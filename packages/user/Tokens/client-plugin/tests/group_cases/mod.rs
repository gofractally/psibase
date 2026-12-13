//! The states of one token's balances that the plugin's tests
//! (tests/groups.rs) and the shared view cases (tests/view_cases.rs) are
//! both said from: every kind of row a token's three groups can hold, as
//! alice reads them.

#![allow(dead_code)]

use tokens_client_plugin::api::{self, Address, EscrowTerms};
use tokens_client_plugin::logic::FUEL_KIND;
use tokens_client_plugin::show::{self, GroupFacts, GroupLine};

pub const ME: &str = "alice";

pub struct Case {
    pub name: &'static str,
    pub token: api::TokenInfo,
    pub lines: Vec<GroupLine>,
    pub accepted: bool,
    pub refused: bool,
    pub fuel: Option<api::FuelSaid>,
    pub kept: Option<Result<String, String>>,
    pub more_mine: bool,
    pub more_held: bool,
}

impl Case {
    pub fn groups(&self) -> api::Groups {
        show::groups(GroupFacts {
            me: ME,
            token: &self.token,
            lines: &self.lines,
            accepted: self.accepted,
            refused: self.refused,
            fuel: self.fuel.as_ref(),
            kept: self.kept.clone(),
            more_mine: self.more_mine,
            more_held: self.more_held,
        })
    }
    /// The same rows as the list of tokens sums them.
    pub fn figures(&self) -> api::TokenFigures {
        show::token_figures(
            ME,
            &self.token,
            self.lines.iter().map(|l| (&l.address, l.amount.as_str())),
            self.accepted,
            self.fuel.as_ref(),
        )
    }
}

pub fn psi() -> api::TokenInfo {
    api::TokenInfo {
        id: 1,
        symbol: "psi".into(),
        name: "PSI".into(),
        issuer_name: "genesis.PSI".into(),
        precision: 4,
        issuer: "genesis".into(),
        issued: "1000000.0000".into(),
        max_issued: "1000000000.0000".into(),
        ..Default::default()
    }
}

/// The terms of a row, from its bits (`tokens_core::terms`).
pub fn terms(bits: u8) -> EscrowTerms {
    EscrowTerms {
        trustee_withdraws: bits & 0x01 != 0,
        beneficiary_withdraws: bits & 0x02 != 0,
        strangers_deposit: bits & 0x04 != 0,
        kept_at_zero: bits & 0x20 != 0,
        all_or_nothing: bits & 0x40 != 0,
    }
}

pub fn line(
    trustee: &str,
    beneficiary: &str,
    kind: u8,
    tag: &str,
    amount: &str,
    bits: u8,
) -> GroupLine {
    GroupLine {
        address: Address {
            trustee: trustee.into(),
            beneficiary: beneficiary.into(),
            kind,
            tag: tag.into(),
            name: String::new(),
        },
        amount: amount.into(),
        terms: terms(bits),
        ..GroupLine::default()
    }
}

/// Alice's own balance: accepted, what others send waits.
pub fn own(amount: &str) -> GroupLine {
    line(ME, ME, 0, "", amount, 0x03)
}

/// A payment that waits: its sender holds it for its receiver, under a
/// tag, on the waiting terms (either takes it; all or nothing).
pub fn waits(from: &str, to: &str, amount: &str, memo: &str) -> GroupLine {
    GroupLine {
        memo: memo.into(),
        ..line(
            from,
            to,
            1,
            "000000000000000000000000000000a7",
            amount,
            0x43,
        )
    }
}

/// The fuel escrow: only the billing service takes from it.
pub fn fuel(amount: &str) -> GroupLine {
    line("vserver", ME, FUEL_KIND, "", amount, 0x05)
}

pub fn said(credit: &str, waiting: &str) -> Option<api::FuelSaid> {
    Some(api::FuelSaid {
        token: 1,
        credit: credit.into(),
        waiting: waiting.into(),
    })
}

pub fn sub(name: &str, kind: u8, amount: &str) -> GroupLine {
    line(
        ME,
        ME,
        kind,
        &api::tag_of_name(name).unwrap(),
        amount,
        if kind == api::sub_account::KEPT {
            0x23
        } else {
            0x03
        },
    )
}

fn case(name: &'static str, lines: Vec<GroupLine>) -> Case {
    // Accepted: alice's own balance has a row.
    let accepted = lines.iter().any(|l| l.address == Address::own(ME));
    Case {
        name,
        token: psi(),
        lines,
        accepted,
        refused: false,
        fuel: None,
        kept: None,
        more_mine: false,
        more_held: false,
    }
}

