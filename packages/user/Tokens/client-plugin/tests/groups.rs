//! One token's balances in three groups (`show::groups`), and the three
//! figures of a token in the list (`show::token_figures`): the grouping
//! and every kind of row, as functions of the rows read. What every view
//! must show of the same states is in tests/view-cases.json (`groups`,
//! `figures`), made from the same cases (tests/group_cases).

mod group_cases;

use group_cases::{cases, Case, ME};
use tokens_client_plugin::api::{self, between, claim, draft as kind, group, row};

fn the(name: &str) -> Case {
    cases()
        .into_iter()
        .find(|c| c.name.starts_with(name))
        .unwrap_or_else(|| panic!("no case {name:?}"))
}

fn labels(actions: &[api::RowAction]) -> Vec<&str> {
    actions.iter().map(|a| a.label.as_str()).collect()
}

fn row_of<'a>(group: &'a api::Group, party: &str) -> &'a api::GroupRow {
    group
        .rows
        .iter()
        .find(|r| r.party == party)
        .unwrap_or_else(|| {
            panic!(
                "no row of {party} in {:?}",
                group.rows.iter().map(|r| &r.party).collect::<Vec<_>>()
            )
        })
}

fn marks(row: &api::GroupRow) -> Vec<&str> {
    row.marks.iter().map(|m| m.text.as_str()).collect()
}

#[test]
fn the_layout_its_owner_approved_a_new_accounts_three_groups() {
    let g = the("a new account").groups();
    assert_eq!(g.title, "psi");
    assert!(!g.accepted);
    // YOURS: nothing yet, and always shown; no rows without a sub-account.
    assert_eq!(
        (
            g.yours.id.as_str(),
            g.yours.heading.as_str(),
            g.yours.total.as_str()
        ),
        (group::YOURS, "YOURS", "0.0000")
    );
    assert!(g.yours.rows.is_empty() && g.yours.empty.is_empty() && g.yours.role.is_empty());
    assert_eq!(g.balance.figure, "0.0000");
    // HELD FOR YOU: the welcome under genesis, then fuel under vserver.
    let h = &g.held_for_you;
    assert_eq!(
        (
            h.heading.as_str(),
            h.role.as_str(),
            h.party_heading.as_str(),
            h.name_heading.as_str(),
            h.amount_heading.as_str()
        ),
        (
            "HELD FOR YOU",
            "(yours, kept by someone else)",
            "Kept by",
            "Name",
            "Amount"
        )
    );
    assert_eq!(
        h.rows
            .iter()
            .map(|r| (r.party.as_str(), r.name.as_str(), r.figure.as_str()))
            .collect::<Vec<_>>(),
        [
            ("genesis", "Welcome · waiting", "100.0000"),
            ("vserver", "Fuel", "122.4500")
        ]
    );
    assert_eq!(h.total, "222.4500");
    let welcome = &h.rows[0];
    assert_eq!(welcome.what, row::WAITING);
    assert_eq!(
        labels(&welcome.actions),
        ["Accept psi's terms to claim", "Send back"]
    );
    let accept = &welcome.actions[0];
    assert!(accept.primary && accept.form);
    assert_eq!(
        (
            accept.draft.kind.as_str(),
            accept.draft.option.as_str(),
            accept.draft.account.as_str(),
            accept.draft.token
        ),
        (kind::ACCEPT, claim::TERMS, "genesis", 1)
    );
    // The draft has the tag as a person reads it (its number: 0xa1).
    assert_eq!(
        (accept.draft.tag.as_str(), welcome.address.tag),
        ("161", group_cases::WAITS_TAG)
    );
    assert_eq!(welcome.memo, "Welcome");
    // Fuel: what is credit and what waits, and who moves it. Nothing to
    // add it from: the account has no balance.
    let fuel = &h.rows[1];
    assert_eq!(fuel.what, row::FUEL);
    assert_eq!(fuel.note, "only @vserver moves it");
    assert_eq!(fuel.detail[0], "122.0000 is your credit with @vserver, which your transactions are charged to; 0.4500 waits in its escrow to be taken into the credit.");
    assert!(fuel.detail[1].starts_with(
        "It pays for this account's transactions and is not part of the balance you spend."
    ));
    assert!(fuel.actions.is_empty() && fuel.names == ["vserver"]);
    // HELD BY YOU FOR OTHERS: what was sent to bob and waits.
    let b = &g.held_by_you;
    assert_eq!(
        (
            b.heading.as_str(),
            b.role.as_str(),
            b.party_heading.as_str(),
            b.total.as_str()
        ),
        (
            "HELD BY YOU FOR OTHERS",
            "(theirs, kept by you)",
            "Belongs to",
            "25.0000"
        )
    );
    let sent = row_of(b, "bob");
    assert_eq!(
        (sent.name.as_str(), sent.figure.as_str()),
        ("Payment · waiting", "25.0000")
    );
    assert_eq!(labels(&sent.actions), ["Take back"]);
    assert_eq!(
        (
            sent.actions[0].draft.kind.as_str(),
            sent.actions[0].draft.account.as_str()
        ),
        (kind::CANCEL, "bob")
    );
    // What waits of a token not accepted, in one line.
    assert_eq!(
        g.to_claim,
        "100.0000 waiting from @genesis: accept psi's terms to claim it"
    );
    assert_eq!(g.names, ["genesis"]);
    assert!(g.more.is_empty() && g.notes.is_empty());
}

