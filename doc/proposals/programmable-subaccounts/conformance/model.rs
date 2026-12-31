// Standalone semantic model. No SDK calls or persistent state.
use std::io::{self, BufRead};
const BASE: u64 = !255;
fn id(s: &str) -> u64 { u64::from_str_radix(s,16).unwrap() }
fn number(s: &str) -> u64 { s.parse().unwrap() }

fn label(child: u64, enabled: bool, name: &str) -> String {
    let parent = child & BASE;
    let sub = child as u8;
    if parent == 0 || sub == 0 { return "error expected subaccount".into(); }
    let state = if enabled { 2 } else { 0 };
    if name == "~" { return format!("{:032x} {state:02x} ~ ~",0); }
    let fail = "error invalid subaccount label";
    if name.len()>24 || name.starts_with('-') || name.ends_with('-') || name.contains("--") {
        return fail.into();
    }
    let mut packed = 0_u128;
    for i in 0..24 {
        let d = match name.as_bytes().get(i).copied() {
            None => 0,
            Some(b'-') => 1,
            Some(c @ b'0'..=b'9') => c-b'0'+2,
            Some(c @ b'a'..=b'z') => c-b'a'+12,
            _ => return fail.into(),
        };
        packed = packed*38 + u128::from(d);
    }
    format!("{packed:032x} {state:02x} 0b1f639e7d000000000400{parent:016x}{packed:032x} {sub:02x}")
}
fn apply(seq: u64, mode: bool, event: &str) -> String {
    let (new_mode, increment) = match event {
        "signout"|"authInc" => (mode,1),
        "enable" => (true, u64::from(!mode)),
        "disable" => (false, u64::from(mode)),
        "assign"|"install"|"replace"|"remove"|"stagedChange" => (false,1),
        "freeze"|"restore"|"rename"|"same"|"upstream"|"otherInc"|"stage"|"hold"|"stagedSame"|"rollback" => (mode,0),
        _ => panic!("unknown event"),
    };
    match seq.checked_add(increment) {
        Some(val) => format!("{val} {} {increment}", new_mode as u8),
        None => "error auth sequence exhausted".into()
    }
}
fn run(input:&str) -> String {
    let parts:Vec<_> = input.split_ascii_whitespace().collect();
    match &parts[..] {
        ["label", child, mode, name] => label(id(child),*mode=="1",name),
        ["move", seq, mode, event] => apply(number(seq),*mode=="1",event),
        ["dispatch", _, "login"|"precheck", ..] => "no-dispatch".into(),
        ["dispatch", _, "root", "1", "0", _] => "error delegation unavailable".into(),
        ["dispatch", _, _, _, _, "0"] => "deny".into(),
        ["dispatch", child, "root", "1", "1", "1"] => format!("{:016x}",id(child)&BASE),
        ["dispatch", child, _, _, _, "1"] => child.to_string(),
        ["state", auth, bits, op] => {
            let old=number(bits);
            if old & !3 != 0 {return "error invalid account state".into();}
            let next=match *op {
                "freeze" => old|1,
                "restore" => old&2,
                "assign"|"install" => old&1,
                "read"|"rename" => old,
                _=>panic!("unknown state action"),
            };
            let decider=if next&1!=0 { "0b1f639e7d000000" } else { *auth };
            format!("{next} {decider}")
        }
        ["grant", signed, current, from, until, now, "0", "1"]
            if number(signed)==number(current) && (number(from)..number(until)).contains(&number(now)) => "allow".into(),
        ["grant", ..] => "deny".into(),
        _ => panic!("unknown case"),
    }
}
fn main() {
    for line in io::stdin().lock().lines() { println!("{}",run(&line.unwrap())); }
}
