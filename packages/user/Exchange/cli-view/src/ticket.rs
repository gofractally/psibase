//! A ticket on the terminal: the fields a person fills in, the plugin's
//! estimate under them, and a button. It holds what was typed and nothing
//! else: what the figures mean, and whether they can be sent, is the
//! plugin's (`estimate`, `place`).

use crate::{dim, head, Drawing, GREEN, RED};
use exchange_client_api as api;
use ratatui::style::{Modifier, Style};
use ratatui::text::Line;

pub(crate) struct Field {
    pub name: &'static str,
    pub label: String,
    pub value: String,
    pub unit: String,
}

#[derive(Default)]
pub(crate) struct Ticket {
    pub kind: String,
    pub side: bool,
    pub market: u64,
    pair: String,
    base: String,
    quote: String,
    pub fields: Vec<Field>,
    pub focus: usize,
    /// A price a row gave, in ticks; 0 once the price is typed.
    pub ticks: u64,
    /// The units or shares of the row the ticket is about.
    pub owned: u64,
    pub estimate: Option<api::Estimate>,
    /// Which estimate is awaited: an answer to an earlier one is dropped.
    pub asked: u64,
    pub sending: bool,
}

/// What a key did to a ticket.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Did {
    Nothing,
    /// What is typed changed: the estimate is asked for again.
    Changed,
    Close,
    Send,
}

const SPOT: [(&str, &str); 3] = [("market", "Market"), ("limit", "Limit"), ("stop", "Stop")];

impl Ticket {
    pub fn new(kind: &str, side: bool, market: Option<&api::Market>) -> Ticket {
        let mut ticket = Ticket {
            kind: kind.to_string(),
            side,
            market: market.map_or(0, |m| m.id),
            pair: market.map_or(String::new(), |m| m.pair.clone()),
            base: market.map_or(String::new(), |m| m.base.symbol.clone()),
            quote: market.map_or(String::new(), |m| m.quote.symbol.clone()),
            ..Ticket::default()
        };
        ticket.lay_out();
        ticket
    }

    fn spot(&self) -> bool {
        SPOT.iter().any(|(kind, _)| *kind == self.kind)
    }

    /// The two sides a ticket has, as its buttons say them (the first is
    /// `side` true); none where it has no sides.
    fn sides(&self) -> Option<(String, String)> {
        match self.kind.as_str() {
            "market" | "limit" | "stop" => Some(("Buy".to_string(), "Sell".to_string())),
            "borrow" => Some((format!("Long {}", self.base), format!("Short {}", self.base))),
            "lend" => Some((format!("{} vault", self.base), format!("{} vault", self.quote))),
            _ => None,
        }
    }

    /// Whether a part of what is available can be asked for (`50%`).
    fn parts(&self) -> bool {
        matches!(self.kind.as_str(), "market" | "limit" | "stop" | "borrow" | "lend" | "add_liquidity" | "withdraw")
    }

    fn title(&self) -> String {
        let what = match self.kind.as_str() {
            "market" | "limit" | "stop" => "Place an order",
            "borrow" => "Open a margin loan",
            "repay" => "Repay a margin loan",
            "lend" => "Lend to a vault",
            "unlend" => "Take back from a lending vault",
            "add_liquidity" => "Add liquidity to the relay",
            "remove_liquidity" => "Remove liquidity from the relay",
            "create_market" => "Create a new market",
            "deposit" => "Deposit: from your wallet to your trading balance",
            "withdraw" => "Withdraw: from your trading balance to your wallet",
            _ => "",
        };
        if self.pair.is_empty() || matches!(self.kind.as_str(), "create_market" | "deposit" | "withdraw") {
            what.to_string()
        } else {
            format!("{what}   {}", self.pair)
        }
    }