#[test]
fn an_empty_group_is_a_line_and_yours_always_has_its_total() {
    let g = the("a balance and nothing else").groups();
    assert!(g.accepted);
    assert_eq!(g.yours.total, "1,204.5000");
    assert_eq!(g.balance.figure, "1,204.5000");
    assert_eq!(marks(&g.balance), ["What others send waits for you"]);
    assert!(
        g.balance.more.is_empty(),
        "nothing is offered on one's own balance but to its token's issuer"
    );
    assert_eq!(
        (
            g.held_for_you.empty.as_str(),
            g.held_for_you.rows.len(),
            g.held_for_you.total.as_str()
        ),
        ("Nothing is held for you", 0, "0.0000")
    );
    assert_eq!(
        (g.held_by_you.empty.as_str(), g.held_by_you.rows.len()),
        ("You hold nothing for others", 0)
    );
    assert!(g.to_claim.is_empty());
}

#[test]
fn own_sub_accounts_are_rows_under_yours_and_in_its_total() {
    let g = the("sub-accounts of one's own").groups();
    assert_eq!(
        g.yours.total, "1,456.0000",
        "the balance and the three sub-accounts"
    );
    assert_eq!(
        g.balance.figure, "1,204.5000",
        "to spend: the balance alone"
    );
    let rows: Vec<(&str, &str, &str)> = g
        .yours
        .rows
        .iter()
        .map(|r| (r.what.as_str(), r.name.as_str(), r.figure.as_str()))
        .collect();
    assert_eq!(
        rows,
        [
            (row::BALANCE, "Balance", "1,204.5000"),
            // The user's own sub-accounts by their names.
            (row::SUB, "rent", "0.0000"),
            (row::SUB, "savings", "250.0000"),
            // (Within a type by the tag as it is shown: digits before letters.)
            // One whose tag is no name's code: called by its number.
            (row::SUB, "11495104353665842533", "1.0000"),
            (row::SUB, "spare", "0.5000"),
        ]
    );
    assert!(g.yours.rows.iter().all(|r| r.party.is_empty()));
    let savings = &g.yours.rows[2];
    assert_eq!(labels(&savings.actions), ["Put in", "Take out"]);
    assert_eq!(savings.actions[1].draft.kind, kind::MOVE);
    assert_eq!(marks(savings), ["You may withdraw", "Kept when empty"]);
    // The one called by its number is put into and taken out of by its
    // row, by its address: there is nothing to name.
    assert_eq!(g.yours.rows[1].address.name, "rent");
    let numbered = &g.yours.rows[3];
    assert_eq!(labels(&numbered.actions), ["Put in", "Take out"]);
    assert_eq!(numbered.actions[1].draft.kind, kind::MOVE);
    assert_eq!(numbered.actions[1].draft.from, numbered.address);
    assert_eq!(numbered.actions[1].draft.from.name, "");
    assert!(numbered.actions[1].draft.to.is_own());
    assert_eq!(labels(&savings.more), ["Place a standing order"]);
    assert!(
        g.held_for_you.rows.is_empty() && g.held_by_you.rows.is_empty(),
        "what one holds for oneself is one's own, once"
    );
}

