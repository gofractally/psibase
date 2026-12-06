use crate::Wrapper;
use psibase::{
    AccountNumber, ChainEmptyResult, InnerTraceEnum, Push, ServiceWrapper, account,
    services::token_types::{Precision, Quantity, TID},
    services::tokens2::{self, Address, STATE_ACCEPT},
    services::virtual_server::{fees_address, fuel_address},
    tester::PRODUCER_ACCOUNT,
};

use super::query::get_user_resources;

pub(super) type Tokens2 = tokens2::Wrapper;

/// The account that issues the billing token in these tests.
pub(super) const ISSUER: AccountNumber = account!("issuer");
/// The fee receiver the tests use unless they name another. It has accepted
/// the token, so it has a balance record for it.
pub(super) const FEES: AccountNumber = account!("fees");

pub(super) fn assert_error(result: ChainEmptyResult, message: &str) {
    let err = result.trace.error_text().unwrap();
    let contains_error = err.contains(message);
    assert!(
        contains_error,
        "Error \"{}\" does not contain: \"{}\"",
        err, message
    );
}

/// What `account` can spend, asked by the account itself: a balance is its
/// owner's to read, so nothing here reads it as anybody else (the resource
/// service never reads one at all). Asked as a query, which is not billed.
pub(super) fn own_balance(chain: &psibase::Chain, token_id: TID, account: AccountNumber) -> u64 {
    let trace = chain.run_action(
        psibase::RunMode::RPC,
        false,
        Tokens2::pack_from(account).getBalance(token_id, account),
    );
    assert!(trace.error.is_none(), "{:?}", trace.error_text());
    psio::from_pssz::<Quantity>(&trace.action_traces[0].raw_retval)
        .unwrap()
        .value
}

pub(super) fn check_balance(
    chain: &psibase::Chain,
    token_id: TID,
    account: AccountNumber,
    expected_value: u64,
) {
    assert_eq!(own_balance(chain, token_id, account), expected_value);
}

/// `from` sends `amount` to the balance of `to`, which accepts the token.
pub(super) fn send(
    chain: &psibase::Chain,
    token: TID,
    from: AccountNumber,
    to: AccountNumber,
    amount: u64,
) -> ChainEmptyResult {
    Tokens2::push_from(chain, from).transfer(
        token,
        Address::own(from),
        Address::own(to),
        amount.into(),
        "".into(),
        vec![],
        0,
        0,
    )
}

/// Buying fuel: `buyer` transfers `amount` into the fuel of `user`. The
/// resource service takes no part.
pub(super) fn buy_fuel(
    chain: &psibase::Chain,
    token: TID,
    buyer: AccountNumber,
    user: AccountNumber,
    amount: u64,
) -> ChainEmptyResult {
    Tokens2::push_from(chain, buyer).transfer(
        token,
        Address::own(buyer),
        fuel_address(user, None),
        amount.into(),
        "".into(),
        vec![],
        0,
        0,
    )
}

pub(super) fn accept(chain: &psibase::Chain, token: TID, account: AccountNumber) {
    // (Accepting the token, then letting what is sent land.)
    Tokens2::push_from(chain, account).accept(token).get().unwrap();
    Tokens2::push_from(chain, account)
        .setState(token, STATE_ACCEPT)
        .get()
        .unwrap();
}

/// Creates the billing token and gives alice and bob some. Returns its id.
pub(super) fn initial_setup(chain: &psibase::Chain) -> Result<TID, psibase::Error> {
    let alice = account!("alice");
    let bob = account!("bob");

    chain.new_account(alice).unwrap();
    chain.new_account(bob).unwrap();
    chain.new_account(ISSUER).unwrap();
    chain.new_account(FEES).unwrap();

    let supply: u64 = 21_000_000_000_0000u64;
    let token = Tokens2::push_from(chain, ISSUER)
        .create(Precision::new(4).unwrap(), Quantity::from(supply))
        .get()?;
    Tokens2::push_from(chain, ISSUER)
        .mint(token, Quantity::from(supply), "".into())
        .get()?;

    // Billing takes only a token whose issuer gave up taking, freezing
    // and cancelling (and that can never be proxied: `create`).
    for setting in [0u8, 1, 2] {
        Tokens2::push_from(chain, ISSUER).setTokenConf(token, setting, true).get()?;
    }

    for account in [alice, bob, FEES, PRODUCER_ACCOUNT] {
        accept(chain, token, account);
    }
    send(chain, token, ISSUER, alice, 100_000_0000).get()?;
    send(chain, token, ISSUER, bob, 100_000_0000).get()?;

    chain.finish_block();

    Ok(token)
}

