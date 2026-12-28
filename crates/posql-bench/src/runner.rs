use crate::{
    Result,
    metrics::{self, Record},
    workload::{self, Step},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    env, fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

const G95: &str = "33f469cddbcce3fa9c9e24ece900e3b89da334f90e4314ed2550d22a50bd2661";
const REV95: &str = "7aa2d043d799a3e57eb1d04296e0291c6c6b6cc7";
const G94: &str = "0c4735c69e59d3be74302eb3c65b1b2a1ffc14ad0cc73ea13da325e4f16d3019";
const REV94: &str = "41839491882fa903442489f7edc61fd6038b3392";
const LEGACY: &str = "eb4b174dbfe62a6eb6209b1b30a80f6949da2ab940db13aac6cf282e2c9f3d34";
#[derive(Deserialize)]
struct Binary {
    path: PathBuf,
    revision: String,
}
type Binaries = BTreeMap<String, Binary>;

fn sha(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::with_capacity(64), |mut s, b| {
            use std::fmt::Write;
            write!(s, "{b:02x}").unwrap();
            s
        })
}
fn hash(file: &Path) -> Result<String> {
    Ok(sha(&fs::read(file)?))
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn save(path: &Path, value: &impl Serialize) -> Result<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, serde_json::to_vec(value)?)?;
    fs::rename(tmp, path)?;
    Ok(())
}
fn load(path: &Path) -> Result<Value> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

