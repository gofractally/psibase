//! The ETH bridge on a terminal: `ethbridge`'s `/cli.view.wasm`.
//!
//! Six screens, by number or by pointing at their names: the Bridge, a
//! Deposit, Withdraw, the user's Activity, the Explorer, and the Relay's
//! tools (among them: publishing a proof from a file). It holds no logic: it draws what its app's plugin answers and
//! tells it what the user asked. What needs a transaction on Ethereum is
//! SHOWN (to, value, data, a ready command line) for the user's own
//! Ethereum wallet: nothing here sends it.

use ethbridge_client_api::{
    self as api, events::ApiHandler as EventsHandler, Batch, Deposit, EthCall, Held, Summary,
    Withdrawal,
};
use psibase_client_plugin::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, host, Connection, Page, Remote, Result};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use std::cell::RefCell;

pub const TABS: [&str; 6] = [
    "Bridge", "Deposit", "Withdraw", "Activity", "Explorer", "Relay",
];
const BRIDGE: usize = 0;
const DEPOSIT: usize = 1;
const WITHDRAW: usize = 2;
const ACTIVITY: usize = 3;
const EXPLORER: usize = 4;
const RELAY: usize = 5;

/// What a list shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Deposits,
    Withdrawals,
    Batches,
}

impl Kind {
    fn title(self) -> &'static str {
        match self {
            Kind::Deposits => "Deposits",
            Kind::Withdrawals => "Withdrawals",
            Kind::Batches => "Batches",
        }
    }
}

#[derive(Debug, Clone)]
pub enum Row {
    D(Deposit),
    W(Withdrawal),
    B(Batch),
}

/// What is being typed, and for what.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prompt {
    DepositAmount,
    ClaimRecipient,
    /// A withdrawal: first where to, then how much.
    WithdrawAddress,
    WithdrawAmount,
    /// A proof to publish: the path of a file that holds one step.
    ProofFile,
}

impl Prompt {
    /// The most characters of what is typed for it.
    fn room(self) -> usize {
        match self {
            Prompt::ProofFile => 400,
            _ => 80,
        }
    }
}

#[derive(Default)]
pub struct Ui {
    screen: Option<Screen>,
    pub tab: usize,
    pub summary: Option<Summary>,
    /// Which of the user's lists the Activity shows.
    pub activity: usize,
    /// The page shown, newest first, and the block it was read at.
    pub rows: Vec<Row>,
    pub block: u32,
    pub selected: usize,
    /// The cursor to go on to older rows from, if there are any.
    pub older: Option<String>,
    /// The cursors the pages before this one were read before (None: the newest).
    pub newer: Vec<Option<String>>,
    /// The cursor this page was read before.
    pub before: Option<String>,
    pub detail: Option<Batch>,
    pub call: Option<EthCall>,
    pub input: Option<(Prompt, String)>,
    /// What the bridge holds for the user, as last read.
    pub held: Option<Held>,
    /// A withdrawal being typed: where to.
    pub to: String,
    pub message: String,
    pub failed: bool,
}

thread_local! {
    static UI: RefCell<Ui> = RefCell::new(Ui::default());
}

fn with<R>(f: impl FnOnce(&mut Ui) -> R) -> R {
    UI.with(|u| f(&mut u.borrow_mut()))
}

/// A call of the app's own plugin: the only thing a view may call. No
/// limit of this view's on it: a command may wait for the user.
fn plugin() -> api::api::Proxy<Remote> {
    api::api::Proxy(Remote::to(host::service()).timeout(0))
}

impl Ui {
    /// The list the tab in front shows, if it shows one.
    pub fn kind(&self) -> Option<Kind> {
        match self.tab {
            ACTIVITY => Some([Kind::Withdrawals, Kind::Deposits][self.activity % 2]),
            // Batches only: there is no list of everybody's deposits or
            // withdrawals (an account's rows are answered to that account).
            EXPLORER => Some(Kind::Batches),
            _ => None,
        }
    }

    fn page_rows(&self) -> u32 {
        let rows = self.screen.as_ref().map_or(24, |s| s.size().1);
        (rows.saturating_sub(9) as u32).clamp(3, 50)
    }

    fn reset_list(&mut self) {
        self.rows.clear();
        self.selected = 0;
        self.older = None;
        self.newer.clear();
        self.before = None;
        self.detail = None;
    }

    pub fn hint(&self) -> String {
        if self.input.is_some() {
            return "Enter done   Esc cancel".to_string();
        }
        if self.call.is_some() {
            return "Esc close   (send it with your own Ethereum wallet)".to_string();
        }
        if self.detail.is_some() {
            return "g gather a published signature   x the call that executes it   Esc back"
                .to_string();
        }
        let tabs = "1-6 screens   r read again   Esc leave";
        match self.tab {
            DEPOSIT => format!("d deposit   {tabs}"),
            WITHDRAW => format!("w withdraw   {tabs}"),
            ACTIVITY => format!(
                "Tab deposits/withdrawals   ↑↓ a row   c cancel   n older   p newer   {tabs}"
            ),
            EXPLORER => format!("↑↓ a row   Enter a batch   n older   p newer   {tabs}"),
            RELAY => {
                format!("m make a batch   c collect allocated ETH   p publish a proof   {tabs}")
            }
            _ => tabs.to_string(),
        }
    }
}

