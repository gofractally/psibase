//! The nft view on a terminal, as text. Its prepared query is opened on
//! THE PLUGIN ITSELF behind the host the plugin's own tests play (a node
//! that has NFTs, and the host's answers about names): the bytes the view
//! reads are the bytes the plugin writes, and what the view asks to have
//! done is done by the plugin's intents, called as the view's own wiring
//! calls them (`nft_cli_view::intent`, through the plugin's interface).
//! Only the terminal and the rest of the wiring of `src/lib.rs` are not
//! here; `Open` below does what that wiring does, in the same order.

#[path = "../../client-plugin/tests/common/mod.rs"]
mod common;

use common::{
    account, number, the_names_are_what_the_tests_take_them_for, written, Host, HASHED, VIEW,
};
use nft_cli_view::intent;
use nft_cli_view::model::{
    lines, window, Ask, Entry, Kind, Model, Target, BURN_KEYS, GIVE_KEYS, HELP_KEYS, ISSUER_KEYS,
    KEYS, MEMO_BYTES, NOT_BURNED, NOT_FOLLOWED, SENDING, SIGN_IN, UPDATED,
};
use nft_cli_view::queries;
use nft_client_plugin::api;
use psibase_client_plugin::envelope::OK;
use psibase_client_plugin::{failure_parts, kind};
use psio::interface::{Caller, Method};

/// What a proxy of the plugin's interface hands a call to, here: the
/// method's name and its packed arguments, which is what the view's own
/// caller sends (`psibase_client_plugin::Remote`).
struct Packed;

impl Caller for Packed {
    type Output<R> = (&'static str, Vec<u8>);
    fn call<M: Method>(&self, args: M) -> (&'static str, Vec<u8>) {
        (M::NAME, psio::to_pssz(&args))
    }
}

/// The view, open on the plugin.
struct Open {
    host: Host,
    model: Model,
    /// The live query, by the number the host gave it.
    mine: u64,
    /// Every call the view made of its plugin: the method and its packed
    /// arguments.
    calls: Vec<(&'static str, Vec<u8>)>,
}

impl Open {
    fn new(mut host: Host) -> Open {
        let request = queries::mine::Variables {}.request().unwrap();
        let mine = host.open("nft", VIEW, request);
        let mut open = Open {
            host,
            model: Model::default(),
            mine,
            calls: Vec::new(),
        };
        open.pushed();
        open
    }

    /// The answers that came since are put into the model, in order; and
    /// the query's end, if it ended, in the plugin's words.
    fn pushed(&mut self) {
        for item in self.host.items(self.mine) {
            self.model.mine(Ok(item));
        }
        if let Some(end) = self.host.reply(self.mine) {
            let why: String = psio::from_pssz(&end.body).unwrap();
            self.model.mine(Err(failure_parts(&why).1.to_string()));
        }
    }

    fn press(&mut self, code: &str) -> Vec<Ask> {
        self.model.press(code, false)
    }

    fn type_in(&mut self, text: &str) {
        for c in text.chars() {
            assert_eq!(self.press(&c.to_string()), vec![]);
        }
    }

    /// The view's wiring sends the plugin what `ask` is: one call of the
    /// plugin's interface (`intent`). The request's number.
    fn send(&mut self, ask: &Ask) -> u64 {
        let (method, body) = intent(&api::api::Proxy(Packed), ask).expect("an intent");
        self.calls.push((method, body.clone()));
        let request = self.host.view(method, body);
        self.pushed();
        request
    }

    /// The plugin answered `request`: the model is told what became of
    /// `ask`, as `run` of the wiring tells it.
    fn answered(&mut self, ask: Ask, request: u64) {
        let reply = self.host.reply(request).expect("the plugin answered");
        let result = match reply.method == OK {
            true => Ok(()),
            false => {
                let why: String = psio::from_pssz(&reply.body).unwrap();
                Err(failure_parts(&why).1.to_string())
            }
        };
        self.model.heard(ask, result);
        self.pushed();
    }

    /// As `run` of the wiring: each thing asked is sent and its answer
    /// heard. (For a host that does not hold transactions.)
    fn run(&mut self, asks: Vec<Ask>) {
        for ask in asks {
            if ask == Ask::Leave {
                continue;
            }
            let request = self.send(&ask);
            self.answered(ask, request);
        }
    }

    fn text(&self) -> Vec<String> {
        lines(&self.model).text()
    }

    /// The lines under the lists, as text.
    fn foot(&self) -> Vec<String> {
        let foot = lines(&self.model).foot;
        foot.iter().map(|row| row.text()).collect()
    }

    fn has(&self, line: &str) -> bool {
        self.text().iter().any(|l| l == line)
    }

    /// The last line: what the view says of what was done, or asks.
    fn said(&self) -> (String, Kind) {
        let row = lines(&self.model).foot.pop().unwrap();
        (row.text().trim().to_string(), row.parts[0].0)
    }

    /// The line pointed at, without its mark. (One line is, and no more.)
    fn pointed(&self) -> String {
        let text = self.text();
        let marked: Vec<&String> = text.iter().filter(|l| l.starts_with(" ▸ ")).collect();
        assert_eq!(marked.len(), 1, "one line is pointed at: {text:#?}");
        marked[0][" ▸ ".len()..].to_string()
    }

