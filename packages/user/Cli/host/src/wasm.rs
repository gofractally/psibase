//! `cli-host.wasm`: the shell behind a small C interface, for the page.
//!
//! ```text
//! imports (module "host"):
//!   deliver(member, ptr, len) -> i32   deliver the packed envelope to the view the page numbered
//!                                      `member`; for each envelope the view sends meanwhile the
//!                                      page calls `sent`; 0, or 1 if the view trapped
//!   log(ptr, len)
//! exports:
//!   memory, alloc(len) -> ptr
//!   sent(ptr, len)                     during `deliver` only: one packed envelope the view sent
//!   input(ptr, len) -> out             one thing that happened, as JSON (see `In`)
//! out: a u64, (ptr << 32) | len, of JSON text valid until the next call:
//!   { "ansi": string,                  what to write to the terminal
//!     "cmds": [Cmd], "log": [string] }
//! ```
//!
//! Every member of `In` is always given (those that do not apply: empty or
//! zero); `t` says what happened:
//!   start      user, network, chain, accounts, apps (those with a terminal view), cols, rows,
//!              app (one to open first, or empty)
//!   key        code, ctrl, alt        mouse    kind, x, y        resize   cols, rows
//!   loaded     app, member, text (the plugin's packed schema, hex)
//!   failed     app, text (why)
//!   reply      id, ok, text           event    app, name, text (its arguments, JSON)
//!   state      app, kind (the status), text (the reason), user
//!   present    app, name (the route), text (the request)
//!   pick       app, id, ok (more than one may be chosen): the client's own question before the
//!              browser's chooser; `choose` or `chosen_none` comes out for `id`
//!   picked     id: the question was answered in the page (files dropped onto the terminal)
//!   file       id, ok, text (the bytes, hex; or why not): a view's `term.file`

use crate::paint::paint;
use crate::screen::Grid;
use crate::shell::{Cmd, Shell, ViewIo};
use psibase_client_plugin::envelope::Envelope;
use psibase_client_plugin::term::Key;
use std::cell::RefCell;

#[link(wasm_import_module = "host")]
extern "C" {
    fn deliver(member: u32, ptr: *const u8, len: usize) -> i32;
    fn log(ptr: *const u8, len: usize);
}

thread_local! {
    static SENT: RefCell<Vec<Vec<u8>>> = RefCell::new(Vec::new());
    static STATE: RefCell<Option<(Shell, Option<Grid>)>> = RefCell::new(None);
    static OUT: RefCell<Vec<u8>> = RefCell::new(Vec::new());
}

struct Page;

impl ViewIo for Page {
    fn deliver(&mut self, member: u32, envelope: &Envelope) -> Result<Vec<Envelope>, String> {
        let packed = psio::to_pssz(envelope);
        // (A view's delivery may lead to another's: what was sent is taken per delivery.)
        let outer = SENT.with(|s| std::mem::take(&mut *s.borrow_mut()));
        let trapped = unsafe { deliver(member, packed.as_ptr(), packed.len()) };
        let sent = SENT.with(|s| std::mem::replace(&mut *s.borrow_mut(), outer));
        if trapped != 0 {
            return Err("the module trapped".to_string());
        }
        Ok(sent
            .iter()
            .filter_map(|bytes| psio::from_pssz::<Envelope>(bytes).ok())
            .collect())
    }
}

#[derive(Default, psio::JsonText)]
struct In {
    t: String,
    app: String,
    id: u32,
    ok: bool,
    text: String,
    name: String,
    code: String,
    ctrl: bool,
    alt: bool,
    kind: String,
    x: u16,
    y: u16,
    cols: u16,
    rows: u16,
    member: u32,
    user: String,
    network: String,
    chain: String,
    apps: Vec<String>,
    accounts: Vec<String>,
}

#[derive(Default, psio::JsonText)]
struct Out {
    ansi: String,
    cmds: Vec<Cmd>,
    log: Vec<String>,
}

