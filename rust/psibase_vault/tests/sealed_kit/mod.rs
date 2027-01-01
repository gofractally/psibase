//! Sealed modules for tests, built byte by byte: the modules the browser's
//! vault is tested with.
//!
//! (MIRRORED: packages/user/Vault/ui/src/sealed/wasm.testkit.ts, name for
//! name; [`Shape::tables`] is this file's own. Change both together.)

#![allow(dead_code)]

const I32: u8 = 0x7f;
const I64: u8 = 0x7e;

fn leb(mut value: u64) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let byte = (value & 0x7f) as u8;
        value >>= 7;
        out.push(if value != 0 { byte | 0x80 } else { byte });
        if value == 0 {
            return out;
        }
    }
}

fn sleb(mut value: i64) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let byte = (value & 0x7f) as u8;
        value >>= 7;
        if (value == 0 && byte & 0x40 == 0) || (value == -1 && byte & 0x40 != 0) {
            out.push(byte);
            return out;
        }
        out.push(byte | 0x80);
    }
}

fn vec(items: &[Vec<u8>]) -> Vec<u8> {
    [leb(items.len() as u64), items.concat()].concat()
}

fn text(value: &str) -> Vec<u8> {
    [leb(value.len() as u64), value.as_bytes().to_vec()].concat()
}

fn section(id: u8, body: Vec<u8>) -> Vec<u8> {
    [vec![id], leb(body.len() as u64), body].concat()
}

fn func(params: &[u8], results: &[u8]) -> Vec<u8> {
    [
        vec![0x60],
        leb(params.len() as u64),
        params.to_vec(),
        leb(results.len() as u64),
        results.to_vec(),
    ]
    .concat()
}

fn body(code: &[u8]) -> Vec<u8> {
    [
        leb(code.len() as u64 + 2),
        vec![0x00],
        code.to_vec(),
        vec![0x0b],
    ]
    .concat()
}

fn i32c(value: i64) -> Vec<u8> {
    [vec![0x41], sleb(value)].concat()
}

fn i64c(value: u64) -> Vec<u8> {
    [vec![0x42], sleb(value as i64)].concat()
}

fn local(index: u8) -> Vec<u8> {
    vec![0x20, index]
}

const STORE32: [u8; 3] = [0x36, 0x02, 0x00];
const EXTEND: u8 = 0xad;
const SHL64: u8 = 0x86;
const OR64: u8 = 0x84;
const ADD: u8 = 0x6a;
const SUB: u8 = 0x6b;

fn span(at: Vec<u8>, length: Vec<u8>) -> Vec<u8> {
    [
        at,
        vec![EXTEND],
        i64c(32),
        vec![SHL64],
        length,
        vec![EXTEND, OR64],
    ]
    .concat()
}

/// A `run` that answers the bytes at `at`, `length` long.
pub fn answer_at(at: u64, length: u64) -> Vec<u8> {
    i64c((at << 32) | length)
}

const METHOD: u8 = 0;
const INPUT: u8 = 2;
const INPUT_LENGTH: u8 = 3;

fn before(bytes: i64) -> Vec<u8> {
    [local(INPUT), i32c(bytes), vec![SUB]].concat()
}

fn method_begins(letter: u8) -> Vec<u8> {
    [
        local(METHOD),
        vec![0x2d, 0x00, 0x00],
        i32c(i64::from(letter)),
        vec![0x46],
    ]
    .concat()
}

/// `wrap`: its input as one record to seal. `reveal`: its input as the
/// result. Any other method: its input as it is.
fn wrap_reveal_or_echo() -> Vec<u8> {
    [
        method_begins(b'w'),
        vec![0x04, I64],
        [before(8), i32c(1), STORE32.to_vec()].concat(),
        [before(4), local(INPUT_LENGTH), STORE32.to_vec()].concat(),
        span(
            before(8),
            [local(INPUT_LENGTH), i32c(8), vec![ADD]].concat(),
        ),
        vec![0x05],
        method_begins(b'r'),
        vec![0x04, I64],
        [before(4), i32c(0), STORE32.to_vec()].concat(),
        span(
            before(4),
            [local(INPUT_LENGTH), i32c(4), vec![ADD]].concat(),
        ),
        vec![0x05],
        span(local(INPUT), local(INPUT_LENGTH)),
        vec![0x0b],
        vec![0x0b],
    ]
    .concat()
}

