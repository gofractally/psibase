use psizam::admission::{Scope, VmOptions, admit_with};
use std::process::Command;

fn main() {
    let generator = std::env::args_os().nth(1).expect("missing generator path");
    let options = VmOptions::default();
    for n in 0u8..=255 {
        let output = Command::new(&generator)
            .arg(format!("{n:02x}{:062x}", 0))
            .output()
            .expect("could not run the generator");
        assert!(output.status.success());
        assert!(output.stdout.len() <= 34 * 1024);
        admit_with(&output.stdout, &options, 0, Scope::Module)
            .unwrap_or_else(|err| panic!("module for seed {n} failed admission: {err}"));
    }
    println!("256 generated workloads passed psibase v0 raw module admission");
}
