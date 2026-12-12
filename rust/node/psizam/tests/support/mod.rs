//! Shared by the integration tests: the corpora, the mutations, the limit
//! probes, the line that describes a verdict, and the C++ reference tool.
#![allow(dead_code)]

use psizam::admission::{admit_with, Admitted, Refusal, Scope, VmOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

pub fn fnv(bytes: impl IntoIterator<Item = u8>) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        h ^= u64::from(byte);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// The line the C++ reference tool prints for the same verdict
/// (`cpp-reference/admission_reference.cpp`): the per-function stack costs,
/// the per-function measure and the entry points of a module that is
/// admitted, the reason of one that is not.
pub fn line(result: &Result<Admitted, Refusal>, scope: Scope) -> String {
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
            // The C++ tool prints `std::exception::what()`, a C string: a
            // reason that quotes a name with a zero byte in it ends there.
            let reason = refusal.reason.split('\0').next().unwrap_or("");
            format!("refuse {}", reason.replace(['\n', '\r', '\t'], " "))
        }
    }
}

pub fn scope_name(scope: Scope) -> &'static str {
    match scope {
        Scope::Chain => "service",
        Scope::DebugChain => "debug",
        Scope::Local => "local",
        Scope::Module => "module",
    }
}

pub fn scope_letter(scope: Scope) -> char {
    match scope {
        Scope::Chain => 'C',
        Scope::DebugChain => 'D',
        Scope::Local => 'L',
        Scope::Module => 'M',
    }
}

/// One input: a module and the members of the configuration that differ from
/// the defaults (index into `VmOptions::MEMBERS`, value).
#[derive(Clone)]
pub struct Case {
    pub id: String,
    pub bytes: Vec<u8>,
    pub settings: Vec<(u32, u32)>,
    /// What a limit probe is built to get: `Some(true)` admitted.
    pub expect: Option<bool>,
}

impl Case {
    pub fn new(id: impl Into<String>, bytes: Vec<u8>) -> Self {
        Case {
            id: id.into(),
            bytes,
            settings: Vec::new(),
            expect: None,
        }
    }

    pub fn options(&self) -> VmOptions {
        let mut options = VmOptions::default();
        for &(member, value) in &self.settings {
            (VmOptions::MEMBERS[member as usize].set)(&mut options, value);
        }
        options
    }

    pub fn judge(&self, scope: Scope) -> String {
        line(&admit_with(&self.bytes, &self.options(), 0, scope), scope)
    }
}

pub fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("admission-data")
}

/// A corpus packed by `tools/pack.py`.
pub fn read_pack(name: &str) -> Vec<Case> {
    let path = data_dir().join(name);
    let data = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    const MAGIC: &[u8] = b"psinode-admission corpus 1\n";
    assert!(
        data.starts_with(MAGIC),
        "{} is not a corpus",
        path.display()
    );
    let mut at = MAGIC.len();
    let mut cases = Vec::new();
    let stem = name.trim_end_matches(".pack");
    while at < data.len() {
        let n = u16::from_le_bytes([data[at], data[at + 1]]) as usize;
        at += 2;
        let id = std::str::from_utf8(&data[at..at + n]).expect("a UTF-8 name");
        at += n;
        let len = u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]) as usize;
        at += 4;
        cases.push(Case::new(
            format!("{stem}/{id}"),
            data[at..at + len].to_vec(),
        ));
        at += len;
    }
    cases
}

/// The same inputs under the configuration with every member at its ceiling.
pub fn at_ceilings(cases: Vec<Case>) -> Vec<Case> {
    let settings: Vec<(u32, u32)> = VmOptions::MEMBERS
        .iter()
        .enumerate()
        .map(|(i, member)| (i as u32, member.ceiling))
        .collect();
    cases
        .into_iter()
        .map(|mut case| {
            case.id = format!("ceiling/{}", case.id);
            case.settings = settings.clone();
            case
        })
        .collect()
}

/// The service modules the C++ tests keep in the repository.
pub fn repo_modules() -> Vec<Case> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../libraries/psibase/native/tests");
    let mut cases = Vec::new();
    for name in [
        "psizam-debug-dwarf-service.wasm",
        "psizam-debug-service.wasm",
        "psizam-policy.wasm",
        "psizam-service.wasm",
    ] {
        let path = dir.join(name);
        let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        cases.push(Case::new(format!("repo/{name}"), bytes));
    }
    cases
}

/// Every `.wasm` under the directories of `PSINODE_ADMISSION_MODULES`
/// (separated by ':'), without duplicates, sorted by path. The id is the
/// content's hash and length, so that a recorded verdict finds its module
/// wherever it is. Directories named `vm-admission-corpus` and `corpus`
/// below `vm-branch-local-pairs` are skipped: they are copies of the
/// structured corpus.
pub fn machine_modules() -> Vec<Case> {
    let Ok(dirs) = std::env::var("PSINODE_ADMISSION_MODULES") else {
        return Vec::new();
    };
    let mut files = Vec::new();
    for dir in dirs.split(':').filter(|d| !d.is_empty()) {
        walk(Path::new(dir), &mut files);
    }
    files.sort();
    let mut seen = std::collections::HashSet::new();
    let mut cases = Vec::new();
    for file in files {
        let Ok(bytes) = std::fs::read(&file) else {
            continue;
        };
        let id = format!("{:016x}-{}", fnv(bytes.iter().copied()), bytes.len());
        if seen.insert(id.clone()) {
            let mut case = Case::new(id, bytes);
            // Kept for messages only.
            case.id = format!("{} {}", case.id, file.display());
            cases.push(case);
        }
    }
    cases
}

fn walk(dir: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            if name == "node_modules"
                || name == "vm-admission-corpus"
                || (name == "corpus" && dir.ends_with("vm-branch-local-pairs"))
            {
                continue;
            }
            walk(&path, files);
        } else if kind.is_file() && name.ends_with(".wasm") {
            files.push(path);
        }
    }
}

// ------------------------------------------------------------------ mutations

/// SplitMix64: the mutations must be the same on every run and machine.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed)
    }
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    pub fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next() % n as u64) as usize
        }
    }
}

/// The sections of a module as (start of the id byte, end): only for
/// choosing what to move, so a module that does not read gives none.
fn sections(module: &[u8]) -> Vec<(usize, usize)> {
    let mut result = Vec::new();
    let mut at = 8;
    while at < module.len() {
        let start = at;
        at += 1;
        let mut len: u64 = 0;
        let mut shift = 0;
        loop {
            let Some(&b) = module.get(at) else {
                return result;
            };
            at += 1;
            len |= u64::from(b & 0x7f) << shift;
            shift += 7;
            if b & 0x80 == 0 {
                break;
            }
            if shift > 28 {
                return result;
            }
        }
        let Some(end) = at
            .checked_add(len as usize)
            .filter(|&end| end <= module.len())
        else {
            return result;
        };
        result.push((start, end));
        at = end;
    }
    result
}