fn say(result: Result<String>) {
    with(|u| match result {
        Ok(text) => {
            u.message = text;
            u.failed = false;
        }
        Err(error) => {
            u.message = match error.kind() {
                pcp::kind::OUT_OF_FUEL => format!("Out of fuel: {}", error.text()),
                pcp::kind::DECLINED => "Not done: you did not approve it.".to_string(),
                pcp::kind::NOT_SIGNED_IN => format!("{} (F1, then Sign in)", error.text()),
                _ => error.text().to_string(),
            };
            u.failed = true;
        }
    });
}

// ---------------------------------------------------------------- drawing

fn short(text: &str, keep: usize) -> String {
    let count = text.chars().count();
    if count <= keep * 2 + 1 {
        return text.to_string();
    }
    let head: String = text.chars().take(keep).collect();
    let tail: String = text.chars().skip(count - keep).collect();
    format!("{head}…{tail}")
}

fn signer_marks(batch: &Batch) -> String {
    (0..3)
        .map(|i| {
            match (
                batch.gathered.get(i).copied().unwrap_or(false),
                batch.published.get(i).copied().unwrap_or(false),
            ) {
                (true, _) => '●',
                (false, true) => '◐',
                _ => '○',
            }
        })
        .collect()
}

/// One row of a list, as a line.
pub fn row_text(row: &Row) -> String {
    match row {
        Row::D(d) => format!(
            "#{:<6} {:>20}  credited {:>20}  proof published by {}",
            d.id, d.amount_text, d.credited_text, d.publisher
        ),
        Row::W(w) => {
            let batch = if w.batch.is_empty() {
                String::new()
            } else {
                format!("  batch {}", w.batch)
            };
            format!(
                "#{:<6} {:>20}  {:<22} to {}{batch}",
                w.id,
                w.amount_text,
                w.status_text,
                short(&w.address, 8)
            )
        }
        Row::B(b) => format!(
            "batch {:<5} {:>20}  {} payment(s)  {}  {}",
            b.nonce,
            b.total_text,
            b.payments.len(),
            signer_marks(b),
            b.stage
        ),
    }
}

