//! Packs the arguments of the actions the roles demo nests inside a proposal
//! or a motion, as hex text, for a fixture or a walk that pushes them from the
//! command line (`psibase push` packs an action's own arguments from JSON, but
//! an action INSIDE another travels packed).
//!
//!   pack_story transfer <from> <to> <units> <memo>
//!       tokens::transfer(1, from's own balance, to's own balance, units, memo, …)
//!   pack_story motion <union> <title> <yes|no> <service> <method> <hex>
//!       union-vote::propose(union, title, [union -> service::method(hex)], voteYes)
//!   pack_story vote <motion> <yes|no>
//!       union-vote::vote(motion, yes)
//!   pack_story accept <token>
//!       tokens::accept(token): the account opens its balance of the token
//!   pack_story state <token> <0|1|2>
//!       tokens::setState(token, state): what is sent to it waits, lands or fails
//!   pack_story union <account> <period> <member=votes>…
//!       union-vote::setUnion(account, [member, votes]…, period): the union's members and their votes
//!   pack_story id <number>
//!       (id): auth-multi::approve / sendPreApproved, union-vote::execute
//!
//! Packed by the chain's own types (psio); nothing is packed by hand.
use psibase::services::token_types::Quantity;
use psibase::services::tokens::{action_structs::transfer, Address, Terms, TransferFlags};
use psibase::{AccountNumber, Action, Memo, MethodNumber};

fn account(name: &str) -> AccountNumber {
    AccountNumber::from_exact(name).unwrap_or_else(|_| panic!("{name:?} is not an account name"))
}

fn unhex(text: &str) -> Vec<u8> {
    assert!(text.len() % 2 == 0, "hex text has an even number of digits");
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).expect("hex digits"))
        .collect()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let packed = match args[..] {
        ["transfer", from, to, units, memo] => psio::to_pssz(&transfer {
            token_id: 1,
            from: Address::own(account(from)),
            to: Address::own(account(to)),
            amount: Quantity::from(units.parse::<u64>().expect("units: a number")),
            memo: Memo::new(memo.to_string()).expect("a memo of at most 80 bytes"),
            data: Vec::new().into(),
            flags: TransferFlags::NONE,
            terms: Terms::NONE,
        }),
        ["motion", union, title, vote, service, method, data] => psio::to_pssz(&(
            account(union),
            title.to_string(),
            vec![Action {
                sender: account(union),
                service: account(service),
                method: MethodNumber::from(method),
                rawData: unhex(data).into(),
            }],
            vote == "yes",
        )),
        ["vote", motion, vote] => psio::to_pssz(&(
            motion.parse::<u64>().expect("a motion's number"),
            vote == "yes",
        )),
        ["accept", token] => psio::to_pssz(&(token.parse::<u32>().expect("a token's number"),)),
        ["state", token, state] => psio::to_pssz(&(
            token.parse::<u32>().expect("a token's number"),
            state.parse::<u8>().expect("a state: 0, 1 or 2"),
        )),
        ["union", union, period, ref members @ ..] if !members.is_empty() => psio::to_pssz(&(
            account(union),
            members
                .iter()
                .map(|m| {
                    let (name, votes) = m.split_once('=').expect("member=votes");
                    (
                        account(name),
                        votes.parse::<u32>().expect("votes: a number"),
                    )
                })
                .collect::<Vec<(AccountNumber, u32)>>(),
            period.parse::<u32>().expect("a period in seconds"),
        )),
        ["id", number] => psio::to_pssz(&(number.parse::<u64>().expect("a number"),)),
        _ => panic!("usage: see the head of examples/pack_story.rs"),
    };
    println!(
        "{}",
        packed
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    );
}
