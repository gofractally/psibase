//! THE MODEL'S PEOPLE ON A CHAIN.
//!
//! Where a tie is broken the stage 2 model orders people by NAME, as text
//! (the first of equally weak positions; the order of position and exit
//! events). A chain's table lists accounts by ACCOUNT NUMBER, and nothing
//! says the numbers stand in the order of the names: by the names that
//! are coming, alice < carol < bob.
//!
//! Decided (19 Dec): the model and the vectors do not change. A name of
//! theirs stands for a person, and the people stand in the order of their
//! account numbers. So a rig that plays the model's people on a chain
//! gives them chain names whose NUMBERS are in the order of the model's
//! names, and works that out from the numbers, never from how the names
//! read: a pool of names is put in the order of its numbers and handed
//! out to the people in the order of the model's names ([`People`]).
//!
//! WHERE IT IS USED. Both vector drivers play a vector under those names
//! ([`on_chain`]): the people of a vector get names of [`pool`], which no
//! vector uses, so a place that was not given its chain name cannot
//! compare equal by chance. The join rig gives the chain and the mock the
//! SAME names (it compares their events byte for byte), so it cannot
//! rename: `Rig::person` refuses a person whose name and number disagree
//! with the people it has ([`in_both_orders`]).

use super::bench::*;
use crate::params::part;
use psibase::*;
use serde_json::{json, Value};

/// A name's account number, as the chain's tables order accounts.
pub fn number(name: &str) -> u64 {
    acct(name).value
}

/// `count` names for the people of a vector: names no vector uses. They
/// come in NO order (not of their text, not of their numbers under any
/// numbering this was written against), so a rig that hands them out as
/// they come is caught by its test.
pub fn pool(count: usize) -> Vec<String> {
    assert!(count <= 101, "the pool has 101 names");
    (0..count)
        .map(|i| format!("who{}", (i * 37 + 11) % 101))
        .collect()
}

/// The model's people and the chain names they were handed.
#[derive(Debug, Clone, PartialEq)]
pub struct People {
    /// (the model's name, the chain's), in the order of the model's names.
    pairs: Vec<(String, String)>,
}

impl People {
    /// The names of `pool` IN THE ORDER OF THEIR NUMBERS, handed to
    /// `people` in the order of their names. `number`: a name's number.
    pub fn handed(
        people: &[String],
        pool: &[String],
        number: impl Fn(&str) -> u64,
    ) -> Result<People, String> {
        let mut people = people.to_vec();
        people.sort();
        if let Some(twice) = people.windows(2).find(|w| w[0] == w[1]) {
            return Err(format!("the person {} is there twice", twice[0]));
        }
        if pool.len() < people.len() {
            return Err(format!(
                "{} people and a pool of {} names",
                people.len(),
                pool.len()
            ));
        }
        let mut pool = pool.to_vec();
        pool.sort_by_key(|name| number(name));
        Ok(People {
            pairs: people.into_iter().zip(pool).collect(),
        })
    }

    /// The people of a vector under names of [`pool`], by the chain's own
    /// numbers. Looked at again before it is used: an order that
    /// disagrees with the numbers plays no vector.
    pub fn of(people: &[String]) -> Result<People, String> {
        let pool = pool(people.len());
        for name in &pool {
            if acct(name).to_string() != *name || people.contains(name) {
                return Err(format!("the pool's {name} is no name for a person here"));
            }
        }
        let out = People::handed(people, &pool, number)?;
        out.agree(number)?;
        Ok(out)
    }

    /// The numbers of the chain names rise with the model's names.
    pub fn agree(&self, number: impl Fn(&str) -> u64) -> Result<(), String> {
        match self
            .pairs
            .windows(2)
            .find(|w| number(&w[0].1) >= number(&w[1].1))
        {
            None => Ok(()),
            Some(w) => Err(format!(
                "the rig's names disagree with the account numbers: {} comes before {} in the model, and {} ({}) does not come before {} ({}) on the chain",
                w[0].0,
                w[1].0,
                w[0].1,
                number(&w[0].1),
                w[1].1,
                number(&w[1].1)
            )),
        }
    }

    /// A person's chain name.
    pub fn name(&self, model: &str) -> Option<&str> {
        self.pairs
            .iter()
            .find(|p| p.0 == model)
            .map(|p| p.1.as_str())
    }

