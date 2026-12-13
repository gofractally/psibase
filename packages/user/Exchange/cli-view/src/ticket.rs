//! A ticket on the terminal: the fields the plugin's `form` names, what
//! was typed in them, the plugin's estimate under them, and a button. It
//! holds what was typed and nothing else: what a ticket asks, in which
//! words and with which defaults, what the figures mean and whether they
//! can be sent are the plugin's (`form`, `estimate`, `place`).

use crate::{dim, head, Drawing, GREEN, RED};
use exchange_client_api as api;
use ratatui::style::{Modifier, Style};
use ratatui::text::Line;

pub(crate) struct Field {
    pub def: api::Field,
    pub value: String,
    /// The user typed in it: it no longer follows the form's default.
    pub touched: bool,
}

#[derive(Default)]
pub(crate) struct Ticket {
    pub form: api::Form,
    pub fields: Vec<Field>,
    pub focus: usize,
    /// The price is still the one a row or a level gave (in ticks).
    priced: bool,
    pub estimate: Option<api::Estimate>,
    /// Which estimate is awaited: an answer to an earlier one is dropped.
    pub asked: u64,
    pub sending: bool,
}

/// What a key did to a ticket.
#[derive(Debug, PartialEq)]
pub(crate) enum Did {
    Nothing,
    /// What is typed changed: the estimate is asked for again.
    Changed,
    /// The side or the kind changed: the plugin lays the ticket out again.
    Layout(api::Draft),
    /// A part of what is available was asked for (percent).
    Part(u32),
    Close,
    Send,
}

impl Ticket {
    pub fn new(form: api::Form) -> Ticket {
        let mut ticket = Ticket {
            priced: form.draft.ticks > 0,
            ..Ticket::default()
        };
        ticket.lay_out(form);
        // The first thing still to be typed.
        ticket.focus = ticket
            .fields
            .iter()
            .position(|f| f.value.is_empty())
            .unwrap_or(0);
        ticket
    }

    pub fn market(&self) -> u64 {
        self.form.draft.market
    }

    /// The plugin's layout, taken: what the user typed under a field's
    /// name stays; a field they did not touch takes the new default.
    pub fn lay_out(&mut self, form: api::Form) {
        let before = std::mem::take(&mut self.fields);
        self.fields = form
            .fields
            .iter()
            .map(
                |def| match before.iter().find(|f| f.def.name == def.name && f.touched) {
                    Some(was) => Field {
                        def: def.clone(),
                        value: was.value.clone(),
                        touched: true,
                    },
                    None => Field {
                        def: def.clone(),
                        value: def.value.clone(),
                        touched: false,
                    },
                },
            )
            .collect();
        self.form = form;
        self.focus = self.focus.min(self.fields.len().saturating_sub(1));
    }

    pub fn set(&mut self, name: &str, value: &str) {
        if let Some(field) = self.fields.iter_mut().find(|f| f.def.name == name) {
            field.value = value.to_string();
            field.touched = true;
        }
    }

    fn value(&self, name: &str) -> Option<String> {
        self.fields
            .iter()
            .find(|f| f.def.name == name)
            .map(|f| f.value.clone())
    }

    /// The ticket as the plugin takes it: the form's draft with what is
    /// in the fields, as typed.
    pub fn draft(&self) -> api::Draft {
        let mut draft = self.form.draft.clone();
        if !self.priced {
            draft.ticks = 0;
        }
        for (name, to) in [
            ("price", &mut draft.price),
            ("amount", &mut draft.amount),
            ("second", &mut draft.second),
            ("lot", &mut draft.lot),
        ] {
            if let Some(value) = self.value(name) {
                *to = value;
            }
        }
        // A token is named as typed: the plugin reads the number.
        if let Some(value) = self.value("token") {
            (draft.token, draft.token_text) = (0, value);
        }
        if let Some(value) = self.value("other") {
            (draft.other, draft.other_text) = (0, value);
        }
        draft
    }