fn inputs(bins: &Binaries, steps: &[Step]) -> Result<Value> {
    let mut hashes = BTreeMap::new();
    let mut revisions = BTreeMap::new();
    for key in steps.iter().map(|s| s.baseline.as_str()).chain(["B"]) {
        if hashes.contains_key(key) {
            continue;
        }
        let bin = bins.get(key).ok_or("missing binary")?;
        let digest = hash(&bin.path)?;
        if bin.revision.len() != 40
            || !bin.revision.bytes().all(|b| b.is_ascii_hexdigit())
            || (key == "v5" && (digest != G95 || bin.revision != REV95))
            || (key == "v4" && (digest != G94 || bin.revision != REV94))
            || (key == "v3"
                && (digest != LEGACY || bin.revision != "b439cd317a5bc35feec65fae0b802e215885a976"))
        {
            return Err("wrong reference identity".into());
        }
        hashes.insert(key, digest);
        revisions.insert(key, bin.revision.clone());
    }
    if env::var("POSQL_LAB_PIN_PG").as_deref() != Ok("1") {
        return Err("set POSQL_LAB_PIN_PG=1 to keep PG on the same CPUs".into());
    }
    let mut tools = BTreeMap::new();
    for file in [
        "Cargo.lock",
        "tests/performance/lab.py",
        "tests/clients/orm/tedious/connection92.mjs",
        "tests/clients/orm/products.sql",
        "tests/clients/orm/fixture93.py",
        "tests/clients/orm/g91.py",
        "tests/clients/orm/g92.py",
        "tests/g7_load.py",
        "tests/g5_load.py",
        "tests/load.py",
        "tests/smoke.py",
        "docs/g9.2/cases.json",
        "docs/g9.3/cases.json",
        "tests/clients/orm/fixture94.py",
        "tests/clients/orm/orders.sql",
        "tests/performance/fixtures/scale94.sql",
        "tests/performance/fixtures/r06.sql",
        "tests/performance/fixtures/r12.sql",
        "tests/performance/fixtures/r15.sql",
        "tests/performance/fixtures/r16.sql",
        "tests/performance/fixtures/r17.sql",
        "tests/performance/fixtures/r18.sql",
        "tests/performance/fixtures/r19.sql",
        "tests/performance/fixtures/r20.sql",
        "tests/performance/fixtures/r21.sql",
        "tests/performance/fixtures/r22.sql",
        "tests/performance/fixtures/r23.sql",
        "tests/performance/fixtures/r24.sql",
        "tests/performance/fixtures/r25.sql",
        "tests/performance/fixtures/r26.sql",
        "tests/clients/orm/tedious/g94.mjs",
        "tests/clients/orm/tedious/package-lock.json",
        "tests/clients/orm/efcore/bin/Release/net10.0/PoSQL.Orm.dll",
        "tests/clients/orm/efcore/packages.lock.json",
        "crates/posql-catalog/src/lab-v3.toml",
        "crates/posql-catalog/src/lab-v4.toml",
        "docs/g9.4/cases.json",
    ] {
        tools.insert(file, hash(Path::new(file))?);
    }
    if steps[0].format >= 5 || steps[0].baseline == "v4" {
        for file in [
            "tests/performance/workloads/g95.toml",
            "tests/clients/orm/fixture95.py",
            "tests/clients/orm/shipments.sql",
            "docs/g9.5/cases.json",
            "crates/posql-catalog/src/lab-v5.toml",
            "tests/performance/fixtures/scale95.sql",
            "tests/performance/fixtures/r27.sql",
            "tests/performance/fixtures/r28.sql",
            "tests/performance/fixtures/r29.sql",
            "tests/performance/fixtures/r30.sql",
            "tests/performance/fixtures/r31.sql",
            "tests/performance/fixtures/r32.sql",
            "tests/performance/fixtures/r33.sql",
            "tests/performance/fixtures/r34.sql",
            "tests/performance/fixtures/t1.sql",
            "tests/performance/fixtures/t2.sql",
        ] {
            tools.insert(file, hash(Path::new(file))?);
        }
    }
    if steps[0].args.is_some() {
        for file in [
            "tests/performance/workloads/g96.toml",
            "docs/g9.6/cases.json",
            "docs/g9.6/check_scales.py",
            "docs/g9.6/recheck.py",
            "crates/posql-catalog/src/lab-v6.toml",
            "tests/performance/fixtures/r35.sql",
            "tests/performance/fixtures/r36.sql",
            "tests/performance/fixtures/r37.sql",
            "tests/performance/fixtures/r38.sql",
            "tests/performance/fixtures/r39.sql",
            "tests/performance/fixtures/r40.sql",
            "tests/performance/fixtures/r41.sql",
            "tests/performance/fixtures/r42.sql",
            "tests/performance/fixtures/o42.sql",
        ] {
            tools.insert(file, hash(Path::new(file))?);
        }
    }
    tools.insert("posql-bench", hash(&env::current_exe()?)?);
    let mut machine = String::new();
    for path in [
        "/proc/sys/kernel/random/boot_id",
        "/sys/fs/cgroup/cpu.max",
        "/sys/fs/cgroup/memory.max",
    ] {
        machine.push_str(&fs::read_to_string(path)?);
    }
    let affinity = fs::read_to_string("/proc/self/status")?
        .lines()
        .find(|s| s.starts_with("Cpus_allowed_list:"))
        .ok_or("missing CPU affinity")?
        .to_owned();
    machine.push_str(&affinity);
    let mut versions = BTreeMap::new();
    for tool in ["node", "dotnet", "python3"] {
        let version = Command::new(tool).arg("--version").output()?;
        if !version.status.success() {
            return Err("missing lab runtime".into());
        }
        versions.insert(tool, String::from_utf8(version.stdout)?.trim().to_owned());
    }
    Ok(
        json!({"pin_pg":true,"affinity":affinity,"versions":versions,"hashes":hashes,"revisions":revisions,"tools":tools,"machine":sha(machine.as_bytes()),"pg":170012}),
    )
}

// A partial group never has a seal. Bind every complete group to both
// the immutable runner inputs and the PG fixture recreated at resume.
fn group_seal(dir: &Path, data: &[u8]) -> Result<String> {
    let id = format!(
        "{}{}{}",
        hash(&dir.join("manifest.json"))?,
        hash(&dir.join("fixture.json"))?,
        sha(data)
    );
    Ok(sha(id.as_bytes()))
}

fn read_group(dir: &Path, group: usize) -> Result<Vec<Record>> {
    let file = dir.join(format!("group-{group}.json"));
    let data = fs::read(&file)?;
    if group_seal(dir, &data)? != fs::read_to_string(file.with_extension("sha256"))? {
        return Err("group checksum mismatch".into());
    }
    Ok(serde_json::from_slice(&data)?)
}

