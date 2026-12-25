//! One thing that happened in the page, as the page says it, done to the
//! shell. Every member of [`In`] is always given (those that do not apply:
//! empty or zero); `t` says what happened:
//!   start      user, network, chain, accounts, apps (those with a terminal view), cols, rows,
//!              app (one to open first, or empty)
//!   key        code, ctrl, alt        mouse    kind, x, y        resize   cols, rows
//!   loaded     app, member, contract (the one the view was built for), text (the plugin's
//!              packed schema, hex)
//!   failed     app, text (why)
//!   reply      id, ok, text           event    app, name, text (its arguments, JSON)
//!   live       id, block, pending, followed, text (what the query selects, packed, hex): one
//!              answer of a live query
//!   live_end   id, ok (its plugin ended it), text (not ok: why): the live query is over
//!   tick       app, id: the page's timer for the view's wake `id` came
//!   state      app, kind (the status), text (the reason), user
//!   present    app, name (the route), text (the request)
//!   pick       app, id, ok (more than one may be chosen): the client's own question before the
//!              browser's chooser; `choose` or `chosen_none` comes out for `id`
//!   picked     id: the question was answered in the page (files dropped onto the terminal)
//!   file       id, ok, text (the bytes, hex; or why not): a view's `term.file`

use crate::shell::{Shell, ViewIo};
use psibase_client_plugin::live::Live;
use psibase_client_plugin::term::Key;

/// What the page says happened: `input`'s JSON.
#[derive(Default, psio::JsonText)]
pub struct In {
    pub t: String,
    pub app: String,
    pub id: u32,
    pub ok: bool,
    pub text: String,
    pub name: String,
    pub code: String,
    pub ctrl: bool,
    pub alt: bool,
    pub kind: String,
    pub x: u16,
    pub y: u16,
    pub cols: u16,
    pub rows: u16,
    pub member: u32,
    pub contract: u32,
    pub block: u32,
    pub pending: bool,
    pub followed: bool,
    pub user: String,
    pub network: String,
    pub chain: String,
    pub apps: Vec<String>,
    pub accounts: Vec<String>,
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

/// Does to the shell what `event` says happened. (`start` is not done here:
/// it makes the shell.)
pub fn apply(shell: &mut Shell, io: &mut dyn ViewIo, event: In) {
    match event.t.as_str() {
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
            Ok(schema) => shell.loaded(io, &event.app, event.member, &schema, event.contract),
            Err(why) => shell.failed(io, &event.app, &format!("its plugin's schema is {why}")),
        },
        "failed" => shell.failed(io, &event.app, &event.text),
        "reply" => shell.reply(io, event.id, event.ok, &event.text),
        "live" => match unhex(&event.text) {
            Ok(answer) => shell.live(
                io,
                event.id,
                Live {
                    block: event.block,
                    pending: event.pending,
                    followed: event.followed,
                    answer,
                },
            ),
            Err(why) => shell.log.push(format!("a live query's answer is {why}")),
        },
        "live_end" => shell.live_end(io, event.id, (!event.ok).then_some(event.text.as_str())),
        "tick" => shell.tick(io, &event.app, event.id),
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
}
