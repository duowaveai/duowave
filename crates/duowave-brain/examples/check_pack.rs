//! The check of language pack files, as the gateway checks a pack from the server (docs/plans/multilingual-speech.md,
//! «Checks»): the drafting script runs it on each draft before the draft is written.
//!
//!   cargo run -q -p duowave-brain --example check_pack -- <commands|talk|sense|thinking> <code>.json…
//!
//! A file's name is its language. Each file's fault is printed; the exit code is 1 when a file has one.

use std::path::Path;
use std::process::ExitCode;

use duowave_brain::locale::packs::Kind;

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let Some(kind) = args.next().as_deref().and_then(Kind::parse) else {
        eprintln!("usage: check_pack <commands|talk|sense|thinking> <code>.json…");
        return ExitCode::from(2);
    };
    let mut failed = false;
    for file in args {
        let code = Path::new(&file).file_stem().and_then(|stem| stem.to_str()).unwrap_or_default().to_string();
        let checked = std::fs::read_to_string(&file)
            .map_err(|error| error.to_string())
            .and_then(|text| duowave_brain::language_packs::check(kind, &code, &text).map_err(|why| why.to_string()));
        match checked {
            Ok(header) => {
                println!("{file}: {kind} {}, version {}, {:?}", header.language, header.version, header.status)
            }
            Err(why) => {
                failed = true;
                eprintln!("{file}: {why}");
            }
        }
    }
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