/// The lines of the screen in front, and for some of them the key they
/// stand for when pointed at.
pub fn lines(u: &Ui) -> (Vec<Line<'static>>, Vec<(usize, String)>, Option<(u16, u16)>) {
    let head = Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD);
    let dim = Style::new().fg(Color::DarkGray);
    let bold = Style::new().add_modifier(Modifier::BOLD);
    let warn = Style::new().fg(Color::LightRed);
    let mut out: Vec<Line<'static>> = Vec::new();
    let mut hits: Vec<(usize, String)> = Vec::new();
    let mut cursor = None;

    // The tabs (their own hit regions are declared where they are drawn).
    let mut spans = Vec::new();
    for (n, title) in TABS.iter().enumerate() {
        let style = if n == u.tab {
            Style::new()
                .fg(Color::Black)
                .bg(Color::Cyan)
                .add_modifier(Modifier::BOLD)
        } else {
            dim
        };
        spans.push(Span::styled(format!(" {} {title} ", n + 1), style));
        spans.push(Span::raw(" "));
    }
    out.push(Line::from(spans));
    let s = u.summary.clone().unwrap_or_default();
    let status = match s.sync.as_str() {
        "live" => Line::styled(format!("  live  ·  block {}", s.block), dim),
        "read" => Line::styled(
            format!("  as of block {}  ·  not followed (r reads again)", s.block),
            dim,
        ),
        "stale" => Line::styled(
            format!("  STALE, from block {}: {}", s.block, s.reason),
            warn,
        ),
        _ => Line::styled("  reading the bridge…", dim),
    };
    out.push(status);
    out.push(Line::from(""));

    if let Some(call) = &u.call {
        out.push(Line::styled(call.what.clone(), head));
        out.push(Line::from(""));
        out.push(Line::from(
            "  Nothing was sent. Send this with your own Ethereum wallet:",
        ));
        out.push(Line::from(""));
        out.push(Line::from(format!("  chain   {}", call.chain_id)));
        out.push(Line::from(format!("  to      {}", call.to)));
        if !call.value_text.is_empty() {
            out.push(Line::from(format!(
                "  value   {}  ({} wei)",
                call.value_text, call.value_wei
            )));
        }
        out.push(Line::from(format!("  data    {}", call.data)));
        out.push(Line::from(""));
        out.push(Line::styled(format!("  {}", call.command), bold));
        out.push(Line::from(""));
        out.push(Line::styled("  It counts here only when its proof is published on this chain (a relayer does that).", dim));
        return (out, hits, cursor);
    }

    if let Some(b) = &u.detail {
        out.push(Line::styled(
            format!("Batch {}  ·  {}", b.nonce, b.total_text),
            head,
        ));
        out.push(Line::from(format!("  {}", b.stage)));
        out.push(Line::from(""));
        for (i, signer) in s.signers.iter().enumerate().take(3) {
            let state = match (
                b.gathered.get(i).copied().unwrap_or(false),
                b.published.get(i).copied().unwrap_or(false),
            ) {
                (true, _) => "gathered",
                (false, true) => "published: ready to gather",
                _ => "waiting for the provider",
            };
            out.push(Line::from(format!(
                "  Signer {}  {:<12} {}  {state}",
                i + 1,
                signer.provider,
                short(&signer.address, 8)
            )));
        }
        out.push(Line::from(""));
        for p in &b.payments {
            // As Ethereum will see it: whose a payment is, is not said.
            out.push(Line::from(format!(
                "  {:>20}  to {}",
                p.amount_text, p.address
            )));
        }
        out.push(Line::from(""));
        out.push(Line::styled(format!("  digest {}", b.digest), dim));
        out.push(Line::from(""));
        if !b.finalized {
            if !b.ready {
                hits.push((out.len(), "g".to_string()));
                out.push(Line::styled("  g   Gather a published signature", bold));
            } else {
                hits.push((out.len(), "x".to_string()));
                out.push(Line::styled(
                    "  x   Show the call that executes it on Ethereum",
                    bold,
                ));
            }
        }
        hits.push((out.len(), "Esc".to_string()));
        out.push(Line::styled("  Esc Back", dim));
        out.push(Line::from(""));
        out.push(Line::styled(
            format!("  {}", u.message),
            if u.failed {
                warn
            } else {
                Style::new().fg(Color::Green)
            },
        ));
        return (out, hits, cursor);
    }

    match u.tab {
        BRIDGE => {
            out.push(Line::styled("ETH Bridge", head));
            if u.summary.is_none() || s.sync == "starting" {
                out.push(Line::styled("  …", dim));
            } else if !s.initialized {
                out.push(Line::from("  The bridge is not set up on this network."));
            } else {
                if s.paused || s.relay_paused {
                    out.push(Line::styled(format!("  PAUSED  {}", s.relay_reason), warn));
                }
                out.push(Line::from(format!(
                    "  Signed in as      {}",
                    if s.user.is_empty() {
                        "nobody (reads only)"
                    } else {
                        &s.user
                    }
                )));
                out.push(Line::from(format!("  Ethereum chain    {}", s.chain_id)));
                out.push(Line::from(format!("  Vault             {}", s.vault)));
                out.push(Line::from(format!(
                    "  In the vault      {}   (issued here: {})",
                    s.reserve_text, s.liability_text
                )));
                out.push(Line::from(format!(
                    "  Locked            {}   for withdrawals asked for",
                    s.escrow_text
                )));
                out.push(Line::from(format!(
                    "  Token             #{}   (eight decimal places: one unit is 10 gwei)",
                    s.token
                )));
                out.push(Line::from(format!(
                    "  Deposit fee       {}%   ({}% of it to whoever publishes the proof first)",
                    s.fee_bps as f64 / 100.0,
                    s.publisher_bps as f64 / 100.0
                )));
                out.push(Line::from(format!(
                    "  Withdrawal fee    {}",
                    s.withdrawal_fee_text
                )));
                out.push(Line::from(format!(
                    "  Batches           at {} request(s), or after five minutes",
                    s.batch_size
                )));
                out.push(Line::from(match s.active_batch.is_empty() {
                    true => "  Outstanding       no batch".to_string(),
                    false => format!("  Outstanding       batch {}", s.active_batch),
                }));
                out.push(Line::from(format!(
                    "  Finalized slot    {}",
                    s.finalized_slot
                )));
                out.push(Line::from(""));
                out.push(Line::from("  Custody: two of three signers"));
                for signer in &s.signers {
                    out.push(Line::from(format!(
                        "    {}  {:<12} {}",
                        signer.index + 1,
                        signer.provider,
                        signer.address
                    )));
                }
            }
        }
        DEPOSIT => {
            out.push(Line::styled("Deposit ETH", head));
            out.push(Line::from("  ETH sent to the vault FOR YOUR ACCOUNT is credited here once Ethereum finalized it"));
            out.push(Line::from(
                "  and its proof is published on this chain. A plain send to the vault is refused.",
            ));
            out.push(Line::from("  The credit is HELD FOR YOU BY THE BRIDGE: your wallet shows it there, to take into"));
            out.push(Line::from("  your balance or to withdraw from."));
            out.push(Line::from(format!(
                "  Fee {}%. Amounts have at most eight decimal places.",
                s.fee_bps as f64 / 100.0
            )));
            out.push(Line::from(""));
            match &u.input {
                Some((Prompt::DepositAmount, typed)) => {
                    out.push(Line::from(format!("  Amount of ETH   {typed}")));
                    cursor = Some((18 + typed.chars().count() as u16, (out.len() - 1) as u16));
                }
                _ => {
                    hits.push((out.len(), "d".to_string()));
                    out.push(Line::styled(
                        "  d   Say how much: this shows the transaction for your Ethereum wallet",
                        bold,
                    ));
                }
            }
            out.push(Line::from(""));
            out.push(Line::styled(
                "  This client holds no Ethereum key and sends nothing to Ethereum.",
                dim,
            ));
        }
        WITHDRAW => {
            out.push(Line::styled("Withdraw ETH", head));
            out.push(Line::from(format!(
                "  A withdrawal locks the amount and a fee of {}; two of three signers",
                s.withdrawal_fee_text
            )));
            out.push(Line::from(
                "  approve a batch, and the ETH is then allocated to the recipient on Ethereum.",
            ));
            out.push(Line::from(""));
            out.push(Line::from(match &u.held {
                Some(held) => format!(
                    "  The bridge holds for you   {}   (as of block {})",
                    held.text, held.block
                ),
                None if s.user.is_empty() => "  Sign in to withdraw.".to_string(),
                None => "  The bridge holds for you   …".to_string(),
            }));
            out.push(Line::from("  A withdrawal is taken from that. What is missing is put in from your balance by the"));
            out.push(Line::from("  wallet, in the same transaction: you are then shown both steps before it is signed."));
            out.push(Line::from(""));
            match &u.input {
                Some((Prompt::WithdrawAddress, typed)) => {
                    out.push(Line::from(format!("  To (0x…)        {typed}")));
                    cursor = Some((18 + typed.chars().count() as u16, (out.len() - 1) as u16));
                }
                Some((Prompt::WithdrawAmount, typed)) => {
                    out.push(Line::from(format!("  To (0x…)        {}", u.to)));
                    out.push(Line::from(format!("  Amount of ETH   {typed}")));
                    cursor = Some((18 + typed.chars().count() as u16, (out.len() - 1) as u16));
                }
                _ => {
                    hits.push((out.len(), "w".to_string()));
                    out.push(Line::styled(
                        "  w   Withdraw: an Ethereum address, then an amount",
                        bold,
                    ));
                }
            }
            out.push(Line::from(""));
            out.push(Line::styled(
                "  A queued withdrawal of yours is cancelled on Activity (4).",
                dim,
            ));
        }
        ACTIVITY | EXPLORER => {
            let kind = u.kind().unwrap_or(Kind::Deposits);
            let whose = if u.tab == ACTIVITY { "Your" } else { "All" };
            out.push(Line::styled(
                format!("{whose} {}", kind.title().to_lowercase()),
                head,
            ));
            if u.rows.is_empty() {
                out.push(Line::styled("  none", dim));
            }
            for (n, row) in u.rows.iter().enumerate() {
                let style = if n == u.selected {
                    Style::new().add_modifier(Modifier::REVERSED)
                } else {
                    Style::new()
                };
                hits.push((out.len(), format!("row:{n}")));
                out.push(Line::styled(format!("  {}", row_text(row)), style));
            }
            out.push(Line::from(""));
            let mut foot = format!("  read at block {}", u.block);
            if u.older.is_some() {
                foot.push_str("  ·  more: n older");
            }
            if !u.newer.is_empty() {
                foot.push_str("  ·  p newer");
            }
            out.push(Line::styled(foot, dim));
            if kind == Kind::Batches {
                out.push(Line::styled(
                    "  ● gathered  ◐ published, ready to gather  ○ waiting for the provider",
                    dim,
                ));
            }
        }
        _ => {
            out.push(Line::styled("Keep the bridge moving", head));
            out.push(Line::from(
                "  Anybody can do these; none needs a custody key.",
            ));
            out.push(Line::from(""));
            hits.push((out.len(), "m".to_string()));
            out.push(Line::styled(
                "  m   Make a batch of the queued withdrawals (when one is due)",
                bold,
            ));
            match &u.input {
                Some((Prompt::ClaimRecipient, typed)) => {
                    out.push(Line::from(format!("  Recipient (0x…)   {typed}")));
                    cursor = Some((20 + typed.chars().count() as u16, (out.len() - 1) as u16));
                }
                _ => {
                    hits.push((out.len(), "c".to_string()));
                    out.push(Line::styled(
                        "  c   Collect ETH a batch allocated to a recipient: shows the call",
                        bold,
                    ));
                }
            }
            out.push(Line::from(""));
            out.push(Line::styled(
                "  Signatures are gathered and a batch is executed from its row on Explorer (5).",
                dim,
            ));
            match &u.input {
                Some((Prompt::ProofFile, typed)) => {
                    out.push(Line::from(format!("  File with the proof   {typed}")));
                    cursor = Some((24 + typed.chars().count() as u16, (out.len() - 1) as u16));
                }
                _ => {
                    hits.push((out.len(), "p".to_string()));
                    out.push(Line::styled("  p   Publish a proof (finality, a deposit, a completed batch): a file's path", bold));
                }
            }
            out.push(Line::from(""));
            out.push(Line::styled("  A proof is one step of a proof source, as JSON in a file: a fact, its witness, and", dim));
            out.push(Line::styled("  for a receipt the Ethereum block (and the batch it completes). It goes to the chain", dim));
            out.push(Line::styled("  with the bridge's action, checked by the relay's validator; a deposit's publisher earns its bounty.", dim));
            out.push(Line::styled(
                "  That a provider published a signature, and Ethereum's finality, are not in the",
                dim,
            ));
            out.push(Line::styled("  bridge's events: r reads them again.", dim));
        }
    }
    out.push(Line::from(""));
    // The message, on as many lines as it needs (a chain's refusal of one
    // step of several says where it stopped and what was published).
    let width = u
        .screen
        .as_ref()
        .map_or(100, |s| s.size().0 as usize)
        .saturating_sub(4)
        .max(20);
    for line in wrapped(&u.message, width) {
        out.push(Line::styled(
            format!("  {line}"),
            if u.failed {
                warn
            } else {
                Style::new().fg(Color::Green)
            },
        ));
    }
    (out, hits, cursor)
}