const INTERESTING: &[u8] = &[
    0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x0b, 0x0c, 0x0d, 0x0e, 0x0f, 0x10, 0x11, 0x1a, 0x1b, 0x1c,
    0x20, 0x21, 0x22, 0x23, 0x24, 0x28, 0x36, 0x3f, 0x40, 0x41, 0x42, 0x60, 0x63, 0x64, 0x69, 0x6f,
    0x70, 0x7b, 0x7c, 0x7d, 0x7e, 0x7f, 0x80, 0xd0, 0xd1, 0xd2, 0xfc, 0xfd, 0xfe, 0xff,
];

/// The `index`-th mutation of `seed`: one of byte changes, bit flips,
/// truncation, insertion, deletion, a copied run, and moving, repeating or
/// removing a section. Deterministic in (`seed`, `index`).
pub fn mutate(seed: &[u8], index: u32) -> Vec<u8> {
    let mut rng = Rng::new(fnv(seed.iter().copied()) ^ (u64::from(index) << 32 | 0x5eed));
    let mut out = seed.to_vec();
    if out.is_empty() {
        return vec![rng.next() as u8];
    }
    // Skewed away from the header: a changed header is refused at once.
    let position = |rng: &mut Rng, len: usize| -> usize {
        if len > 8 && rng.below(16) != 0 {
            8 + rng.below(len - 8)
        } else {
            rng.below(len)
        }
    };
    match rng.below(12) {
        0 | 1 => {
            // one to three bytes, each to a byte that means something
            for _ in 0..1 + rng.below(3) {
                let at = position(&mut rng, out.len());
                out[at] = INTERESTING[rng.below(INTERESTING.len())];
            }
        }
        2 | 3 => {
            // one to three bytes, each to any byte
            for _ in 0..1 + rng.below(3) {
                let at = position(&mut rng, out.len());
                out[at] = rng.next() as u8;
            }
        }
        4 => {
            let at = position(&mut rng, out.len());
            out[at] ^= 1 << rng.below(8);
        }
        5 => {
            // small change of a byte: the next or previous opcode, type or count
            let at = position(&mut rng, out.len());
            out[at] = if rng.below(2) == 0 {
                out[at].wrapping_add(1)
            } else {
                out[at].wrapping_sub(1)
            };
        }
        6 => {
            let at = rng.below(out.len());
            out.truncate(at);
        }
        7 => {
            let at = position(&mut rng, out.len() + 1).min(out.len());
            for _ in 0..1 + rng.below(4) {
                out.insert(at, INTERESTING[rng.below(INTERESTING.len())]);
            }
        }
        8 => {
            let at = position(&mut rng, out.len());
            let n = (1 + rng.below(4)).min(out.len() - at);
            out.drain(at..at + n);
        }
        9 => {
            // a run copied from elsewhere in the module, over what is there
            let n = 1 + rng.below(16.min(out.len()));
            let from = rng.below(out.len() - n + 1);
            let to = rng.below(out.len() - n + 1);
            out.copy_within(from..from + n, to);
        }
        _ => {
            let found = sections(seed);
            if found.is_empty() {
                let at = position(&mut rng, out.len());
                out[at] = rng.next() as u8;
            } else {
                let (start, end) = found[rng.below(found.len())];
                let section = seed[start..end].to_vec();
                match rng.below(4) {
                    0 => {
                        // twice in a row
                        out.splice(end..end, section);
                    }
                    1 => {
                        // removed
                        out.drain(start..end);
                    }
                    2 => {
                        // moved to the end
                        out.drain(start..end);
                        out.extend_from_slice(&section);
                    }
                    _ => {
                        // moved to before another section
                        let (other, _) = found[rng.below(found.len())];
                        out.drain(start..end);
                        let at = if other > start {
                            other - section.len()
                        } else {
                            other
                        };
                        out.splice(at..at, section);
                    }
                }
            }
        }
    }
    out
}

// -------------------------------------------------------------- limit probes

pub const I32: u8 = 0x7f;
pub const I64: u8 = 0x7e;
pub const F64: u8 = 0x7c;
pub const V128: u8 = 0x7b;
pub const FUNCREF: u8 = 0x70;

pub fn leb(mut n: u64) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let b = (n & 0x7f) as u8;
        n >>= 7;
        if n == 0 {
            out.push(b);
            return out;
        }
        out.push(b | 0x80);
    }
}

fn name(text: &str) -> Vec<u8> {
    let mut out = leb(text.len() as u64);
    out.extend_from_slice(text.as_bytes());
    out
}

/// (groups of locals, instructions without the final end)
pub type FunctionBody = (Vec<(u32, u8)>, Vec<u8>);

/// A module in parts, encoded canonically. The default is the smallest
/// service: `start` (i64) and `called` (i64, i64, i64, i32, i32), both empty.
#[derive(Clone)]
pub struct Builder {
    pub types: Vec<(Vec<u8>, Vec<u8>)>,
    /// (field, type index): functions of module "env"
    pub imports: Vec<(String, u32)>,
    pub functions: Vec<u32>,
    /// (initial, maximum)
    pub tables: Vec<(u32, Option<u32>)>,
    pub memories: Vec<(u32, Option<u32>)>,
    /// (type, mutable, constant expression with its end)
    pub globals: Vec<(u8, bool, Vec<u8>)>,
    /// (name, kind, index)
    pub exports: Vec<(String, u8, u32)>,
    /// each segment, encoded
    pub elements: Vec<Vec<u8>>,
    pub datacount: Option<u32>,
    pub bodies: Vec<FunctionBody>,
    /// each segment, encoded
    pub data: Vec<Vec<u8>>,
    /// (name, payload), after everything else
    pub customs: Vec<(String, Vec<u8>)>,
}

impl Builder {
    pub fn service() -> Self {
        Builder {
            types: vec![(vec![I64], vec![]), (vec![I64, I64, I64, I32, I32], vec![])],
            imports: Vec::new(),
            functions: vec![0, 1],
            tables: Vec::new(),
            memories: Vec::new(),
            globals: Vec::new(),
            exports: vec![("start".into(), 0, 0), ("called".into(), 0, 1)],
            elements: Vec::new(),
            datacount: None,
            bodies: vec![(vec![], vec![]), (vec![], vec![])],
            data: Vec::new(),
            customs: Vec::new(),
        }
    }

    /// Adds a function of a new type and returns its index among the
    /// functions the module defines.
    pub fn function(
        &mut self,
        params: &[u8],
        results: &[u8],
        locals: &[(u32, u8)],
        code: Vec<u8>,
    ) -> u32 {
        self.types.push((params.to_vec(), results.to_vec()));
        self.functions.push(self.types.len() as u32 - 1);
        self.bodies.push((locals.to_vec(), code));
        self.functions.len() as u32 - 1
    }

