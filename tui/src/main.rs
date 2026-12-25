//! A small terminal program around the engine: it opens one file, edits it and saves it. tui/README.md says what it does.

mod file;

use file::File;
use std::io::{IsTerminal, stdout};
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "usage: modal FILE   edits one file in the terminal, :w saves and :q leaves";

fn main() -> ExitCode {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    if args == [PathBuf::from("--help")] {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let ([path], true) = (&args[..], stdout().is_terminal()) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let (file, text) = match File::open(path.clone()) {
        Ok(opened) => opened,
        Err(why) => {
            eprintln!("modal: {why}");
            return ExitCode::FAILURE;
        }
    };
    let _ = (file, text);
    ExitCode::SUCCESS
}
