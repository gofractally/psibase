//! Runs one scenario on the Rust engine and prints what
//! `cpp-reference/engine/vm-reference` prints for the same arguments. See
//! `psizam::engine::testing::run_scenario` for the arguments.

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match psizam::engine::testing::run_scenario(&args) {
        Ok(text) => print!("{text}"),
        Err(e) => {
            eprintln!("vm_run: {e}");
            std::process::exit(2);
        }
    }
}
