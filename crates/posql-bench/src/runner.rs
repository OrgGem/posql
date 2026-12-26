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
            || (key == "v3"
                && (digest != LEGACY || bin.revision != "b439cd317a5bc35feec65fae0b802e215885a976"))
        {
            return Err("wrong reference identity".into());
        }
        hashes.insert(key, digest);
        revisions.insert(key, bin.revision.clone());
    }
    let mut tools = BTreeMap::new();
    for file in [
        "Cargo.lock",
        "tests/performance/lab.py",
        "tests/clients/orm/fixture94.py",
        "tests/clients/orm/orders.sql",
        "tests/performance/fixtures/scale94.sql",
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
    tools.insert("posql-bench", hash(&env::current_exe()?)?);
    let mut machine = String::new();
    for path in [
        "/proc/sys/kernel/random/boot_id",
        "/sys/fs/cgroup/cpu.max",
        "/sys/fs/cgroup/memory.max",
    ] {
        machine.push_str(&fs::read_to_string(path)?);
    }
    Ok(
        json!({"hashes":hashes,"revisions":revisions,"tools":tools,"machine":sha(machine.as_bytes()),"pg":170012}),
    )
}

fn read_group(dir: &Path, group: usize) -> Result<Vec<Record>> {
    let file = dir.join(format!("group-{group}.json"));
    let data = fs::read(&file)?;
    if sha(&data) != fs::read_to_string(file.with_extension("sha256"))? {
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
    let manifest = load(&dir.join("manifest.json"))?;
    let plan = workload::plan(
        manifest["profile"].as_str().ok_or("profile")?,
        serde_json::from_value(manifest["stage"].clone())?,
    )?;
    if manifest["plan"] != json!(plan)
        || manifest["spec"] != sha(workload::SPEC.as_bytes())
        || manifest["inputs"]["hashes"]["v3"] != LEGACY
    {
        return Err("schedule or reference differs".into());
    }
    let rows = BufReader::new(fs::File::open(dir.join("samples.jsonl"))?)
        .lines()
        .map(|line| Ok(serde_json::from_str(&line?)?))
        .collect::<Result<Vec<Record>>>()?;
    let summary = metrics::summarize(&plan, &rows, &manifest["inputs"]["hashes"])?;
    if serde_json::to_vec(&summary)? != fs::read(dir.join("summary.json"))? {
        return Err("summary mismatch".into());
    }
    println!("BENCH-94 verified {} runs", plan.len());
    Ok(())
}

pub fn run(profile: &str, stage: u8, files: &Path, dir: &Path, resume: bool) -> Result<()> {
    let plan = workload::plan(profile, stage)?;
    let bins: Binaries = serde_json::from_slice(&fs::read(files)?)?;
    let manifest = json!({"profile":profile,"stage":stage,"plan":plan,"spec":sha(workload::SPEC.as_bytes()),"inputs":inputs(&bins,&plan)?});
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
        .stdout(Stdio::piped())
        .stdin(Stdio::piped())
        .spawn()?;
    let mut input = process.stdin.take().unwrap();
    let mut output = BufReader::new(process.stdout.take().unwrap());
    let mut message = || -> Result<Value> {
        let mut line = String::new();
        if output.read_line(&mut line)? == 0 {
            return Err("disposable lab terminated".into());
        }
        Ok(serde_json::from_str(&line)?)
    };
    let result = (|| -> Result<()> {
        if message()?["phase"] != "ready" {
            return Err("lab not ready".into());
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
                    rows.push(row);
                    break;
                }
                done += 1;
            }
            save(&file, &rows)?;
            fs::write(file.with_extension("sha256"), hash(&file)?)?;
        }
        Ok(())
    })();
    drop(input);
    let status = process.wait()?;
    if let Err(err) = result {
        save(
            &dir.join("failure.json"),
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