    pub fn build(&self) -> Vec<u8> {
        let mut out = b"\0asm\x01\0\0\0".to_vec();
        let mut section = |id: u8, count: usize, items: Vec<u8>| {
            let mut payload = leb(count as u64);
            payload.extend(items);
            out.push(id);
            out.extend(leb(payload.len() as u64));
            out.extend(payload);
        };
        let limits = |&(initial, maximum): &(u32, Option<u32>)| -> Vec<u8> {
            let mut out = vec![u8::from(maximum.is_some())];
            out.extend(leb(u64::from(initial)));
            if let Some(maximum) = maximum {
                out.extend(leb(u64::from(maximum)));
            }
            out
        };
        if !self.types.is_empty() {
            let mut items = Vec::new();
            for (params, results) in &self.types {
                items.push(0x60);
                items.extend(leb(params.len() as u64));
                items.extend(params);
                items.extend(leb(results.len() as u64));
                items.extend(results);
            }
            section(1, self.types.len(), items);
        }
        if !self.imports.is_empty() {
            let mut items = Vec::new();
            for (field, ty) in &self.imports {
                items.extend(name("env"));
                items.extend(name(field));
                items.push(0);
                items.extend(leb(u64::from(*ty)));
            }
            section(2, self.imports.len(), items);
        }
        if !self.functions.is_empty() {
            let items = self
                .functions
                .iter()
                .flat_map(|&t| leb(u64::from(t)))
                .collect();
            section(3, self.functions.len(), items);
        }
        if !self.tables.is_empty() {
            let mut items = Vec::new();
            for table in &self.tables {
                items.push(FUNCREF);
                items.extend(limits(table));
            }
            section(4, self.tables.len(), items);
        }
        if !self.memories.is_empty() {
            let items = self.memories.iter().flat_map(limits).collect();
            section(5, self.memories.len(), items);
        }
        if !self.globals.is_empty() {
            let mut items = Vec::new();
            for (ty, mutable, init) in &self.globals {
                items.push(*ty);
                items.push(u8::from(*mutable));
                items.extend(init);
            }
            section(6, self.globals.len(), items);
        }
        if !self.exports.is_empty() {
            let mut items = Vec::new();
            for (field, kind, index) in &self.exports {
                items.extend(name(field));
                items.push(*kind);
                items.extend(leb(u64::from(*index)));
            }
            section(7, self.exports.len(), items);
        }
        if !self.elements.is_empty() {
            section(9, self.elements.len(), self.elements.concat());
        }
        if let Some(datacount) = self.datacount {
            out.push(12);
            let payload = leb(u64::from(datacount));
            out.extend(leb(payload.len() as u64));
            out.extend(payload);
        }
        let mut section = |id: u8, count: usize, items: Vec<u8>| {
            let mut payload = leb(count as u64);
            payload.extend(items);
            out.push(id);
            out.extend(leb(payload.len() as u64));
            out.extend(payload);
        };
        if !self.bodies.is_empty() {
            let mut items = Vec::new();
            for (locals, code) in &self.bodies {
                let mut body = leb(locals.len() as u64);
                for (count, ty) in locals {
                    body.extend(leb(u64::from(*count)));
                    body.push(*ty);
                }
                body.extend(code);
                body.push(0x0b);
                items.extend(leb(body.len() as u64));
                items.extend(body);
            }
            section(10, self.bodies.len(), items);
        }
        if !self.data.is_empty() {
            section(11, self.data.len(), self.data.concat());
        }
        for (custom, payload) in &self.customs {
            let mut body = name(custom);
            body.extend(payload);
            out.push(0);
            out.extend(leb(body.len() as u64));
            out.extend(body);
        }
        out
    }
}

fn member(name: &str) -> u32 {
    VmOptions::MEMBERS
        .iter()
        .position(|m| m.name == name)
        .expect("a member") as u32
}

