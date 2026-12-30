//! The states of one token's balances that the plugin's tests
//! (tests/groups.rs) and the shared view cases (tests/view_cases.rs) are
//! both said from: every kind of row a token's three groups can hold, as
//! alice reads them.

#![allow(dead_code)]

use tokens_client_plugin::api::{self, Address, EscrowTerms};
use tokens_client_plugin::logic::FUEL_KIND;
use tokens_client_plugin::show::{self, GroupFacts, GroupLine};

pub const ME: &str = "alice";

/// The tag of the payments that wait in these cases: a number the ledger
/// gave, shown as that number (161).
pub const WAITS_TAG: u64 = 0xa1;
/// A tag that is no name's code: a sub-account under it is called by its
/// decimal digits.
pub const NO_NAME_TAG: u64 = 0x9f86_d081_884c_7d65;
/// AN APP'S OWN NUMBERS AS TAGS: an exchange's market 3 and an escrow's
/// ticket 8. Each happens to be some word's code (3 is "ends5"'s, 8 is
/// "arerd"'s), and is shown as its number all the same: a tag is a name
/// only at a sub-account of the user's own (`api::tag_name`).
pub const MARKET_TAG: u64 = 3;
pub const TICKET_TAG: u64 = 8;

pub struct Case {
    pub name: &'static str,
    pub token: api::TokenInfo,
    pub lines: Vec<GroupLine>,
    pub accepted: bool,
    pub refused: bool,
    pub fuel: Option<api::FuelSaid>,
    /// THE ACCOUNT THE CASE'S NETWORK NAMES AS ITS BILLING SERVICE: what
    /// its rows were read with. Empty: the network names none, nobody
    /// bills. (`show` names no account: it words fuel by this alone.)
    pub bills: &'static str,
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
            bills: self.bills,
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
            self.bills,
        )
    }
}