    pub fn key(&mut self, code: &str) -> Did {
        if self.sending {
            return Did::Nothing;
        }
        let blocked = !self.form.problem.is_empty();
        match code {
            "Esc" => return Did::Close,
            "Enter" if !blocked => return Did::Send,
            "Tab" | "Down" => self.focus = (self.focus + 1) % self.fields.len().max(1),
            "Up" => {
                self.focus = (self.focus + self.fields.len().max(1) - 1) % self.fields.len().max(1)
            }
            "Left" | "Right" | "side:1" | "side:0" if self.form.sides.len() == 2 => {
                let side = match code {
                    "side:1" => true,
                    "side:0" => false,
                    _ => !self.form.draft.side,
                };
                return Did::Layout(api::Draft {
                    side,
                    ..self.draft()
                });
            }
            "t" if !self.form.kinds.is_empty() => {
                let at = self
                    .form
                    .kinds
                    .iter()
                    .position(|c| c.kind == self.form.kind)
                    .unwrap_or(0);
                let kind = self.form.kinds[(at + 1) % self.form.kinds.len()]
                    .kind
                    .clone();
                return Did::Layout(api::Draft {
                    kind,
                    ..self.draft()
                });
            }
            kind if kind.starts_with("type:")
                && self.form.kinds.iter().any(|c| c.kind == kind[5..]) =>
            {
                return Did::Layout(api::Draft {
                    kind: kind[5..].to_string(),
                    ..self.draft()
                });
            }
            part if part.starts_with("pct:") && !blocked => {
                if let Some(percent) = part[4..]
                    .parse::<u32>()
                    .ok()
                    .filter(|p| self.form.parts.contains(p))
                {
                    return Did::Part(percent);
                }
            }
            field if field.starts_with("field:") => {
                self.focus = field[6..]
                    .parse::<usize>()
                    .unwrap_or(0)
                    .min(self.fields.len().saturating_sub(1));
            }
            "Backspace" => {
                if let Some(field) = self.fields.get_mut(self.focus) {
                    // A default is taken away whole; what was typed, a letter at a time.
                    if field.touched {
                        field.value.pop();
                    } else {
                        field.value.clear();
                    }
                    field.touched = true;
                    if field.def.name == "price" {
                        self.priced = false;
                    }
                    return Did::Changed;
                }
            }
            typed
                if typed.len() == 1
                    && (typed.as_bytes()[0].is_ascii_digit()
                        || matches!(typed, "." | "," | "%")) =>
            {
                if let Some(field) = self.fields.get_mut(self.focus) {
                    // The first figure typed takes the place of a default.
                    if !field.touched {
                        field.value.clear();
                        field.touched = true;
                    }
                    if field.value.len() < 40 {
                        field.value.push_str(typed);
                        if field.def.name == "price" {
                            self.priced = false;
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
        if self.form.sides.len() == 2 {
            hint.push_str("   ← → side");
        }
        if !self.form.kinds.is_empty() {
            hint.push_str("   t order type");
        }
        hint.push_str("   Enter send   Esc close");
        hint
    }

    pub fn draw(&self, out: &mut Drawing) {
        let on = Style::new().add_modifier(Modifier::BOLD | Modifier::REVERSED);
        out.line(Line::styled(format!("  {}", self.form.title), head()));
        out.line(Line::from(""));
        if !self.form.problem.is_empty() {
            // Why this ticket cannot be filled in, in the plugin's words.
            out.line(Line::styled(
                format!("    {}", self.form.problem),
                Style::new().fg(RED),
            ));
            // The one thing to do about it, where it is done elsewhere.
            if !self.form.link.is_empty() {
                out.line(Line::from(format!(
                    "    {}: {}",
                    self.form.link_text, self.form.link
                )));
            }
            out.line(Line::from(""));
            out.pieces(vec![
                ("  ".to_string(), Style::new(), ""),
                (
                    " Esc  Close ".to_string(),
                    Style::new().add_modifier(Modifier::REVERSED),
                    "Esc",
                ),
            ]);
            return;
        }
        // Something to know that holds nothing back, with where to read
        // of it and, where there is one, the button that ends it.
        if !self.form.notice.is_empty() {
            out.line(Line::styled(format!("    {}", self.form.notice), dim()));
            if !self.form.link.is_empty() {
                out.line(Line::from(format!(
                    "    {}: {}",
                    self.form.link_text, self.form.link
                )));
            }
            if !self.form.ask.is_empty() {
                out.pieces(vec![
                    ("    ".to_string(), Style::new(), ""),
                    (
                        format!(" {} ", self.form.ask),
                        Style::new().add_modifier(Modifier::REVERSED),
                        "grant",
                    ),
                ]);
            }
            out.line(Line::from(""));
        }
        if let [yes, no] = self.form.sides.as_slice() {
            let side = self.form.draft.side;
            out.pieces(vec![
                ("  ".to_string(), Style::new(), ""),
                (
                    format!(" {yes} "),
                    if side { on } else { Style::new() },
                    "side:1",
                ),
                ("  ".to_string(), Style::new(), ""),
                (
                    format!(" {no} "),
                    if side { Style::new() } else { on },
                    "side:0",
                ),
            ]);
        }
        if !self.form.kinds.is_empty() {
            let keys: Vec<String> = self
                .form
                .kinds
                .iter()
                .map(|c| format!("type:{}", c.kind))
                .collect();
            let mut pieces = vec![("  ".to_string(), Style::new(), "")];
            for (choice, key) in self.form.kinds.iter().zip(&keys) {
                pieces.push((
                    format!(" {} ", choice.label),
                    if choice.kind == self.form.kind {
                        on
                    } else {
                        Style::new()
                    },
                    key.as_str(),
                ));
                pieces.push(("  ".to_string(), Style::new(), ""));
            }
            out.pieces(pieces);
        }
        out.line(Line::from(""));
        for (i, field) in self.fields.iter().enumerate() {
            let focused = i == self.focus;
            // An empty field says what it stands for, where it stands for something.
            let shown = if field.value.is_empty() && !focused && !field.def.placeholder.is_empty() {
                format!("({})", field.def.placeholder)
            } else {
                field.value.clone()
            };
            let typed = if focused { format!("{shown}_") } else { shown };
            out.row(
                Line::styled(
                    format!(
                        "  {} {:<34} [ {typed:<22} ] {}",
                        if focused { "▸" } else { " " },
                        field.def.label,
                        field.def.unit
                    ),
                    if focused {
                        Style::new().add_modifier(Modifier::BOLD)
                    } else {
                        Style::new()
                    },
                ),
                format!("field:{i}"),
            );
        }
        if !self.form.parts.is_empty() {
            let keys: Vec<String> = self.form.parts.iter().map(|p| format!("pct:{p}")).collect();
            let mut pieces = vec![("    ".to_string(), Style::new(), "")];
            for (part, key) in self.form.parts.iter().zip(&keys) {
                pieces.push((format!(" {part}% "), dim(), key.as_str()));
                pieces.push((" ".to_string(), Style::new(), ""));
            }
            pieces.push((" of what is available".to_string(), dim(), ""));
            out.pieces(pieces);
        }
        out.line(Line::from(""));
        let mut action = String::new();
        match &self.estimate {
            None => out.line(Line::styled("    …", dim())),
            Some(estimate) => {
                action = estimate.action.clone();
                if !estimate.available.is_empty() {
                    out.line(Line::from(format!(
                        "    {:<34} {}",
                        crate::AVAILABLE,
                        estimate.available
                    )));
                }
                for line in &estimate.lines {
                    out.line(Line::from(format!("    {:<34} {}", line.label, line.text)));
                }
                if !estimate.problem.is_empty() {
                    out.line(Line::styled(
                        format!("    {}", estimate.problem),
                        Style::new().fg(RED),
                    ));
                } else {
                    out.line(Line::styled("    An estimate from what is held now: nothing is done until the chain applies it.", dim()));
                }
            }
        }
        out.line(Line::from(""));
        let ready = self.estimate.as_ref().is_some_and(|e| e.problem.is_empty()) && !self.sending;
        let button = if self.sending {
            " Sending… ".to_string()
        } else {
            format!(
                " Enter  {} ",
                if action.is_empty() { "Send" } else { &action }
            )
        };
        out.pieces(vec![
            ("  ".to_string(), Style::new(), ""),
            (
                button,
                if ready {
                    Style::new()
                        .fg(GREEN)
                        .add_modifier(Modifier::BOLD | Modifier::REVERSED)
                } else {
                    dim()
                },
                "Enter",
            ),
            ("   ".to_string(), Style::new(), ""),
            (
                " Esc  Close ".to_string(),
                Style::new().add_modifier(Modifier::REVERSED),
                "Esc",
            ),
        ]);
        if !self.form.note.is_empty() {
            out.line(Line::from(""));
            out.line(Line::styled(format!("    {}", self.form.note), dim()));
        }
    }
}
