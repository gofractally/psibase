//! Prints admission's verdict on each file, in the lines of the C++
//! reference tool (`cpp-reference/admission_reference.cpp`), so that the two
//! outputs can be compared with `diff`.
//!
//!   cargo run --release -p psinode-admission --example admit -- \
//!       [--mode module|service|local] [--vm-version N] [--ceiling] \
//!       [--set <member>=<value>]... <file.wasm>...

use psinode_admission::{admit_with, Admitted, Scope, VmOptions};

fn fnv(values: impl Iterator<Item = u8>) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in values {
        h ^= u64::from(byte);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// The line of the C++ tool for the same verdict.
pub fn line(result: &Result<Admitted, psinode_admission::Refusal>, scope: Scope) -> String {
    match result {
        Ok(admitted) => {
            let mut line = format!(
                "accept functions={} costs={:016x} pairs={:016x}",
                admitted.costs.len(),
                fnv(admitted.costs.iter().flat_map(|c| c.to_le_bytes())),
                fnv(admitted
                    .branch_local_pairs
                    .iter()
                    .flat_map(|p| p.to_le_bytes())),
            );
            if scope != Scope::Module {
                let entry = |index: Option<u32>| index.map_or("-".to_string(), |i| i.to_string());
                let e = &admitted.entry_points;
                line += &format!(
                    " start={} called={} serve={} processTransaction={}",
                    entry(e.start),
                    entry(e.called),
                    entry(e.serve),
                    entry(e.process_transaction)
                );
            }
            line
        }
        Err(refusal) => {
            // The C++ tool prints `what()`, a C string: it ends at a zero byte.
            let reason = refusal.reason.split('\0').next().unwrap_or("");
            format!("refuse {}", reason.replace(['\n', '\r', '\t'], " "))
        }
    }
}

fn main() {
    let mut scope = Scope::Chain;
    let mut vm_version = 0u8;
    let mut options = VmOptions::default();
    let mut args = std::env::args().skip(1);
    let mut files = Vec::new();
    let mut list = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--mode" => {
                scope = match args.next().as_deref() {
                    Some("service") => Scope::Chain,
                    Some("local") => Scope::Local,
                    Some("module") => Scope::Module,
                    other => panic!("--mode {other:?}: not service, local or module"),
                }
            }
            "--vm-version" => {
                vm_version = args.next().and_then(|v| v.parse().ok()).expect("a number")
            }
            "--ceiling" => options = VmOptions::at_ceiling(),
            "--costs" => list = true,
            "--set" => {
                let setting = args.next().expect("<member>=<value>");
                let (name, value) = setting.split_once('=').expect("<member>=<value>");
                let member = VmOptions::member(name).expect("a member of VmOptions");
                (member.set)(&mut options, value.parse().expect("a number"));
            }
            _ => files.push(arg),
        }
    }
    for file in files {
        let code = std::fs::read(&file).expect("a readable file");
        let result = admit_with(&code, &options, vm_version, scope);
        let mut text = line(&result, scope);
        if let (true, Ok(admitted)) = (list, &result) {
            // Every function's stack cost and measure in full.
            text += " costs:";
            for cost in &admitted.costs {
                text += &format!(" {cost}");
            }
            text += " pairs:";
            for pairs in &admitted.branch_local_pairs {
                text += &format!(" {pairs}");
            }
        }
        println!("{text}\t{file}");
    }
}