#[test]
fn a_waiting_payment_is_claimed_accepted_with_its_terms_or_only_sent_back() {
    let g = the("a payment that waits for an account that accepted").groups();
    let waiting = row_of(&g.held_for_you, "bob");
    assert_eq!(labels(&waiting.actions), ["Claim", "Send back"]);
    assert_eq!(waiting.actions[0].draft.option, claim::CLAIM);
    assert_eq!(
        (
            waiting.actions[1].draft.kind.as_str(),
            waiting.actions[1].draft.option.as_str()
        ),
        (kind::DECLINE, claim::SEND_BACK)
    );
    // Its name begins with what its sender wrote, as written (a memo is
    // never a place where an account is marked); the memo is there whole.
    assert_eq!(waiting.name, "for lunch, thanks… · waiting");
    assert_eq!(waiting.memo, "for lunch, thanks @carol");
    assert!(!waiting.names.contains(&"carol".to_string()));
    assert!(
        g.to_claim.is_empty(),
        "accepted: what waits is claimed with a plain Claim"
    );

    // The issuer has rejected the account: nothing can be claimed.
    let g = the("a payment that waits, the issuer has rejected").groups();
    let waiting = row_of(&g.held_for_you, "bob");
    assert_eq!(labels(&waiting.actions), ["Send back"]);
    assert_eq!(
        waiting.note,
        "The issuer has rejected this account for psi: you cannot take this payment."
    );
    assert_eq!(g.to_claim, "5.0000 waiting from @bob: the issuer has rejected this account for psi, so it can only be sent back");

    // Two senders: the line names none; a long memo is cut in the name.
    let g = the("payments that wait from two senders").groups();
    assert_eq!(g.to_claim, "7.5000 waiting: accept psi's terms to claim it");
    assert_eq!(
        row_of(&g.held_for_you, "bob").name,
        "rent for December… · waiting"
    );
    assert_eq!(
        row_of(&g.held_for_you, "bob").memo,
        "rent for December and the deposit as agreed"
    );
    assert_eq!(row_of(&g.held_for_you, "carol").name, "Payment · waiting");
}

#[test]
fn fuel_says_what_is_credit_and_what_waits_in_the_escrow() {
    // All of it credit: the escrow was taken whole and has no row at the
    // token service; the account has it all the same.
    let g = the("fuel, all of it credit").groups();
    let fuel = row_of(&g.held_for_you, "vserver");
    assert_eq!(
        (fuel.name.as_str(), fuel.figure.as_str()),
        ("Fuel", "122.4500")
    );
    assert_eq!(
        fuel.detail[0],
        "All of it is your credit with @vserver, which your transactions are charged to."
    );
    assert_eq!(labels(&fuel.actions), ["Add fuel"]);
    let add = &fuel.actions[0].draft;
    assert_eq!(
        (
            add.kind.as_str(),
            add.option.as_str(),
            add.to.trustee.as_str(),
            add.to.beneficiary.as_str()
        ),
        (kind::BETWEEN, between::FUEL, "vserver", ME)
    );
    assert!(add.from.is_own());
    assert!(
        fuel.more.is_empty() && fuel.marks.is_empty(),
        "there is no row to mark or to place an order on"
    );
    assert_eq!(g.held_for_you.total, "122.4500");

    // Nobody told the view what the billing service holds: the figure is
    // the escrow's, and it is said that the credit is not in it.
    let g = the("fuel, the billing service has said nothing").groups();
    let fuel = row_of(&g.held_for_you, "vserver");
    assert_eq!(fuel.figure, "0.3000");
    assert_eq!(fuel.detail[0], "This is what waits in the escrow @vserver holds for you. Your credit with @vserver, which your transactions are charged to, is kept by @vserver itself and is not in this figure.");
    assert_eq!(fuel.note, "only @vserver moves it");
    assert_eq!(
        marks(fuel),
        ["Anyone may deposit"],
        "who alone withdraws is what the note says"
    );

    // What the billing service said of another token's fuel is not this token's.
    let other = Case {
        fuel: Some(api::FuelSaid {
            token: 2,
            credit: "9.0000".into(),
            waiting: "0.0000".into(),
        }),
        ..the("a balance and nothing else")
    };
    assert!(other.groups().held_for_you.rows.is_empty());
}

