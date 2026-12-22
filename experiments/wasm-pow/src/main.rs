use std::io::{self, Write};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let seed = args
        .next()
        .filter(|arg| arg.len() == 2 * pow::SEED_SIZE && arg.is_ascii())
        .ok_or("usage: psibase-wasm-pow-experiment <64 hex seed digits> > validator.wasm")?;
    let batch = match args.next().as_deref() {
        None => false,
        Some("--batch") if args.next().is_none() => true,
        _ => return Err("expected a seed and optional --batch".into()),
    };
    let mut bytes = [0; pow::SEED_SIZE];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&seed[2 * i..2 * i + 2], 16)?;
    }
    let code = if batch {
        pow::generate_batch(&bytes)
    } else {
        pow::generate(&bytes)
    };
    io::stdout().lock().write_all(&code)?;
    Ok(())
}
