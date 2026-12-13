//! Chat on a terminal: `chat`'s `/cli/cli.wasm`.
//!
//! A PLACEHOLDER, so that the package has both modules: it says what is
//! true and leaves on `q` or `Esc`. It reads nothing and opens nothing:
//! the plugin is not asked, and the vault is not asked for any key.
//!
//! WHAT A TERMINAL VIEW WOULD STAND ON, when it is built: Chat's keys are
//! the account's (its key roots), so a terminal that was signed in through
//! the browser has what the plugin needs (`host::app_secret`,
//! `host::app_decap`, `host::app_sign` are answered by clpsi's vault from
//! the roots handed over at sign-in), and one signed in from a key file has
//! not (`vault-locked`, in the host's own sentence). Nothing is set up in
//! Chat on any device. The view (the conversations, one conversation,
//! sending text) replaces this file; everything it needs is the client
//! plugin's interface (`chat-client-api`: `open`, then the reading and
//! sending methods).

use psibase_client_plugin::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, Result};
use ratatui::widgets::Paragraph;
use std::cell::RefCell;

/// What the screen says.
pub const LINE: &str = "Chat: the terminal view is not built yet. Nothing is read or sent from here.\n\nUse Chat in the browser. Your keys in Chat are your account's own: there is nothing to set up, here or there.";

thread_local! {
    static SCREEN: RefCell<Option<Screen>> = const { RefCell::new(None) };
}

struct View;

impl ViewHandler for View {
    async fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        SCREEN.with(|screen| {
            let mut screen = screen.borrow_mut();
            match screen.as_mut() {
                Some(screen) => screen.resize(cols, rows),
                None => *screen = Some(Screen::new(cols, rows)),
            }
            if let Some(screen) = screen.as_mut() {
                screen.draw(|frame| frame.render_widget(Paragraph::new(LINE).wrap(ratatui::widgets::Wrap { trim: true }), frame.area()));
            }
        });
        term::client().hint("q: leave".to_string());
        Ok(())
    }

    async fn key(&self, key: Key) -> Result<()> {
        if key.code == "q" || key.code == "Esc" {
            term::client().quit();
        }
        Ok(())
    }

    async fn mouse(&self, _mouse: Mouse) -> Result<()> {
        Ok(())
    }

    async fn present(&self, _route: String, _request: String) -> Result<()> {
        Ok(())
    }
}

psibase_client_plugin::export! {
    interfaces: [],
    tables: [],
    dispatch: |m: pcp::Incoming| async move {
        if m.from == pcp::envelope::HOST {
            term::view::api_dispatch(&View, &m.method, &m.body).await
        } else {
            // The plugin's events: nothing is shown of them yet.
            Ok(Vec::new())
        }
    },
}
