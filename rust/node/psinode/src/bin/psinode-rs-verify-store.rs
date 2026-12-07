//! `psinode-rs-verify-store DATABASE`: checks the store of a stopped node.
//! See `psinode::verify_store`. Exit status 0 and one line when the store
//! is whole; 1 and the reason when it is not; 2 for a wrong command line.

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() != 1 || args[0].starts_with('-') {
        eprintln!("Usage: psinode-rs-verify-store DATABASE");
        std::process::exit(2);
    }
    match psinode::verify_store::verify_store(std::path::Path::new(&args[0])) {
        Ok(verified) => eprintln!("{}", verified.summary()),
        Err(reason) => {
            eprintln!("{reason}");
            std::process::exit(1);
        }
    }
}
