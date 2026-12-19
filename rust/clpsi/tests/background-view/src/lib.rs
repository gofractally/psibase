//! An app that SENDS IN THE BACKGROUND, on a terminal: a `/cli/cli.wasm` for
//! the echo test plugin (packages/user/Supervisor/BACKGROUND-SEND.md is the
//! rule a host keeps).
//!
//! It exists for clpsi's live driver (rust/clpsi/tests/pty_test.py, P11),
//! which runs it as the app `nft`: an app whose service has an action anybody
//! may send (`mint`), so that what the chain applied can be read back from the
//! chain.
//!
//! NOBODY PRESSES A KEY IN IT. When it opens, by itself and in this order:
//!
//!   switch: on | off      whether the host says the person's switch is on
//!                         (`host::background`)
//!   send 1: …             its plugin sends ONE transaction of its own accord
//!                         (a wake, then `submit_under`), WHATEVER THE SWITCH
//!                         SAYS: an app is not trusted to hold back, the host
//!                         is. `APPLIED <transaction>`, or `REFUSED` and the
//!                         host's words exactly as the plugin was given them
//!   asked: …              only where the switch was off: the person is asked
//!                         (`host::background_ask`, with this app's reason).
//!                         `ALLOWED`, `NOT NOW`, or `REFUSED` and the host's
//!                         words
//!   send 2: …             and then its plugin sends once more, as before
//!   done
//!
//! So with the switch on it sends once, and with it off it shows two refusals
//! around the question's answer. `q` and Esc leave.

use psibase_client_plugin::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, host, Remote, Result};
use ratatui::text::Line;
use ratatui::widgets::Paragraph;
use std::cell::RefCell;

/// This app's own words for why it asks: its purposes, as an app writes
/// them. Longer than a row of the question, and with a sentence that says
/// the contrary of the host's own, so that where the host puts it is seen.
const REASON: &str = "Mint a test NFT when this view opens. These will never use your fuel.";
/// What each transaction is sent under: what the person is told of it.
const WORDS: &str = "mint one test NFT, as the view opened";

const HINT: &str = "a test app: it sends by itself when it opens   q leave";

#[derive(Default)]
struct Sender {
    screen: Option<Screen>,
    lines: Vec<String>,
}

thread_local! {
    static SENDER: RefCell<Sender> = RefCell::new(Sender::default());
}

fn redraw() {
    SENDER.with(|s| {
        let mut s = s.borrow_mut();
        let Some(mut screen) = s.screen.take() else {
            return;
        };
        let mut lines = vec![Line::from("The background sender"), Line::from("")];
        lines.extend(s.lines.iter().map(|line| Line::from(format!("  {line}"))));
        screen.draw(|frame| frame.render_widget(Paragraph::new(lines), frame.area()));
        s.screen = Some(screen);
    });
}

fn say(line: String) {
    SENDER.with(|s| s.borrow_mut().lines.push(line));
    redraw();
}

/// The app's own plugin: the only thing a view may call.
fn plugin() -> Remote {
    Remote::to(host::service())
}

/// One send of the plugin's own accord, and what became of it, in a line.
async fn send(which: u32) {
    // (`mint` with no NFT named: the service picks the next id.)
    let args = psio::to_pssz(&(
        "mint".to_string(),
        psio::to_pssz(&(Option::<u32>::None,)),
        WORDS.to_string(),
    ));
    let became = async {
        let number: u32 = psio::from_pssz(&plugin().call_raw("bg_arm", args).await?)?;
        let sent = plugin()
            .call_raw("bg_sent", psio::to_pssz(&(number,)))
            .await?;
        Ok::<(bool, String), pcp::Error>(psio::from_pssz(&sent)?)
    }
    .await;
    say(match became {
        Ok((true, transaction)) => format!("send {which}: APPLIED {transaction}"),
        Ok((false, words)) => format!("send {which}: REFUSED {words}"),
        Err(error) => format!("send {which}: FAILED {error}"),
    });
}

/// What the view does when it opens: see the head of this file.
async fn opened() {
    let on = async {
        let bytes = plugin().call_raw("bg_on", psio::to_pssz(&())).await?;
        Ok::<bool, pcp::Error>(psio::from_pssz(&bytes)?)
    }
    .await;
    let on = match on {
        Ok(on) => {
            say(format!("switch: {}", if on { "on" } else { "off" }));
            on
        }
        Err(error) => {
            say(format!("switch: FAILED {error}"));
            false
        }
    };
    send(1).await;
    if !on {
        let asked = async {
            let args = psio::to_pssz(&(REASON.to_string(),));
            let bytes = plugin().call_raw("bg_ask", args).await?;
            Ok::<(bool, String), pcp::Error>(psio::from_pssz(&bytes)?)
        }
        .await;
        say(match asked {
            Ok((true, _)) => "asked: ALLOWED".to_string(),
            Ok((false, words)) if words.is_empty() => "asked: NOT NOW".to_string(),
            Ok((false, words)) => format!("asked: REFUSED {words}"),
            Err(error) => format!("asked: FAILED {error}"),
        });
        send(2).await;
    }
    say("done".to_string());
}

struct View;

impl ViewHandler for View {
    async fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        let first = SENDER.with(|s| {
            let mut s = s.borrow_mut();
            match &mut s.screen {
                Some(screen) => {
                    screen.resize(cols, rows);
                    false
                }
                None => {
                    s.screen = Some(Screen::new(cols, rows));
                    true
                }
            }
        });
        redraw();
        if first {
            term::client().hint(HINT.to_string());
            // A task of the view's own: the host is not kept waiting for
            // `resize` while the person takes their time over the question.
            pcp::spawn(async {
                opened().await;
                Ok(())
            });
        }
        Ok(())
    }

    async fn present(&self, _route: String, _request: String) -> Result<()> {
        redraw();
        Ok(())
    }

    async fn key(&self, key: Key) -> Result<()> {
        if matches!(key.code.as_str(), "q" | "Esc") {
            term::client().quit();
        }
        Ok(())
    }

    async fn mouse(&self, _mouse: Mouse) -> Result<()> {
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
            // The plugin's events: nothing here is drawn from them.
            Ok(Vec::new())
        }
    },
}