pub(super) fn enable_billing(
    chain: &psibase::Chain,
    token: TID,
) -> Result<Vec<i64>, psibase::Error> {
    enable_billing_with_receiver(chain, token, FEES)
}

/// Returns what the transaction that enabled billing wrote on the system
/// account: it is the first to be settled.
pub(super) fn enable_billing_with_receiver(
    chain: &psibase::Chain,
    token: TID,
    fee_receiver: AccountNumber,
) -> Result<Vec<i64>, psibase::Error> {
    Wrapper::push(&chain).init().get()?;

    let alice = account!("alice");
    let auth_prod = chain.login(PRODUCER_ACCOUNT, Wrapper::SERVICE)?;

    chain.finish_block();

    chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
        .init_billing(fee_receiver, token)
        .get()?;

    let min_resource_buffer = get_user_resources(&chain, PRODUCER_ACCOUNT, &auth_prod)?
        .bufferCapacity
        .quantity
        .value;

    send(chain, token, alice, PRODUCER_ACCOUNT, min_resource_buffer).get()?;
    buy_fuel(chain, token, PRODUCER_ACCOUNT, PRODUCER_ACCOUNT, min_resource_buffer).get()?;

    // Give producer account some more tokens for general use
    send(chain, token, alice, PRODUCER_ACCOUNT, 50_000_0000).get()?;

    let enabled = chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
        .enable_billing();
    enabled.get()?;

    Ok(system_writes(&enabled.trace))
}

/// Each write of objective state that settlement made on the system
/// account, in one transaction, in bytes: what `Transact::systemWrite` let
/// through.
pub(super) fn system_writes(trace: &psibase::TransactionTrace) -> Vec<i64> {
    fn walk(atrace: &psibase::ActionTrace, writes: &mut Vec<i64>) {
        let action = &atrace.action;
        if action.service == Wrapper::SERVICE
            && action.method
                == psibase::MethodNumber::from(
                    <crate::action_structs::useDiskSys as psio::interface::Method>::NAME,
                )
        {
            let args =
                psio::from_pssz::<crate::action_structs::useDiskSys>(&action.rawData).unwrap();
            if args.user == AccountNumber::new(0) && matches!(args.db_id, psibase::DbId::Service) {
                writes.push(args.amount_bytes);
            }
        }
        for inner in &atrace.inner_traces {
            if let InnerTraceEnum::ActionTrace(child) = &inner.inner {
                walk(child, writes);
            }
        }
    }
    let mut writes = Vec::new();
    for atrace in &trace.action_traces {
        walk(atrace, &mut writes);
    }
    writes
}

/// What is in an escrow, asked by its beneficiary. Asked as a query, which is
/// not billed.
pub(super) fn escrow_balance(chain: &psibase::Chain, token_id: TID, address: Address) -> u64 {
    let trace = chain.run_action(
        psibase::RunMode::RPC,
        false,
        Tokens2::pack_from(address.beneficiary).getEscrow(token_id, address),
    );
    assert!(trace.error.is_none(), "{:?}", trace.error_text());
    psio::from_pssz::<psibase::services::tokens2::Escrow>(&trace.action_traces[0].raw_retval)
        .unwrap()
        .amount
        .value
}

/// The fees collected for `receiver` and not yet withdrawn.
pub(super) fn fees_held(chain: &psibase::Chain, token_id: TID, receiver: AccountNumber) -> u64 {
    escrow_balance(chain, token_id, fees_address(receiver))
}

/// The row of `account`'s credit, or of its reserve named `sub`: read from
/// the service's table as the node holds it.
pub(super) fn credit_row(
    chain: &psibase::Chain,
    account: AccountNumber,
    sub: Option<&str>,
) -> Option<crate::tables::tables::Credit> {
    use psibase::Table;
    chain
        .open::<_, crate::tables::tables::CreditTable>()
        .get_index_pk()
        .get(&(account, sub.map(psibase::services::virtual_server::res_sub_tag).unwrap_or_default()))
}

/// What the row takes in the database, key and value: what writing it for
/// the first time allocates.
pub(super) fn credit_row_bytes(chain: &psibase::Chain, row: &crate::tables::tables::Credit) -> i64 {
    use crate::tables::tables::CreditTable;
    use psibase::{Table, TableRecord};
    let table = chain.open::<_, CreditTable>();
    let prefix = psio::to_key(&(CreditTable::SERVICE, CreditTable::TABLE_INDEX));
    let key = table.serialize_key(0, &row.get_primary_key());
    (prefix.len() + key.data.len() + psio::to_pssz(row).len()) as i64
}