fn finish(dir: &Path, plan: &[Step], manifest: &Value) -> Result<()> {
    let mut rows = Vec::new();
    for g in 1..=plan.last().ok_or("empty plan")?.group {
        rows.extend(read_group(dir, g)?);
    }
    let summary = metrics::summarize(plan, &rows, &manifest["inputs"]["hashes"])?;
    let mut raw = fs::File::create(dir.join("samples.jsonl"))?;
    for row in &rows {
        serde_json::to_writer(&raw, row)?;
        writeln!(raw)?;
    }
    save(&dir.join("summary.json"), &summary)?;
    let mut seal = BTreeMap::new();
    for name in [
        "manifest.json",
        "fixture.json",
        "samples.jsonl",
        "summary.json",
        "attempts.json",
    ] {
        seal.insert(name, hash(&dir.join(name))?);
    }
    save(&dir.join("checksums.json"), &seal)?;
    verify(dir)
}

pub fn verify(dir: &Path) -> Result<()> {
    let seal = load(&dir.join("checksums.json"))?;
    let manifest = load(&dir.join("manifest.json"))?;
    let profile = manifest["profile"].as_str().ok_or("profile")?;
    let paging = profile.starts_with("g96:");
    let scoped = profile.starts_with("g95:");
    let enhanced = manifest["schema"] == schema(profile);
    if (scoped || paging) && !enhanced {
        return Err("wrong evidence schema for workload".into());
    }
    if !enhanced
        && (manifest.get("schema").is_some() || manifest["stage"].as_u64().unwrap_or(9) > 4)
    {
        return Err("missing or unknown evidence schema".into());
    }
    if enhanced && hash(&dir.join("fixture.json"))? != seal["fixture.json"] {
        return Err("changed fixture".into());
    }
    for file in [
        "manifest.json",
        "samples.jsonl",
        "summary.json",
        "attempts.json",
    ] {
        if hash(&dir.join(file))? != seal[file] {
            return Err("invalid report digest".into());
        }
    }
    let plan = workload::plan(
        manifest["profile"].as_str().ok_or("profile")?,
        serde_json::from_value(manifest["stage"].clone())?,
    )?;
    if manifest["plan"] != json!(plan)
        || manifest["spec"] != sha(workload::spec(profile).as_bytes())
        || (!scoped && !paging && manifest["inputs"]["hashes"]["v3"] != LEGACY)
        || (scoped
            && manifest["inputs"]["tools"]["tests/performance/workloads/g95.toml"]
                != manifest["spec"])
        || (paging
            && manifest["inputs"]["tools"]["tests/performance/workloads/g96.toml"]
                != manifest["spec"])
        || (profile == "g96:control"
            && (manifest["inputs"]["hashes"]["v5"] != G95
                || manifest["inputs"]["revisions"]["v5"] != REV95))
        || (profile == "g95:control"
            && (manifest["inputs"]["hashes"]["v4"] != G94
                || manifest["inputs"]["revisions"]["v4"] != REV94))
    {
        return Err("schedule or reference differs".into());
    }
    for key in plan.iter().map(|s| s.baseline.as_str()).chain(["B"]) {
        for (field, len) in [("hashes", 64), ("revisions", 40)] {
            let s = manifest["inputs"][field][key]
                .as_str()
                .ok_or("missing identity")?;
            if s.len() != len || !s.bytes().all(|c| c.is_ascii_hexdigit()) {
                return Err("invalid identity".into());
            }
        }
    }
    if !scoped
        && !paging
        && manifest["inputs"]["revisions"]["v3"] != "b439cd317a5bc35feec65fae0b802e215885a976"
    {
        return Err("wrong reference revision".into());
    }
    let rows = BufReader::new(fs::File::open(dir.join("samples.jsonl"))?)
        .lines()
        .map(|line| Ok(serde_json::from_str(&line?)?))
        .collect::<Result<Vec<Record>>>()?;
    if enhanced {
        for row in &rows {
            row.check_clocks()?;
        }
    }
    let summary = metrics::summarize(&plan, &rows, &manifest["inputs"]["hashes"])?;
    if serde_json::to_vec(&summary)? != fs::read(dir.join("summary.json"))? {
        return Err("summary mismatch".into());
    }
    println!(
        "BENCH-{} verified {} runs",
        if paging {
            96
        } else if scoped {
            95
        } else {
            94
        },
        plan.len()
    );
    Ok(())
}

fn schema(profile: &str) -> u8 {
    if profile.starts_with("g96:") {
        4
    } else if profile.starts_with("g95:") {
        3
    } else {
        2
    }
}