/// A sentence on lines of at most `width` characters, broken at spaces
/// (a word longer than a line is cut). At least one line, and at most six.
pub fn wrapped(text: &str, width: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let mut word: Vec<char> = word.chars().collect();
        loop {
            let last = lines.last_mut().unwrap();
            let used = last.chars().count();
            let room = width.saturating_sub(used + usize::from(used > 0));
            if word.len() <= room {
                if used > 0 {
                    last.push(' ');
                }
                last.extend(word.iter());
                break;
            }
            if used == 0 {
                last.extend(word.drain(..width.max(1)));
            }
            lines.push(String::new());
        }
    }
    lines.truncate(6);
    lines
}

fn redraw() {
    with(|u| {
        let Some(mut screen) = u.screen.take() else {
            return;
        };
        let (lines, hits, cursor) = lines(u);
        screen.draw(|frame| {
            let area = frame.area();
            // The tabs: each title is the digit that opens it.
            let mut at = area.x;
            for (n, title) in TABS.iter().enumerate() {
                let width = (title.chars().count() + 4) as u16;
                if at + width <= area.x + area.width {
                    term::hit(Rect::new(at, area.y, width, 1), (n + 1).to_string());
                }
                at += width + 1;
            }
            for (line, key) in hits {
                if (line as u16) < area.height {
                    term::hit(Rect::new(area.x, area.y + line as u16, area.width, 1), key);
                }
            }
            frame.render_widget(Paragraph::new(lines), area);
            if let Some((x, y)) = cursor {
                if y < area.height {
                    frame.set_cursor_position((area.x + x, area.y + y));
                }
            }
        });
        u.screen = Some(screen);
    });
    term::client().hint(with(|u| u.hint()));
}