const SCRATCH: i64 = 2040;

/// Bodies of `run`.
pub mod run {
    use super::*;

    pub fn declines(code: u32) -> Vec<u8> {
        i64c(u64::from(code))
    }
    pub fn traps() -> Vec<u8> {
        vec![0x00]
    }
    pub fn never_ends() -> Vec<u8> {
        vec![0x03, 0x40, 0x0c, 0x00, 0x0b, 0x00]
    }
    pub fn answers_outside_its_memory() -> Vec<u8> {
        answer_at(0x7fff_0000, 16)
    }
    pub fn answers_no_list() -> Vec<u8> {
        answer_at(SCRATCH as u64, 2)
    }
    pub fn answers_eight_random_bytes() -> Vec<u8> {
        [
            i32c(SCRATCH + 4),
            i32c(8),
            vec![0x10, 0x00],
            answer_at(SCRATCH as u64, 12),
        ]
        .concat()
    }
    pub fn answers_how_often_its_instance_ran() -> Vec<u8> {
        [
            vec![0x23, 0x01],
            i32c(1),
            vec![ADD, 0x24, 0x01],
            i32c(SCRATCH + 4),
            vec![0x23, 0x01],
            STORE32.to_vec(),
            answer_at(SCRATCH as u64, 8),
        ]
        .concat()
    }
    pub fn answers_no_records_and_no_result() -> Vec<u8> {
        answer_at(SCRATCH as u64, 4)
    }
    pub fn answers_nothing_at_all() -> Vec<u8> {
        answer_at(SCRATCH as u64, 0)
    }
}

const DROP: u8 = 0x1a;
const CALL: u8 = 0x10;

fn asked() -> Vec<u8> {
    [local(METHOD), local(1), local(INPUT), local(INPUT_LENGTH)].concat()
}

/// Bodies of `run` that call the library imported as function `library`.
pub mod calls {
    use super::*;

    pub fn and_answers_what_it_said(library: u8) -> Vec<u8> {
        [asked(), vec![CALL, library]].concat()
    }
    pub fn twice_and_answers_what_it_said_last(library: u8) -> Vec<u8> {
        [
            asked(),
            vec![CALL, library, DROP],
            asked(),
            vec![CALL, library],
        ]
        .concat()
    }
    pub fn and_answers_nothing_of_it(library: u8) -> Vec<u8> {
        [
            asked(),
            vec![CALL, library, DROP],
            run::answers_no_records_and_no_result(),
        ]
        .concat()
    }
    pub fn and_answers_the_number_it_got(library: u8) -> Vec<u8> {
        [
            i32c(SCRATCH + 4),
            asked(),
            vec![CALL, library, 0x37, 0x03, 0x00],
            answer_at(SCRATCH as u64, 12),
        ]
        .concat()
    }
    pub fn with_input_at(library: u8, at: i64, length: i64) -> Vec<u8> {
        [
            local(METHOD),
            local(1),
            i32c(at),
            i32c(length),
            vec![CALL, library, DROP],
            run::answers_no_records_and_no_result(),
        ]
        .concat()
    }
    pub fn with_method_at(library: u8, at: i64, length: i64) -> Vec<u8> {
        [
            i32c(at),
            i32c(length),
            local(INPUT),
            local(INPUT_LENGTH),
            vec![CALL, library, DROP],
            run::answers_no_records_and_no_result(),
        ]
        .concat()
    }
    pub fn with_its_input_as_the_method(library: u8) -> Vec<u8> {
        [
            local(INPUT),
            local(INPUT_LENGTH),
            local(INPUT),
            local(INPUT_LENGTH),
            vec![CALL, library],
        ]
        .concat()
    }
}

/// How a module's import names the library `module` of `from` with the hash `hash`.
pub fn library_name(hash: &str, from: &str, module: &str) -> String {
    format!("lib:{from}/{module}@{hash}")
}