    /// The fields of the ticket's kind and side; what was typed under a
    /// field's name stays.
    fn lay_out(&mut self) {
        let (base, quote) = (self.base.clone(), self.quote.clone());
        let side = |yes: &String, no: &String| if self.side { yes.clone() } else { no.clone() };
        let field = |name: &'static str, label: &str, unit: String, value: &str| Field { name, label: label.to_string(), value: value.to_string(), unit };
        let fields = match self.kind.as_str() {
            "market" => vec![
                field("amount", if self.side { "Amount to spend" } else { "Amount to sell" }, side(&quote, &base), ""),
                field("second", "Slippage limit", "%".to_string(), "1.00"),
            ],
            "limit" => vec![field("price", "Limit price", quote.clone(), ""), field("amount", "Size", base.clone(), "")],
            "stop" => vec![
                field("price", "Trigger price", quote.clone(), ""),
                field("amount", if self.side { "Amount to spend" } else { "Amount to sell" }, side(&quote, &base), ""),
            ],
            "borrow" => vec![field("price", "Liquidation price", quote.clone(), ""), field("amount", "Collateral", side(&base, &quote), "")],
            "repay" => vec![field("amount", "Amount to repay (empty: all)", side(&quote, &base), "")],
            "lend" => vec![field("amount", "Amount to lend", side(&base, &quote), "")],
            "unlend" => vec![field("amount", "Amount to take back (empty: all)", side(&base, &quote), "")],
            "add_liquidity" => vec![field("amount", "Base amount", base.clone(), "")],
            "remove_liquidity" => vec![field("amount", "Portion to remove", "%".to_string(), "100")],
            "create_market" => vec![
                field("token", "Base token number", String::new(), ""),
                field("other", "Quote token number", String::new(), ""),
                field("amount", "Base reserve", String::new(), ""),
                field("second", "Quote reserve", String::new(), ""),
                field("lot", "Smallest order (base)", String::new(), "0.0001"),
                field("price", "Price step (quote)", String::new(), ""),
            ],
            "deposit" | "withdraw" => vec![field("token", "Token number", String::new(), ""), field("amount", "Amount", String::new(), "")],
            _ => Vec::new(),
        };
        let before = std::mem::replace(&mut self.fields, fields);
        for field in &mut self.fields {
            if let Some(was) = before.iter().find(|f| f.name == field.name) {
                field.value = was.value.clone();
            }
        }
        self.focus = self.focus.min(self.fields.len().saturating_sub(1));
    }

    pub fn set(&mut self, name: &str, value: &str) {
        if let Some(field) = self.fields.iter_mut().find(|f| f.name == name) {
            field.value = value.to_string();
        }
    }

    fn value(&self, name: &str) -> String {
        self.fields.iter().find(|f| f.name == name).map_or(String::new(), |f| f.value.clone())
    }

    /// The ticket as the plugin takes it.
    pub fn draft(&self) -> api::Draft {
        api::Draft {
            kind: self.kind.clone(),
            market: self.market,
            side: self.side,
            price: self.value("price"),
            ticks: self.ticks,
            amount: self.value("amount"),
            second: self.value("second"),
            owned: self.owned,
            token: self.value("token").parse().unwrap_or(0),
            other: self.value("other").parse().unwrap_or(0),
            lot: self.value("lot"),
        }
    }

    pub fn key(&mut self, code: &str) -> Did {
        if self.sending {
            return Did::Nothing;
        }
        match code {
            "Esc" => return Did::Close,
            "Enter" => return Did::Send,
            "Tab" | "Down" => self.focus = (self.focus + 1) % self.fields.len().max(1),
            "Up" => self.focus = (self.focus + self.fields.len().max(1) - 1) % self.fields.len().max(1),
            "Left" | "Right" | "side:1" | "side:0" if self.sides().is_some() => {
                self.side = match code {
                    "side:1" => true,
                    "side:0" => false,
                    _ => !self.side,
                };
                self.lay_out();
                return Did::Changed;
            }
            "t" if self.spot() => {
                let at = SPOT.iter().position(|(kind, _)| *kind == self.kind).unwrap_or(0);
                self.kind = SPOT[(at + 1) % SPOT.len()].0.to_string();
                self.lay_out();
                return Did::Changed;
            }
            kind if kind.starts_with("type:") && self.spot() && SPOT.iter().any(|(k, _)| *k == &kind[5..]) => {
                self.kind = kind[5..].to_string();
                self.lay_out();
                return Did::Changed;
            }
            part if part.starts_with("pct:") && self.parts() => {
                self.set("amount", &format!("{}%", &part[4..]));
                return Did::Changed;
            }
            field if field.starts_with("field:") => {
                self.focus = field[6..].parse::<usize>().unwrap_or(0).min(self.fields.len().saturating_sub(1));
            }
            "Backspace" => {
                if let Some(field) = self.fields.get_mut(self.focus) {
                    field.value.pop();
                    if field.name == "price" {
                        self.ticks = 0;
                    }
                    return Did::Changed;
                }
            }
            typed if typed.len() == 1 && (typed.as_bytes()[0].is_ascii_digit() || matches!(typed, "." | "," | "%")) => {
                if let Some(field) = self.fields.get_mut(self.focus) {
                    if field.value.len() < 40 {
                        field.value.push_str(typed);
                        if field.name == "price" {
                            self.ticks = 0;
                        }
                        return Did::Changed;
                    }
                }
            }
            _ => {}
        }
        Did::Nothing
    }