    /// Points at `target` with the arrow keys.
    fn point_at(&mut self, target: Target) {
        let targets = self.model.targets();
        let to = targets
            .iter()
            .position(|t| *t == target)
            .unwrap_or_else(|| panic!("{target:?} is not among {targets:?}"));
        while self.model.at < to {
            self.press("Down");
        }
        while self.model.at > to {
            self.press("Up");
        }
        assert_eq!(self.model.selected, Some(target));
    }

    /// Every piece of the screen drawn in the style kept for names.
    fn names(&self) -> Vec<String> {
        let shown = lines(&self.model);
        let rows = shown.head.iter().chain(&shown.body).chain(&shown.foot);
        rows.flat_map(|row| &row.parts)
            .filter(|part| part.0 == Kind::Name)
            .map(|part| part.1.clone())
            .collect()
    }

    /// The service's action of the transaction submitted last, which is
    /// of that one action.
    fn action(&self) -> &str {
        let actions = self.host.submitted.last().expect("a transaction");
        assert_eq!(actions.len(), 1, "{actions:?}");
        &actions[0].method
    }
}

/// alice: her own 3 and 5 (5 on offer to bob), 9 that bob made and offers
/// to her; and she accepts carol's NFTs at once.
fn typical() -> Host {
    let mut host = Host::start();
    let node = &mut host.node;
    node.mint(3, "alice");
    node.mint(5, "alice");
    node.credit(5, "bob");
    node.mint(9, "bob");
    node.credit(9, "alice");
    node.set_auto("alice", "carol", true);
    host
}

fn text(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|line| line.to_string()).collect()
}

/// Lines, whichever of them is pointed at.
fn unmarked(lines: &[String]) -> Vec<String> {
    lines
        .iter()
        .map(|line| line.replacen(" ▸ ", "   ", 1))
        .collect()
}

const TYPICAL: [&str; 13] = [
    "Nifty   @alice",
    "",
    "Yours  2",
    " ▸ #3   @alice",
    "   #5   @alice   → @bob  waiting",
    "",
    "Offered to you  1",
    "   #9   @bob   from @bob",
    "",
    "Accept at once  1",
    "   @carol",
    "",
    "  ",
];

// THE FAULTS THIS CATCHES: a list drawn from another list of the answer (what was offered to the account among what
// it owns), a row without its issuer, an NFT on offer not said to be, an account's name written by hand (no `@`, or
// outside the one style).
#[test]
fn the_screen_is_three_lists_of_what_the_plugin_answers() {
    let open = Open::new(typical());
    assert_eq!(open.text(), text(&TYPICAL));
    // Every account's name is drawn by the one helper: `@name`, in the style kept for names; and no `@` is
    // written anywhere else.
    assert_eq!(
        open.names(),
        ["@alice", "@alice", "@alice", "@bob", "@bob", "@bob", "@carol"]
    );
    let shown = lines(&open.model);
    for row in shown.head.iter().chain(&shown.body).chain(&shown.foot) {
        for (kind, piece) in &row.parts {
            assert!(*kind == Kind::Name || !piece.contains('@'), "{row:?}");
        }
    }
    // The key bar: what the row pointed at takes, then what is there everywhere.
    assert_eq!(
        open.model.hint(),
        "g give   b burn   n new   + issuer   ↑↓ move   ? help   Esc leave"
    );
    // The view asked its plugin for nothing but its one query.
    assert!(open.calls.is_empty() && open.host.submitted.is_empty());
}

#[test]
fn an_empty_list_is_one_dim_word_and_nothing_is_shown_before_the_plugin_answers() {
    // Before the first answer.
    assert_eq!(
        lines(&Model::default()).text(),
        text(&["Nifty", "", "   …", "", "  "])
    );
    let mut open = Open::new(Host::start());
    assert_eq!(
        open.text(),
        text(&[
            "Nifty   @alice",
            "",
            "Yours",
            "   None",
            "",
            "Offered to you",
            "   None",
            "",
            "Accept at once",
            "   None",
            "",
            "  ",
        ])
    );
    let shown = lines(&open.model);
    let none: Vec<_> = shown
        .body
        .iter()
        .filter(|r| r.text() == "   None")
        .collect();
    assert_eq!(none.len(), 3);
    assert!(none.iter().all(|row| row.parts[0].0 == Kind::Dim));
    // Nothing is pointed at: only the keys that need no row do anything.
    assert_eq!((open.model.selected.clone(), shown.pointed), (None, None));
    assert_eq!(open.model.hint(), KEYS);
    for key in ["g", "t", "b", "a", "-", "Down", "Up", "y", "Enter"] {
        assert_eq!(open.press(key), vec![], "{key}");
        assert_eq!(open.model.entry, None, "{key}");
    }
}

// THE FAULTS THIS CATCHES: a list the cursor skips, a key bar that says another row's keys, more than one line
// marked, a mouse press that points at another row than the one under it.
#[test]
fn the_cursor_moves_through_every_row_of_the_three_lists_and_the_key_bar_says_what_each_takes() {
    let mut open = Open::new(typical());
    assert_eq!(open.press("Up"), vec![]);
    let rows = [
        (Target::Owned(3), "#3   @alice", "g give   b burn   "),
        (
            Target::Owned(5),
            "#5   @alice   → @bob  waiting",
            "t take back   ",
        ),
        (Target::Offered(9), "#9   @bob   from @bob", "a accept   "),
        (Target::Issuer("carol".to_string()), "@carol", "- stop   "),
    ];
    for (target, line, keys) in &rows {
        assert_eq!(open.model.selected.as_ref(), Some(target));
        assert_eq!(open.pointed(), *line);
        assert_eq!(open.model.hint(), format!("{keys}{KEYS}"));
        assert_eq!(open.press("Down"), vec![]);
    }
    // (Down on the last row stays there.)
    assert_eq!(open.pointed(), "@carol");
    // k and j are the arrows.
    assert_eq!(open.press("k"), vec![]);
    assert_eq!(open.model.selected, Some(Target::Offered(9)));
    assert_eq!(open.press("j"), vec![]);
    assert_eq!(open.pointed(), "@carol");
    // Each row says its place to the mouse, in the order drawn; a press there points at it.
    let shown = lines(&open.model);
    let hits: Vec<(String, String)> = shown
        .body
        .iter()
        .filter_map(|row| Some((row.hit.clone()?, row.text())))
        .collect();
    let places: Vec<&str> = hits.iter().map(|(hit, _)| hit.as_str()).collect();
    assert_eq!(places, ["row:0", "row:1", "row:2", "row:3"]);
    assert!(hits[2].1.contains("#9"), "{hits:?}");
    assert_eq!(open.press("row:1"), vec![]);
    assert_eq!(open.model.selected, Some(Target::Owned(5)));
    // The line pointed at is the one the screen says is (what `window` keeps in sight).
    let shown = lines(&open.model);
    assert_eq!(
        shown.body[shown.pointed.unwrap()].text(),
        " ▸ #5   @alice   → @bob  waiting"
    );
    // Moving asked the plugin for nothing.
    assert!(open.calls.is_empty() && open.host.submitted.is_empty());
    // Esc and q leave: the client is told, and the plugin is asked nothing.
    for key in ["Esc", "q"] {
        assert_eq!(open.press(key), vec![Ask::Leave]);
    }
    assert!(intent(&api::api::Proxy(Packed), &Ask::Leave).is_none());
}

#[test]
fn the_cursor_stays_on_its_row_when_the_lists_change_under_it() {
    let mut open = Open::new(typical());
    open.point_at(Target::Owned(5));
    // NFT 3 is burned elsewhere: the row pointed at is still NFT 5, now the first.
    open.host.chain(|node| vec![node.burn(3)]);
    open.pushed();
    assert_eq!(
        (open.model.selected.clone(), open.model.at),
        (Some(Target::Owned(5)), 0)
    );
    assert_eq!(open.pointed(), "#5   @alice   → @bob  waiting");
    // bob accepts NFT 5: it is no longer listed, and the row now at its place is pointed at.
    open.host.chain(|node| vec![node.debit(5)]);
    open.pushed();
    assert!(open.has("   None"), "{:#?}", open.text());
    assert_eq!(open.model.selected, Some(Target::Offered(9)));
    assert_eq!(open.pointed(), "#9   @bob   from @bob");
}

// THE FAULTS THIS CATCHES: `n` sending another intent than `mint`; the answer's `pending` not marked, or marked when
// the chain has said.
#[test]
fn n_makes_a_new_nft_which_shows_as_sending_until_the_chain_gives_it_its_id() {
    let mut open = Open::new(typical());
    open.host.hold_transactions = true;
    // (Whatever is pointed at.)
    open.point_at(Target::Issuer("carol".to_string()));
    let before = open.text();
    let asks = open.press("n");
    assert_eq!(asks, vec![Ask::Mint]);
    assert_eq!(open.said(), (SENDING.to_string(), Kind::Good));
    let request = open.send(&asks[0]);
    // ONE call of the plugin, `mint`, which made one transaction of the service's `mint`.
    assert_eq!(open.calls, [("mint", psio::to_pssz(&()))]);
    assert_eq!((open.host.submitted.len(), open.action()), (1, "mint"));
    // The plugin's answer includes what the chain has not said: the title says so. Its id is the service's to
    // give, so no row is invented.
    assert_eq!(open.text()[0], "Nifty   @alice   (sending…)");
    assert_eq!(open.text()[1..11], before[1..11]);
    // The chain's word: the NFT, and the mark is gone.
    open.host.chain(|node| vec![node.mint(11, "alice")]);
    open.pushed();
    assert_eq!(
        open.text()[..5],
        text(&[
            "Nifty   @alice",
            "",
            "Yours  3",
            "   #3    @alice",
            "   #5    @alice   → @bob  waiting",
        ])
    );
    assert!(open.has("   #11   @alice"), "{:#?}", open.text());
    open.host.applied();
    open.answered(Ask::Mint, request);
    assert_eq!(open.said(), ("Made.".to_string(), Kind::Good));
    assert_eq!(open.calls.len(), 1);
}

// THE FAULTS THIS CATCHES: `g` giving another NFT than the one pointed at, to another account, or without its memo;
// a key that is a letter of the name or the memo taken as a command; a memo longer than the plugin takes.
#[test]
fn g_asks_for_an_account_and_a_memo_and_gives_the_nft_pointed_at() {
    let mut open = Open::new(typical());
    open.host.hold_transactions = true;
    assert_eq!(open.press("g"), vec![]);
    assert_eq!(open.model.hint(), GIVE_KEYS);
    assert_eq!(
        open.foot(),
        text(&["", "  Give #3", "    To     ", "    Memo      0/80", "  "])
    );
    // The text cursor is in the field typed into: the name's.
    assert_eq!(lines(&open.model).cursor, Some((11, 2)));
    // Enter with no name sends nothing; the field waits.
    assert_eq!(open.press("Enter"), vec![]);
    assert_eq!(open.model.hint(), GIVE_KEYS);
    open.type_in("carol");
    assert_eq!(open.press("Tab"), vec![]);
    // (Letters that are keys of the lists are letters here.)
    open.type_in("for you: n+b-q?");
    assert_eq!(open.press("Backspace"), vec![]);
    assert_eq!(
        open.foot(),
        text(&[
            "",
            "  Give #3",
            "    To     carol",
            "    Memo   for you: n+b-q   14/80",
            "  ",
        ])
    );
    assert_eq!(lines(&open.model).cursor, Some((25, 3)));
    // What is typed is no account the program named: it is not drawn as one.
    assert_eq!(open.names().len(), 7);
    let asks = open.press("Enter");
    assert_eq!(
        asks,
        vec![Ask::Give {
            id: 3,
            to: "carol".to_string(),
            memo: "for you: n+b-q".to_string(),
        }]
    );
    assert_eq!(open.model.entry, None);
    let request = open.send(&asks[0]);
    // ONE call of the plugin: `give`, of NFT 3, to the name typed, with the memo typed.
    let args = (3u32, "carol".to_string(), "for you: n+b-q".to_string());
    assert_eq!(open.calls, [("give", psio::to_pssz(&args))]);
    assert_eq!((open.host.submitted.len(), open.action()), (1, "transfer"));
    assert_eq!(open.host.typed, ["carol"]);
    // At once, from the plugin's answer: on offer to carol, not yet confirmed.
    let offered = [
        "",
        "Yours  2",
        " ▸ #3   @alice   → @carol  waiting",
        "   #5   @alice   → @bob  waiting",
    ];
    assert_eq!(open.text()[0], "Nifty   @alice   (sending…)");
    assert_eq!(open.text()[1..5], text(&offered));
    // The chain's word.
    open.host.chain(|node| node.transfer(3, "carol"));
    open.pushed();
    assert_eq!(open.text()[0], "Nifty   @alice");
    assert_eq!(open.text()[1..5], text(&offered));
    open.host.applied();
    open.answered(asks[0].clone(), request);
    assert_eq!(open.said(), ("Sent.".to_string(), Kind::Good));

    // Esc lets go of what was typed: nothing is sent. (Of an NFT that is not on offer: one made since.)
    open.host.chain(|node| vec![node.mint(11, "alice")]);
    open.pushed();
    open.point_at(Target::Owned(11));
    assert_eq!(open.press("g"), vec![]);
    open.type_in("dave");
    assert_eq!(open.press("Esc"), vec![]);
    assert_eq!((open.model.entry.clone(), open.calls.len()), (None, 1));
    // A memo stops at the 80 bytes the plugin takes, whole characters only; a name is not counted.
    assert_eq!(MEMO_BYTES, 80);
    assert_eq!(open.press("g"), vec![]);
    open.type_in(&"n".repeat(90));
    assert_eq!(open.press("Tab"), vec![]);
    open.type_in(&"é".repeat(39));
    open.type_in("xyz€");
    let Some(Entry::Give { id, fields, .. }) = open.model.entry.clone() else {
        panic!("the fields: {:?}", open.model.entry);
    };
    assert_eq!((id, fields[0].len()), (11, 90));
    assert_eq!(fields[1], format!("{}xy", "é".repeat(39)));
    assert_eq!(fields[1].len(), 80);
    assert!(open.foot()[3].ends_with("   80/80"), "{:#?}", open.foot());
}

// THE FAULT THIS CATCHES: `g` opening its field, or sending something, for an NFT that is on offer already. (The
// service refuses a second offer of an NFT that is on offer: the key could only ever be refused.)
#[test]
fn g_does_nothing_on_an_nft_that_is_on_offer_and_the_key_bar_does_not_offer_it() {
    let mut open = Open::new(typical());
    open.point_at(Target::Owned(5));
    assert_eq!(open.pointed(), "#5   @alice   → @bob  waiting");
    let before = open.text();
    // g: no field is opened, nothing is said, nothing is sent.
    assert_eq!(open.press("g"), vec![]);
    assert_eq!(open.model.entry, None);
    assert_eq!(open.text(), before);
    // What is typed next is not typed into a field: a name and Enter give nothing away.
    assert_eq!(open.press("d"), vec![]);
    assert_eq!(open.press("Enter"), vec![]);
    assert_eq!(open.model.entry, None);
    assert!(open.calls.is_empty() && open.host.submitted.is_empty());
    // The key bar of that row: taking the offer back, and neither giving nor burning.
    assert_eq!(open.model.hint(), format!("t take back   {KEYS}"));
    // Once the offer is taken back the NFT can be given again: the key is offered, and opens its field.
    open.host.chain(|node| vec![node.uncredit(5)]);
    open.pushed();
    assert_eq!(open.pointed(), "#5   @alice");
    assert_eq!(open.model.hint(), format!("g give   b burn   {KEYS}"));
    assert_eq!(open.press("g"), vec![]);
    assert!(
        matches!(open.model.entry, Some(Entry::Give { id: 5, .. })),
        "{:?}",
        open.model.entry
    );
}

// THE FAULTS THIS CATCHES: `t` sending another intent than `take_back`, or for another NFT; `t` doing something on
// an NFT that is not on offer.
#[test]
fn t_takes_back_the_offer_of_the_nft_pointed_at_and_only_one_that_is_on_offer() {
    let mut open = Open::new(typical());
    open.host.hold_transactions = true;
    // NFT 3 is not on offer: nothing to take back.
    assert_eq!(open.press("t"), vec![]);
    open.point_at(Target::Owned(5));
    let asks = open.press("t");
    assert_eq!(asks, vec![Ask::TakeBack { id: 5 }]);
    let request = open.send(&asks[0]);
    assert_eq!(
        open.calls,
        [("take_back", psio::to_pssz(&(5u32, String::new())))]
    );
    assert_eq!((open.host.submitted.len(), open.action()), (1, "uncredit"));
    assert_eq!(open.text()[0], "Nifty   @alice   (sending…)");
    assert_eq!(open.pointed(), "#5   @alice");
    open.host.chain(|node| vec![node.uncredit(5)]);
    open.pushed();
    assert_eq!(open.text()[0], "Nifty   @alice");
    assert_eq!(open.pointed(), "#5   @alice");
    // The key bar follows what the row is now.
    assert_eq!(open.model.hint(), format!("g give   b burn   {KEYS}"));
    open.host.applied();
    open.answered(asks[0].clone(), request);
    assert_eq!(open.said(), ("Taken back.".to_string(), Kind::Good));
}

// THE FAULTS THIS CATCHES: an NFT destroyed by one key; `y` burning another NFT; an NFT on offer offered to burn.
#[test]
fn b_burns_only_after_y_and_only_an_nft_that_is_not_on_offer() {
    let mut open = Open::new(typical());
    open.host.hold_transactions = true;
    // Any key but `y` lets go of it: nothing is sent, and the key does nothing else (no new NFT, no leaving).
    for key in ["Enter", "n", "Y", "Esc", "b", "q"] {
        assert_eq!(open.press("b"), vec![]);
        assert_eq!(
            open.said(),
            ("Burn #3? It cannot be undone.".to_string(), Kind::Warn)
        );
        assert_eq!(open.model.hint(), BURN_KEYS);
        assert_eq!(open.press(key), vec![], "{key}");
        assert_eq!(open.said(), (NOT_BURNED.to_string(), Kind::Good));
        assert_eq!(open.model.entry, None);
    }
    assert!(open.calls.is_empty() && open.host.submitted.is_empty());
    assert_eq!(open.text()[..11], text(&TYPICAL)[..11]);
    // b, then y.
    assert_eq!(open.press("b"), vec![]);
    let asks = open.press("y");
    assert_eq!(asks, vec![Ask::Burn { id: 3 }]);
    let request = open.send(&asks[0]);
    assert_eq!(open.calls, [("burn", psio::to_pssz(&(3u32,)))]);
    assert_eq!((open.host.submitted.len(), open.action()), (1, "burn"));
    assert_eq!(
        open.text()[..4],
        text(&[
            "Nifty   @alice   (sending…)",
            "",
            "Yours  1",
            " ▸ #5   @alice   → @bob  waiting",
        ])
    );
    open.host.chain(|node| vec![node.burn(3)]);
    open.pushed();
    assert_eq!(open.text()[0], "Nifty   @alice");
    open.host.applied();
    open.answered(asks[0].clone(), request);
    assert_eq!(open.said(), ("Burned.".to_string(), Kind::Good));
    // NFT 5 is on offer: b asks nothing, and y alone does nothing.
    assert_eq!(open.model.selected, Some(Target::Owned(5)));
    assert_eq!(open.press("b"), vec![]);
    assert_eq!(open.model.entry, None);
    assert_eq!(open.press("y"), vec![]);
    assert_eq!(open.calls.len(), 1);
}

#[test]
fn what_is_asked_about_an_nft_is_let_go_of_when_the_nft_is_no_longer_the_accounts() {
    let mut open = Open::new(typical());
    assert_eq!(open.press("b"), vec![]);
    assert_eq!(open.model.entry, Some(Entry::Burn(3)));
    // NFT 3 is burned elsewhere meanwhile: y burns nothing.
    open.host.chain(|node| vec![node.burn(3)]);
    open.pushed();
    assert_eq!(open.model.entry, None);
    assert_eq!(open.press("y"), vec![]);
    assert!(open.host.submitted.is_empty());
}

// THE FAULTS THIS CATCHES: `a` sending another intent than `take`, or for another NFT; `a` doing something on a row
// of another list.
#[test]
fn a_accepts_the_nft_offered_that_is_pointed_at() {
    let mut open = Open::new(typical());
    open.host.hold_transactions = true;
    // On an NFT of the account's own there is nothing to accept.
    assert_eq!(open.press("a"), vec![]);
    open.point_at(Target::Offered(9));
    let asks = open.press("a");
    assert_eq!(asks, vec![Ask::Take { id: 9 }]);
    let request = open.send(&asks[0]);
    assert_eq!(
        open.calls,
        [("take", psio::to_pssz(&(9u32, String::new())))]
    );
    assert_eq!((open.host.submitted.len(), open.action()), (1, "debit"));
    assert_eq!(open.text()[0], "Nifty   @alice   (sending…)");
    open.host.chain(|node| vec![node.debit(9)]);
    open.pushed();
    assert_eq!(
        open.text()[..9],
        text(&[
            "Nifty   @alice",
            "",
            "Yours  3",
            "   #3   @alice",
            "   #5   @alice   → @bob  waiting",
            // (The row that is now at the place pointed at.)
            " ▸ #9   @bob",
            "",
            "Offered to you",
            "   None",
        ])
    );
    open.host.applied();
    open.answered(asks[0].clone(), request);
    assert_eq!(open.said(), ("Accepted.".to_string(), Kind::Good));
}

// THE FAULTS THIS CATCHES: `+` turning an issuer off, or `-` on; `-` stopping another issuer than the one pointed
// at; `-` doing something on a row that is no issuer.
#[test]
fn plus_adds_an_issuer_to_accept_at_once_and_minus_stops_the_one_pointed_at() {
    let mut open = Open::new(typical());
    // (An NFT is pointed at: - stops nothing there; + is there everywhere.)
    assert_eq!(open.press("-"), vec![]);
    assert_eq!(open.press("+"), vec![]);
    assert_eq!(open.model.hint(), ISSUER_KEYS);
    assert_eq!(
        open.foot(),
        text(&["", "  Accept at once the NFTs of   ", "  "])
    );
    assert_eq!(lines(&open.model).cursor, Some((31, 1)));
    assert_eq!(open.press("Enter"), vec![]);
    open.type_in("bobn-");
    assert_eq!(open.press("Backspace"), vec![]);
    assert_eq!(open.press("Backspace"), vec![]);
    assert_eq!(open.foot()[1], "  Accept at once the NFTs of   bob");
    let asks = open.press("Enter");
    assert_eq!(
        asks,
        vec![Ask::AutoAccept {
            issuer: "bob".to_string(),
            on: true,
        }]
    );
    open.run(asks);
    assert_eq!(
        open.calls,
        [("set_auto_accept", psio::to_pssz(&("bob".to_string(), true)))]
    );
    assert_eq!(
        (open.host.submitted.len(), open.action()),
        (1, "setAutoDebit")
    );
    assert_eq!(open.said(), ("Added.".to_string(), Kind::Good));
    // (Applied, and the chain has yet to say: bob is listed, as not confirmed.)
    assert_eq!(open.text()[0], "Nifty   @alice   (sending…)");
    open.host.chain(|node| node.set_auto("alice", "bob", true));
    open.pushed();
    // (In the plugin's order: by the accounts' numbers.)
    assert_eq!(
        open.text()[8..],
        text(&[
            "",
            "Accept at once  2",
            "   @carol",
            "   @bob",
            "",
            "  Added."
        ])
    );
    // - on carol's row stops carol's, and nobody else's.
    open.point_at(Target::Issuer("carol".to_string()));
    let asks = open.press("-");
    assert_eq!(
        asks,
        vec![Ask::AutoAccept {
            issuer: "carol".to_string(),
            on: false,
        }]
    );
    open.run(asks);
    assert_eq!(
        open.calls[1],
        (
            "set_auto_accept",
            psio::to_pssz(&("carol".to_string(), false))
        )
    );
    assert_eq!(
        (open.host.submitted.len(), open.action()),
        (2, "setAutoDebit")
    );
    open.host
        .chain(|node| node.set_auto("alice", "carol", false));
    open.pushed();
    assert_eq!(
        open.text()[8..],
        text(&["", "Accept at once  1", " ▸ @bob", "", "  Stopped."])
    );
    // Esc lets go of a name typed.
    assert_eq!(open.press("+"), vec![]);
    open.type_in("dave");
    assert_eq!(open.press("Esc"), vec![]);
    assert_eq!((open.model.entry.clone(), open.calls.len()), (None, 2));
}

// THE FAULTS THIS CATCHES: a refusal reworded, or swallowed; a refusal shown as if it were done.
#[test]
fn a_refusal_is_said_on_one_line_as_the_plugin_worded_it() {
    let mut open = Open::new(typical());
    // A name that is no account: the plugin refuses before anything is sent.
    assert_eq!(open.press("g"), vec![]);
    open.type_in("zed");
    let asks = open.press("Enter");
    open.run(asks);
    assert_eq!(
        open.said(),
        ("zed is not an account".to_string(), Kind::Bad)
    );
    assert!(open.host.submitted.is_empty());
    assert_eq!(open.text()[..11], text(&TYPICAL)[..11]);
    // The same of an issuer.
    assert_eq!(open.press("+"), vec![]);
    // (Opening a field clears what was said.)
    assert_eq!(open.said(), (String::new(), Kind::Good));
    open.type_in("Zed");
    let asks = open.press("Enter");
    open.run(asks);
    assert_eq!(
        open.said(),
        ("Zed is not an account".to_string(), Kind::Bad)
    );
    // The chain refuses what was sent: its words, and what the plugin answers again is what is shown.
    open.host.hold_transactions = true;
    open.point_at(Target::Offered(9));
    let asks = open.press("a");
    let request = open.send(&asks[0]);
    assert_eq!(open.text()[0], "Nifty   @alice   (sending…)");
    open.host.refused("chain: the nft service said no");
    open.answered(asks[0].clone(), request);
    assert_eq!(
        open.said(),
        ("the nft service said no".to_string(), Kind::Bad)
    );
    assert_eq!(open.pointed(), "#9   @bob   from @bob");
    assert_eq!(
        unmarked(&open.text()[..11]),
        unmarked(&text(&TYPICAL)[..11])
    );
    // Words of more than one line are said on one.
    open.model
        .heard(Ask::Mint, Err("no room\nfor it".to_string()));
    assert_eq!(open.said(), ("no room for it".to_string(), Kind::Bad));
    assert_eq!(open.foot().len(), 2);
}

// THE FAULT THIS CATCHES: the "not live" line missing while the node sends the plugin no events, or there while it
// does.
#[test]
fn the_view_says_it_is_not_updating_by_itself_only_while_the_answer_says_so() {
    assert_eq!(
        NOT_FOLLOWED,
        "Not updating by itself right now. It refreshes when you open this view or do something."
    );
    let note = format!("  {NOT_FOLLOWED}");
    let mut host = typical();
    host.hold_subscriptions = true;
    let mut open = Open::new(host);
    // (Not answered before the subscription is.)
    assert_eq!(open.text(), text(&["Nifty", "", "   …", "", "  "]));
    // The node is full: it answers the subscription's query and ends it.
    open.host.answer_subscription();
    open.host.end_subscription(kind::NO_PLACE);
    open.pushed();
    // Under the title, in the dim style; the lists are shown as ever.
    let mut expected = text(&TYPICAL);
    expected.insert(1, note.clone());
    assert_eq!(open.text(), expected);
    assert_eq!(lines(&open.model).head[1].parts[0].0, Kind::Dim);
    // The node follows again: the line is gone.
    open.host.follow_begins();
    open.pushed();
    assert_eq!(open.text(), text(&TYPICAL));
}

// THE FAULT THIS CATCHES: lists that are cut shown as if they were whole, or whole lists said to be cut.
#[test]
fn lists_that_are_cut_say_so_in_one_line() {
    let cut = "  Lists are cut at 1000.";
    // (Lists that are whole: no such line, `the_screen_is_three_lists_of_what_the_plugin_answers`.)
    assert!(!TYPICAL.contains(&cut));
    // A node that gives one row of each list: alice has two NFTs.
    let mut host = typical();
    host.node.most = 1;
    let open = Open::new(host);
    assert_eq!(open.foot(), text(&["", cut, "  "]));
    assert_eq!(lines(&open.model).foot[1].parts[0].0, Kind::Dim);
    assert!(open.has("Yours  1"), "{:#?}", open.text());
}

// THE FAULTS THIS CATCHES: an account shown as the text of its number, or its name written without the helper; the
// host asked for a name the view could have been given; who made an NFT shown as who offers it; the columns of a
// list out of line where names differ in length.
#[test]
fn an_account_whose_name_is_hashed_is_shown_by_the_spelling_the_host_gives() {
    the_names_are_what_the_tests_take_them_for();
    assert_eq!(HASHED, "tkbznonku");
    let mut host = Host::start();
    let node = &mut host.node;
    // 4: the hashed account's, offered to alice. 6: alice's, on offer to it. 7: bob made it, alice owns it and
    // offers it to carol. 8: carol made it, bob owns it and offers it to alice. And alice accepts the hashed
    // account's NFTs at once.
    node.mint(4, HASHED);
    node.credit(4, "alice");
    node.mint(6, "alice");
    node.credit(6, HASHED);
    node.mint(7, "bob");
    node.credit(7, "alice");
    node.debit(7);
    node.credit(7, "carol");
    node.mint(8, "carol");
    node.credit(8, "bob");
    node.debit(8);
    node.credit(8, "alice");
    node.set_auto("alice", HASHED, true);
    let mut open = Open::new(host);
    assert_eq!(
        open.text(),
        text(&[
            "Nifty   @alice",
            "",
            "Yours  2",
            " ▸ #6   @alice   → @tkbznonku  waiting",
            "   #7   @bob     → @carol  waiting",
            "",
            "Offered to you  2",
            "   #4   @tkbznonku   from @tkbznonku",
            "   #8   @carol       from @bob",
            "",
            "Accept at once  1",
            "   @tkbznonku",
            "",
            "  ",
        ])
    );
    assert_eq!(
        open.names(),
        [
            "@alice",
            "@alice",
            "@tkbznonku",
            "@bob",
            "@carol",
            "@tkbznonku",
            "@tkbznonku",
            "@carol",
            "@bob",
            "@tkbznonku"
        ]
    );
    // The text of its number is nowhere on the screen, and the host was asked for its name once, by the plugin.
    let numbered = written(account(HASHED));
    assert!(numbered.starts_with('#'));
    assert!(
        !open.text().iter().any(|line| line.contains(&numbered)),
        "{:#?}",
        open.text()
    );
    assert_eq!(open.host.name_calls, [vec![number(HASHED)]]);
    // Stopping it sends back the text the row is listed as, which is how the plugin takes the row to stop: it
    // is that row's issuer, and nobody is asked whose name it is.
    open.point_at(Target::Issuer(HASHED.to_string()));
    let asks = open.press("-");
    open.run(asks);
    assert_eq!(
        open.calls,
        [(
            "set_auto_accept",
            psio::to_pssz(&(HASHED.to_string(), false))
        )]
    );
    assert!(open.host.typed.is_empty(), "{:?}", open.host.typed);
    assert_eq!(open.action(), "setAutoDebit");
    assert_eq!(open.said(), ("Stopped.".to_string(), Kind::Good));
    open.host
        .chain(|node| node.set_auto("alice", HASHED, false));
    open.pushed();
    assert_eq!(
        open.text()[9..],
        text(&["", "Accept at once", "   None", "", "  Stopped."])
    );
}

#[test]
fn the_account_signed_in_is_named_in_the_title_as_it_is_signed_in() {
    // An account whose own name is hashed.
    let open = Open::new(Host::start_as(HASHED));
    assert_eq!(open.text()[0], "Nifty   @tkbznonku");
    assert_eq!(open.names(), ["@tkbznonku"]);
    assert!(open.host.name_calls.is_empty());
}

#[test]
fn nobody_signed_in_is_told_to_sign_in() {
    // One dim line, and no list.
    let open = Open::new(Host::start_as(""));
    assert_eq!(
        open.text(),
        text(&["Nifty", "", &format!("   {SIGN_IN}"), "", "  "])
    );
    assert_eq!(lines(&open.model).body[1].parts[0].0, Kind::Dim);
    assert_eq!(open.model.hint(), KEYS);
}

#[test]
fn the_help_panel_says_what_the_words_mean_in_at_most_six_lines() {
    let mut open = Open::new(typical());
    for key in ["?", "i"] {
        let before = lines(&open.model);
        assert_eq!(open.press(key), vec![]);
        assert_eq!(open.model.hint(), HELP_KEYS);
        let shown = lines(&open.model);
        // The lists stay; the panel is under them.
        assert_eq!((&shown.head, &shown.body), (&before.head, &before.body));
        let panel: Vec<String> = shown.foot[1..].iter().map(|row| row.text()).collect();
        assert!(panel.len() <= 6, "{panel:#?}");
        // What each line is about: its first column.
        let about: Vec<&str> = panel.iter().map(|line| line[..19].trim()).collect();
        assert_eq!(
            about,
            ["Offer", "Accept", "Take back", "Accept at once", "Burn"]
        );
        // (Each fits a terminal of 80 columns.)
        assert!(panel.iter().all(|l| l.chars().count() <= 80), "{panel:#?}");
        // Any key closes it and does nothing else.
        assert_eq!(open.press("n"), vec![]);
        assert_eq!(lines(&open.model), before);
    }
    assert!(open.calls.is_empty() && open.host.submitted.is_empty());
}

// THE FAULT THIS CATCHES: a cursor that leaves the screen in a long list, or what is being typed and what was said
// pushed off the screen by it.
#[test]
fn a_long_list_is_scrolled_so_that_the_row_pointed_at_and_the_foot_stay_in_sight() {
    let mut host = Host::start();
    for id in 1..=40 {
        host.node.mint(id, "alice");
    }
    let mut open = Open::new(host);
    // A screen with room for all of it shows all of it.
    let shown = lines(&open.model);
    assert_eq!(window(&shown, 0, 80), (0, shown.body.len()));
    // Twelve lines: the title, nine lines of the lists, the two of the foot.
    let (height, mut offset) = (12, 0);
    let mut firsts = Vec::new();
    for id in 1..=40u32 {
        let shown = lines(&open.model);
        let (first, count) = window(&shown, offset, height);
        assert_eq!(shown.head.len() + count + shown.foot.len(), height);
        let at = shown.pointed.expect("a row is pointed at");
        assert!(first <= at && at < first + count, "{id}: {first} {at}");
        assert_eq!(
            shown.body[at].text(),
            format!(" ▸ {:<6}@alice", format!("#{id}"))
        );
        firsts.push(first);
        offset = first;
        assert_eq!(open.press("Down"), vec![]);
    }
    // At the top the list's heading is in sight; the lists move only when the row would leave.
    assert_eq!(firsts[..7], [0; 7]);
    assert_eq!(firsts[7..10], [1, 2, 3]);
    // Back up: the heading of the list comes back with its first row.
    for _ in 0..40 {
        open.press("Up");
        offset = window(&lines(&open.model), offset, height).0;
    }
    assert_eq!(offset, 0);
    // A field typed into takes its lines from the lists, and is whole.
    assert_eq!(open.press("g"), vec![]);
    let shown = lines(&open.model);
    let (first, count) = window(&shown, offset, height);
    assert_eq!((first, count, shown.foot.len()), (0, 6, 5));
}

// THE FAULTS THIS CATCHES: an answer that could not be read shown as an empty account; the lists dropped when one
// answer fails.
#[test]
fn an_answer_that_cannot_be_read_is_said_in_words_and_what_was_shown_stays() {
    let mut open = Open::new(typical());
    // The plugin has another schema than the view was built for.
    let mut other = queries::mine::Variables {}.request().unwrap();
    other[0] ^= 1;
    let query = open.host.open("nft", VIEW, other);
    let item = open.host.last(query);
    open.model.mine(Ok(item));
    assert_eq!(open.said(), (UPDATED.to_string(), Kind::Bad));
    assert_eq!(open.text()[..11], text(&TYPICAL)[..11]);
    // The query ended.
    open.model.mine(Err("the query ended".to_string()));
    assert_eq!(open.said(), ("the query ended".to_string(), Kind::Bad));
    assert_eq!(open.text()[..11], text(&TYPICAL)[..11]);
}

#[test]
fn a_query_the_plugin_ends_is_said_with_the_plugins_reason() {
    // The service refuses the account's NFTs: the query ends with the plugin's reason, said on the one line.
    let mut host = typical();
    host.node.refuses = true;
    let open = Open::new(host);
    let (why, kind) = open.said();
    assert_eq!(kind, Kind::Bad);
    assert!(why.contains("permission denied"), "{why}");
    assert_eq!(open.text()[..3], text(&["Nifty", "", "   …"]));
}
