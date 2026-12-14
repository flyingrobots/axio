# Pinned official Rust 1.100.1 slim Debian Bookworm image (multi-arch index digest).
# Build: docker build -f experiments/m0/Dockerfile -t axio-m0-operational:local .
# Run offline: docker run --rm --network=none axio-m0-operational:local
FROM rust:1.100.1-slim-bookworm@sha256:e7e97f5b70b6b2ddad4aa07a235d2cf56863618ea254483aebf9e93fbac6f3bc

RUN apt-get update \
    && apt-get install --no-install-recommends -y python3 time \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /work

COPY docs/m0 /work/docs/m0
COPY experiments/m0/manifest.json /work/experiments/m0/manifest.json
COPY experiments/m0/measure_operational.py /work/experiments/m0/measure_operational.py
COPY experiments/m0/harness /work/experiments/m0/harness
COPY experiments/m0/candidates /work/experiments/m0/candidates

RUN CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/tmp/axio-m0-build \
    cargo build --release --locked --manifest-path /work/experiments/m0/harness/Cargo.toml \
    && cp /tmp/axio-m0-build/release/axio-m0-harness /usr/local/bin/axio-m0-harness \
    && CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/tmp/axio-m0-build \
    cargo build --release --locked --manifest-path /work/experiments/m0/candidates/regorus-rego/Cargo.toml \
    && cp /tmp/axio-m0-build/release/axio-m0-regorus /usr/local/bin/axio-m0-regorus \
    && CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/tmp/axio-m0-build \
    cargo build --release --locked --manifest-path /work/experiments/m0/candidates/rust-dedicated/Cargo.toml \
    && cp /tmp/axio-m0-build/release/axio-m0-rust-dedicated /usr/local/bin/axio-m0-rust-dedicated \
    && rm -rf /tmp/axio-m0-build /usr/local/cargo/registry/cache

ENV LC_ALL=C
ENV TZ=UTC

ENTRYPOINT ["python3", "/work/experiments/m0/measure_operational.py", "--container-mode", "--repo", "/work"]