/// Modules built to stand just under, at and just over each limit of the
/// configuration, mostly with the limit set low so that the module is small,
/// and at the default where a module of that size is cheap. `expect` says
/// what each is built to get.
pub fn probes() -> Vec<Case> {
    let cases: std::cell::RefCell<Vec<Case>> = std::cell::RefCell::new(Vec::new());
    let add = |id: String, builder: &Builder, settings: &[(&str, u32)], expect: Option<bool>| {
        cases.borrow_mut().push(Case {
            id: format!("probe/{id}"),
            bytes: builder.build(),
            settings: settings.iter().map(|&(n, v)| (member(n), v)).collect(),
            expect,
        });
    };
    // A count of something against a limit: one under, at, one over.
    let around = |limit: u32| [(limit - 1, true), (limit, true), (limit + 1, false)];
    let i32_const_0 = [0x41u8, 0x00];

    for (n, ok) in around(6) {
        let mut b = Builder::service();
        while (b.types.len() as u32) < n {
            b.types.push((vec![I32], vec![]));
        }
        add(
            format!("types-{n}-of-6"),
            &b,
            &[("max_type_section_elements", 6)],
            Some(ok),
        );
    }
    for n in [4096u32, 4097] {
        // at the default limit
        let mut b = Builder::service();
        while (b.types.len() as u32) < n {
            b.types.push((vec![I32], vec![]));
        }
        add(format!("types-{n}"), &b, &[], Some(n <= 4096));
    }
    for (n, ok) in around(3) {
        let mut b = Builder::service();
        b.types.push((vec![I32], vec![]));
        for _ in 0..n {
            b.imports.push(("kvClose".into(), 2));
        }
        for export in &mut b.exports {
            export.2 += n;
        }
        add(
            format!("imports-{n}-of-3"),
            &b,
            &[("max_import_section_elements", 3)],
            Some(ok),
        );
    }
    for (n, ok) in around(5) {
        let mut b = Builder::service();
        while (b.functions.len() as u32) < n {
            b.functions.push(0);
            b.bodies.push((vec![], vec![]));
        }
        add(
            format!("functions-{n}-of-5"),
            &b,
            &[("max_function_section_elements", 5)],
            Some(ok),
        );
    }
    for n in [20_000u32, 20_001] {
        let mut b = Builder::service();
        while (b.functions.len() as u32) < n {
            b.functions.push(0);
            b.bodies.push((vec![], vec![]));
        }
        add(format!("functions-{n}"), &b, &[], Some(n <= 20_000));
    }
    for (n, ok) in around(4) {
        let mut b = Builder::service();
        for _ in 0..n {
            b.globals.push((I32, false, vec![0x41, 0x07, 0x0b]));
        }
        add(
            format!("globals-{n}-of-4"),
            &b,
            &[("max_global_section_elements", 4)],
            Some(ok),
        );
    }
    for (n, ok) in around(5) {
        let mut b = Builder::service();
        while (b.exports.len() as u32) < n {
            b.exports.push((format!("e{}", b.exports.len()), 0, 0));
        }
        add(
            format!("exports-{n}-of-5"),
            &b,
            &[("max_export_section_elements", 5)],
            Some(ok),
        );
    }
    for (n, ok) in around(3) {
        let mut b = Builder::service();
        b.tables.push((4, None));
        for _ in 0..n {
            // active, table 0, offset 0, one function
            b.elements.push(vec![0x00, 0x41, 0x00, 0x0b, 0x01, 0x00]);
        }
        add(
            format!("element-segments-{n}-of-3"),
            &b,
            &[("max_element_section_elements", 3)],
            Some(ok),
        );
    }
    for (n, ok) in around(4) {
        let mut b = Builder::service();
        b.tables.push((8, None));
        let mut segment = vec![0x00, 0x41, 0x00, 0x0b];
        segment.extend(leb(u64::from(n)));
        segment.extend(std::iter::repeat(0u8).take(n as usize));
        b.elements.push(segment);
        add(
            format!("element-items-{n}-of-4"),
            &b,
            &[("max_element_segment_elements", 4)],
            Some(ok),
        );
    }
    for (n, ok) in around(3) {
        let mut b = Builder::service();
        b.memories.push((1, None));
        for _ in 0..n {
            b.data.push(vec![0x00, 0x41, 0x00, 0x0b, 0x01, 0xaa]);
        }
        add(
            format!("data-segments-{n}-of-3"),
            &b,
            &[("max_data_section_elements", 3)],
            Some(ok),
        );
    }
    for (n, ok) in around(8) {
        let mut b = Builder::service();
        b.memories.push((1, None));
        let mut segment = vec![0x00, 0x41, 0x00, 0x0b];
        segment.extend(leb(u64::from(n)));
        segment.extend(std::iter::repeat(0xaau8).take(n as usize));
        b.data.push(segment);
        add(
            format!("data-bytes-{n}-of-8"),
            &b,
            &[("max_data_segment_bytes", 8)],
            Some(ok),
        );
    }
    for (n, ok) in around(8) {
        let mut b = Builder::service();
        b.exports.push(("x".repeat(n as usize), 0, 0));
        add(
            format!("export-name-{n}-of-8"),
            &b,
            &[("max_symbol_bytes", 8)],
            Some(ok),
        );
        let mut b = Builder::service();
        b.customs.push(("c".repeat(n as usize), vec![1, 2, 3]));
        add(
            format!("custom-name-{n}-of-8"),
            &b,
            &[("max_symbol_bytes", 8)],
            Some(ok),
        );
        let mut b = Builder::service();
        b.types.push((vec![I32], vec![]));
        b.imports.push(("f".repeat(n as usize), 2));
        for export in &mut b.exports {
            export.2 += 1;
        }
        // Not a host function: for the module rule only the length matters.
        add(
            format!("import-name-{n}-of-8"),
            &b,
            &[("max_symbol_bytes", 8)],
            None,
        );
    }
    {
        // type size: 1 + (2 + 1) for start + (2 + 2) for called = 8
        let b = Builder::service();
        // (the largest type of the smallest service is `called`'s)
        for (limit, ok) in [(12, true), (11, true), (10, false)] {
            add(
                format!("type-size-11-of-{limit}"),
                &b,
                &[("max_type_size", limit)],
                Some(ok),
            );
        }
    }
    // (above the five of `called`)
    for (n, ok) in around(6) {
        let mut b = Builder::service();
        b.function(&vec![I32; n as usize], &[], &[], vec![]);
        add(
            format!("params-{n}-of-6"),
            &b,
            &[("max_function_params", 6)],
            Some(ok),
        );
    }
    for (n, ok) in around(2) {
        let mut b = Builder::service();
        b.function(
            &[],
            &vec![I32; n as usize],
            &[],
            i32_const_0.repeat(n as usize),
        );
        add(
            format!("results-{n}-of-2"),
            &b,
            &[("max_function_results", 2)],
            Some(ok),
        );
    }
    for n in [16u32, 17] {
        let mut b = Builder::service();
        b.function(
            &[],
            &vec![I32; n as usize],
            &[],
            i32_const_0.repeat(n as usize),
        );
        add(format!("results-{n}"), &b, &[], Some(n <= 16));
        // v128 results: 8 make 128 bytes, the most psizam returns; 9 do not fit.
    }
    for n in [8u32, 9] {
        let mut b = Builder::service();
        let mut code = Vec::new();
        for _ in 0..n {
            code.extend([0xfd, 0x0c]);
            code.extend([0u8; 16]);
        }
        b.function(&[], &vec![V128; n as usize], &[], code);
        add(format!("v128-results-{n}"), &b, &[], Some(n <= 8));
    }
    for (n, ok) in around(10) {
        // parameters plus declared locals
        let mut b = Builder::service();
        b.function(&[I32, I32], &[], &[(n - 2, I32)], vec![]);
        add(
            format!("locals-{n}-of-10"),
            &b,
            &[("max_function_locals", 10)],
            Some(ok),
        );
        let mut b = Builder::service();
        b.function(&[I32, I32], &[], &[(1, I64), (n - 3, I32)], vec![]);
        add(
            format!("locals-two-groups-{n}-of-10"),
            &b,
            &[("max_function_locals", 10)],
            Some(ok),
        );
    }
    for n in [2048u32, 2049, 50_000, 50_001, 1_000_000] {
        let mut b = Builder::service();
        b.function(&[], &[], &[(n, I32)], vec![]);
        add(format!("locals-{n}"), &b, &[], Some(n <= 2048));
    }
    {
        // A group count that overflows 32 bits with the one before it.
        let mut b = Builder::service();
        b.function(&[], &[], &[(0xffff_ffff, I32), (2, I32)], vec![]);
        add("locals-overflow".into(), &b, &[], Some(false));
    }
    for (n, ok) in around(8) {
        // bytes of parameters and locals: n i64
        let mut b = Builder::service();
        b.function(&[I64], &[], &[(n - 1, I64)], vec![]);
        add(
            format!("local-bytes-{}-of-64", n * 8),
            &b,
            &[("max_func_local_bytes", 64)],
            Some(ok),
        );
        // bytes of the operand stack: n i64 pushed and dropped
        let mut b = Builder::service();
        let mut code = [0x42u8, 0x00].repeat(n as usize);
        code.extend(std::iter::repeat(0x1au8).take(n as usize));
        b.function(&[], &[], &[], code);
        add(
            format!("stack-bytes-{}-of-64", n * 8),
            &b,
            &[("max_func_local_bytes", 64)],
            Some(ok),
        );
    }
    for n in [8192u32, 8193] {
        // at the default of 65,536 bytes: 8,192 i64 locals
        let mut b = Builder::service();
        b.function(&[], &[], &[(n, I64)], vec![]);
        add(
            format!("local-bytes-{}", n * 8),
            &b,
            &[("max_function_locals", 50_000)],
            Some(n <= 8192),
        );
    }
    {
        // What unreachable code does to the count (psizam's accounting):
        // operands of unreachable code are not counted, operands discarded by
        // a branch stay counted, and after two branches in one block nothing
        // more is counted in the function.
        let mut b = Builder::service();
        let mut code = vec![0x00];
        code.extend([0x42u8, 0x00].repeat(100));
        code.extend(std::iter::repeat(0x1au8).take(100));
        b.function(&[], &[], &[], code);
        add(
            "stack-bytes-unreachable".into(),
            &b,
            &[("max_func_local_bytes", 64)],
            Some(true),
        );
        let mut b = Builder::service();
        let mut code = Vec::new();
        for _ in 0..9 {
            // block, i64.const 0, br 0, end: each leaves 8 bytes counted
            code.extend([0x02, 0x40, 0x42, 0x00, 0x0c, 0x00, 0x0b]);
        }
        b.function(&[], &[], &[], code);
        add(
            "stack-bytes-leak-72-of-64".into(),
            &b,
            &[("max_func_local_bytes", 64)],
            Some(false),
        );
        let mut b = Builder::service();
        // block, br 0, br 0, end; then 100 i64 pushed and dropped: counted
        // (they were not, before psizam 6ad3a93: NOTES.md 5.1)
        let mut code = vec![0x02, 0x40, 0x0c, 0x00, 0x0c, 0x00, 0x0b];
        code.extend([0x42u8, 0x00].repeat(100));
        code.extend(std::iter::repeat(0x1au8).take(100));
        b.function(&[], &[], &[], code);
        add(
            "stack-bytes-after-two-branches".into(),
            &b,
            &[("max_func_local_bytes", 64)],
            Some(false),
        );
    }
    for (n, ok) in around(30) {
        // a body of n bytes: the locals count, nops, end
        let mut b = Builder::service();
        b.function(&[], &[], &[], vec![0x01; n as usize - 2]);
        add(
            format!("code-bytes-{n}-of-30"),
            &b,
            &[("max_code_bytes", 30)],
            Some(ok),
        );
    }
    for n in [1_048_576u32, 1_048_577] {
        let mut b = Builder::service();
        b.function(&[], &[], &[], vec![0x01; n as usize - 2]);
        add(format!("code-bytes-{n}"), &b, &[], Some(n <= 1_048_576));
    }
    for (n, ok) in around(4) {
        let mut b = Builder::service();
        let mut code = vec![0x41, 0x00, 0x0e];
        code.extend(leb(u64::from(n)));
        code.extend(std::iter::repeat(0u8).take(n as usize + 1));
        b.function(&[], &[], &[], code);
        add(
            format!("br-table-{n}-of-4"),
            &b,
            &[("max_br_table_elements", 4)],
            Some(ok),
        );
    }
    for n in [4096u32, 4097] {
        let mut b = Builder::service();
        let mut code = vec![0x41, 0x00, 0x0e];
        code.extend(leb(u64::from(n)));
        code.extend(std::iter::repeat(0u8).take(n as usize + 1));
        b.function(&[], &[], &[], code);
        add(format!("br-table-{n}"), &b, &[], Some(n <= 4096));
    }
    for (n, ok) in around(5) {
        // blocks, loops and ifs open at once, the function included: n - 1 blocks
        for (what, open) in [
            ("block", vec![0x02u8, 0x40]),
            ("loop", vec![0x03, 0x40]),
            ("if", vec![0x41, 0x00, 0x04, 0x40]),
        ] {
            let mut b = Builder::service();
            let mut code = open.repeat(n as usize - 1);
            // An instruction inside the innermost one: the depth is checked
            // when the next instruction is read.
            code.push(0x01);
            code.extend(std::iter::repeat(0x0bu8).take(n as usize - 1));
            b.function(&[], &[], &[], code);
            add(
                format!("nested-{what}-{n}-of-5"),
                &b,
                &[("max_nested_structures", 5)],
                Some(ok),
            );
        }
    }
    for n in [1024u32, 1025, 5000] {
        let mut b = Builder::service();
        let mut code = [0x02u8, 0x40].repeat(n as usize - 1);
        code.push(0x01);
        code.extend(std::iter::repeat(0x0bu8).take(n as usize - 1));
        b.function(&[], &[], &[], code);
        add(format!("nested-block-{n}"), &b, &[], Some(n <= 1024));
    }
    for (n, ok) in around(2) {
        for (what, opcode) in [("block", 0x02u8), ("loop", 0x03), ("if", 0x04)] {
            let mut b = Builder::service();
            // a block type with n parameters, which it gives back
            b.types.push((vec![I32; n as usize], vec![I32; n as usize]));
            let ty = b.types.len() as u8 - 1;
            let mut code = i32_const_0.repeat(n as usize);
            if opcode == 0x04 {
                code.extend(i32_const_0);
            }
            code.extend([opcode, ty, 0x0b]);
            code.extend(std::iter::repeat(0x1au8).take(n as usize));
            b.function(&[], &[], &[], code);
            add(
                format!("{what}-params-{n}-of-2"),
                &b,
                &[("max_block_params", 2)],
                Some(ok),
            );
        }
    }
    for n in [16u32, 17] {
        let mut b = Builder::service();
        b.types.push((vec![I32; n as usize], vec![]));
        let ty = b.types.len() as u8 - 1;
        let mut code = i32_const_0.repeat(n as usize);
        code.extend([0x02, ty]);
        code.extend(std::iter::repeat(0x1au8).take(n as usize));
        code.push(0x0b);
        b.function(&[], &[], &[], code);
        add(format!("block-params-{n}"), &b, &[], Some(n <= 16));
    }
    {
        // max_branch_local_pairs: a block with one local written inside it
        // and k br_if to it has (1 + k) x 1 pairs.
        let function = |k: u32| -> Vec<u8> {
            let mut code = vec![0x02, 0x40, 0x41, 0x00, 0x21, 0x00];
            for _ in 0..k {
                code.extend([0x41, 0x00, 0x0d, 0x00]);
            }
            code.push(0x0b);
            code
        };
        for (pairs, ok) in around(6) {
            let mut b = Builder::service();
            b.function(&[], &[], &[(1, I32)], function(pairs - 1));
            add(
                format!("pairs-{pairs}-of-6"),
                &b,
                &[("max_branch_local_pairs", 6)],
                Some(ok),
            );
        }
        for (pairs, ok) in around(12) {
            // three functions; the last makes the sum
            let mut b = Builder::service();
            b.function(&[], &[], &[(1, I32)], function(3));
            b.function(&[], &[], &[(1, I32)], function(3));
            b.function(&[], &[], &[(1, I32)], function(pairs - 8 - 1));
            add(
                format!("module-pairs-{pairs}-of-12"),
                &b,
                &[("max_module_branch_local_pairs", 12)],
                Some(ok),
            );
        }
        // Other shapes of the measure, for the number itself: loops, ifs,
        // br_table, results, nested regions, a local written twice.
        let mut b = Builder::service();
        b.types.push((vec![I32], vec![I32]));
        let ty = b.types.len() as u8 - 1;
        let mut code = vec![
            0x41, 0x00, 0x03, ty, // loop (param i32) (result i32)
            0x22, 0x00, // local.tee 0
            0x04, 0x7f, // if (result i32), on the value just written
            0x41, 0x01, 0x21, 0x01, 0x41, 0x02, // local.set 1
            0x05, 0x41, 0x03, 0x22, 0x00, // else, local.tee 0
            0x0b, // end if
            0x02, 0x40, 0x41, 0x00, 0x0e, 0x02, 0x00, 0x00, 0x00,
            0x0b, // block, br_table 0 0 0
            0x41, 0x00, 0x0d, 0x00, // br_if 0 (the loop)
            0x0b, // end loop
            0x0f, // return
        ];
        code.push(0x00);
        b.function(&[I32], &[I32], &[(2, I32)], code);
        add("pairs-shapes".into(), &b, &[], Some(true));
    }
    for (n, ok) in around(2) {
        // bytes of mutable globals: n i64
        let mut b = Builder::service();
        for _ in 0..n {
            b.globals.push((I64, true, vec![0x42, 0x00, 0x0b]));
        }
        // an immutable one does not count
        b.globals.push((
            V128,
            false,
            [vec![0xfd, 0x0c], vec![0u8; 16], vec![0x0b]].concat(),
        ));
        add(
            format!("mutable-global-bytes-{}-of-16", n * 8),
            &b,
            &[("max_mutable_global_bytes", 16)],
            Some(ok),
        );
    }
    for (n, ok) in around(10) {
        let mut b = Builder::service();
        b.tables.push((n, None));
        add(
            format!("table-{n}-of-10"),
            &b,
            &[("max_table_elements", 10)],
            Some(ok),
        );
        let mut b = Builder::service();
        b.tables.push((1, Some(n)));
        // The maximum is not limited: the limit is on what the table has.
        add(
            format!("table-maximum-{n}-of-10"),
            &b,
            &[("max_table_elements", 10)],
            Some(true),
        );
    }
    for (n, ok) in around(4) {
        let mut b = Builder::service();
        b.memories.push((n, None));
        add(format!("pages-{n}-of-4"), &b, &[("max_pages", 4)], Some(ok));
        let mut b = Builder::service();
        b.memories.push((1, Some(n)));
        add(
            format!("pages-maximum-{n}-of-4"),
            &b,
            &[("max_pages", 4)],
            Some(true),
        );
    }
    for (maximum, ok) in [(65_536u32, true), (65_537, false)] {
        let mut b = Builder::service();
        b.memories.push((1, Some(maximum)));
        add(format!("pages-maximum-{maximum}"), &b, &[], Some(ok));
        let mut b = Builder::service();
        b.memories.push((maximum, None));
        add(
            format!("pages-{maximum}-at-ceiling"),
            &b,
            &[("max_pages", 65_536)],
            Some(ok),
        );
    }
    for n in [1u32, 2] {
        let mut b = Builder::service();
        for _ in 0..n {
            b.memories.push((1, None));
        }
        add(format!("memories-{n}"), &b, &[], Some(n <= 1));
        add(
            format!("memories-{n}-of-2"),
            &b,
            &[("max_memory_section_elements", 2)],
            Some(n <= 1),
        );
        let mut b = Builder::service();
        for _ in 0..n {
            b.tables.push((1, None));
        }
        add(format!("tables-{n}"), &b, &[], Some(n <= 1));
        add(
            format!("tables-{n}-of-2"),
            &b,
            &[("max_table_section_elements", 2)],
            Some(n <= 1),
        );
    }
    {
        let b = Builder::service();
        let len = b.build().len() as u32;
        for (limit, ok) in [(len + 1, true), (len, true), (len - 1, false)] {
            add(
                format!("module-bytes-{len}-of-{limit}"),
                &b,
                &[("max_module_bytes", limit)],
                Some(ok),
            );
        }
    }
    {
        // Constant expressions: one instruction, and only some of them.
        let global = |ty: u8, init: &[u8]| {
            let mut b = Builder::service();
            b.globals.push((I32, false, vec![0x41, 0x01, 0x0b]));
            b.globals.push((ty, false, init.to_vec()));
            b
        };
        add(
            "const-i32".into(),
            &global(I32, &[0x41, 0x7f, 0x0b]),
            &[],
            Some(true),
        );
        add(
            "const-i32-add".into(),
            &global(I32, &[0x41, 0x01, 0x41, 0x02, 0x6a, 0x0b]),
            &[],
            Some(false),
        );
        add(
            "const-i64-mul".into(),
            &global(I64, &[0x42, 0x01, 0x42, 0x02, 0x7e, 0x0b]),
            &[],
            Some(false),
        );
        add(
            "const-global-get-defined".into(),
            &global(I32, &[0x23, 0x00, 0x0b]),
            &[],
            Some(false),
        );
        add(
            "const-ref-func".into(),
            &global(FUNCREF, &[0xd2, 0x00, 0x0b]),
            &[],
            Some(true),
        );
        add(
            "const-ref-null".into(),
            &global(FUNCREF, &[0xd0, 0x70, 0x0b]),
            &[],
            Some(true),
        );
        add(
            "const-ref-null-extern-in-funcref".into(),
            &global(FUNCREF, &[0xd0, 0x6f, 0x0b]),
            &[],
            Some(false),
        );
        add(
            "const-wrong-type".into(),
            &global(I64, &[0x41, 0x00, 0x0b]),
            &[],
            Some(false),
        );
        add(
            "const-f64".into(),
            &global(F64, &[0x44, 0, 0, 0, 0, 0, 0, 0, 0, 0x0b]),
            &[],
            Some(true),
        );
        add(
            "const-two-values".into(),
            &global(I32, &[0x41, 0x01, 0x41, 0x02, 0x0b]),
            &[],
            Some(false),
        );
        add(
            "const-nop".into(),
            &global(I32, &[0x41, 0x01, 0x01, 0x0b]),
            &[],
            Some(false),
        );
        // A long one: 1,000 additions.
        let mut long = vec![0x41, 0x01];
        for _ in 0..1000 {
            long.extend([0x41, 0x01, 0x6a]);
        }
        long.push(0x0b);
        add(
            "const-1000-additions".into(),
            &global(I32, &long),
            &[],
            Some(false),
        );
    }
    {
        // Proposals that are off, each in an otherwise valid module.
        let with = |code: Vec<u8>| {
            let mut b = Builder::service();
            b.memories.push((1, None));
            b.tables.push((1, None));
            b.function(&[], &[], &[], code);
            b
        };
        add(
            "off-return-call".into(),
            &with(vec![0x12, 0x00]),
            &[],
            Some(false),
        );
        add(
            "off-return-call-indirect".into(),
            &with(vec![0x41, 0x00, 0x13, 0x00, 0x00]),
            &[],
            Some(false),
        );
        add(
            "off-try-table".into(),
            &with(vec![0x1f, 0x40, 0x00, 0x0b]),
            &[],
            Some(false),
        );
        add(
            "off-throw".into(),
            &with(vec![0x08, 0x00]),
            &[],
            Some(false),
        );
        add(
            "off-ref-null-typed".into(),
            &with(vec![0xd0, 0x00, 0x1a]),
            &[],
            Some(false),
        );
        add(
            "off-call-ref".into(),
            &with(vec![0x14, 0x00]),
            &[],
            Some(false),
        );
        add(
            "off-memory-index".into(),
            &with(vec![0x41, 0x00, 0x28, 0x42, 0x00, 0x00, 0x1a]),
            &[],
            Some(false),
        );
        add(
            "on-sign-extension".into(),
            &with(vec![0x41, 0x00, 0xc0, 0x1a]),
            &[],
            Some(true),
        );
        add(
            "on-saturating".into(),
            &with(vec![0x43, 0, 0, 0, 0, 0xfc, 0x00, 0x1a]),
            &[],
            Some(true),
        );
        add(
            "on-bulk-memory".into(),
            &with(vec![0x41, 0, 0x41, 0, 0x41, 0, 0xfc, 0x0b, 0x00]),
            &[],
            Some(true),
        );
        add(
            "on-atomic-load".into(),
            &with(vec![0x41, 0x00, 0xfe, 0x10, 0x02, 0x00, 0x1a]),
            &[],
            Some(true),
        );
        add(
            "on-wide-arithmetic".into(),
            &with(vec![0x42, 0, 0x42, 0, 0xfc, 0x15, 0x1a, 0x1a]),
            &[],
            Some(true),
        );
        add(
            "on-relaxed-simd".into(),
            &with(
                [
                    vec![0xfd, 0x0c],
                    vec![0u8; 16],
                    vec![0xfd, 0x0c],
                    vec![0u8; 16],
                    vec![0xfd, 0x80, 0x02, 0x1a],
                ]
                .concat(),
            ),
            &[],
            Some(true),
        );
        add(
            "on-multi-value-block".into(),
            &{
                let mut b = Builder::service();
                b.types.push((vec![], vec![I32, I32]));
                let ty = b.types.len() as u8 - 1;
                b.function(
                    &[],
                    &[],
                    &[],
                    vec![0x02, ty, 0x41, 0, 0x41, 0, 0x0b, 0x1a, 0x1a],
                );
                b
            },
            &[],
            Some(true),
        );
        let mut shared = Builder::service();
        shared.memories.push((1, Some(1)));
        let mut bytes = shared.build();
        // The memory's flags byte: 1 (has a maximum) to 3 (and shared).
        let at = bytes
            .windows(4)
            .position(|w| w == [0x05, 0x04, 0x01, 0x01])
            .expect("the memory section")
            + 3;
        bytes[at] = 0x03;
        cases.borrow_mut().push(Case {
            id: "probe/off-shared-memory".into(),
            bytes,
            settings: vec![],
            expect: Some(false),
        });
    }
    {
        // Two modules the WebAssembly validator refuses and psizam's parser
        // admits (NOTES.md, "admitted and invalid"): a br_table whose
        // labels take operands of different types. psizam compares the
        // number of operands of each label with the default's, and of the
        // types only the first result of a block; the operands themselves
        // are checked against the default label alone.
        let mut b = Builder::service();
        b.types.push((vec![I32], vec![]));
        let loop_i32 = b.types.len() as u8 - 1;
        b.types.push((vec![I64], vec![]));
        let loop_i64 = b.types.len() as u8 - 1;
        b.function(
            &[],
            &[],
            &[],
            vec![
                0x41, 0x00, 0x03, loop_i32, // i32.const 0, loop (param i32)
                0x1a, 0x42, 0x00, 0x03, loop_i64, // drop, i64.const 0, loop (param i64)
                0x41, 0x00, 0x0e, 0x01, 0x01, 0x00, // i32.const 0, br_table 1 (default 0)
                0x0b, 0x0b,
            ],
        );
        add(
            "br-table-loop-parameters-differ".into(),
            &b,
            &[],
            Some(true),
        );
        let mut b = Builder::service();
        b.types.push((vec![], vec![I32, F64]));
        let outer = b.types.len() as u8 - 1;
        b.types.push((vec![], vec![I32, I64]));
        let inner = b.types.len() as u8 - 1;
        b.function(
            &[],
            &[],
            &[],
            [
                vec![0x02, outer, 0x02, inner],
                vec![0x41, 0x00, 0x42, 0x00, 0x41, 0x00, 0x0e, 0x01, 0x01, 0x00], // br_table 1 (default 0)
                vec![
                    0x0b, 0x1a, 0x1a, 0x41, 0x00, 0x44, 0, 0, 0, 0, 0, 0, 0, 0, 0x0b, 0x1a, 0x1a,
                ],
            ]
            .concat(),
        );
        add("br-table-second-results-differ".into(), &b, &[], Some(true));
    }
    {
        // psizam's execution profile: a custom section "psizam.execution"
        // makes the module a memory16 one, which must have exactly one
        // memory of one page that cannot grow, and offsets below 64 KiB.
        const P16: [u8; 4] = [0x01, 0x10, 0x10, 0x00];
        const P32: [u8; 4] = [0x01, 0x10, 0x20, 0x00];
        let profile = |payload: &[u8], memory: Option<(u32, Option<u32>)>, code: Vec<u8>| {
            let mut b = Builder::service();
            b.memories.extend(memory);
            b.function(&[], &[], &[], code);
            b.customs
                .push(("psizam.execution".into(), payload.to_vec()));
            b
        };
        let fixed = Some((1, Some(1)));
        // i32.const 0, i32.load align 2 offset N, drop
        let load = |offset: u32| {
            [
                vec![0x41, 0x00, 0x28, 0x02],
                leb(u64::from(offset)),
                vec![0x1a],
            ]
            .concat()
        };
        // i32.const 0, i32.atomic.load align 2 offset N, drop
        let atomic = |offset: u32| {
            [
                vec![0x41, 0x00, 0xfe, 0x10, 0x02],
                leb(u64::from(offset)),
                vec![0x1a],
            ]
            .concat()
        };
        add(
            "memory16-p16".into(),
            &profile(&P16, fixed, load(0xffff)),
            &[],
            Some(true),
        );
        add(
            "memory16-p32".into(),
            &profile(&P32, fixed, load(0xffff)),
            &[],
            Some(true),
        );
        add(
            "memory16-twice".into(),
            &profile(&[P32, P32].concat(), fixed, vec![]),
            &[],
            Some(true),
        );
        add(
            "memory16-conflict".into(),
            &profile(&[P16, P32].concat(), fixed, vec![]),
            &[],
            Some(false),
        );
        add(
            "memory16-unknown-profile".into(),
            &profile(&[1, 0, 0, 0], fixed, vec![]),
            &[],
            Some(false),
        );
        add(
            "memory16-empty".into(),
            &profile(&[], fixed, vec![]),
            &[],
            Some(false),
        );
        add(
            "memory16-five-bytes".into(),
            &profile(&[0x01, 0x10, 0x20, 0x00, 0x00], fixed, vec![]),
            &[],
            Some(false),
        );
        add(
            "memory16-no-memory".into(),
            &profile(&P32, None, vec![]),
            &[],
            Some(false),
        );
        add(
            "memory16-no-maximum".into(),
            &profile(&P32, Some((1, None)), vec![]),
            &[],
            Some(false),
        );
        add(
            "memory16-two-pages".into(),
            &profile(&P32, Some((1, Some(2))), vec![]),
            &[],
            Some(false),
        );
        add(
            "memory16-zero-pages".into(),
            &profile(&P32, Some((0, Some(1))), vec![]),
            &[],
            Some(false),
        );
        add(
            "memory16-offset-65536".into(),
            &profile(&P32, fixed, load(0x1_0000)),
            &[],
            Some(false),
        );
        add(
            "memory16-atomic-offset-65535".into(),
            &profile(&P32, fixed, atomic(0xffff)),
            &[],
            Some(true),
        );
        add(
            "memory16-atomic-offset-65536".into(),
            &profile(&P32, fixed, atomic(0x1_0000)),
            &[],
            Some(false),
        );
        add(
            "no-profile-offset-65536".into(),
            &{
                let mut b = Builder::service();
                b.memories.push((1, Some(1)));
                b.function(&[], &[], &[], load(0x1_0000));
                b
            },
            &[],
            Some(true),
        );
        // Two sections that each name the profile.
        let mut twice = profile(&P32, fixed, vec![]);
        twice
            .customs
            .push(("psizam.execution".into(), P32.to_vec()));
        add("memory16-two-sections".into(), &twice, &[], Some(true));
        let mut conflict = profile(&P32, fixed, vec![]);
        conflict
            .customs
            .push(("psizam.execution".into(), P16.to_vec()));
        add(
            "memory16-two-sections-conflict".into(),
            &conflict,
            &[],
            Some(false),
        );

        // The branch hint section is read (and a malformed one refused);
        // any other custom section is skipped whatever it holds.
        let custom = |name: &str, payload: &[u8]| {
            let mut b = Builder::service();
            b.customs.push((name.into(), payload.to_vec()));
            b
        };
        let hints = "metadata.code.branch_hint";
        add(
            "branch-hints-none".into(),
            &custom(hints, &[0x00]),
            &[],
            Some(true),
        );
        add(
            "branch-hints-one".into(),
            &custom(hints, &[0x01, 0x00, 0x01, 0x05, 0x01]),
            &[],
            Some(true),
        );
        add(
            "branch-hints-empty".into(),
            &custom(hints, &[]),
            &[],
            Some(false),
        );
        add(
            "branch-hints-short".into(),
            &custom(hints, &[0x01, 0x00, 0x01, 0x05]),
            &[],
            Some(false),
        );
        add(
            "branch-hints-long".into(),
            &custom(hints, &[0x00, 0x00]),
            &[],
            Some(false),
        );
        add(
            "branch-hints-count".into(),
            &custom(hints, &[0x7f]),
            &[],
            Some(false),
        );
        add(
            "name-section-garbage".into(),
            &custom("name", &[0xff, 0xff, 0xff]),
            &[],
            Some(true),
        );
        add(
            "custom-garbage".into(),
            &custom("anything", &[0xff, 0xff, 0xff]),
            &[],
            Some(true),
        );
        // A custom section whose name is not UTF-8, and one that is, in four bytes.
        let mut b = Builder::service();
        let mut bytes = b.build();
        bytes.extend([0x00, 0x03, 0x02, 0xc0, 0x80]);
        cases.borrow_mut().push(Case {
            id: "probe/custom-name-overlong-utf8".into(),
            bytes,
            settings: vec![],
            expect: Some(false),
        });
        b.customs.push(("\u{10ffff}".into(), vec![]));
        add("custom-name-last-code-point".into(), &b, &[], Some(true));
    }
    {
        // A configuration that cannot be used at all.
        let b = Builder::service();
        cases.borrow_mut().push(Case {
            id: "probe/config-pages-65537".into(),
            bytes: b.build(),
            settings: vec![(member("max_pages"), 65_537)],
            expect: Some(false),
        });
        cases.borrow_mut().push(Case {
            id: "probe/config-stack-2g".into(),
            bytes: b.build(),
            settings: vec![(member("max_stack_bytes"), 0x8000_0000)],
            expect: Some(false),
        });
        cases.borrow_mut().push(Case {
            id: "probe/config-stack-2g-less-1".into(),
            bytes: b.build(),
            settings: vec![(member("max_stack_bytes"), 0x7fff_ffff)],
            expect: Some(true),
        });
    }
    cases.into_inner()
}

