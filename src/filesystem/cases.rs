//! Compare each case to its own row, including ordered recovery and whole reader tuples.
use super::{Check, Findings, input::Index};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn check(
    p: &Value,
    plan: &Value,
    pin: &str,
    index: &Index<'_>,
    f: &mut Findings,
) -> Check<()> {
    let mut expected = BTreeSet::new();
    let files = &p["files"];
    let duplicates = duplicate_keys(files, index);
    for row in plan["cases"].as_array().ok_or("case table")? {
        let key = row["key"].as_str().ok_or("case key")?;
        let path = format!("cases/{key}.json");
        let Some(record) = files.get(&path) else {
            f.add(key, "case", "missing");
            continue;
        };
        expected.insert(path);
        if record["key"]
            .as_str()
            .is_some_and(|k| k != key && duplicates.contains(k))
        {
            f.add(key, "key", "duplicate-case");
        }
        let mut case = Case {
            key,
            files,
            index,
            f,
        };
        for (field, value) in [
            ("schema", json!("keep.case/1")),
            ("key", json!(key)),
            ("run", p["run"].clone()),
            ("plan", json!(pin)),
            ("sequence", json!("retention")),
            ("fixture", json!("one-anchor-root")),
        ] {
            case.f.equal(key, field, record.get(field), &value);
        }
        if record.get("error").is_some() {
            case.f.add(key, "error", "reported-error");
        }
        for field in ["recovery", "retry"] {
            case.f.equal(key, field, record.get(field), &row[field]);
        }
        super::placement::objects(record, plan, &files["environment.json"], key, case.f)?;
        case.events(record, plan)?;
        let mut original = None;
        for phase in ["first", "recovered", "final"] {
            case.reader(record.get(phase), phase, &row[phase])?;
            if row["preserve"] == true || record.get(format!("{phase}_effects")).is_some() {
                let observed = case.effects(record, phase, row)?;
                if phase == "first" {
                    original = observed;
                } else if row["preserve"] == true
                    && observed.is_some()
                    && original.is_some()
                    && original != observed
                {
                    case.f.add(key, phase, "preservation");
                }
            }
        }
    }
    for path in index.keys().filter(|path| path.starts_with("cases/")) {
        if !expected.contains(*path) {
            f.add("", path, "unexpected-case");
        }
    }
    Ok(())
}
struct Case<'a, 'b> {
    key: &'a str,
    files: &'a Value,
    index: &'a Index<'a>,
    f: &'b mut Findings,
}
impl<'a> Case<'a, '_> {
    fn resolve(
        &mut self,
        reference: Option<&Value>,
        field: &str,
        suffix: &str,
    ) -> Check<Option<&'a Value>> {
        let Some(r) = reference.filter(|v| !v.is_null()) else {
            self.f.add(self.key, field, "missing");
            return Ok(None);
        };
        let name = r["path"].as_str().ok_or("invalid reference")?;
        let entry = self.index.get(name).ok_or("unindexed reference")?;
        if *entry != r || name != format!("artifacts/{}-{suffix}", self.key) {
            self.f.add(self.key, field, "reference");
            return Ok(None);
        }
        Ok(self.files.get(name))
    }
    fn events(&mut self, c: &Value, plan: &Value) -> Check<()> {
        let (point, pos) = self
            .key
            .strip_suffix("-0")
            .and_then(|s| s.rsplit_once('-'))
            .ok_or("invalid boundary")?;
        let marker = json!(hex::encode(format!("{point}\t{pos}\n")));
        for field in ["boundary", "reached", "supervisor"] {
            let (ext, expected) = if field == "supervisor" {
                ("json", &plan["termination"])
            } else {
                ("txt", &marker)
            };
            if let Some(v) = self.resolve(c.get(field), field, &format!("{field}.{ext}"))? {
                self.f.equal(self.key, field, Some(v), expected);
            }
        }
        Ok(())
    }
    fn reader(&mut self, r: Option<&Value>, phase: &str, row: &Value) -> Check<()> {
        let Some(v) = self.resolve(r, phase, &format!("{phase}-reader.json"))? else {
            return Ok(());
        };
        self.f.equal(
            self.key,
            &format!("{phase}.retry_started"),
            v.get("retry_started"),
            &json!(phase == "final"),
        );
        for k in ["generation", "head", "root"] {
            let field = format!("{phase}.{k}");
            let Some(actual) = v.get(k) else {
                self.f.add(self.key, &field, "missing");
                continue;
            };
            let observed = if k == "generation" || actual.is_null() {
                actual
            } else {
                if self
                    .resolve(Some(actual), &field, &format!("{phase}-{k}.bin"))?
                    .is_none()
                {
                    continue;
                }
                &actual["blake3"]
            };
            if observed != &row[k] {
                self.f.add(self.key, &field, "illegal-reader");
            }
        }
        Ok(())
    }
    fn effects<'c>(
        &mut self,
        c: &'c Value,
        phase: &str,
        row: &Value,
    ) -> Check<Option<BTreeMap<&'c str, &'c Value>>> {
        let field = format!("{phase}_effects");
        let Some(items) = c[&field].as_array() else {
            self.f.add(self.key, &field, "missing");
            return Ok(None);
        };
        let mut effects = BTreeMap::new();
        let mut seen = BTreeSet::new();
        for effect in items {
            let r = &effect["artifact"];
            let name = effect["name"].as_str().ok_or("effect name")?;
            if !name.split('/').all(super::input::safe) {
                return Err("invalid effect path");
            }
            let path = r["path"].as_str().ok_or("effect path")?;
            let number = path
                .strip_prefix(&format!("artifacts/{}-{phase}-stored-", self.key))
                .and_then(|s| s.strip_suffix(".bin"))
                .and_then(|s| s.parse::<u32>().ok())
                .ok_or("effect coordinate")?;
            self.resolve(Some(r), &field, &format!("{phase}-stored-{number}.bin"))?;
            if !seen.insert(number) || effects.insert(name, r).is_some() {
                return Err("duplicate effect");
            }
        }
        if row["preserve"] == true {
            let recovery = &row["recovery"];
            let stage = format!(
                "retention/{}",
                recovery["stage"].as_str().ok_or("missing stage")?
            );
            let label = format!("{field}.stage");
            if let Some(r) = effects.get(stage.as_str()) {
                self.f
                    .equal(self.key, &label, r.get("length"), &recovery["observed"]);
            } else {
                self.f.add(self.key, &label, "missing");
            }
        } else if items.is_empty() && phase != "first" {
            self.f.add(self.key, &field, "missing");
        }
        Ok(Some(
            effects
                .into_iter()
                .map(|(name, r)| (name, &r["blake3"]))
                .collect(),
        ))
    }
}

// Determine multiplicity before walking the plan so the order of entries is immaterial.
fn duplicate_keys<'a>(files: &'a Value, index: &Index<'_>) -> BTreeSet<&'a str> {
    let mut seen = BTreeSet::new();
    index
        .keys()
        .filter(|name| name.starts_with("cases/"))
        .filter_map(|path| files.get(*path)?.get("key")?.as_str())
        .filter(|key| !seen.insert(*key))
        .collect()
}
