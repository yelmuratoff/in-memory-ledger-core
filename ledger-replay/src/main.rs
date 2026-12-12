//! Replays the event stream and prints the daily report to stdout.
//!
//! With no argument it replays the fixture stream. With a path it replays that file,
//! written in the format of `ledger-core/fixtures/scenario.txt`.

use std::error::Error;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::{env, fs};

use ledger_core::parse::parse;
use ledger_core::replay::replay;
use ledger_core::report::render;
use ledger_core::scenario::Scenario;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            // Nothing is left to report to if stderr itself fails.
            let _ignored = writeln!(io::stderr().lock(), "ledger-replay: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let mut args = env::args_os().skip(1);
    let scenario = match (args.next(), args.next()) {
        (None, _) => Scenario::fixture()?,
        (Some(path), None) => load(&PathBuf::from(path))?,
        (Some(_), Some(_)) => return Err("usage: ledger-replay [stream-file]".into()),
    };
    let report = render(&replay(&scenario)?)?;
    io::stdout().lock().write_all(report.as_bytes())?;
    Ok(())
}

fn load(path: &PathBuf) -> Result<Scenario, Box<dyn Error>> {
    let text = fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(parse(&text).map_err(|error| format!("{}: {error}", path.display()))?)
}