pub fn run(profile: &str, stage: u8, files: &Path, dir: &Path, resume: bool) -> Result<()> {
    let plan = workload::plan(profile, stage)?;
    let bins: Binaries = serde_json::from_slice(&fs::read(files)?)?;
    let manifest = json!({"schema":schema(profile),"profile":profile,"stage":stage,"plan":plan,"spec":sha(workload::spec(profile).as_bytes()),"inputs":inputs(&bins,&plan)?});
    let mut attempts: Vec<Value> = if resume {
        if dir.join("checksums.json").exists() || load(&dir.join("manifest.json"))? != manifest {
            return Err("completed or mismatched run".into());
        }
        serde_json::from_slice(&fs::read(dir.join("attempts.json"))?)?
    } else {
        fs::create_dir(dir)?;
        save(&dir.join("manifest.json"), &manifest)?;
        Vec::new()
    };
    attempts.push(json!({"utc":now(),"resume":resume}));
    save(&dir.join("attempts.json"), &attempts)?;
    save(
        &dir.join("progress.json"),
        &json!({"phase":"setup","total":plan.len(),"utc":now()}),
    )?;
    let mut process = Command::new("python3")
        .arg("-u")
        .arg("tests/performance/lab.py")
        .arg(env::current_exe()?)
        .arg(plan[0].orders.to_string())
        .arg(plan[0].format.to_string())
        .stdout(Stdio::piped())
        .stdin(Stdio::piped())
        .spawn()?;
    let mut input = process.stdin.take().unwrap();
    let mut output = BufReader::new(process.stdout.take().unwrap());
    let mut message = || -> Result<Value> {
        loop {
            let mut line = String::new();
            if output.read_line(&mut line)? == 0 {
                return Err("disposable lab terminated".into());
            }
            let value: Value = serde_json::from_str(&line)?;
            if value["heartbeat"] != true {
                return Ok(value);
            }
            let path = dir.join("progress.json");
            let mut progress = load(&path)?;
            progress["utc"] = json!(now());
            save(&path, &progress)?;
        }
    };
    let result = (|| -> Result<()> {
        let ready = message()?;
        if ready["phase"] != "ready"
            || ready["fixture"].as_object().map(|x| x.len())
                != Some(if plan[0].format >= 5 { 7 } else { 6 })
        {
            return Err("lab not ready".into());
        }
        let fixture = dir.join("fixture.json");
        if fixture.exists() {
            if load(&fixture)? != ready["fixture"] {
                return Err("different lab data".into());
            }
        } else {
            save(&fixture, &ready["fixture"])?;
        }
        let mut done = 0;
        let start = Instant::now();
        for group in plan.chunk_by(|x, y| x.group == y.group) {
            let id = group[0].group;
            let file = dir.join(format!("group-{id}.json"));
            if resume && file.with_extension("sha256").exists() {
                let rows = read_group(dir, id)?;
                metrics::summarize(group, &rows, &manifest["inputs"]["hashes"])?;
                done += rows.len();
                continue;
            }
            let mut rows = Vec::new();
            for step in group {
                let mut item = json!(step);
                let key = if step.side.starts_with('A') {
                    step.baseline.as_str()
                } else {
                    "B"
                };
                item["binary"] = json!(bins[key].path.canonicalize()?);
                println!(
                    "{}/{} {} {} {} x{} {}",
                    done + 1,
                    plan.len(),
                    profile,
                    step.code,
                    step.client,
                    step.sessions,
                    step.side
                );
                let update = |phase: &str| {
                    save(
                        &dir.join("progress.json"),
                        &json!({"done":done,"total":plan.len(),"step":step,"phase":phase,"utc":now(),"elapsed":start.elapsed().as_secs(),"remaining_measure_s":(plan.len()-done) as u64*(step.warm+step.duration)}),
                    )
                };
                update("launch")?;
                writeln!(input, "{item}")?;
                loop {
                    let reply = message()?;
                    if let Some(phase) = reply["phase"].as_str() {
                        update(phase)?;
                        continue;
                    }
                    let row = Record {
                        step: step.clone(),
                        sample: serde_json::from_value(reply["result"].clone())?,
                    };
                    row.check(step)?;
                    row.check_clocks()?;
                    rows.push(row);
                    break;
                }
                done += 1;
                if dir.join("pause").exists() {
                    update_paused(dir, done, plan.len(), step)?;
                    return Err("operator pause; resume from the start of this group".into());
                }
            }
            save(&file, &rows)?;
            let tmp = file.with_extension("pending");
            fs::write(&tmp, group_seal(dir, &fs::read(&file)?)?)?;
            fs::rename(tmp, file.with_extension("sha256"))?;
        }
        Ok(())
    })();
    drop(input);
    let status = process.wait()?;
    if let Err(err) = result {
        save(
            &dir.join(format!("failure-{}.json", attempts.len())),
            &json!({"utc":now(),"progress":load(&dir.join("progress.json"))?}),
        )?;
        return Err(err);
    }
    if !status.success() || inputs(&bins, &plan)? != manifest["inputs"] {
        return Err("inputs changed during run".into());
    }
    finish(dir, &plan, &manifest)?;
    save(
        &dir.join("progress.json"),
        &json!({"done":plan.len(),"total":plan.len(),"phase":"done","utc":now()}),
    )
}

