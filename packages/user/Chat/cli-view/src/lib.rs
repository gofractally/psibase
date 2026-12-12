//! Chat on a terminal: `chat`'s `/cli/cli.wasm`.
//!
//! A PLACEHOLDER, so that the package has both modules: it draws one line
//! and leaves on `q` or `Esc`. The terminal view (the conversations, one
//! conversation, sending text) replaces this file; everything it needs is
//! the client plugin's interface (`chat-client-api`).

use psibase_client_plugin::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, Result};
use ratatui::widgets::Paragraph;
use std::cell::RefCell;

/// What the screen says.
pub const LINE: &str = "Chat: the terminal view is not built yet";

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
                screen.draw(|frame| frame.render_widget(Paragraph::new(LINE), frame.area()));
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