/// WHO BILLS IS THE NETWORK'S TO SAY: `show` names no account, and words
/// as fuel what THE ACCOUNT ITS ROWS' ANSWER NAMES holds under the fuel
/// kind, and nothing else. The fault this catches: an account written
/// into the wallet again (the base's `vserver`), which would call the
/// base's escrow "Fuel" on a network that bills through another account,
/// and call that network's fuel "Holding · type 31".
#[test]
fn fuel_is_what_the_account_the_network_names_holds_and_nothing_else() {
    let kind = tokens_client_plugin::logic::FUEL_KIND;
    let holding = format!("Holding · type {kind}");
    let rows = |g: &api::Groups| -> Vec<(String, String, String, bool)> {
        g.held_for_you
            .rows
            .iter()
            .map(|r| {
                (
                    r.party.clone(),
                    r.name.clone(),
                    r.figure.clone(),
                    r.what == row::FUEL,
                )
            })
            .collect()
    };
    let row = |party: &str, name: &str, figure: &str, fuel: bool| {
        (
            party.to_string(),
            name.to_string(),
            figure.to_string(),
            fuel,
        )
    };

    // A network that names `fuel`: its escrow is the fuel, with the
    // credit it said; the base's billing service's escrow of the same
    // kind is a holding as any other app's.
    let g = the("a network that names another billing service: fuel is").groups();
    assert_eq!(
        rows(&g),
        [
            row("fuel", "Fuel", "122.4500", true),
            row("vserver", &holding, "0.3000", false)
        ]
    );
    assert_eq!(g.held_for_you.total, "122.7500");
    let fuel = row_of(&g.held_for_you, "fuel");
    assert_eq!(fuel.note, "only @fuel moves it");
    assert_eq!(fuel.detail[0], "122.0000 is your credit with @fuel, which your transactions are charged to; 0.4500 waits in its escrow to be taken into the credit.");
    assert_eq!(fuel.names, ["fuel"]);
    assert_eq!(labels(&fuel.actions), ["Add fuel"]);
    let add = &fuel.actions[0].draft;
    assert_eq!(
        (
            add.kind.as_str(),
            add.option.as_str(),
            add.to.trustee.as_str(),
            add.to.beneficiary.as_str()
        ),
        (kind::BETWEEN, between::FUEL, "fuel", ME)
    );
    let base = row_of(&g.held_for_you, "vserver");
    assert!(
        base.detail.iter().all(|said| !said.contains("credit")),
        "nothing of a credit is said of an escrow that is not the fuel: {:?}",
        base.detail
    );
    assert!(
        base.actions.iter().all(|a| a.draft.option != between::FUEL),
        "{:?}",
        labels(&base.actions)
    );

    // The same network, the escrow taken whole into the credit: there is
    // no row at the token service, and the row the credit is shown in is
    // the NAMED account's.
    let g = the("a network that names another billing service, all of the fuel credit").groups();
    assert_eq!(rows(&g), [row("fuel", "Fuel", "122.4500", true)]);
    let fuel = row_of(&g.held_for_you, "fuel");
    assert_eq!(
        fuel.detail[0],
        "All of it is your credit with @fuel, which your transactions are charged to."
    );
    assert_eq!(
        (
            fuel.address.trustee.as_str(),
            fuel.address.beneficiary.as_str(),
            fuel.address.kind
        ),
        ("fuel", ME, kind)
    );

    // A network that names none: nothing is fuel. The escrow is a
    // holding, and a credit a page was told of is shown nowhere.
    let g = the("a network where nobody bills").groups();
    assert_eq!(rows(&g), [row("vserver", &holding, "0.3000", false)]);
    assert_eq!(g.held_for_you.total, "0.3000");

    // THE SAME ROWS, READ ON A NETWORK THAT NAMES THE OTHER ACCOUNT: which
    // of the two escrows is the fuel follows the network's answer alone.
    let turned = Case {
        bills: group_cases::BASE_BILLS,
        ..the("a network that names another billing service: fuel is")
    };
    assert_eq!(
        rows(&turned.groups()),
        [
            row("fuel", &holding, "0.4500", false),
            // (The credit that was said, and what waits in THIS escrow.)
            row("vserver", "Fuel", "122.3000", true)
        ]
    );
}