pub fn psi() -> api::TokenInfo {
    api::TokenInfo {
        id: 1,
        name: "psi".into(),
        label: "psi".into(),
        precision: 4,
        issuer: "psi".into(),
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
    tag: u64,
    amount: &str,
    bits: u8,
) -> GroupLine {
    GroupLine {
        address: Address {
            trustee: trustee.into(),
            beneficiary: beneficiary.into(),
            kind,
            tag,
            name: String::new(),
        },
        amount: amount.into(),
        terms: terms(bits),
        ..GroupLine::default()
    }
}

/// Alice's own balance: accepted, what others send waits.
pub fn own(amount: &str) -> GroupLine {
    line(ME, ME, 0, 0, amount, 0x03)
}

/// A payment that waits: its sender holds it for its receiver, under a
/// tag, on the waiting terms (either takes it; all or nothing).
pub fn waits(from: &str, to: &str, amount: &str, memo: &str) -> GroupLine {
    GroupLine {
        memo: memo.into(),
        ..line(from, to, 1, WAITS_TAG, amount, 0x43)
    }
}

/// THE BASE'S OWN BILLING SERVICE: the account most of these cases'
/// network names as billing ([`Case::bills`]). The cases at the end are
/// of a network that names another account ([`OTHER_BILLS`]) and of one
/// that names none: the wallet words fuel by what the network names, and
/// holds no name of its own.
pub const BASE_BILLS: &str = "vserver";
/// Another network's billing service.
pub const OTHER_BILLS: &str = "fuel";

/// The fuel escrow of a network whose billing service is the base's own:
/// only the billing service takes from it.
pub fn fuel(amount: &str) -> GroupLine {
    fuel_with(BASE_BILLS, amount)
}

/// What `trustee` holds for alice under the fuel kind, on the fuel's
/// terms. It is alice's FUEL where the network names `trustee` as
/// billing, and an escrow as any other where it does not.
pub fn fuel_with(trustee: &str, amount: &str) -> GroupLine {
    line(trustee, ME, FUEL_KIND, 0, amount, 0x05)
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
        api::tag_of_name(name).unwrap(),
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
        bills: BASE_BILLS,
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
                sub("rent", api::sub_account::KEPT, "0.0000"),
                sub("spare", api::sub_account::PASSING, "0.5000"),
                // A tag that is no name's code (something other than the
                // wallet made it): listed by its number.
                line(
                    ME,
                    ME,
                    api::sub_account::PASSING,
                    NO_NAME_TAG,
                    "1.0000",
                    0x03,
                ),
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
                        tag: WAITS_TAG + 1,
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
                line("exchange", ME, 16, 0, "12.5000", 0x23),
                line("escrowapp", ME, 20, TICKET_TAG, "9.0000", 0x01),
                line("bridge", ME, 17, 0, "3.0000", 0x42),
            ],
        ),
        case(
            "what the account holds for others, by its terms",
            vec![
                own("10.0000"),
                // The trustee alone withdraws; the beneficiary alone; both; all or nothing; anyone deposits, kept when empty.
                line(ME, "bob", 16, 0, "1.0000", 0x01),
                line(ME, "carol", 16, 0, "2.0000", 0x02),
                line(ME, "dave", 16, 0, "3.0000", 0x03),
                line(ME, "erin", 17, 0, "4.0000", 0x41),
                line(ME, "frank", 18, MARKET_TAG, "0.0000", 0x27),
                GroupLine {
                    trustee_proves: true,
                    beneficiary_proves: true,
                    ..line(ME, "gina", 16, 0, "6.0000", 0x03)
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
                    ..line("exchange", ME, 16, 0, "12.5000", 0x23)
                },
                GroupLine {
                    frozen: true,
                    ..line(ME, "bob", 16, 0, "1.0000", 0x03)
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
                    line("exchange", ME, 16, 0, "12.5000", 0x23),
                    line(ME, "bob", 16, 0, "1.0000", 0x03),
                ],
            )
        },
        Case {
            token: api::TokenInfo {
                id: 9,
                name: "books".into(),
                label: "bookkeeper.books".into(),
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
                name: "books".into(),
                label: "bookkeeper.books".into(),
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
                name: String::new(),
                label: format!("{ME}.#3"),
                precision: 0,
                issuer: ME.into(),
                ..psi()
            },
            ..case(
                "the issuer's own token: it may freeze and take",
                vec![
                    own("1000"),
                    line("exchange", ME, 16, 0, "40", 0x23),
                    waits(ME, "bob", "7", ""),
                ],
            )
        },
        Case {
            more_mine: true,
            more_held: true,
            ..case("lists that go on past what was read", vec![own("1.0000")])
        },
        // WHO BILLS IS THE NETWORK'S TO SAY. (At the end, so that the
        // cases above keep their places in what is made from them.)
        // A network that names another account: what THAT account holds
        // under the fuel kind is the fuel; what the base's own billing
        // service holds under the same kind there is an escrow as any
        // other (it is installed, and bills nobody).
        Case {
            fuel: said("122.0000", "0.4500"),
            bills: OTHER_BILLS,
            ..case(
                "a network that names another billing service: fuel is what that account holds",
                vec![
                    own("10.0000"),
                    fuel_with(OTHER_BILLS, "0.4500"),
                    fuel_with(BASE_BILLS, "0.3000"),
                ],
            )
        },
        // The same network, the escrow taken whole into the credit: the
        // row the credit is shown in is the named account's.
        Case {
            fuel: said("122.4500", "0.0000"),
            bills: OTHER_BILLS,
            ..case(
                "a network that names another billing service, all of the fuel credit",
                vec![own("10.0000")],
            )
        },
        // A network that names none: nothing is fuel, whatever a page was
        // told of a credit.
        Case {
            fuel: said("122.0000", "0.3000"),
            bills: "",
            ..case(
                "a network where nobody bills: nothing is fuel",
                vec![own("10.0000"), fuel_with(BASE_BILLS, "0.3000")],
            )
        },
    ]
}
