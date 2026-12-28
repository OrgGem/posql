//! BENCH-94/95/96 is a lab tool. No listener, production endpoint or legacy scoring mode.
mod metrics;
mod postgres;
mod runner;
mod workload;
use std::{env, path::Path};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    match args.as_slice() {
        [cmd, code, sessions, warm, measure, file] if cmd == "postgres" => {
            postgres::execute(
                code,
                sessions.parse()?,
                warm.parse()?,
                measure.parse()?,
                Path::new(file),
            )
            .await?
        }
        [cmd, profile, stage] if cmd == "plan" => println!(
            "{}",
            serde_json::to_string_pretty(&workload::plan(profile, stage.parse()?)?)?
        ),
        [cmd, profile, stage, files, dir] if cmd == "run" || cmd == "resume" => runner::run(
            profile,
            stage.parse()?,
            Path::new(files),
            Path::new(dir),
            cmd == "resume",
        )?,
        [cmd, dir] if cmd == "verify" => runner::verify(Path::new(dir))?,
        _ => {
            return Err(
                "plan PROFILE STAGE | run/resume PROFILE STAGE BINARIES.json NEW_DIR | verify DIR"
                    .into(),
            );
        }
    }
    Ok(())
}