#[derive(Clone)]
pub enum Import {
    Random,
    Clock,
    Memory,
    /// The `run` of the library of that name.
    Library(String),
    /// Another function of a library.
    Field(String, &'static str),
    /// A library's table.
    Table(String),
}

/// What a module is to be; the default is a module of the interface whose
/// `run` wraps, reveals or echoes.
#[derive(Clone, Default)]
pub struct Shape {
    pub run: Option<Vec<u8>>,
    pub imports: Vec<Import>,
    pub start: bool,
    /// Its memory's limits as the binary has them; none: one page, 16 at most.
    pub memory: Option<Vec<u8>>,
    /// No memory of its own.
    pub no_memory: bool,
    /// An export to leave out.
    pub without: &'static str,
    pub version: Option<i64>,
    pub no_room: bool,
    pub only_changes_the_hash: Option<u8>,
    /// Tables of function references, each of so many entries.
    pub tables: Vec<u64>,
    /// More exports: a name, what kind of thing (0 a function, 3 a global) and which.
    pub also_exports: Vec<(&'static str, u8, u8)>,
}

fn imported(one: &Import) -> Vec<u8> {
    match one {
        Import::Random => [text("sealed"), text("random"), vec![0x00, 3]].concat(),
        Import::Clock => [text("env"), text("now"), vec![0x00, 1]].concat(),
        Import::Memory => [text("env"), text("memory"), vec![0x02, 0x01, 1, 16]].concat(),
        Import::Library(library) => [text(library), text("run"), vec![0x00, 2]].concat(),
        Import::Field(library, field) => [text(library), text(field), vec![0x00, 2]].concat(),
        Import::Table(library) => {
            [text(library), text("run"), vec![0x01, 0x70, 0x00, 0x00]].concat()
        }
    }
}

pub fn sealed_module(shape: &Shape) -> Vec<u8> {
    let first = shape
        .imports
        .iter()
        .filter(|one| !matches!(one, Import::Memory | Import::Table(_)))
        .count() as u8;
    let (alloc, version, run, nothing) = (first, first + 1, first + 2, first + 3);
    let exported: Vec<Vec<u8>> = [
        ("memory", 0x02, 0),
        ("alloc", 0x00, alloc),
        ("version", 0x00, version),
        ("run", 0x00, run),
    ]
    .into_iter()
    .filter(|(name, _, _)| *name != shape.without)
    .chain(shape.also_exports.iter().copied())
    .map(|(name, kind, index)| [text(name), vec![kind, index]].concat())
    .collect();
    let memory = shape.memory.clone().unwrap_or(vec![0x01, 1, 16]);
    let alloc_body = match shape.no_room {
        true => i32c(0),
        false => [
            vec![0x23, 0x00],
            i32c(8),
            vec![ADD, 0x23, 0x00],
            local(0),
            vec![ADD],
            i32c(8),
            vec![ADD, 0x24, 0x00],
        ]
        .concat(),
    };
    let mut out = vec![0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00];
    out.extend(section(
        1,
        vec(&[
            func(&[I32], &[I32]),
            func(&[], &[I32]),
            func(&[I32, I32, I32, I32], &[I64]),
            func(&[I32, I32], &[]),
            func(&[], &[]),
        ]),
    ));
    if !shape.imports.is_empty() {
        out.extend(section(
            2,
            vec(&shape.imports.iter().map(imported).collect::<Vec<_>>()),
        ));
    }
    out.extend(section(3, vec(&[vec![0], vec![1], vec![2], vec![4]])));
    if !shape.tables.is_empty() {
        let tables: Vec<Vec<u8>> = shape
            .tables
            .iter()
            .map(|entries| [vec![0x70, 0x00], leb(*entries)].concat())
            .collect();
        out.extend(section(4, vec(&tables)));
    }
    if !shape.no_memory {
        out.extend(section(5, vec(&[memory])));
    }
    out.extend(section(
        6,
        vec(&[
            [vec![I32, 0x01], i32c(1024), vec![0x0b]].concat(),
            [vec![I32, 0x01], i32c(0), vec![0x0b]].concat(),
        ]),
    ));
    out.extend(section(7, vec(&exported)));
    if shape.start {
        out.extend(section(8, leb(u64::from(nothing))));
    }
    out.extend(section(
        10,
        vec(&[
            body(&alloc_body),
            body(&i32c(shape.version.unwrap_or(1))),
            body(&shape.run.clone().unwrap_or_else(wrap_reveal_or_echo)),
            body(&[]),
        ]),
    ));
    if let Some(mark) = shape.only_changes_the_hash {
        out.extend(section(0, [text("mark"), vec![mark]].concat()));
    }
    out
}
