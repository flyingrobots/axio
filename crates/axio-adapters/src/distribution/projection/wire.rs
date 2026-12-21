//! Bound the v1 representation before copying strings into every family.
//! For this integer-only schema, compact JSON and JCS have the same byte
//! length. Sorting keys changes their order alone. Count escaped bytes.

use super::{BindingError, ReleaseInput, ReleaseReceipt, invalid};
use axio_core::{InputError, MAX_INPUT_BYTES};
use serde::Serialize;
use std::io::{self, Write};

struct Count(usize);

impl Write for Count {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0 = self.0.saturating_add(bytes.len());
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn bytes<T: Serialize + ?Sized>(value: &T) -> Result<usize, BindingError> {
    let mut count = Count(0);
    serde_json::to_writer(&mut count, value).map_err(|_| invalid("invalid release encoding"))?;
    Ok(count.0)
}

fn check(actual: usize) -> Result<(), BindingError> {
    if actual > MAX_INPUT_BYTES {
        return Err(InputError::InputTooLarge {
            actual,
            limit: MAX_INPUT_BYTES,
        }
        .into());
    }
    Ok(())
}

pub(super) fn check_receipt(receipt: &ReleaseReceipt) -> Result<(), BindingError> {
    check(bytes(receipt)?)
}

pub(super) fn expand(
    mut input: ReleaseInput,
    collector: &str,
) -> Result<ReleaseInput, BindingError> {
    let subject = &input.subject;
    let roster = &input.context.trusted_producers;
    let claims = input.observations.len();
    // Empty placeholders already contribute two quotes each. Seven families
    // and individually bounded AX01 inputs keep all products within usize.
    let content = |s: &str| bytes(s).map(|n| n.saturating_sub(2));
    let mut total = bytes(&input)?;
    for field in [
        &subject.repository,
        &subject.version,
        &subject.source_commit,
        &subject.target_registry,
    ] {
        total = total.saturating_add(content(field)?.saturating_mul(claims));
    }
    let producers = roster.len().saturating_add(claims);
    check(total.saturating_add(content(collector)?.saturating_mul(producers)))?;

    for producers in input.context.trusted_producers.values_mut() {
        for producer in producers {
            collector.clone_into(producer);
        }
    }
    for claim in &mut input.observations {
        collector.clone_into(&mut claim.producer);
        claim.repository.clone_from(&subject.repository);
        claim.version.clone_from(&subject.version);
        claim.source_commit.clone_from(&subject.source_commit);
        claim.target_registry.clone_from(&subject.target_registry);
    }
    Ok(input)
}