    pub fn hint(&self) -> String {
        let mut hint = "type a figure   Tab next field".to_string();
        if self.sides().is_some() {
            hint.push_str("   ← → side");
        }
        if self.spot() {
            hint.push_str("   t order type");
        }
        hint.push_str("   Enter send   Esc close");
        hint
    }

    pub fn draw(&self, out: &mut Drawing) {
        let on = Style::new().add_modifier(Modifier::BOLD | Modifier::REVERSED);
        out.line(Line::styled(format!("  {}", self.title()), head()));
        out.line(Line::from(""));
        if let Some((yes, no)) = self.sides() {
            out.pieces(vec![
                ("  ".to_string(), Style::new(), ""),
                (format!(" {yes} "), if self.side { on } else { Style::new() }, "side:1"),
                ("  ".to_string(), Style::new(), ""),
                (format!(" {no} "), if self.side { Style::new() } else { on }, "side:0"),
            ]);
        }
        if self.spot() {
            const KEYS: [&str; 3] = ["type:market", "type:limit", "type:stop"];
            let mut pieces = vec![("  ".to_string(), Style::new(), "")];
            for (i, (kind, name)) in SPOT.iter().enumerate() {
                pieces.push((format!(" {name} "), if *kind == self.kind { on } else { Style::new() }, KEYS[i]));
                pieces.push(("  ".to_string(), Style::new(), ""));
            }
            out.pieces(pieces);
        }
        out.line(Line::from(""));
        for (i, field) in self.fields.iter().enumerate() {
            let focused = i == self.focus;
            let typed = if focused { format!("{}_", field.value) } else { field.value.clone() };
            out.row(
                Line::styled(
                    format!("  {} {:<34} [ {typed:<22} ] {}", if focused { "▸" } else { " " }, field.label, field.unit),
                    if focused { Style::new().add_modifier(Modifier::BOLD) } else { Style::new() },
                ),
                format!("field:{i}"),
            );
        }
        if self.parts() {
            out.pieces(vec![
                ("    ".to_string(), Style::new(), ""),
                (" 25% ".to_string(), dim(), "pct:25"),
                (" ".to_string(), Style::new(), ""),
                (" 50% ".to_string(), dim(), "pct:50"),
                (" ".to_string(), Style::new(), ""),
                (" 75% ".to_string(), dim(), "pct:75"),
                (" ".to_string(), Style::new(), ""),
                (" 100% ".to_string(), dim(), "pct:100"),
                ("  of what is available".to_string(), dim(), ""),
            ]);
        }
        out.line(Line::from(""));
        let mut action = String::new();
        match &self.estimate {
            None => out.line(Line::styled("    …", dim())),
            Some(estimate) => {
                action = estimate.action.clone();
                if !estimate.available.is_empty() {
                    out.line(Line::from(format!("    {:<34} {}", "Available in your trading balance", estimate.available)));
                }
                for line in &estimate.lines {
                    out.line(Line::from(format!("    {:<34} {}", line.label, line.text)));
                }
                if !estimate.problem.is_empty() {
                    out.line(Line::styled(format!("    {}", estimate.problem), Style::new().fg(RED)));
                } else {
                    out.line(Line::styled("    An estimate from what is held now: nothing is done until the chain applies it.", dim()));
                }
            }
        }
        out.line(Line::from(""));
        let ready = self.estimate.as_ref().is_some_and(|e| e.problem.is_empty()) && !self.sending;
        let button = if self.sending { " Sending… ".to_string() } else { format!(" Enter  {} ", if action.is_empty() { "Send" } else { &action }) };
        out.pieces(vec![
            ("  ".to_string(), Style::new(), ""),
            (button, if ready { Style::new().fg(GREEN).add_modifier(Modifier::BOLD | Modifier::REVERSED) } else { dim() }, "Enter"),
            ("   ".to_string(), Style::new(), ""),
            (" Esc  Close ".to_string(), Style::new().add_modifier(Modifier::REVERSED), "Esc"),
        ]);
    }
}