pub fn cases() -> Vec<Case> {
    vec![
        // The layout its owner approved: a new account. Nothing is its
        // own yet; the welcome waits under genesis, the fuel is with the
        // billing service, and a payment it sent waits for bob.
        Case {
            fuel: said("122.0000", "0.4500"),
            ..case(
                "a new account: the welcome waits, fuel, a payment sent that waits",
                vec![
                    waits("genesis", ME, "100.0000", "Welcome"),
                    fuel("0.4500"),
                    waits(ME, "bob", "25.0000", ""),
                ],
            )
        },
        case("a balance and nothing else", vec![own("1204.5000")]),
        case(
            "sub-accounts of one's own: rows under YOURS, the total on its line",
            vec![
                own("1204.5000"),
                sub("savings", api::sub_account::KEPT, "250.0000"),
                sub("spare", api::sub_account::PASSING, "0.5000"),
                GroupLine {
                    told_name: String::new(),
                    ..line(
                        ME,
                        ME,
                        api::sub_account::PASSING,
                        "9f86d081884c7d659a2feaa0c55ad015",
                        "1.0000",
                        0x03,
                    )
                },
            ],
        ),
        case(
            "a payment that waits for an account that accepted the token",
            vec![
                own("3.0000"),
                waits("bob", ME, "5.0000", "for lunch, thanks @carol"),
            ],
        ),
        Case {
            refused: true,
            ..case(
                "a payment that waits, the issuer has rejected the account",
                vec![waits("bob", ME, "5.0000", "")],
            )
        },
        case(
            "payments that wait from two senders, the token not accepted",
            vec![
                waits(
                    "bob",
                    ME,
                    "5.0000",
                    "rent for December and the deposit as agreed",
                ),
                GroupLine {
                    address: Address {
                        tag: "000000000000000000000000000000a8".into(),
                        ..waits("carol", ME, "2.5000", "").address
                    },
                    ..waits("carol", ME, "2.5000", "")
                },
            ],
        ),
        Case {
            fuel: said("122.4500", "0.0000"),
            ..case(
                "fuel, all of it credit: the escrow was taken and has no row",
                vec![own("10.0000")],
            )
        },
        case(
            "fuel, the billing service has said nothing",
            vec![own("10.0000"), fuel("0.3000")],
        ),
        case(
            "what apps hold for the account: one it may withdraw from, one only the app moves",
            vec![
                own("10.0000"),
                line("exchange", ME, 16, "", "12.5000", 0x23),
                line(
                    "escrowapp",
                    ME,
                    20,
                    &api::tag_of_name("deal-7").unwrap(),
                    "9.0000",
                    0x01,
                ),
                line("bridge", ME, 17, "", "3.0000", 0x42),
            ],
        ),
        case(
            "what the account holds for others, by its terms",
            vec![
                own("10.0000"),
                // The trustee alone withdraws; the beneficiary alone; both; all or nothing; anyone deposits, kept when empty.
                line(ME, "bob", 16, "", "1.0000", 0x01),
                line(ME, "carol", 16, "", "2.0000", 0x02),
                line(ME, "dave", 16, "", "3.0000", 0x03),
                line(ME, "erin", 17, "", "4.0000", 0x41),
                line(
                    ME,
                    "frank",
                    18,
                    &api::tag_of_name("rent").unwrap(),
                    "0.0000",
                    0x27,
                ),
                GroupLine {
                    trustee_proves: true,
                    beneficiary_proves: true,
                    ..line(ME, "gina", 16, "", "6.0000", 0x03)
                },
            ],
        ),
        case(
            "rows the issuer froze",
            vec![
                GroupLine {
                    frozen: true,
                    ..own("10.0000")
                },
                GroupLine {
                    frozen: true,
                    ..waits("bob", ME, "5.0000", "")
                },
                GroupLine {
                    frozen: true,
                    ..line("exchange", ME, 16, "", "12.5000", 0x23)
                },
                GroupLine {
                    frozen: true,
                    ..line(ME, "bob", 16, "", "1.0000", 0x03)
                },
            ],
        ),
        Case {
            token: api::TokenInfo {
                cancelled: 1_800_000_000,
                ..psi()
            },
            ..case(
                "a cancelled token: nothing of it moves",
                vec![
                    own("10.0000"),
                    waits("bob", ME, "5.0000", ""),
                    line("exchange", ME, 16, "", "12.5000", 0x23),
                    line(ME, "bob", 16, "", "1.0000", 0x03),
                ],
            )
        },
        Case {
            token: api::TokenInfo {
                id: 9,
                symbol: "books".into(),
                name: "BOOKS".into(),
                issuer_name: "bookkeeper.BOOKS".into(),
                precision: 2,
                issuer: "bookkeeper".into(),
                proxies: api::proxy::READ | api::proxy::TRANSFER,
                may_proxy: 15,
                ..psi()
            },
            accepted: true,
            kept: Some(Ok("7.00".into())),
            ..case(
                "a token whose balances its issuer keeps: the figure is the issuer's answer",
                vec![],
            )
        },
        Case {
            token: api::TokenInfo {
                id: 9,
                symbol: "books".into(),
                name: "BOOKS".into(),
                issuer_name: "bookkeeper.BOOKS".into(),
                precision: 2,
                issuer: "bookkeeper".into(),
                proxies: api::proxy::READ,
                may_proxy: 15,
                ..psi()
            },
            kept: Some(Err("the issuer's contract did not answer".into())),
            ..case(
                "a token whose balances its issuer keeps, and the issuer does not answer",
                vec![],
            )
        },
        Case {
            token: api::TokenInfo {
                id: 3,
                symbol: String::new(),
                name: String::new(),
                issuer_name: format!("{ME}.#3"),
                precision: 0,
                issuer: ME.into(),
                ..psi()
            },
            ..case(
                "the issuer's own token: it may freeze and take",
                vec![
                    own("1000"),
                    line("exchange", ME, 16, "", "40", 0x23),
                    waits(ME, "bob", "7", ""),
                ],
            )
        },
        Case {
            more_mine: true,
            more_held: true,
            ..case("lists that go on past what was read", vec![own("1.0000")])
        },
    ]
}
