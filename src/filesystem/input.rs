//! Bounded local acquisition and closed Keep plan vocabulary.
use super::{Check, Findings, digest};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsStr,
};

#[cfg(unix)]
pub(super) fn read(path: &OsStr, limit: usize) -> Check<Value> {
    use rustix::fs::{CWD, Mode, OFlags, openat};
    use std::{
        fs::File,
        io::Read,
        path::{Component, Path},
    };
    // Components normalizes trailing directory syntax, which would change the target.
    let raw = path.as_encoded_bytes();
    if raw.ends_with(b"/") || raw.ends_with(b"/.") {
        return Err("expected file path");
    }
    let mut parts = Path::new(path).components().peekable();
    let mut parent = None;
    while let Some(part) = parts.next() {
        if part == Component::ParentDir {
            return Err("parent traversal");
        }
        let mut flags =
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC | OFlags::NOCTTY;
        if parts.peek().is_some() {
            flags |= OFlags::DIRECTORY;
        }
        let dir = parent.as_ref().map_or(CWD, std::os::fd::AsFd::as_fd);
        let fd =
            openat(dir, part.as_os_str(), flags, Mode::empty()).map_err(|_| "cannot open input")?;
        parent = Some(fd);
    }
    let file = File::from(parent.ok_or("empty path")?);
    if !file.metadata().is_ok_and(|m| m.is_file()) {
        return Err("expected regular file");
    }
    let mut raw = Vec::new();
    file.take(u64::try_from(limit).map_err(|_| "invalid limit")? + 1)
        .read_to_end(&mut raw)
        .map_err(|_| "read failed")?;
    if raw.len() > limit {
        return Err("input too large");
    }
    axio_core::parse_strict_json_value(&raw).map_err(|_| "invalid JSON input")
}
#[cfg(not(unix))]
pub(super) fn read(_: &OsStr, _: usize) -> Check<Value> {
    Err("requires Unix descriptor-relative input")
}

fn exact(v: &Value, names: &str) -> bool {
    v.as_object().is_some_and(|o| {
        o.len() == names.split_whitespace().count()
            && names.split_whitespace().all(|k| o.contains_key(k))
    })
}
fn is_hex(v: &Value, len: usize) -> bool {
    v.as_str().is_some_and(|s| {
        s.len() == len
            && s.bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    })
}
fn strings(v: &Value) -> Check<BTreeSet<&str>> {
    let items = v.as_array().ok_or("expected array")?;
    let set: BTreeSet<_> = items.iter().filter_map(Value::as_str).collect();
    if set.is_empty() || set.contains("") || items.len() != set.len() {
        return Err("invalid plan set");
    }
    Ok(set)
}

fn legal_tuple(v: &Value) -> bool {
    exact(v, "generation head root")
        && (v == &json!({"generation":null,"head":null,"root":null})
            || (v["generation"].is_u64() && is_hex(&v["head"], 64) && is_hex(&v["root"], 64)))
}

fn parameters(p: &Value) -> Check<()> {
    let placement = &p["required_placement"];
    let fixture = &p["fixture"];
    let term = &p["termination"];
    if !["head", "root", "catalog", "segment"]
        .iter()
        .all(|k| is_hex(&fixture[*k], 64))
        || !term["signal"].is_u64()
        || !term["code"].is_null()
        || term["ready"].as_str().is_none_or(str::is_empty)
        || !placement["image_bytes"].is_u64()
        || placement["loop"] != true
        || placement["tool"] != "mkfs.ext4"
        || strings(&p["controls"])? != BTreeSet::from(["missing-reader", "mixed-generation"])
    {
        return Err("unsupported campaign parameters");
    }
    Ok(())
}