/// The credit of `account` (of its reserve named `sub`); nothing while it
/// has no row.
pub(super) fn credit_of(chain: &psibase::Chain, account: AccountNumber, sub: Option<&str>) -> u64 {
    credit_row(chain, account, sub).map_or(0, |row| row.credit)
}

/// Every call the billing service made into the token service in one
/// transaction, by the method called: what billing cost the token
/// service. (Read from the trace, which the tester keeps; nothing in the
/// service depends on it.)
pub(super) fn token_calls(trace: &psibase::TransactionTrace) -> Vec<String> {
    fn walk(atrace: &psibase::ActionTrace, calls: &mut Vec<String>) {
        let action = &atrace.action;
        if action.sender == Wrapper::SERVICE && action.service == Tokens2::SERVICE {
            calls.push(action.method.to_string());
        }
        for inner in &atrace.inner_traces {
            if let InnerTraceEnum::ActionTrace(child) = &inner.inner {
                walk(child, calls);
            }
        }
    }
    let mut calls = Vec::new();
    for atrace in &trace.action_traces {
        walk(atrace, &mut calls);
    }
    calls
}

/// The billing events the chain emitted since the last call, in order:
/// the UI events (to whom, and what they say) and how many history events.
/// Finishes the block being built: an event is read back once its block is
/// the head.
pub(super) struct BillingEvents {
    pub ui: Vec<(Vec<AccountNumber>, psibase::services::virtual_server::Billed)>,
    pub history: usize,
}

pub(super) fn billing_events(chain: &psibase::Chain) -> BillingEvents {
    use psibase::services::virtual_server::{Billed, UI_EVENT_BILLED};
    chain.finish_block();
    let u16_at = |bytes: &[u8], at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]) as usize;
    let u64_at = |bytes: &[u8], at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
    let mut events = BillingEvents { ui: Vec::new(), history: 0 };
    for emitted in chain.take_events() {
        if emitted.service != Wrapper::SERVICE {
            continue;
        }
        // The packed event (psibase::pack_history_event): two offsets, the
        // audience, the body (service, type, data).
        let event = &emitted.event;
        let body = 2 + u16_at(event, 4);
        let data = &event[body + 20..];
        let event_bit = u64_at(event, body + 10) & ((1u64 << 56) - 1);
        if emitted.kind == 0 {
            assert_eq!(event_bit, UI_EVENT_BILLED);
            assert_eq!(event[6], 0, "a billing event is never public");
            let readers = event[11..body]
                .chunks(8)
                .map(|account| AccountNumber::new(u64::from_le_bytes(account.try_into().unwrap())))
                .collect();
            events.ui.push((readers, Billed::unpack(data).expect("a billing event")));
        } else if u64_at(data, 0) == psibase::MethodNumber::from("billed").value {
            events.history += 1;
        }
    }
    events
}

/// The innermost call of this service that failed: where a charge was
/// refused.
pub(super) fn refused_at(trace: &psibase::TransactionTrace) -> String {
    fn walk(atrace: &psibase::ActionTrace, found: &mut String) {
        if atrace.error.is_some() && atrace.action.service == Wrapper::SERVICE {
            *found = atrace.action.method.to_string();
        }
        for inner in &atrace.inner_traces {
            if let InnerTraceEnum::ActionTrace(child) = &inner.inner {
                walk(child, found);
            }
        }
    }
    let mut found = String::new();
    for atrace in &trace.action_traces {
        walk(atrace, &mut found);
    }
    found
}

/// How many of the billing service's calls of the token service's `method`
/// were made inside its own action `within`.
pub(super) fn called_in(trace: &psibase::TransactionTrace, within: &str, method: &str) -> usize {
    fn walk(atrace: &psibase::ActionTrace, inside: bool, within: &str, method: &str) -> usize {
        let action = &atrace.action;
        let inside = inside
            || (action.service == Wrapper::SERVICE && action.method.to_string() == within);
        let own = (inside
            && action.sender == Wrapper::SERVICE
            && action.service == Tokens2::SERVICE
            && action.method.to_string() == method) as usize;
        own + atrace
            .inner_traces
            .iter()
            .map(|inner| match &inner.inner {
                InnerTraceEnum::ActionTrace(child) => walk(child, inside, within, method),
                _ => 0,
            })
            .sum::<usize>()
    }
    trace.action_traces.iter().map(|atrace| walk(atrace, false, within, method)).sum()
}