fn give(out: &Out) -> u64 {
    let json = psio::to_json(out).into_bytes();
    OUT.with(|buffer| {
        *buffer.borrow_mut() = json;
        let buffer = buffer.borrow();
        ((buffer.as_ptr() as u64) << 32) | buffer.len() as u64
    })
}

fn unhex(text: &str) -> Result<Vec<u8>, String> {
    if text.len() % 2 != 0 {
        return Err("not hex".to_string());
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).map_err(|_| "not hex".to_string()))
        .collect()
}

#[no_mangle]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    let mut buffer = Vec::<u8>::with_capacity(len.max(1));
    let ptr = buffer.as_mut_ptr();
    std::mem::forget(buffer);
    ptr
}

/// During the import `deliver`: one envelope the view sent.
#[no_mangle]
pub unsafe extern "C" fn sent(ptr: *const u8, len: usize) {
    let bytes = std::slice::from_raw_parts(ptr, len).to_vec();
    SENT.with(|s| s.borrow_mut().push(bytes));
}

#[no_mangle]
pub unsafe extern "C" fn input(ptr: *const u8, len: usize) -> u64 {
    let text = String::from_utf8_lossy(std::slice::from_raw_parts(ptr, len)).into_owned();
    let event: In = match psio::from_json(&text) {
        Ok(event) => event,
        Err(error) => {
            return give(&Out {
                log: vec![format!("not an input: {error}")],
                ..Out::default()
            })
        }
    };
    let io = &mut Page;
    STATE.with(|state| {
        let mut state = state.borrow_mut();
        if event.t == "start" {
            std::panic::set_hook(Box::new(|info| {
                let text = info.to_string();
                unsafe { log(text.as_ptr(), text.len()) };
            }));
            let mut shell = Shell::new(
                &event.user,
                &event.network,
                &event.chain,
                event.accounts.clone(),
                event.apps.clone(),
                (event.cols, event.rows),
            );
            shell.first(io, Some(event.app.as_str()).filter(|app| !app.is_empty()));
            *state = Some((shell, None));
        }
        let Some((shell, shown)) = state.as_mut() else {
            return give(&Out {
                log: vec!["not started".to_string()],
                ..Out::default()
            });
        };
        match event.t.as_str() {
            "start" => {}
            "key" => shell.key(
                io,
                Key {
                    code: event.code,
                    ctrl: event.ctrl,
                    alt: event.alt,
                },
            ),
            "mouse" => shell.mouse(io, &event.kind, event.x, event.y),
            "resize" => shell.resize(io, (event.cols, event.rows)),
            "loaded" => match unhex(&event.text) {
                Ok(schema) => shell.loaded(io, &event.app, event.member, &schema),
                Err(why) => shell.failed(io, &event.app, &format!("its plugin's schema is {why}")),
            },
            "failed" => shell.failed(io, &event.app, &event.text),
            "reply" => shell.reply(io, event.id, event.ok, &event.text),
            "event" => shell.event(io, &event.app, &event.name, &event.text),
            "state" => shell.state(&event.app, &event.kind, &event.text, &event.user),
            "present" => shell.present(io, &event.app, &event.name, &event.text),
            "pick" => {
                if !shell.ask_for_files(&event.app, event.id, event.ok) {
                    shell.refuse_files(event.id);
                }
            }
            "picked" => shell.question_done(event.id),
            "file" => {
                let result = if event.ok {
                    unhex(&event.text)
                } else {
                    Err(event.text)
                };
                shell.file(io, event.id, result);
            }
            other => shell
                .log
                .push(format!("an input of no known kind: {other}")),
        }
        let grid = shell.grid();
        let ansi = paint(&grid, shown.as_ref());
        *shown = Some(grid);
        give(&Out {
            ansi,
            cmds: shell.take_cmds(),
            log: std::mem::take(&mut shell.log),
        })
    })
}