// ------------------------------------------------------- the C++ reference

/// One `admission-reference --stream` process.
pub struct Reference {
    tool: PathBuf,
    scope: Scope,
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<String>,
    /// Modules on which the tool died or stopped answering, with what was
    /// recorded for each ("CRASH ..." or "HANG").
    pub failures: Vec<(String, String)>,
}

fn spawn(tool: &Path, scope: Scope) -> (Child, ChildStdin, Receiver<String>) {
    let mut child = Command::new(tool)
        .args(["--mode", scope_name(scope), "--stream"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("{}: {e}", tool.display()));
    let stdin = child.stdin.take().expect("a pipe");
    let stdout = child.stdout.take().expect("a pipe");
    let (send, lines) = channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            if send.send(line).is_err() {
                break;
            }
        }
    });
    (child, stdin, lines)
}

impl Reference {
    pub fn new(tool: &Path, scope: Scope) -> Self {
        let (child, stdin, lines) = spawn(tool, scope);
        Reference {
            tool: tool.to_path_buf(),
            scope,
            child,
            stdin: Some(stdin),
            lines,
            failures: Vec::new(),
        }
    }

    fn restart(&mut self) -> String {
        let _ = self.child.kill();
        let mut stderr = String::new();
        if let Some(mut pipe) = self.child.stderr.take() {
            let _ = pipe.read_to_string(&mut stderr);
        }
        let _ = self.child.wait();
        let (child, stdin, lines) = spawn(&self.tool, self.scope);
        self.child = child;
        self.stdin = Some(stdin);
        self.lines = lines;
        stderr.trim().replace('\n', " ")
    }

