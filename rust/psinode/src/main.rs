//! `psinode-rs`: see `psinode::options` for the command line and
//! `NOTES.md` beside this crate for everything else.

use psinode::options::{parse, Parsed, USAGE};

fn main() {
    let options = match parse(std::env::args().skip(1)) {
        Ok(Parsed::Help) => {
            print!("{USAGE}");
            return;
        }
        Ok(Parsed::Version) => {
            println!("psinode-rs {}", env!("CARGO_PKG_VERSION"));
            return;
        }
        Ok(Parsed::Run(options)) => options.0,
        Err(e) => {
            eprintln!("psinode-rs: {e}");
            std::process::exit(2);
        }
    };
    psinode::logger::install(options.log_level);
    let result = match &options.dump_state {
        Some(path) => psinode::run::run_dump(&options, path).map(|()| 0),
        None => psinode::run::run(&options),
    };
    match result {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            log::error!(target: "chain", "{e}");
            eprintln!("psinode-rs: {e}");
            std::process::exit(1);
        }
    }
}