#[test]
fn an_apps_holding_offers_what_its_terms_allow_this_user() {
    let g = the("what apps hold for the account").groups();
    let h = &g.held_for_you;
    assert_eq!(
        h.rows
            .iter()
            .map(|r| (r.party.as_str(), r.name.as_str()))
            .collect::<Vec<_>>(),
        [
            ("bridge", "Holding · type 17"),
            // An app's tag is its number: the escrow's ticket 8, never the
            // word 8 is the code of.
            ("escrowapp", "Holding 8 · type 20"),
            ("exchange", "Holding · type 16")
        ]
    );
    // The beneficiary may withdraw: all of it at once by the row's own
    // button; adding to it and taking a part are the keeper's forms.
    let ticket = row_of(h, "escrowapp");
    assert_eq!(
        (ticket.address.tag, ticket.address.name.as_str()),
        (group_cases::TICKET_TAG, "")
    );
    let exchange = row_of(h, "exchange");
    assert_eq!(
        labels(&exchange.actions),
        ["Withdraw", "Deposit more", "Withdraw part"]
    );
    let all = &exchange.actions[0];
    assert!(all.primary && !all.form);
    assert_eq!(
        (
            all.draft.kind.as_str(),
            all.draft.account.as_str(),
            all.draft.type_text.as_str(),
            all.draft.amount.as_str()
        ),
        (kind::WITHDRAW, "exchange", "16", "12.5000")
    );
    assert_eq!(
        (
            exchange.actions[1].draft.kind.as_str(),
            exchange.actions[1].form
        ),
        (kind::DEPOSIT, true)
    );
    assert_eq!(
        (
            exchange.actions[2].draft.kind.as_str(),
            exchange.actions[2].draft.amount.as_str(),
            exchange.actions[2].form
        ),
        (kind::WITHDRAW, "", true)
    );
    assert!(exchange.note.is_empty());
    assert_eq!(
        marks(exchange),
        ["You and @exchange may withdraw", "Kept when empty"]
    );
    // Only its trustee moves it: said where an action would stand. (One
    // of several under a tag: added to by the one transfer.)
    let escrow = row_of(h, "escrowapp");
    assert_eq!(labels(&escrow.actions), ["Deposit more"]);
    assert_eq!(
        (
            escrow.actions[0].draft.kind.as_str(),
            escrow.actions[0].draft.option.as_str()
        ),
        (kind::BETWEEN, between::DEPOSIT)
    );
    assert_eq!(escrow.note, "only @escrowapp moves it");
    // All or nothing: the whole of it, and no part.
    let bridge = row_of(h, "bridge");
    assert_eq!(labels(&bridge.actions), ["Withdraw", "Deposit more"]);
    assert_eq!(bridge.actions[0].draft.amount, "3.0000");
    assert_eq!(marks(bridge), ["Only you may withdraw", "All or nothing"]);
    // A holding under one of the token rule's own types (none of a
    // keeper's): taken back by the one transfer, whole or in part.
    let plain = Case {
        lines: vec![
            group_cases::own("1.0000"),
            // (No type, so no tag: a tag needs a type.)
            group_cases::line("carol", ME, 0, 0, "2.0000", 0x03),
        ],
        ..the("a balance and nothing else")
    };
    let g2 = plain.groups();
    let gift = row_of(&g2.held_for_you, "carol");
    assert_eq!(
        (gift.name.as_str(), labels(&gift.actions)),
        ("Holding", vec!["Withdraw", "Deposit more", "Withdraw part"])
    );
    let whole = &gift.actions[0].draft;
    assert_eq!(
        (
            whole.kind.as_str(),
            whole.option.as_str(),
            whole.amount.as_str(),
            whole.second.as_str()
        ),
        (kind::BETWEEN, between::WITHDRAW, "2.0000", "2.0000")
    );
    assert!(whole.to.is_own() && whole.from == gift.address && !gift.actions[0].form);
    assert_eq!(
        (gift.actions[2].draft.amount.as_str(), gift.actions[2].form),
        ("", true)
    );
    assert_eq!(h.total, "24.5000");
}

