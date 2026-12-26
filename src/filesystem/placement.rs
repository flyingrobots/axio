//! Bind the launcher's placement observations to every opened object.
use super::{Check, Findings};
use serde_json::{Value, json};
use std::collections::BTreeSet;

pub(super) fn check(p: &Value, plan: &Value, f: &mut Findings) -> Check<()> {
    let env = p["files"].get("environment.json").ok_or("environment")?;
    let l = &p["launcher"];
    let required = &plan["required_placement"];
    admission(env, &required["kind"], f)?;
    for field in plan["required_environment"]
        .as_array()
        .ok_or("environment")?
    {
        let name = field.as_str().ok_or("field")?;
        if env[name].as_str().is_none_or(str::is_empty) {
            f.add("", name, "missing");
        }
    }
    for (field, expected) in [
        ("schema", json!("keep.environment/1")),
        ("driver", required["kind"].clone()),
        ("scratch", json!("TMPDIR")),
        ("profile", json!("repository-tasks")),
        ("admission", json!("unchecked-repository-reopen")),
    ] {
        f.equal("", field, env.get(field), &expected);
    }
    for field in ["kind", "image_bytes", "loop", "tool", "mount_id"] {
        let source = if field == "mount_id" { env } else { required };
        f.equal(
            "",
            &format!("placement.{field}"),
            env["placement"].get(field),
            &source[field],
        );
    }
    for (field, expected) in [
        ("exit", json!(0)),
        ("mount_table_changed", json!(false)),
        ("cleanup", json!("released")),
        ("used", json!("TMPDIR")),
        ("formatter", required["tool"].clone()),
        ("kind", required["kind"].clone()),
        ("mount_id", env["mount_id"].clone()),
    ] {
        f.equal("", &format!("launcher.{field}"), l.get(field), &expected);
    }
    if p.get("launcher_blake3").is_none() {
        f.add("", "launcher_blake3", "missing");
    }
    let Some(report) = l["report"].as_str() else {
        f.add("", "launcher.report", "missing");
        return Ok(());
    };
    if report.len() > 4096 {
        return Err("oversized report");
    }
    let raw = report
        .replace("@scratch-", "/tmp/keep-fs-")
        .replace("@loop-", "/dev/loop");
    f.equal(
        "",
        "launcher_blake3",
        p.get("launcher_blake3"),
        &json!(blake3::hash(raw.as_bytes()).to_hex().as_str()),
    );
    if !report_matches(
        &required["image_bytes"],
        l,
        report,
        env["mount_id"].as_str().unwrap_or(""),
    ) {
        f.add("", "launcher.report", "placement");
    }
    Ok(())
}

fn report_matches(size: &Value, l: &Value, report: &str, mount: &str) -> bool {
    let Some(dirs) = l["final_directories"].as_array() else {
        return false;
    };
    let lines: Vec<_> = report.lines().collect();
    let [
        made,
        root,
        tmp,
        stable,
        root_id,
        tmp_id,
        unused,
        used,
        released,
    ] = lines.as_slice()
    else {
        return false;
    };
    let Some(scratch) = released.strip_prefix("released @scratch-") else {
        return false;
    };
    let Some(source) = root
        .split_whitespace()
        .find(|s| s.starts_with("source=@loop-"))
    else {
        return false;
    };
    if source
        .strip_prefix("source=@loop-")
        .is_none_or(|s| s.parse::<u32>().is_err())
        || !scratch
            .split_once('-')
            .is_some_and(|(a, b)| a.parse::<u32>().is_ok() && b.parse::<u16>().is_ok())
        || !report.ends_with('\n')
        || !report
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b" \n.=_-,:@/".contains(&b))
        || dirs.len() != 2
        || mount.is_empty()
        || !mount.bytes().all(|b| b.is_ascii_digit())
        || *made != format!("made ext4 with mkfs.ext4 in {size} bytes")
        || *stable != "the mount table did not change during the campaign"
        || *unused != "KEEP_TEST_SCRATCH_ROOT was not used"
        || *used != "TMPDIR was used"
    {
        return false;
    }
    for (var, observation, last) in [
        ("TMPDIR", tmp, tmp_id),
        ("KEEP_TEST_SCRATCH_ROOT", root, root_id),
    ] {
        let prefix = format!(
            "observed {var}: type=ext4 mount-point=@scratch-{scratch}/m mount-id={mount} {source} image=@scratch-{scratch}/image "
        );
        if !observation.strip_prefix(&prefix).is_some_and(options)
            || !dirs.iter().any(|d| {
                d["variable"] == var
                    && d["device"].is_u64()
                    && d["inode"].is_u64()
                    && *last
                        == format!(
                            "{var} is still mount-id={mount} device={} inode={}",
                            d["device"], d["inode"]
                        )
            })
        {
            return false;
        }
    }
    true
}

fn options(text: &str) -> bool {
    let Some((mount, fs)) = text.split_once(" filesystem-options=") else {
        return false;
    };
    mount.starts_with("mount-options=")
        && !fs.is_empty()
        && !text.contains(['@', '/'])
        && !mount.contains(' ')
        && !fs.contains(' ')
}

pub(super) fn objects(
    c: &Value,
    plan: &Value,
    env: &Value,
    key: &str,
    f: &mut Findings,
) -> Check<()> {
    let Some(opened) = c["opened"].as_array() else {
        f.add(key, "opened", "missing");
        return Ok(());
    };
    let expected = plan["required_placement"]
        .get("objects")
        .ok_or("objects")?
        .as_array()
        .ok_or("placement objects")?;
    let mut seen = BTreeSet::new();
    for o in opened {
        if !expected.contains(&o["object"]) || !seen.insert(o["object"].as_str()) {
            f.add(key, "opened", "coverage");
        }
        f.equal(
            key,
            "opened.driver",
            o.get("driver"),
            plan["required_placement"].get("kind").ok_or("kind")?,
        );
        f.equal(key, "opened.mount_id", o.get("mount_id"), &env["mount_id"]);
    }
    if expected.iter().any(|v| !seen.contains(&v.as_str())) {
        f.add(key, "opened", "missing");
    }
    Ok(())
}

// The underlying filesystem and the driver reporting the mount can differ.
fn admission(env: &Value, required: &Value, f: &mut Findings) -> Check<()> {
    let Some(probe) = env.get("admission_probe") else {
        return Ok(());
    };
    let fs = probe["filesystem"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or("invalid filesystem observation")?;
    let admitted = probe["admitted"]
        .as_bool()
        .ok_or("invalid admission observation")?;
    match (required == fs, admitted) {
        (false, true) => f.add("", "admission_probe.filesystem", "outside-profile-admitted"),
        (false, false) => f.add("", "admission_probe.filesystem", "outside-profile"),
        (true, false) => f.add("", "admission_probe.admitted", "refused"),
        (true, true) => {}
    }
    Ok(())
}