    fn send(&mut self, case: &Case) -> std::io::Result<()> {
        let stdin = self.stdin.as_mut().expect("a running tool");
        let mut record = Vec::with_capacity(case.bytes.len() + 16);
        record.extend((case.settings.len() as u32).to_le_bytes());
        for &(member, value) in &case.settings {
            record.extend(member.to_le_bytes());
            record.extend(value.to_le_bytes());
        }
        record.extend((case.bytes.len() as u32).to_le_bytes());
        record.extend(&case.bytes);
        stdin.write_all(&record)?;
        stdin.flush()
    }

    /// The tool's line for each case, in order. A module the tool dies on
    /// gets "CRASH <what it wrote to stderr>" and one it does not answer in
    /// two minutes "HANG"; the tool is started again for the rest.
    pub fn judge(&mut self, cases: &[Case]) -> Vec<String> {
        let mut result = Vec::with_capacity(cases.len());
        // Sent in small batches: the tool answers each module before it
        // reads the next, and its answers are drained by a thread.
        for batch in cases.chunks(64) {
            let mut next = 0;
            while next < batch.len() {
                let mut sent = next;
                for case in &batch[next..] {
                    if self.send(case).is_err() {
                        break;
                    }
                    sent += 1;
                }
                let mut failed = None;
                let expected = sent.max(next + 1).min(batch.len()) - next;
                for _ in 0..expected {
                    match self.lines.recv_timeout(Duration::from_secs(120)) {
                        Ok(line) => {
                            result.push(line);
                            next += 1;
                        }
                        Err(error) => {
                            failed = Some(error);
                            break;
                        }
                    }
                }
                if let Some(error) = failed {
                    let hang = matches!(error, std::sync::mpsc::RecvTimeoutError::Timeout);
                    let stderr = self.restart();
                    let verdict = if hang {
                        "HANG".to_string()
                    } else {
                        format!("CRASH {stderr}")
                    };
                    self.failures
                        .push((batch[next].id.clone(), verdict.clone()));
                    result.push(verdict);
                    next += 1;
                }
            }
        }
        result
    }
}

impl Drop for Reference {
    fn drop(&mut self) {
        drop(self.stdin.take());
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The reference tool, if `PSINODE_ADMISSION_REFERENCE` names it.
pub fn reference_tool() -> Option<PathBuf> {
    std::env::var_os("PSINODE_ADMISSION_REFERENCE").map(PathBuf::from)
}