// ---------------------------------------------------------------- loading

async fn load_summary() {
    match plugin().summary().await {
        Ok(summary) => with(|u| u.summary = Some(summary)),
        Err(error) => say(Err(error)),
    }
}

fn take<T>(u: &mut Ui, page: Connection<T>, row: impl Fn(T) -> Row) {
    u.block = page.block;
    u.older = page
        .page_info
        .has_previous_page
        .then(|| page.page_info.start_cursor.clone());
    // Read oldest first; shown newest first.
    u.rows = page.edges.into_iter().rev().map(|e| row(e.node)).collect();
    u.selected = u.selected.min(u.rows.len().saturating_sub(1));
}

/// Reads the page the list in front shows.
async fn load_list() {
    let Some((kind, page)) = with(|u| {
        let kind = u.kind()?;
        let rows = u.page_rows();
        let page = match &u.before {
            Some(cursor) => Page::before(rows, cursor.clone()),
            None => Page::last(rows),
        };
        Some((kind, page))
    }) else {
        return;
    };
    let result = match kind {
        Kind::Deposits => plugin()
            .deposits(page)
            .await
            .map(|p| with(|u| take(u, p, Row::D))),
        Kind::Withdrawals => plugin()
            .withdrawals(page)
            .await
            .map(|p| with(|u| take(u, p, Row::W))),
        Kind::Batches => plugin()
            .batches(page)
            .await
            .map(|p| with(|u| take(u, p, Row::B))),
    };
    if let Err(error) = result {
        with(|u| u.rows.clear());
        say(Err(error));
    }
    // A batch that is open is read again with its list.
    if let Some(nonce) = with(|u| u.detail.as_ref().map(|b| b.nonce.clone())) {
        if let Ok(Some(batch)) = plugin().batch(nonce).await {
            with(|u| u.detail = Some(batch));
        }
    }
}

/// What the bridge holds for the user: read when the Withdraw screen is
/// in front, and again when the plugin says something changed.
async fn load_held() {
    if with(|u| u.tab != WITHDRAW || u.summary.as_ref().map_or(true, |s| s.user.is_empty())) {
        return;
    }
    match plugin().held().await {
        Ok(held) => with(|u| u.held = Some(held)),
        Err(error) => say(Err(error)),
    }
}

async fn open_tab(tab: usize) {
    with(|u| {
        u.tab = tab.min(TABS.len() - 1);
        u.reset_list();
        u.input = None;
        u.call = None;
    });
    load_list().await;
    load_held().await;
}

async fn command(result: Result<api::Receipt>) {
    say(result.map(|r| match r.block {
        0 => format!(
            "{}  ·  transaction {}…",
            r.text,
            r.transaction.chars().take(12).collect::<String>()
        ),
        block => format!("{}  ·  in block {block}", r.text),
    }));
}

// ---------------------------------------------------------------- keys

async fn typed(prompt: Prompt, text: String) {
    let result = match prompt {
        Prompt::DepositAmount => plugin().deposit_request(text).await,
        Prompt::ClaimRecipient => plugin().claim_call(text).await,
        Prompt::WithdrawAddress => {
            // Then how much.
            with(|u| {
                u.to = text;
                u.input = Some((Prompt::WithdrawAmount, String::new()));
            });
            return;
        }
        Prompt::ProofFile => {
            say(Ok("Publishing the proof…".to_string()));
            redraw();
            // A view has no file system: the client hands it the bytes of
            // the file the user named, and the plugin is handed the step.
            let step = match term::ask_client().file(text.trim().to_string()).await {
                Ok(bytes) => String::from_utf8(bytes)
                    .map_err(|_| pcp::Error::new("that file is not text: a proof step is JSON")),
                Err(error) => Err(error),
            };
            match step {
                // The last receipt says what the last step was; before it, how many there were.
                Ok(steps) => {
                    command(plugin().prove(steps).await.map(|mut receipts| {
                        let count = receipts.len();
                        let mut last = receipts.pop().unwrap_or_default();
                        if count > 1 {
                            last.text =
                                format!("{count} proofs published; the last: {}", last.text);
                        }
                        last
                    }))
                    .await
                }
                Err(error) => say(Err(error)),
            }
            return;
        }
        Prompt::WithdrawAmount => {
            let to = with(|u| u.to.clone());
            say(Ok("Asking for the withdrawal…".to_string()));
            redraw();
            command(plugin().withdraw(to, text).await).await;
            load_held().await;
            return;
        }
    };
    match result {
        Ok(call) => with(|u| {
            u.call = Some(call);
            u.message.clear();
            u.failed = false;
        }),
        Err(error) => say(Err(error)),
    }
}

pub struct View;

