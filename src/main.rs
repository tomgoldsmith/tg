use std::io::{self, Write};
use std::process::ExitCode;

use clap::Parser;
use clap::error::ErrorKind;
use serde_json::json;

use tg::cli::Cli;

fn wants_json() -> bool {
    std::env::args().any(|a| a == "--json")
}

fn report_error(json: bool, message: &str) {
    if json {
        eprintln!("{}", json!({ "error": message }));
    } else {
        eprintln!("tg: {message}");
    }
}

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(e) if matches!(e.kind(), ErrorKind::DisplayHelp | ErrorKind::DisplayVersion) => {
            e.exit()
        }
        Err(e) if wants_json() => {
            report_error(true, e.to_string().trim());
            return ExitCode::from(2);
        }
        Err(e) => e.exit(),
    };
    let json = cli.json;
    let out = match tg::run(cli) {
        Ok(out) => out,
        Err(e) => {
            report_error(json, &format!("{e:#}"));
            return ExitCode::FAILURE;
        }
    };
    let text = if json {
        serde_json::to_string_pretty(&out.json).expect("a Value always serializes")
    } else {
        out.human
    };
    if text.is_empty() {
        return ExitCode::SUCCESS;
    }
    match writeln!(io::stdout().lock(), "{text}") {
        Ok(()) => ExitCode::SUCCESS,
        // The reader went away, as `tg list | head -1` does; nothing is left to tell it.
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(e) => {
            report_error(json, &format!("cannot write to stdout: {e}"));
            ExitCode::FAILURE
        }
    }
}