fn update_paused(dir: &Path, done: usize, total: usize, step: &Step) -> Result<()> {
    save(
        &dir.join("progress.json"),
        &json!({"done":done,"total":total,"step":step,"phase":"paused","utc":now()}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pin_paging_workload_and_control_identity() {
        let spec = workload::spec("g96:control");
        assert_eq!(
            sha(spec.as_bytes()),
            "4f6171a27aab2fb27f0c376e289f7649434b4d410996f078c04bd5f76f28cf17"
        );
        let config: toml::Value = toml::from_str(spec).unwrap();
        assert_eq!(config["reference_gateway"].as_str(), Some(REV95));
        assert_eq!(config["reference_sha256"].as_str(), Some(G95));
        assert_eq!(schema("g96:control"), 4);
        let mut bins = Binaries::new();
        bins.insert(
            "v5".to_owned(),
            Binary {
                path: env::current_exe().unwrap(),
                revision: REV95.to_owned(),
            },
        );
        let plan = workload::plan("g96:control", 6).unwrap();
        assert_eq!(
            inputs(&bins, &plan).unwrap_err().to_string(),
            "wrong reference identity"
        );
    }
    #[test]
    fn pin_scoped_workload_and_control_identity() {
        let spec = workload::spec("g95:control");
        let config: toml::Table = toml::from_str(spec).unwrap();
        assert_eq!(
            sha(spec.as_bytes()),
            "2497923bd26454a4ff7c05214e69d0eee7f88cd88dc4cb46478fc97f0ffd3069"
        );
        assert_eq!(config["workload"].as_str(), Some("g95"));
        assert_eq!(config["version"].as_integer(), Some(1));
        assert_eq!(config["reference_catalog_format"].as_integer(), Some(4));
        assert_eq!(config["reference_gateway"].as_str(), Some(REV94));
        assert_eq!(config["reference_sha256"].as_str(), Some(G94));
        // The old release must match its binary hash, even if given its true Git SHA.
        let bins = BTreeMap::from([(
            "v4".to_owned(),
            Binary {
                path: env::current_exe().unwrap(),
                revision: REV94.to_owned(),
            },
        )]);
        let plan = workload::plan("g95:control", 6).unwrap();
        assert_eq!(
            inputs(&bins, &plan).unwrap_err().to_string(),
            "wrong reference identity"
        );
    }

    #[test]
    fn group_replay_binds_samples_manifest_and_fixture() {
        let dir = env::temp_dir().join(format!("posql-group-{}-{}", std::process::id(), now()));
        fs::create_dir(&dir).unwrap();
        let seal = dir.join("group-1.sha256");
        let group = dir.join("group-1.json");
        let manifest = dir.join("manifest.json");
        let fixture = dir.join("fixture.json");
        fs::write(&group, "[]").unwrap();
        fs::write(&manifest, "v1").unwrap();
        fs::write(&fixture, "six").unwrap();
        assert!(read_group(&dir, 1).is_err());
        fs::write(&seal, group_seal(&dir, b"[]").unwrap()).unwrap();
        assert!(read_group(&dir, 1).is_ok());
        for (file, original) in [(&manifest, "v1"), (&fixture, "six"), (&group, "[]")] {
            fs::write(file, "different").unwrap();
            assert!(read_group(&dir, 1).is_err());
            fs::write(file, original).unwrap();
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