impl ViewHandler for View {
    async fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        let first = with(|u| match &mut u.screen {
            Some(screen) => {
                screen.resize(cols, rows);
                false
            }
            None => {
                u.screen = Some(Screen::new(cols, rows));
                true
            }
        });
        redraw();
        if first {
            load_summary().await;
            redraw();
        }
        Ok(())
    }

    async fn present(&self, _route: String, _request: String) -> Result<()> {
        redraw();
        Ok(())
    }

    async fn key(&self, key: Key) -> Result<()> {
        let code = key.code.as_str();
        // Typing.
        if let Some((prompt, _)) = with(|u| u.input.clone()) {
            match code {
                "Esc" => with(|u| u.input = None),
                "Enter" => {
                    let text = with(|u| u.input.take())
                        .map(|(_, text)| text)
                        .unwrap_or_default();
                    typed(prompt, text).await;
                }
                "Backspace" => with(|u| {
                    if let Some((_, text)) = &mut u.input {
                        text.pop();
                    }
                }),
                c if c.chars().count() == 1 && !key.ctrl => with(|u| {
                    if let Some((_, text)) = &mut u.input {
                        if text.chars().count() < prompt.room() {
                            text.push_str(c);
                        }
                    }
                }),
                _ => {}
            }
            redraw();
            return Ok(());
        }
        // A call that is shown: Esc closes it.
        if with(|u| u.call.is_some()) {
            if matches!(code, "Esc" | "Enter" | "q") {
                with(|u| u.call = None);
            }
            redraw();
            return Ok(());
        }
        // A batch that is open.
        if let Some(batch) = with(|u| u.detail.clone()) {
            match code {
                "Esc" | "q" => with(|u| u.detail = None),
                "g" => {
                    // The first signer whose signature is published and not gathered.
                    let ready = (0..3).find(|i| {
                        batch.published.get(*i).copied().unwrap_or(false)
                            && !batch.gathered.get(*i).copied().unwrap_or(false)
                    });
                    match ready {
                        Some(signer) => {
                            say(Ok("Gathering…".to_string()));
                            redraw();
                            command(plugin().gather(batch.nonce.clone(), signer as u32).await).await;
                            load_list().await;
                        }
                        None => say(Err(pcp::Error::new("no signature is published and waiting: the signing providers publish them"))),
                    }
                }
                "x" => match plugin().batch_call(batch.nonce.clone()).await {
                    Ok(call) => with(|u| u.call = Some(call)),
                    Err(error) => say(Err(error)),
                },
                "r" => {
                    let _ = plugin().refresh().await;
                    load_list().await;
                }
                _ => {}
            }
            redraw();
            return Ok(());
        }
        match code {
            // The top level: Esc leaves (the client shows the landing page).
            "Esc" | "q" => term::client().quit(),
            "1" | "2" | "3" | "4" | "5" | "6" => {
                open_tab(code.parse::<usize>().unwrap_or(1) - 1).await
            }
            "Right" => open_tab((with(|u| u.tab) + 1) % TABS.len()).await,
            "Left" => open_tab((with(|u| u.tab) + TABS.len() - 1) % TABS.len()).await,
            "r" => {
                say(Ok(String::new()));
                // The plugin says `activity_changed` when it has read: the list follows.
                if let Err(error) = plugin().refresh().await {
                    say(Err(error));
                }
                load_summary().await;
            }
            "Tab" | "BackTab" if with(|u| u.kind().is_some()) => {
                with(|u| {
                    match u.tab {
                        ACTIVITY => u.activity = (u.activity + 1) % 2,
                        // The Explorer has one list.
                        _ => {}
                    }
                    u.reset_list();
                });
                load_list().await;
            }
            "Up" | "k" => with(|u| u.selected = u.selected.saturating_sub(1)),
            "Down" | "j" => {
                with(|u| u.selected = (u.selected + 1).min(u.rows.len().saturating_sub(1)))
            }
            row if row.starts_with("row:") => {
                if let Ok(row) = row[4..].parse::<usize>() {
                    let again = with(|u| {
                        let again = u.selected == row;
                        u.selected = row.min(u.rows.len().saturating_sub(1));
                        again
                    });
                    // Pointing at the selected batch again opens it.
                    if again {
                        with(|u| {
                            if let Some(Row::B(batch)) = u.rows.get(u.selected).cloned() {
                                u.detail = Some(batch);
                            }
                        });
                    }
                }
            }
            "Enter" => with(|u| {
                if let Some(Row::B(batch)) = u.rows.get(u.selected).cloned() {
                    u.detail = Some(batch);
                }
            }),
            "n" if with(|u| u.kind().is_some()) => {
                let moved = with(|u| match u.older.take() {
                    Some(cursor) => {
                        let was = u.before.replace(cursor);
                        u.newer.push(was);
                        u.selected = 0;
                        true
                    }
                    None => false,
                });
                if moved {
                    load_list().await;
                }
            }
            "p" if with(|u| u.kind().is_some()) => {
                let moved = with(|u| match u.newer.pop() {
                    Some(cursor) => {
                        u.before = cursor;
                        u.selected = 0;
                        true
                    }
                    None => false,
                });
                if moved {
                    load_list().await;
                }
            }
            "c" if with(|u| u.tab == ACTIVITY) => match with(|u| u.rows.get(u.selected).cloned()) {
                Some(Row::W(w)) if w.can_cancel => {
                    say(Ok("Cancelling…".to_string()));
                    redraw();
                    command(plugin().cancel(w.id).await).await;
                }
                Some(Row::W(_)) => say(Err(pcp::Error::new(
                    "only a queued withdrawal of your own can be cancelled",
                ))),
                _ => say(Err(pcp::Error::new("choose a withdrawal (Tab shows them)"))),
            },
            "d" if with(|u| u.tab == DEPOSIT) => {
                with(|u| u.input = Some((Prompt::DepositAmount, String::new())))
            }
            "w" if with(|u| u.tab == WITHDRAW) => {
                with(|u| u.input = Some((Prompt::WithdrawAddress, String::new())))
            }
            "c" if with(|u| u.tab == RELAY) => {
                with(|u| u.input = Some((Prompt::ClaimRecipient, String::new())))
            }
            "p" if with(|u| u.tab == RELAY) => {
                with(|u| u.input = Some((Prompt::ProofFile, String::new())))
            }
            "m" if with(|u| u.tab == RELAY) => {
                say(Ok("Making a batch…".to_string()));
                redraw();
                command(plugin().make_batch().await).await;
            }
            _ => {}
        }
        redraw();
        Ok(())
    }

    async fn mouse(&self, mouse: Mouse) -> Result<()> {
        // Outside every region: the wheel moves the selection.
        match mouse.kind.as_str() {
            "scroll-up" => with(|u| u.selected = u.selected.saturating_sub(1)),
            "scroll-down" => {
                with(|u| u.selected = (u.selected + 1).min(u.rows.len().saturating_sub(1)))
            }
            _ => return Ok(()),
        }
        redraw();
        Ok(())
    }
}

