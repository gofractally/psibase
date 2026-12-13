//! The shop on a terminal: the echo test plugin's `/cli/cli.wasm`.
//!
//! It exists for clpsi's tests: an app other than the wallet whose view is
//! in front when its plugin asks the wallet's for something only the user
//! can decide. `p` asks for a standing permission (2 a payment, 5 in 30
//! days, of token 1), `b` for the user's balances; what came back is shown.
//! `y` buys: one transaction of the wallet's payment (1.5 of token 1 to
//! the account `prod`, which the wallet's plugin adds if the user lets it) and this app's
//! own action (`mint` with no NFT named: what the `nft` service takes, for
//! the test that runs this view as that app); `Y` the same, asking also to
//! do it in future without asking.

use psibase_client_plugin::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, host, Remote, Result};
use ratatui::text::Line;
use ratatui::widgets::Paragraph;
use std::cell::RefCell;

#[derive(Default)]
struct Shop {
    screen: Option<Screen>,
    lines: Vec<String>,
}

thread_local! {
    static SHOP: RefCell<Shop> = RefCell::new(Shop::default());
}

const HINT: &str = "p ask for a standing permission   b read the balances   y buy   Y buy, and in future   q leave";

fn redraw() {
    SHOP.with(|s| {
        let mut s = s.borrow_mut();
        let Some(mut screen) = s.screen.take() else {
            return;
        };
        let mut lines = vec![Line::from("The shop"), Line::from("")];
        lines.extend(s.lines.iter().map(|line| Line::from(format!("  {line}"))));
        screen.draw(|frame| frame.render_widget(Paragraph::new(lines), frame.area()));
        s.screen = Some(screen);
    });
}

fn say(line: String) {
    SHOP.with(|s| s.borrow_mut().lines.push(line));
    redraw();
}

/// The app's own plugin: the only thing a view may call.
fn plugin() -> Remote {
    Remote::to(host::service())
}

fn failed(error: &pcp::Error) -> String {
    match error.kind() {
        "" => error.text().to_string(),
        kind => format!("[{kind}] {}", error.text()),
    }
}

struct View;

impl ViewHandler for View {
    async fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        let first = SHOP.with(|s| {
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
        if first {
            term::client().hint(HINT.to_string());
        }
        redraw();
        Ok(())
    }

    async fn present(&self, _route: String, _request: String) -> Result<()> {
        redraw();
        Ok(())
    }

    async fn key(&self, key: Key) -> Result<()> {
        match key.code.as_str() {
            // Esc does NOTHING here, on purpose: this is the view that does
            // not keep the contract (Esc at the top level leaves), for the
            // test that the client then leaves it itself.
            "q" => term::client().quit(),
            "p" => {
                say("asking the wallet for a permission…".to_string());
                let args = psio::to_pssz(&(1u32, "2".to_string(), "5".to_string(), 30u32));
                say(match plugin().call_raw("shop_ask", args).await {
                    Ok(bytes) => match psio::from_pssz::<bool>(&bytes) {
                        Ok(true) => "PERMISSION GIVEN".to_string(),
                        Ok(false) => "PERMISSION DECLINED".to_string(),
                        Err(error) => format!("permission: {error}"),
                    },
                    Err(error) => format!("PERMISSION: {}", failed(&error)),
                });
            }
            code @ ("y" | "Y") => {
                say("buying: the wallet is asked for the payment…".to_string());
                // (A terminal has no address to return to: the client goes back by itself.)
                let args = psio::to_pssz(&(
                    1u32,
                    "1.5".to_string(),
                    "prod".to_string(),
                    "tea".to_string(),
                    "mint".to_string(),
                    psio::to_pssz(&(Option::<u32>::None,)),
                    code == "Y",
                    String::new(),
                ));
                say(match plugin().call_raw("shop_buy", args).await {
                    Ok(bytes) => match psio::from_pssz::<String>(&bytes) {
                        Ok(said) if said == "declined" => "BUY DECLINED".to_string(),
                        Ok(said) => format!("BOUGHT: {said}"),
                        Err(error) => format!("buy: {error}"),
                    },
                    Err(error) => format!("BUY: {}", failed(&error)),
                });
            }
            "b" => {
                say("asking the wallet for the balances…".to_string());
                say(
                    match plugin().call_raw("shop_balances", psio::to_pssz(&())).await {
                        Ok(bytes) => match psio::from_pssz::<Vec<String>>(&bytes) {
                            Ok(lines) => format!("BALANCES: {}", lines.join(", ")),
                            Err(error) => format!("balances: {error}"),
                        },
                        Err(error) => format!("BALANCES: {}", failed(&error)),
                    },
                );
            }
            _ => {}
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