pub(super) fn validate_plan(p: &Value) -> Check<()> {
    if !exact(
        p,
        "candidate_binary candidate_commit cases controls dependency_lock fixture harness hash oracle policy profile repetitions required_environment required_placement schema sequence termination",
    ) || p["schema"] != "keep.plan/1"
        || p["policy"] != "keep.retention-process-death/1"
        || p["profile"] != "linux-ext4"
        || p["sequence"] != "retention"
        || p["hash"] != "blake3"
        || p["repetitions"] != 1
        || !is_hex(&p["candidate_commit"], 40)
        || !["candidate_binary", "dependency_lock", "harness", "oracle"]
            .iter()
            .all(|k| is_hex(&p[*k], 64))
        || !exact(&p["fixture"], "head root catalog segment")
        || !exact(&p["termination"], "code ready signal")
        || !exact(
            &p["required_placement"],
            "image_bytes kind loop objects tool",
        )
        || p["required_placement"].get("kind").ok_or("kind")? != "ext4"
    {
        return Err("unsupported plan");
    }
    strings(&p["required_environment"])?;
    strings(p["required_placement"].get("objects").ok_or("objects")?)?;
    parameters(p)?;
    let rows = p["cases"]
        .as_array()
        .filter(|a| !a.is_empty())
        .ok_or("empty plan")?;
    let mut keys = BTreeSet::new();
    for row in rows {
        let key = row["key"].as_str().ok_or("missing case key")?;
        if !exact(row, "key first recovered final recovery retry preserve")
            || !keys.insert(key)
            || !safe(key)
            || !key.ends_with("-0")
            || !row["preserve"].is_boolean()
            || !["first", "recovered", "final"]
                .iter()
                .all(|k| legal_tuple(&row[*k]))
            || !(row["retry"].is_string() || exact(&row["retry"], "expected observed reason stage"))
            || !(exact(&row["recovery"], "outcome steps")
                && row["recovery"].get("steps").ok_or("steps")?.is_array()
                || exact(&row["recovery"], "expected observed reason stage"))
        {
            return Err("unsupported case predicate");
        }
    }
    Ok(())
}
pub(super) fn safe(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}
fn allowed(path: &str) -> bool {
    matches!(path, "plan.json" | "environment.json")
        || path.split_once('/').is_some_and(|(dir, name)| {
            safe(name)
                && (dir == "cases" && name.rsplit_once('.').is_some_and(|(_, ext)| ext == "json")
                    || dir == "artifacts"
                        && [".bin", ".txt", ".json"]
                            .iter()
                            .any(|ext| name.ends_with(ext)))
        })
}
pub(super) type Index<'a> = BTreeMap<&'a str, &'a Value>;
pub(super) fn index<'a>(p: &'a Value, f: &mut Findings) -> Check<Index<'a>> {
    let idx = &p["index"];
    if p["schema"] != "keep.campaign/1"
        || idx["schema"] != "keep.index/1"
        || idx["artifacts"] != "keep.artifact/1"
        || !is_hex(&p["run"], 64)
    {
        return Err("unknown campaign");
    }
    f.equal("", "run", idx.get("run"), &p["run"]);
    f.equal(
        "",
        "index_blake3",
        p.get("index_blake3"),
        &json!(digest(idx)?),
    );
    let files = p["files"].as_object().ok_or("missing files")?;
    let entries = idx["files"].as_array().ok_or("missing index")?;
    if !(1..=2048).contains(&entries.len())
        || files.len() != entries.len()
        || !files.contains_key("plan.json")
        || !files.contains_key("environment.json")
    {
        return Err("index coverage");
    }
    let mut index = Index::new();
    for entry in entries {
        let name = entry["path"].as_str().ok_or("missing path")?;
        if !allowed(name)
            || !exact(entry, "path length blake3")
            || index.insert(name, entry).is_some()
        {
            return Err("invalid or duplicate path");
        }
        let item = files.get(name).ok_or("missing indexed file")?;
        let bytes = if name.rsplit_once('.').is_some_and(|(_, ext)| ext == "json") {
            axio_core::encode_value_jcs(item)
                .map_err(|_| "invalid member")?
                .into_bytes()
        } else {
            hex::decode(item.as_str().ok_or("expected hex")?).map_err(|_| "invalid hex")?
        };
        if bytes.len() > 65536 {
            return Err("oversized member");
        }
        if entry["length"] != bytes.len()
            || entry["blake3"] != blake3::hash(&bytes).to_hex().as_str()
        {
            f.add("", name, "integrity");
        }
    }
    Ok(index)
}
