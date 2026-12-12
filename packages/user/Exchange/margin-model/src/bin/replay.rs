//! Replays a sequence the property test printed:
//!   scripts/cargo-host.sh run --release --bin replay -- findings/<file>.txt
//! The file's `seed N` line names the starting market (gen::start); the
//! switches are the defaults unless named after the file, as field=value
//! in the words the test prints (see `setting`).
use exchange_margin_model::check::{apply_checked, Depth};
use exchange_margin_model::gen;
use exchange_margin_model::params::*;
use exchange_margin_model::settings::setting;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let text = std::fs::read_to_string(&args[0]).expect("a file of actions");
    let mut seed = 0;
    let mut name = "default".to_string();
    let mut body = String::new();
    for l in text.lines() {
        if let Some(s) = l.strip_prefix("seed ") {
            seed = s.trim().parse().unwrap();
        } else if let Some(s) = l.strip_prefix("# setting: ") {
            name = s.trim().to_string();
        } else {
            body.push_str(l);
            body.push('\n');
        }
    }
    if let Some(n) = args.get(1) {
        name = n.clone();
    }
    let p: Params = setting(&name).unwrap_or_else(|| panic!("no setting named {name}"));
    let actions = exchange_margin_model::text::parse(&body).unwrap();
    let mut m = gen::start(p, seed);
    #[allow(unused_mut)]
    let mut _unused = ();
    println!("setting {name}, seed {seed}: relay {} base / {} quote", m.res[0], m.res[1]);
    for (i, a) in actions.iter().enumerate() {
        let f = apply_checked(&mut m, a, Depth::Claims);
        println!("{i:>4}  {a:<44} {}", f.refused.map_or("ok".to_string(), |r| format!("REFUSED: {r}")));
        for e in &m.events {
            println!("        {e:?}");
        }
        if let Some(h) = f.hard {
            println!("      MUST HOLD, FAILED: {h}");
        }
        for (n, d) in f.soft {
            println!("      FOUND {n}: {d}");
            if n == "S2-liquidate-all" {
                // What the simulated liquidation of everything did.
                println!("        state: relay {:?}, K {}, debt base {} quote {}", m.res, m.k, m.debt[0].sd >> 32, m.debt[1].sd >> 32);
                for d in 0..2 {
                    for (j, l) in &m.debt[d].levels {
                        println!("        side {d} level {j}: units {}, collateral {}, members {:?}", l.units, l.locked, l.members);
                    }
                }
                let (all, _) = exchange_margin_model::check::s2_liquidate_all(&m);
                for e in &all.events {
                    println!("        sim: {e:?}");
                }
            }
        }
    }
    println!("after: relay {} / {}, debt base {} quote {}, losses {:?}", m.res[0], m.res[1], m.debt[0].sd >> 32, m.debt[1].sd >> 32, [m.loss[0] >> 32, m.loss[1] >> 32]);
}