    /// The person a chain name was handed to.
    pub fn person(&self, chain: &str) -> Option<&str> {
        self.pairs
            .iter()
            .find(|p| p.1 == chain)
            .map(|p| p.0.as_str())
    }

    /// Who is who, for the words of a failure.
    pub fn legend(&self) -> String {
        self.pairs
            .iter()
            .map(|(model, chain)| format!("{model} is {chain}"))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// Names that a rig gives to BOTH the model and the chain: their numbers
/// rise as their text does.
pub fn in_both_orders(names: &[String], number: impl Fn(&str) -> u64) -> Result<(), String> {
    let mut by_text = names.to_vec();
    by_text.sort();
    match by_text
        .windows(2)
        .find(|w| number(&w[0]) >= number(&w[1]))
    {
        None => Ok(()),
        Some(w) => Err(format!(
            "the rig's people are named for the model and the chain alike, so their account numbers must rise as their names do: {} ({}) and {} ({}) do not. Name them anew: sort candidates by number and keep those that are also in the order of their text",
            w[0],
            number(&w[0]),
            w[1],
            number(&w[1])
        )),
    }
}

/// An address as a vector writes it (`trustee.beneficiary.kind.tag`), its
/// people under their chain names.
fn address(text: &str, people: &People) -> String {
    let parts: Vec<&str> = text.split('.').collect();
    if parts.len() != 4 {
        return text.to_string();
    }
    parts
        .iter()
        .enumerate()
        .map(|(i, part)| match people.name(part) {
            Some(chain) if i < 2 => chain,
            _ => part,
        })
        .collect::<Vec<_>>()
        .join(".")
}

/// A VECTOR AS A CHAIN PLAYS IT: its people under their chain names, in
/// every place a vector names a person, and who is who. The places:
/// `accounts`; `funds[].account`; a step's `sender`; the addresses of a
/// `tokens.transfer` step (`args.from`, `args.to`), of an expected
/// transfer (`from`, `to`) and of a final row (`address`); an account
/// among an expected event's fields; the user of a final query
/// (`me(user: "...")`). Any other name (`ex`) stays.
pub fn on_chain(vector: &Value) -> Result<(Value, People), String> {
    let names: Vec<String> = vector["accounts"]
        .as_array()
        .map(|a| a.as_slice())
        .unwrap_or(&[])
        .iter()
        .map(|a| a.as_str().unwrap_or_default().to_string())
        .collect();
    let people = People::of(&names)?;
    let named = |v: &mut Value| {
        if let Some(chain) = v.as_str().and_then(|n| people.name(n)) {
            *v = json!(chain);
        }
    };
    let at = |v: &mut Value| {
        if let Some(text) = v.as_str() {
            *v = json!(address(text, &people));
        }
    };
    let mut out = vector.clone();
    if let Some(accounts) = out.get_mut("accounts").and_then(|a| a.as_array_mut()) {
        accounts.iter_mut().for_each(named);
    }
    if let Some(funds) = out.get_mut("funds").and_then(|f| f.as_array_mut()) {
        for fund in funds {
            if let Some(account) = fund.get_mut("account") {
                named(account);
            }
        }
    }
    if let Some(steps) = out.get_mut("steps").and_then(|s| s.as_array_mut()) {
        for step in steps {
            if let Some(sender) = step.get_mut("sender") {
                named(sender);
            }
            if let Some(args) = step.get_mut("args") {
                for key in ["from", "to"] {
                    if let Some(a) = args.get_mut(key) {
                        at(a);
                    }
                }
            }
            let Some(expect) = step.get_mut("expect") else {
                continue;
            };
            if let Some(transfers) = expect.get_mut("transfers").and_then(|t| t.as_array_mut()) {
                for transfer in transfers {
                    for key in ["from", "to"] {
                        if let Some(a) = transfer.get_mut(key) {
                            at(a);
                        }
                    }
                }
            }
            if let Some(events) = expect.get_mut("events").and_then(|e| e.as_array_mut()) {
                for event in events {
                    if let Some(fields) = event.get_mut("fields").and_then(|f| f.as_array_mut()) {
                        fields.iter_mut().for_each(named);
                    }
                }
            }
        }
    }
    if let Some(last) = out.get_mut("final") {
        if let Some(rows) = last.get_mut("rows").and_then(|r| r.as_array_mut()) {
            for row in rows {
                if let Some(a) = row.get_mut("address") {
                    at(a);
                }
            }
        }
        if let Some(queries) = last.get_mut("queries").and_then(|q| q.as_array_mut()) {
            for q in queries {
                let Some(text) = q.get("query").and_then(|t| t.as_str()) else {
                    continue;
                };
                // `me(user: "bob") { .. }`: the name between the first two quotes after `user:`.
                let Some((head, rest)) = text.split_once("user: \"") else {
                    continue;
                };
                let Some((user, tail)) = rest.split_once('"') else {
                    continue;
                };
                if let Some(chain) = people.name(user) {
                    q["query"] = json!(format!("{head}user: \"{chain}\"{tail}"));
                }
            }
        }
    }
    Ok((out, people))
}

/// A numbering that is not the alphabet: a name's bytes read from its
/// END. (Whatever the chain's numbers are in the tree this runs in, the
/// rule is held under numbers that do not follow the text.)
pub fn from_the_end(name: &str) -> u64 {
    name.bytes().rev().take(8).fold(0, |n, b| n << 8 | b as u64)
}

/// The rule itself, from the numbers alone: the people in the order of
/// the model's names have chain names whose numbers rise. Under the
/// chain's own numbers, and under numbers that do not follow the text; in
/// both the pool as it comes is NOT in the order of its numbers, and
/// under the second neither is the pool in the order of its text, so
/// neither a rig that hands the pool out as it comes nor one that sorts
/// it by name passes.
#[test]
fn the_people_are_handed_names_in_the_order_of_the_numbers_not_of_the_text() {
    let people: Vec<String> = [
        "dave", "alice", "crowd2", "carol", "crowd10", "bob", "erin", "mallory",
    ]
    .iter()
    .map(|n| n.to_string())
    .collect();
    let pool = pool(people.len());
    let rising = |names: &[String], number: &dyn Fn(&str) -> u64| {
        names.windows(2).all(|w| number(&w[0]) < number(&w[1]))
    };
    let mut by_text = pool.clone();
    by_text.sort();
    assert!(
        !rising(&pool, &number) && !rising(&pool, &from_the_end),
        "the fixture: the pool comes in the order of its numbers"
    );
    assert!(
        !rising(&by_text, &from_the_end),
        "the fixture: the second numbering follows the text"
    );

    let mut in_the_models_order = people.clone();
    in_the_models_order.sort();
    assert_eq!(
        in_the_models_order[2..4],
        ["carol".to_string(), "crowd10".to_string()],
        "the model's order is the text's: crowd10 before crowd2"
    );
    for (which, number) in [
        ("the chain's numbers", &number as &dyn Fn(&str) -> u64),
        (
            "numbers read from the end",
            &from_the_end as &dyn Fn(&str) -> u64,
        ),
    ] {
        let handed = People::handed(&people, &pool, number).unwrap();
        let chain: Vec<String> = in_the_models_order
            .iter()
            .map(|p| handed.name(p).expect("every person has a name").to_string())
            .collect();
        assert!(
            rising(&chain, number),
            "{which}: the names handed out, in the model's order of the people, are {chain:?}"
        );
        assert_eq!(handed.agree(number), Ok(()), "{which}");
        // Each name once, and each back to its person.
        for p in &people {
            assert_eq!(handed.person(handed.name(p).unwrap()), Some(p.as_str()));
        }
    }
    // The look before a vector is played says so when the two disagree: names handed out by one
    // numbering, looked at by the other.
    let other = People::handed(&people, &pool, from_the_end).unwrap();
    assert!(other.agree(number).is_err());
    // And for a rig that names both sides alike.
    let alike: Vec<String> = ["ab", "ba", "cz"].iter().map(|n| n.to_string()).collect();
    assert_eq!(in_both_orders(&alike, |n| n.as_bytes()[0] as u64), Ok(()));
    assert!(in_both_orders(&alike, from_the_end).is_err());
}

/// A vector's people are renamed in every place it names one, and
/// nowhere else.
#[test]
fn a_vector_is_played_under_the_chain_names_in_every_place_it_names_a_person() {
    let vector = json!({
        "accounts": ["bob", "alice"],
        "funds": [{ "account": "bob", "token": 1, "spot": "5" }],
        "steps": [{
            "time": 1, "sender": "bob", "action": "tokens.transfer",
            "args": { "token": 1, "from": "bob.bob.0.0", "to": "ex.alice.16.0", "amount": "1" },
            "expect": {
                "refused": null,
                "transfers": [{ "token": 1, "from": "ex.bob.16.0", "to": "ex.ex.18.1", "amount": "1", "memo": "bob" }],
                "events": [{ "name": "positionChanged", "fields": [1, "alice", "7", ["bob"]] }]
            }
        }, { "time": 2, "sender": "ex", "action": "setOpen", "args": { "bits": 1 }, "expect": { "refused": "not owner" } }],
        "final": {
            "rows": [{ "address": "ex.alice.16.0", "token": 1, "amount": "0" }],
            "queries": [{ "query": "me(user: \"alice\") { exit(market: 1) { stake } }", "answer": { "me": null } },
                        { "query": "public { config { open built } }", "answer": {} }]
        }
    });
    let (played, people) = on_chain(&vector).unwrap();
    let (a, b) = (people.name("alice").unwrap(), people.name("bob").unwrap());
    assert!(number(a) < number(b) && a != "alice" && b != "bob");
    let want = json!({
        "accounts": [b, a],
        "funds": [{ "account": b, "token": 1, "spot": "5" }],
        "steps": [{
            "time": 1, "sender": b, "action": "tokens.transfer",
            "args": { "token": 1, "from": format!("{b}.{b}.0.0"), "to": format!("ex.{a}.16.0"), "amount": "1" },
            "expect": {
                "refused": null,
                "transfers": [{ "token": 1, "from": format!("ex.{b}.16.0"), "to": "ex.ex.18.1", "amount": "1", "memo": "bob" }],
                "events": [{ "name": "positionChanged", "fields": [1, a, "7", ["bob"]] }]
            }
        }, { "time": 2, "sender": "ex", "action": "setOpen", "args": { "bits": 1 }, "expect": { "refused": "not owner" } }],
        "final": {
            "rows": [{ "address": format!("ex.{a}.16.0"), "token": 1, "amount": "0" }],
            "queries": [{ "query": format!("me(user: \"{a}\") {{ exit(market: 1) {{ stake }} }}"), "answer": { "me": null } },
                        { "query": "public { config { open built } }", "answer": {} }]
        }
    });
    assert_eq!(played, want);
}

/// ON A CHAIN. Four people each put an atom into a margin account, the
/// last of the model's order first. The table of positions lists them by
/// account number: read whole, in the table's own order, it names the
/// people in the order of the model's names.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn a_table_lists_the_models_people_in_the_order_of_their_names(chain: Chain) -> Result<(), Error> {
    let names: Vec<String> = ["alice", "bob", "carol", "dave"]
        .iter()
        .map(|n| n.to_string())
        .collect();
    let people = People::of(&names).unwrap();
    let mut b = Bench::new(chain);
    let (base, quote) = (b.token(4, true), b.token(4, true));
    let accounts: Vec<AccountNumber> = names
        .iter()
        .map(|n| b.account(people.name(n).unwrap()))
        .collect();
    for a in &accounts {
        b.fund(*a, base, 2_000_000_000);
        b.fund(*a, quote, 200_000_000_000);
    }
    let market = b
        .create_market(
            accounts[0],
            base,
            quote,
            1_000_000_000,
            100_000_000_000,
            1000,
        )
        .id() as u32;
    let ex = |who: AccountNumber| crate::Wrapper::push_from(&b.chain, who);
    assert_eq!(refusal(&ex(EX).setOpen(part::MARGIN).trace), None);
    for a in accounts.iter().rev() {
        assert_eq!(refusal(&ex(*a).openMargin(market, base).trace), None);
        assert_eq!(refusal(&ex(*a).toMargin(market, base, 1).trace), None);
    }
    let listed: Vec<String> = b
        .positions()
        .iter()
        .map(|p| {
            people
                .person(&p.account.to_string())
                .expect("a position of one of the four")
                .to_string()
        })
        .collect();
    assert_eq!(
        listed,
        names,
        "the positions in the table's order ({})",
        people.legend()
    );
    Ok(())
}
