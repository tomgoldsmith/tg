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
    match tg::run(cli) {
        Ok(out) => {
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&out.json).expect("a Value always serializes")
                );
            } else if !out.human.is_empty() {
                println!("{}", out.human);
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            report_error(json, &format!("{e:#}"));
            ExitCode::FAILURE
        }
    }
}