#[test]
fn what_is_held_for_others_offers_what_each_rows_terms_allow_the_trustee() {
    let g = the("what the account holds for others").groups();
    let b = &g.held_by_you;
    assert_eq!(
        b.rows.iter().map(|r| r.party.as_str()).collect::<Vec<_>>(),
        ["bob", "carol", "dave", "erin", "frank", "gina"]
    );
    // The trustee alone withdraws.
    assert_eq!(
        labels(&row_of(b, "bob").actions),
        ["Take back", "Deposit more"]
    );
    assert_eq!(row_of(b, "bob").actions[0].draft.option, between::TAKE_BACK);
    assert_eq!(marks(row_of(b, "bob")), ["Only you may withdraw"]);
    // The beneficiary alone: the trustee cannot take it back.
    let carol = row_of(b, "carol");
    assert_eq!(
        (labels(&carol.actions), carol.note.as_str()),
        (vec!["Deposit more"], "only @carol moves it")
    );
    // Both.
    assert_eq!(
        labels(&row_of(b, "dave").actions),
        ["Take back", "Deposit more"]
    );
    assert_eq!(marks(row_of(b, "dave")), ["You and @dave may withdraw"]);
    // All or nothing: the whole amount, which is not the user's to change.
    let erin = row_of(b, "erin");
    assert_eq!(labels(&erin.actions), ["Take back all", "Deposit more"]);
    assert_eq!(
        (
            erin.actions[0].draft.amount.as_str(),
            erin.actions[0].draft.fixed.clone()
        ),
        ("4.0000", Some(vec!["amount".to_string()]))
    );
    // Empty and kept, anyone deposits: nothing to take back.
    let frank = row_of(b, "frank");
    assert_eq!(
        (frank.name.as_str(), labels(&frank.actions)),
        // (Its tag is the user's own number for it, 3: shown as 3.)
        ("Holding 3 · type 18", vec!["Deposit more"])
    );
    assert_eq!(
        marks(frank),
        [
            "You and @frank may withdraw",
            "Anyone may deposit",
            "Kept when empty"
        ]
    );
    // Standing orders: whose, and withdrawing one's own.
    let gina = row_of(b, "gina");
    assert_eq!(
        marks(gina),
        [
            "You and @gina may withdraw",
            "Your standing order",
            "@gina's standing order"
        ]
    );
    assert_eq!(gina.marks[1].tone, "order");
    assert_eq!(labels(&gina.more), ["Withdraw my standing order"]);
    assert_eq!(
        (
            gina.more[0].draft.kind.as_str(),
            gina.more[0].draft.option.as_str(),
            gina.more[0].form
        ),
        (kind::ORDER, "off", false)
    );
    assert_eq!(labels(&row_of(b, "bob").more), ["Place a standing order"]);
    assert_eq!(b.total, "16.0000");
}

#[test]
fn a_frozen_row_offers_nothing_and_says_so() {
    let g = the("rows the issuer froze").groups();
    assert_eq!(
        g.balance.note,
        "Frozen by the token's issuer: nothing goes in or out until it is unfrozen."
    );
    assert_eq!(
        g.balance.marks[0],
        api::Mark {
            text: "Frozen".into(),
            tone: "frozen".into()
        }
    );
    let waiting = row_of(&g.held_for_you, "bob");
    assert!(waiting.actions.is_empty());
    assert_eq!(waiting.note, "Frozen by the token's issuer: it can be neither claimed nor sent back nor taken back until it is unfrozen.");
    for held in [
        row_of(&g.held_for_you, "exchange"),
        row_of(&g.held_by_you, "bob"),
    ] {
        assert!(held.actions.is_empty(), "{held:?}");
        assert_eq!(
            held.note,
            "Frozen by the token's issuer: nothing goes in or out until it is unfrozen."
        );
        assert_eq!(held.marks[0].tone, "frozen");
    }
    // The frozen balance is not spent from: nothing is deposited either.
    assert!(g
        .held_for_you
        .rows
        .iter()
        .chain(&g.held_by_you.rows)
        .all(|r| labels(&r.actions).is_empty()));
}

#[test]
fn nothing_of_a_cancelled_token_is_offered() {
    let g = the("a cancelled token").groups();
    let every = g
        .yours
        .rows
        .iter()
        .chain(&g.held_for_you.rows)
        .chain(&g.held_by_you.rows)
        .chain(std::iter::once(&g.balance));
    for row in every {
        assert!(row.actions.is_empty() && row.more.is_empty(), "{row:?}");
    }
    assert_eq!(
        row_of(&g.held_for_you, "exchange").note,
        "The token is cancelled: nothing of it moves again."
    );
    assert_eq!(g.notes, ["psi is cancelled, to be removed: its issuer, @psi, cancelled it. Nothing of it can be sent, accepted or claimed again, and what anyone held of it is gone."]);
    assert!(g.to_claim.is_empty());
    assert_eq!(
        the("a cancelled token").figures().status,
        "cancelled, to be removed"
    );
}