impl EventsHandler for View {
    async fn synced(&self, _block: u32) -> Result<()> {
        load_summary().await;
        redraw();
        Ok(())
    }
    async fn stale(&self, _reason: String) -> Result<()> {
        load_summary().await;
        redraw();
        Ok(())
    }
    async fn state_changed(&self) -> Result<()> {
        load_summary().await;
        redraw();
        Ok(())
    }
    async fn activity_changed(&self) -> Result<()> {
        load_list().await;
        load_held().await;
        redraw();
        Ok(())
    }
    async fn notice(&self, text: String) -> Result<()> {
        // In front, the screen says it; in the background the client's frame does.
        say(Ok(text));
        redraw();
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
            api::events::api_dispatch(&View, &m.method, &m.body).await
        }
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(u: &Ui) -> (String, Vec<(usize, String)>) {
        let (lines, hits, _) = lines(u);
        (
            lines
                .iter()
                .map(|l| {
                    l.spans
                        .iter()
                        .map(|s| s.content.as_ref())
                        .collect::<String>()
                })
                .collect::<Vec<_>>()
                .join("\n"),
            hits,
        )
    }

    fn summary() -> Summary {
        Summary {
            user: "alice".into(),
            sync: "read".into(),
            block: 7,
            initialized: true,
            chain_id: "1337".into(),
            vault: "0xaa".into(),
            reserve_text: "1.00000000 ETH".into(),
            signers: vec![api::Signer {
                index: 0,
                provider: "prova".into(),
                address: "0x11".into(),
            }],
            ..Summary::default()
        }
    }

    #[test]
    fn the_bridge_screen_says_whether_it_is_live_and_as_of_which_block() {
        let u = Ui {
            summary: Some(summary()),
            ..Ui::default()
        };
        let (text, _) = text(&u);
        assert!(
            text.contains("as of block 7") && text.contains("not followed"),
            "{text}"
        );
        let live = Ui {
            summary: Some(Summary {
                sync: "live".into(),
                ..summary()
            }),
            ..Ui::default()
        };
        assert!(self::text(&live).0.contains("live  ·  block 7"));
        assert!(text.contains("In the vault      1.00000000 ETH"), "{text}");
        let stale = Ui {
            summary: Some(Summary {
                sync: "stale".into(),
                reason: "the node is away".into(),
                ..summary()
            }),
            ..Ui::default()
        };
        assert!(self::text(&stale)
            .0
            .contains("STALE, from block 7: the node is away"));
    }

