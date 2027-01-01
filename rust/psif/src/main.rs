use psif::{command, run, Output};
use std::io::Write;
use std::process::ExitCode;

fn write(name: &str, bytes: &[u8]) -> Result<(), String> {
    std::fs::write(name, bytes).map_err(|error| format!("{name}: {error}"))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let done = command(&args).and_then(|command| {
        let input = std::fs::read(command.input())
            .map_err(|error| format!("{}: {error}", command.input()))?;
        match run(&command, &input)? {
            Output::File { name, bytes } => write(&name, &bytes),
            Output::Directory { directory, files } => {
                std::fs::create_dir_all(&directory)
                    .map_err(|error| format!("{directory}: {error}"))?;
                files
                    .iter()
                    .try_for_each(|(name, bytes)| write(&format!("{directory}{name}"), bytes))
            }
            Output::Text(text) => std::io::stdout()
                .write_all(text.as_bytes())
                .map_err(|error| format!("standard output: {error}")),
        }
    });
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(said) => {
            eprintln!("{said}");
            ExitCode::FAILURE
        }
    }
}