#[test]
fn a_token_whose_issuer_keeps_its_balances_shows_the_issuers_answer() {
    let g = the("a token whose balances its issuer keeps: the figure").groups();
    assert_eq!(
        (g.balance.figure.as_str(), g.yours.total.as_str()),
        ("7.00", "7.00")
    );
    assert_eq!(
        g.balance.note,
        "Balances kept by its issuer: this figure is what @bookkeeper's contract answers."
    );
    assert_eq!(g.notes, ["Note: this token is run by its issuer's contract; the network guarantees only its interface."]);
    let g = the("a token whose balances its issuer keeps, and the issuer does not answer").groups();
    assert_eq!(
        (g.balance.figure.as_str(), g.yours.total.as_str()),
        ("not answered", "not answered")
    );
}

#[test]
fn the_tokens_issuer_may_freeze_and_take_a_step_away() {
    let g = the("the issuer's own token").groups();
    assert_eq!(g.title, format!("{ME}.#3"));
    assert_eq!(labels(&g.balance.more), ["Freeze"]);
    let held = row_of(&g.held_for_you, "exchange");
    assert_eq!(
        labels(&held.more),
        ["Place a standing order", "Freeze", "Take as issuer"]
    );
    let take = &held.more[2];
    assert!(take.form);
    assert_eq!(
        (take.draft.kind.as_str(), take.draft.option.as_str()),
        (kind::TAKE, "keep")
    );
    assert_eq!(take.draft.from, held.address);
    // A payment that waits has no standing order of its own to place.
    assert_eq!(
        labels(&row_of(&g.held_by_you, "bob").more),
        ["Freeze", "Take as issuer"]
    );
    // A token that gave both rights up offers neither.
    let mut given_up = the("the issuer's own token");
    given_up.token.unfreezable = true;
    given_up.token.unrecallable = true;
    assert_eq!(
        labels(&row_of(&given_up.groups().held_for_you, "exchange").more),
        ["Place a standing order"]
    );
}

#[test]
fn a_list_that_goes_on_says_so_and_claims_no_total() {
    let g = the("lists that go on").groups();
    assert_eq!(
        g.more,
        "There are more than were read: the totals are of these rows."
    );
    assert_eq!(
        (
            g.yours.total_note.as_str(),
            g.held_for_you.total_note.as_str(),
            g.held_by_you.total_note.as_str()
        ),
        ("and more", "and more", "and more")
    );
    assert_eq!(
        g.held_for_you.empty,
        "Nothing is held for you among what was read"
    );
    assert_eq!(
        g.held_by_you.empty,
        "You hold nothing for others among what was read"
    );
}

#[test]
fn the_list_of_tokens_shows_the_three_figures_of_the_three_groups() {
    for case in cases() {
        // (A token whose issuer keeps its balances is in no list of the wallet's.)
        if case.kept.is_some() {
            continue;
        }
        let (g, f) = (case.groups(), case.figures());
        let figures: Vec<(&str, &str, &str)> = f
            .figures
            .iter()
            .map(|x| (x.id.as_str(), x.label.as_str(), x.figure.as_str()))
            .collect();
        assert_eq!(
            figures,
            [
                (group::YOURS, "Yours", g.yours.total.as_str()),
                (
                    group::HELD_FOR_YOU,
                    "Held for you",
                    g.held_for_you.total.as_str()
                ),
                (
                    group::HELD_BY_YOU,
                    "Held by you",
                    g.held_by_you.total.as_str()
                )
            ],
            "{}",
            case.name
        );
        assert!(f
            .figures
            .iter()
            .all(|x| x.zero == !x.figure.bytes().any(|b| (b'1'..=b'9').contains(&b))));
        assert_eq!(f.route, format!("/token/{}", case.token.id));
        // What waits of a token not accepted is the same line in both
        // (the list does not ask whether the issuer rejected the account).
        if !case.refused {
            assert_eq!(f.to_claim, g.to_claim, "{}", case.name);
        }
        assert_eq!(
            f.waiting,
            g.held_for_you
                .rows
                .iter()
                .any(|r| r.what == row::WAITING
                    && r.amount.bytes().any(|b| (b'1'..=b'9').contains(&b)))
        );
    }
    let f = the("a new account").figures();
    assert_eq!(
        f.figures
            .iter()
            .map(|x| x.figure.as_str())
            .collect::<Vec<_>>(),
        ["0.0000", "222.4500", "25.0000"]
    );
    assert_eq!(
        f.to_claim,
        "100.0000 waiting from @genesis: accept psi's terms to claim it"
    );
}