    #[test]
    fn a_long_message_is_shown_whole_on_several_lines() {
        let said = "step 2 of 2: ETH batch is not outstanding; the 1 before it were published";
        let lines = wrapped(said, 40);
        assert!(
            lines.len() > 1 && lines.iter().all(|l| l.chars().count() <= 40),
            "{lines:?}"
        );
        assert_eq!(lines.join(" "), said);
        assert_eq!(wrapped("", 40), [""]);
        assert_eq!(
            wrapped(&"x".repeat(90), 40)
                .iter()
                .map(|l| l.len())
                .collect::<Vec<_>>(),
            [40, 40, 10]
        );
        let u = Ui {
            tab: RELAY,
            message: said.to_string(),
            failed: true,
            ..Ui::default()
        };
        assert!(text(&u)
            .0
            .replace('\n', " ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .contains("the 1 before it were published"));
    }

    #[test]
    fn every_row_and_every_action_can_be_pointed_at() {
        let w = |id: &str, can: bool| {
            Row::W(Withdrawal {
                id: id.into(),
                can_cancel: can,
                status_text: "queued".into(),
                ..Withdrawal::default()
            })
        };
        let u = Ui {
            tab: ACTIVITY,
            summary: Some(summary()),
            rows: vec![w("2", true), w("1", false)],
            selected: 1,
            ..Ui::default()
        };
        assert_eq!(u.kind(), Some(Kind::Withdrawals));
        let (text, hits) = text(&u);
        assert!(text.contains("Your withdrawals"), "{text}");
        let keys: Vec<&str> = hits.iter().map(|(_, k)| k.as_str()).collect();
        assert_eq!(keys, ["row:0", "row:1"]);
        // The relay's three actions and the deposit's one.
        let relay = Ui {
            tab: RELAY,
            ..Ui::default()
        };
        assert_eq!(
            self::text(&relay)
                .1
                .iter()
                .map(|(_, k)| k.clone())
                .collect::<Vec<_>>(),
            ["m", "c", "p"]
        );
        // A proof is published from a file the user names: the path is typed where the action was.
        let typing = Ui {
            tab: RELAY,
            input: Some((Prompt::ProofFile, "/tmp/deposit-step.json".to_string())),
            ..Ui::default()
        };
        let (text, hits) = self::text(&typing);
        assert!(
            text.contains("File with the proof   /tmp/deposit-step.json"),
            "{text}"
        );
        assert_eq!(
            hits.iter().map(|(_, k)| k.clone()).collect::<Vec<_>>(),
            ["m", "c"]
        );
        assert!(
            Prompt::ProofFile.room() > Prompt::DepositAmount.room(),
            "a path is longer than an amount"
        );
        let deposit = Ui {
            tab: DEPOSIT,
            ..Ui::default()
        };
        assert_eq!(
            self::text(&deposit)
                .1
                .iter()
                .map(|(_, k)| k.clone())
                .collect::<Vec<_>>(),
            ["d"]
        );
    }

    #[test]
    fn a_withdrawal_is_two_things_typed_and_says_what_the_bridge_holds() {
        let held = Held {
            units: "999000".into(),
            text: "0.00999000 ETH".into(),
            block: 9,
        };
        let u = Ui {
            tab: WITHDRAW,
            summary: Some(summary()),
            held: Some(held),
            ..Ui::default()
        };
        let (text, hits) = text(&u);
        assert!(
            text.contains("The bridge holds for you   0.00999000 ETH   (as of block 9)"),
            "{text}"
        );
        assert_eq!(
            hits.iter().map(|(_, k)| k.as_str()).collect::<Vec<_>>(),
            ["w"]
        );
        let typing = Ui {
            tab: WITHDRAW,
            summary: Some(summary()),
            to: "0xabc".into(),
            input: Some((Prompt::WithdrawAmount, "0.0".into())),
            ..Ui::default()
        };
        let (text, _) = self::text(&typing);
        assert!(
            text.contains("To (0x…)        0xabc") && text.contains("Amount of ETH   0.0"),
            "{text}"
        );
        // Nothing here says a credit is in the user's balance: it is held by the bridge.
        let deposit = self::text(&Ui {
            tab: DEPOSIT,
            ..Ui::default()
        })
        .0;
        assert!(
            deposit.contains("HELD FOR YOU BY THE BRIDGE")
                && !deposit.contains("arrives in your balance"),
            "{deposit}"
        );
    }

    #[test]
    fn an_ethereum_call_is_shown_and_never_sent() {
        let call = EthCall {
            what: "Deposit 0.10000000 ETH into the vault, to be credited to alice".into(),
            chain_id: "1337".into(),
            to: "0xaa".into(),
            value_wei: "100000000000000000".into(),
            value_text: "0.10000000 ETH".into(),
            data: "0x13765838".into(),
            command: "cast send 0xaa 0x13765838 --value 100000000000000000".into(),
        };
        let u = Ui {
            tab: DEPOSIT,
            call: Some(call),
            ..Ui::default()
        };
        let (text, _) = text(&u);
        for part in [
            "Nothing was sent",
            "to      0xaa",
            "value   0.10000000 ETH  (100000000000000000 wei)",
            "data    0x13765838",
            "cast send 0xaa",
        ] {
            assert!(text.contains(part), "{part} in {text}");
        }
        assert!(u.hint().contains("your own Ethereum wallet"));
    }

    #[test]
    fn a_batch_says_what_it_waits_for_and_offers_the_step_that_is_due() {
        let paid = ethbridge_client_api::Payment {
            address: "0xbb".into(),
            amount_text: "0.05000000 ETH".into(),
        };
        let batch = Batch {
            nonce: "0".into(),
            payments: vec![paid],
            published: vec![true, true, false],
            gathered: vec![true, false, false],
            stage: "1 of 2".into(),
            ..Batch::default()
        };
        assert_eq!(signer_marks(&batch), "●◐○");
        let u = Ui {
            tab: EXPLORER,
            summary: Some(summary()),
            detail: Some(batch.clone()),
            ..Ui::default()
        };
        // The Explorer is the batches and nothing else: nobody's deposits or withdrawals are listed.
        assert_eq!(
            (0..4)
                .map(|n| Ui {
                    tab: EXPLORER,
                    activity: n,
                    ..Ui::default()
                }
                .kind())
                .collect::<Vec<_>>(),
            [Some(Kind::Batches); 4]
        );
        let (text, hits) = text(&u);
        assert!(text.contains("Signer 1  prova"), "{text}");
        // A payment is an amount and an Ethereum address: not a request, not an account.
        assert!(
            text.contains("0.05000000 ETH  to 0xbb") && !text.contains("request #"),
            "{text}"
        );
        assert_eq!(
            hits.iter().map(|(_, k)| k.as_str()).collect::<Vec<_>>(),
            ["g", "Esc"]
        );
        let ready = Ui {
            detail: Some(Batch {
                ready: true,
                ..batch.clone()
            }),
            ..Ui::default()
        };
        assert_eq!(
            self::text(&ready)
                .1
                .iter()
                .map(|(_, k)| k.as_str())
                .collect::<Vec<_>>(),
            ["x", "Esc"]
        );
        let done = Ui {
            detail: Some(Batch {
                finalized: true,
                ready: true,
                ..batch
            }),
            ..Ui::default()
        };
        assert_eq!(
            self::text(&done)
                .1
                .iter()
                .map(|(_, k)| k.as_str())
                .collect::<Vec<_>>(),
            ["Esc"]
        );
    }
}
