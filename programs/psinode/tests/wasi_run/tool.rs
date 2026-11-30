// A small WASI command for testing psibase-wasi-run. Built with
//   rustc --target wasm32-wasip1 -O tool.rs
use std::fs;
use std::io::Write;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mode = args.get(1).map(String::as_str).unwrap_or("");
    match mode {
        // count <in> <out>: lines, words and bytes of a file; lists the
        // folder on standard output and leaves a temporary file behind.
        "count" => {
            let text = fs::read(&args[2]).expect("read input");
            let lines = text.iter().filter(|b| **b == b'\n').count();
            let words = String::from_utf8_lossy(&text).split_whitespace().count();
            if let Some(dir) = std::path::Path::new(&args[3]).parent() {
                fs::create_dir_all(dir).expect("output directory");
            }
            fs::write(&args[3], format!("{} {} {}\n", lines, words, text.len())).expect("write output");
            fs::create_dir_all("/tmp").expect("tmp");
            fs::write("/tmp/scratch.txt", b"not worth keeping\n").expect("write temporary");
            let mut names: Vec<String> = Vec::new();
            for entry in fs::read_dir("/").expect("list") {
                names.push(entry.expect("entry").file_name().to_string_lossy().into_owned());
            }
            // As the host returned them: the order is the host's to fix.
            println!("{}", names.join(" "));
            for (name, value) in std::env::vars() {
                println!("{}={}", name, value);
            }
        }
        // time: asks for the clock and for random bytes.
        "time" => {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock");
            let state = std::collections::hash_map::RandomState::new();
            use std::hash::{BuildHasher, Hasher};
            let mut h = state.build_hasher();
            h.write_u8(1);
            println!("{} {}", now.as_nanos(), h.finish());
        }
        // big <out> <bytes>: a file of that many bytes, the same every time.
        "big" => {
            let size: usize = args[3].parse().expect("size");
            let mut out = fs::File::create(&args[2]).expect("create");
            let mut x: u32 = 12345;
            let mut block = vec![0u8; 65536];
            let mut left = size;
            while left > 0 {
                for b in block.iter_mut() {
                    x = x.wrapping_mul(1664525).wrapping_add(1013904223);
                    *b = (x >> 24) as u8;
                }
                let n = left.min(block.len());
                out.write_all(&block[..n]).expect("write");
                left -= n;
            }
        }
        "rm" => fs::remove_file(&args[2]).expect("remove"),
        // escape <path>: tries to read outside the folder.
        "escape" => match fs::read(&args[2]) {
            Ok(_) => println!("read it"),
            Err(e) => println!("refused: {:?}", e.kind()),
        },
        "fail" => {
            eprintln!("it did not work");
            std::process::exit(3);
        }
        "spin" => loop {
            std::hint::black_box(0);
        },
        "grow" => {
            let mut hold: Vec<Vec<u8>> = Vec::new();
            loop {
                hold.push(vec![1u8; 16 << 20]);
                std::hint::black_box(&hold);
            }
        }
        _ => {
            eprintln!("unknown mode {:?}", mode);
            std::process::exit(2);
        }
    }
}
