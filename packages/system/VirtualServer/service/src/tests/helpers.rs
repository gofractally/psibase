use crate::Wrapper;
use psibase::{
    account,
    services::token_types::{Precision, Quantity, TID},
    services::tokens::{self, Address, STATE_ACCEPT},
    services::virtual_server::{fees_address, fuel_address},
    tester::PRODUCER_ACCOUNT,
    AccountNumber, ChainEmptyResult, InnerTraceEnum, Push, ServiceWrapper,
};

use super::query::get_user_resources;

pub(super) type Tokens = tokens::Wrapper;

/// The account that issues the billing token in these tests.
pub(super) const ISSUER: AccountNumber = account!("issuer");
/// The fee receiver the tests use unless they name another. It has accepted
/// the token, so it has a balance record for it.
pub(super) const FEES: AccountNumber = account!("fees");

/// A transfer's outcome without its number (a transfer answers its
/// number, `Seq`; these tests look only at whether it went through).
pub(super) fn moved(
    result: psibase::ChainResult<psibase::services::tokens::Seq>,
) -> ChainEmptyResult {
    ChainEmptyResult {
        trace: result.trace,
    }
}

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
        Tokens::pack_from(account).getBalance(token_id, account),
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
    moved(Tokens::push_from(chain, from).transfer(
        token,
        Address::own(from),
        Address::own(to),
        amount.into(),
        "".into(),
        vec![],
        psibase::services::tokens::TransferFlags::NONE,
        psibase::services::tokens::Terms::NONE,
    ))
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
    moved(Tokens::push_from(chain, buyer).transfer(
        token,
        Address::own(buyer),
        fuel_address(user, None),
        amount.into(),
        "".into(),
        vec![],
        psibase::services::tokens::TransferFlags::NONE,
        psibase::services::tokens::Terms::NONE,
    ))
}

pub(super) fn accept(chain: &psibase::Chain, token: TID, account: AccountNumber) {
    // (Accepting the token, then letting what is sent land.)
    Tokens::push_from(chain, account)
        .accept(token)
        .get()
        .unwrap();
    Tokens::push_from(chain, account)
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
    let token = Tokens::push_from(chain, ISSUER)
        .create(Precision::new(4).unwrap(), Quantity::from(supply))
        .get()?;
    Tokens::push_from(chain, ISSUER)
        .mint(token, Quantity::from(supply), "".into())
        .get()?;

    // Billing takes only a token whose issuer gave up taking, freezing
    // and cancelling (and that can never be proxied: `create`).
    for setting in [
        psibase::services::tokens::TokenSettings::UNRECALLABLE,
        psibase::services::tokens::TokenSettings::UNFREEZABLE,
        psibase::services::tokens::TokenSettings::UNCANCELLABLE,
    ] {
        Tokens::push_from(chain, ISSUER)
            .setTokenConf(token, setting)
            .get()?;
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
) -> Result<SystemWrites, psibase::Error> {
    enable_billing_with_receiver(chain, token, FEES)
}

/// Returns what the transaction that enabled billing wrote on the system
/// account: it is the first to be settled.
pub(super) fn enable_billing_with_receiver(
    chain: &psibase::Chain,
    token: TID,
    fee_receiver: AccountNumber,
) -> Result<SystemWrites, psibase::Error> {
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
    buy_fuel(
        chain,
        token,
        PRODUCER_ACCOUNT,
        PRODUCER_ACCOUNT,
        min_resource_buffer,
    )
    .get()?;

    // Give producer account some more tokens for general use
    send(chain, token, alice, PRODUCER_ACCOUNT, 50_000_0000).get()?;

    let records = records(chain);
    let enabled = chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
        .enable_billing();
    enabled.get()?;

    Ok(system_writes(&records, chain, &enabled.trace))
}

/// What a transaction stored on the system's account, net, in billed
/// bytes, as `Transact` told it at settlement (gofractally/psibase#2437),
/// LESS THE RECORD OF THE TRANSACTION ITSELF AND LESS WHAT WAITED FROM
/// BEFORE IT ([`Waiting`]: what the settlement before stored, which
/// `Transact` hands on with this one), to be compared with what it
/// stored besides: `assert_eq!(system_writes(&records, &chain, &trace),
/// vec![…])`, an empty list for nothing. The comparison is exact. What
/// settlement itself writes comes after that reading, and is told with
/// the next settlement (`stored_after`).
///
/// THE RECORD OF THE TRANSACTION (gofractally/psibase#2512), for one that
/// is not sequenced, is a row of its own in `transact`'s table of applied
/// transactions ([`TRANSACTION_RECORD`]), and before it writes that row
/// the transaction removes up to two such rows whose expiration has
/// passed. How many stood is not in a transaction's trace: it is read
/// from the table, before the transaction (`records`, taken by
/// [`records`]) and after it. (A sequenced transaction leaves no row and
/// removes none: its account's row is rewritten at the size it has.)
pub(super) fn system_writes(
    records: &Records,
    chain: &psibase::Chain,
    trace: &psibase::TransactionTrace,
) -> SystemWrites {
    let settled = trace
        .storage_settled()
        .expect("the transaction was settled");
    SystemWrites(
        settled.system.objectiveAdded as i64
            - settled.system.objectiveRemoved as i64
            - records.net_of_one(chain)
            - records.waited().net(),
    )
}

/// WHAT A TRANSACTION STORED IN ALL UP TO ITS END, the record apart: what
/// `transact` told as the system's AND what it told as the root actions',
/// together, in the form of [`system_writes`].
///
/// For a transaction in which THE SERVICE WRITES ROWS OF ITS OWN INSIDE
/// AN ACTION (a row of fuel made when an escrow is taken in
/// `refresh_res` or `bill_to_sub`, an account row made for an inviter).
/// `transact` marks nothing as the system's inside an action: those
/// bytes are told in the action's figure, and the service, which
/// measured the write, takes them off it itself
/// (`tx_cache::started::taken_off`). Which of the two figures a refill
/// lands in depends on where the escrow was taken (at the start, which
/// is the system's by `transact`'s count, or in the action): the sum
/// does not. THAT THE PAYER IS CHARGED FOR NONE OF IT is not in this
/// figure: each test that uses it shows that beside it (the payer's
/// billing event, or its row).
pub(super) fn all_writes(
    records: &Records,
    chain: &psibase::Chain,
    trace: &psibase::TransactionTrace,
) -> SystemWrites {
    let settled = trace
        .storage_settled()
        .expect("the transaction was settled");
    SystemWrites(
        settled.system.objectiveAdded as i64 - settled.system.objectiveRemoved as i64
            + settled.user.objectiveAdded as i64
            - settled.user.objectiveRemoved as i64
            - records.net_of_one(chain)
            - records.waited().net(),
    )
}

/// WHAT ONE TRANSFER BY THE BILLING SERVICE ITSELF STORES IN THE TOKEN
/// SERVICE'S HISTORY LOG, in billed bytes, on the system's account: the
/// entry of a transfer between two accounts with no memo and no data
/// (taking an account's escrow, paying fees into a receiver's): the log
/// row (a key of 19 bytes, a value of 76), and for each of the two
/// accounts an index row of 27 bytes and one of 31: 316. Billing moves
/// funds only when an escrow is drained or filled, never for an ordinary
/// transaction: a test that expects this once fails if billing makes one
/// transfer more.
pub(super) const TRANSFER_LOG: i64 = (psibase::storage_cost(19, 76)
    + 2 * psibase::storage_cost(27, 0)
    + 2 * psibase::storage_cost(31, 0)) as i64;

/// See [`system_writes`]: the system's net besides the transaction's record.
#[derive(Debug, Clone, Copy)]
pub(super) struct SystemWrites(pub i64);

impl PartialEq<Vec<i64>> for SystemWrites {
    fn eq(&self, besides_the_record: &Vec<i64>) -> bool {
        self.0 == besides_the_record.iter().sum::<i64>()
    }
}

/// What a transaction's row in `transact`'s table of applied transactions
/// is counted as (`psibase::storage_cost`): a stored key of 23 bytes
/// (`transact`'s account, 8; the table, 2; the index, 1; the expiration,
/// 4; the first 64 bits of the id, 8) and a value of 12, 35 bytes in all:
/// 51.
pub(super) const TRANSACTION_RECORD: i64 = psibase::storage_cost(23, 12) as i64;

/// `transact`'s rows of applied transactions as they stood at one moment,
/// and what waited in its row for the next settlement at that moment.
pub(super) struct Records(Vec<(Vec<u8>, usize)>, Waiting);

/// `transact`'s rows of applied transactions as they stand now, and what
/// waits for the next settlement: read before a transaction, to say
/// afterwards what its record came to and what it was handed from before.
pub(super) fn records(chain: &psibase::Chain) -> Records {
    Records(transaction_record_rows(chain), waiting(chain))
}

/// WHAT WAITS IN `transact`'S ROW FOR THE NEXT SETTLEMENT
/// (gofractally/psibase#3478; `transact`'s table 8, one row of two
/// counts). A transaction has two calls of its billing service and none
/// after its end: what a settlement itself stores (a credit row or a disk
/// account row it makes, an escrow it takes), what the save of the event
/// tree's root stores after it, and what a block's start stores, are told
/// to nobody when they happen. `transact` keeps them, added and removed,
/// with the row's own bytes, and the next settlement is told of them in
/// the system's bytes and takes the row away. UNTIL THEN THE SERVICE'S
/// COUNT OF WHAT THE CHAIN HOLDS IS BEHIND BY WHAT THE ROW HOLDS.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Waiting {
    /// The row's two counts; nothing where no row is
    pub added: u64,
    pub removed: u64,
    /// What the row itself is counted as, where it is there. It is in
    /// `added`, from when the row was made.
    pub own_row: u64,
}

impl Waiting {
    /// What the chain holds that the service was not told of yet, in
    /// billed bytes: the row's own bytes are in it.
    pub(super) fn held(&self) -> i64 {
        self.added as i64 - self.removed as i64
    }

    /// What the next settlement is told for it in the system's bytes,
    /// added and removed: the row's own bytes are in both (it was made,
    /// and that settlement takes it away).
    pub(super) fn told(&self) -> (u64, u64) {
        (self.added, self.removed + self.own_row)
    }

    /// The net of what the next settlement is told for it: what was
    /// stored after the last reading a settlement was given, the row
    /// apart.
    pub(super) fn net(&self) -> i64 {
        self.held() - self.own_row as i64
    }
}

/// What waits in `transact`'s row now ([`Waiting`]); nothing where no row
/// is.
pub(super) fn waiting(chain: &psibase::Chain) -> Waiting {
    let key = psio::to_key(&(psibase::services::transact::SERVICE, 8u16, 0u8));
    match chain.kv_get_bytes(psibase::DbId::Service, &key) {
        None => Waiting::default(),
        Some(row) => {
            let (added, removed): (u64, u64) = psio::from_pssz(&row).expect("two counts");
            Waiting {
                added,
                removed,
                own_row: psibase::storage_cost(key.len() as u64, row.len() as u64),
            }
        }
    }
}

impl Records {
    /// What waited for the next settlement when these were read.
    pub(super) fn waited(&self) -> Waiting {
        self.1
    }

    /// How many of the rows have gone since, and how many are new.
    pub(super) fn changed(&self, chain: &psibase::Chain) -> (usize, usize) {
        let now = transaction_record_rows(chain);
        let gone = self.0.iter().filter(|row| !now.contains(row)).count();
        let new = now.iter().filter(|row| !self.0.contains(row)).count();
        (gone, new)
    }

    /// What the record of the ONE transaction applied since came to on the
    /// system's account: its own row, less the expired rows it removed
    /// (none, one or two). 51, 0 or -51, and which of them is read here.
    pub(super) fn net_of_one(&self, chain: &psibase::Chain) -> i64 {
        assert_eq!(TRANSACTION_RECORD, 51);
        let (gone, new) = self.changed(chain);
        assert_eq!(
            new, 1,
            "one transaction that is not sequenced was applied: one row"
        );
        assert!(
            gone <= 2,
            "a transaction removes at most two expired rows, not {gone}"
        );
        let net = rows_bytes(&transaction_record_rows(chain)) - rows_bytes(&self.0);
        assert_eq!(net, (1 - gone as i64) * TRANSACTION_RECORD);
        net
    }
}

/// What the settlement of the transaction just applied stored itself,
/// net, in billed bytes: what waits in `transact`'s row for the next
/// settlement ([`Waiting`]), the row apart; 0 when nothing waits. What
/// the save of the event tree's root stored after that settlement is in
/// it too.
///
/// AND WHAT THE START OF A BLOCK SINCE STORED, where one has started (the
/// tester starts a block after every call it pushes for a test). After a
/// transaction with no proven event that is nothing. AFTER ONE WITH A
/// PROVEN EVENT IT IS NOT, AND IT CAN BE LESS THAN NOTHING. Such a start
/// empties the tree's row, so what the save added comes off again; and
/// the merkle service takes the block's root into its row of the range,
/// which holds one hash for each set bit of the count of blocks: a root
/// that completes subtrees leaves that row SHORTER than it was (five
/// hashes to three is 120 billed bytes less), and at a range's end the
/// row goes. Read after such a start the figure is the start's and says
/// nothing of the transaction: for a transaction with a proven event it
/// is read before the start ([`stored_before_the_start`]).
///
/// (ONE CASE IS LEFT AS IT IS: the start of the block that ends a range,
/// every 128th by default, removes the range's row whatever the block
/// before it held, so a figure read after THAT start is less by the row
/// even with no proven event in the transaction. No test here reads one
/// that far along its chain.)
pub(super) fn stored_after(chain: &psibase::Chain) -> i64 {
    waiting(chain).net()
}

/// THE LEAST A PROVEN EVENT LEAVES WAITING, for the first transaction of
/// its block that has one and whose settlement stored nothing itself: the
/// tree's row, which the block's start left empty, is saved after the
/// settlement with one hash in it, 32 bytes longer, and a row is counted
/// at least a byte more for each byte it is longer
/// (`psibase::storage_cost`).
pub(super) const ONE_HASH: i64 = 32;

/// PUSHES `action` AS A TRANSACTION OF ITS OWN AND READS WHAT IT LEFT
/// WAITING ([`stored_after`]) BEFORE THE NEXT BLOCK STARTS; then starts
/// that block, as the tester does after a call it pushes for a test, so
/// the blocks are the same as with such a call. Returns the trace and
/// the figure. For a transaction with a proven event: see
/// [`stored_after`].
pub(super) fn stored_before_the_start(
    chain: &psibase::Chain,
    action: psibase::Action,
) -> (psibase::TransactionTrace, i64) {
    let trace = push_actions(chain, vec![action]);
    let waits = stored_after(chain);
    chain.start_block();
    (trace, waits)
}

/// What is in an escrow, asked by its beneficiary. Asked as a query, which is
/// not billed.
pub(super) fn escrow_balance(chain: &psibase::Chain, token_id: TID, address: Address) -> u64 {
    let trace = chain.run_action(
        psibase::RunMode::RPC,
        false,
        Tokens::pack_from(address.beneficiary).getEscrow(token_id, address),
    );
    assert!(trace.error.is_none(), "{:?}", trace.error_text());
    psio::from_pssz::<psibase::services::tokens::Escrow>(&trace.action_traces[0].raw_retval)
        .unwrap()
        .amount
        .value
}

/// The fees collected for `receiver` and not yet withdrawn.
pub(super) fn fees_held(chain: &psibase::Chain, token_id: TID, receiver: AccountNumber) -> u64 {
    escrow_balance(chain, token_id, fees_address(receiver))
}

/// The account's row (its fuel and its disk), as the node holds it.
pub(super) fn account_row(
    chain: &psibase::Chain,
    account: AccountNumber,
) -> Option<crate::tables::tables::DiskAccountRow> {
    use psibase::Table;
    chain
        .open::<_, crate::tables::tables::DiskAccountTable>()
        .get_index_pk()
        .get(&account)
}

/// The row of the fuel of the account's reserve named `sub`.
pub(super) fn reserve_row(
    chain: &psibase::Chain,
    account: AccountNumber,
    sub: &str,
) -> Option<crate::tables::tables::Credit> {
    use psibase::Table;
    chain
        .open::<_, crate::tables::tables::CreditTable>()
        .get_index_pk()
        .get(&(account, psibase::services::virtual_server::res_sub_tag(sub)))
}

/// What an account's row is billed as (`psibase::storage_cost` of its
/// key and value): what writing it for the first time adds.
pub(super) fn account_row_bytes(
    chain: &psibase::Chain,
    row: &crate::tables::tables::DiskAccountRow,
) -> i64 {
    use crate::tables::tables::DiskAccountTable;
    use psibase::{Table, TableRecord};
    let table = chain.open::<_, DiskAccountTable>();
    let prefix = psio::to_key(&(DiskAccountTable::SERVICE, DiskAccountTable::TABLE_INDEX));
    let key = table.serialize_key(0, &row.get_primary_key());
    psibase::storage_cost(
        (prefix.len() + key.data.len()) as u64,
        psio::to_pssz(row).len() as u64,
    ) as i64
}

/// What a row of a table is billed as, whether or not it is there: the
/// table's prefix, the primary index and the row's key, and its value.
pub(super) fn table_row_bytes<R: psibase::TableRecord, T: psibase::Table<R>>(
    chain: &psibase::Chain,
    row: &R,
) -> i64 {
    let table = chain.open::<_, T>();
    let prefix = psio::to_key(&(T::SERVICE, T::TABLE_INDEX));
    let key = table.serialize_key(0, &row.get_primary_key());
    psibase::storage_cost(
        (prefix.len() + key.data.len()) as u64,
        psio::to_pssz(row).len() as u64,
    ) as i64
}

/// Every row there is under a prefix of the objective database of
/// services (a service's account; with a table's number, that table): its
/// key and the size of its value.
pub(super) fn rows_under(chain: &psibase::Chain, prefix: &[u8]) -> Vec<(Vec<u8>, usize)> {
    chain
        .database_rows(psibase::DbId::Service)
        .into_iter()
        .filter(|(key, _)| key.starts_with(prefix))
        .collect()
}

/// What rows are billed as, in all.
pub(super) fn rows_bytes(rows: &[(Vec<u8>, usize)]) -> i64 {
    rows.iter()
        .map(|(key, value)| psibase::storage_cost(key.len() as u64, *value as u64) as i64)
        .sum()
}

/// `transact`'s rows of applied transactions (its table 3, the primary
/// index): one for each transaction that is not sequenced, until a later
/// transaction removes it after its expiration.
pub(super) fn transaction_record_rows(chain: &psibase::Chain) -> Vec<(Vec<u8>, usize)> {
    let mut prefix = psio::to_key(&(psibase::services::transact::SERVICE, 3u16));
    prefix.push(0);
    let rows = rows_under(chain, &prefix);
    for (key, value) in &rows {
        assert_eq!(
            (key.len(), *value),
            (23, 12),
            "a row of an applied transaction"
        );
    }
    rows
}

/// The fuel of `account` (of its reserve named `sub`); nothing while it
/// has no row.
pub(super) fn credit_of(chain: &psibase::Chain, account: AccountNumber, sub: Option<&str>) -> u64 {
    match sub {
        None => account_row(chain, account).map_or(0, |row| row.fuel),
        Some(sub) => reserve_row(chain, account, sub).map_or(0, |row| row.credit),
    }
}

/// WHAT A BLOCK'S CPU COSTS at the price of now: an account whose fuel is
/// under this at the start of a transaction is refilled from its escrow.
pub(super) fn block_cpu_cost(chain: &psibase::Chain) -> u64 {
    use crate::tables::tables::{NetworkSpecsTable, RateLimitPricingTable};
    use psibase::Table;
    let cpu_ns = chain
        .open::<_, NetworkSpecsTable>()
        .get_index_pk()
        .get(&())
        .expect("network specs")
        .cpu_ns;
    let unit = chain
        .open::<_, RateLimitPricingTable>()
        .get_index_pk()
        .get(&0u8)
        .expect("cpu pricing")
        .billable_unit;
    let whole = cpu_ns / unit * unit;
    let trace = chain.run_action(
        psibase::RunMode::RPC,
        false,
        Wrapper::pack_from(PRODUCER_ACCOUNT).get_cpu_cost(whole),
    );
    assert!(trace.error.is_none(), "{:?}", trace.error_text());
    psio::from_pssz::<Quantity>(&trace.action_traces[0].raw_retval)
        .unwrap()
        .value
}

/// Every call the billing service made into the token service in one
/// transaction, by the method called: what billing cost the token
/// service. (Read from the trace, which the tester keeps; nothing in the
/// service depends on it.)
pub(super) fn token_calls(trace: &psibase::TransactionTrace) -> Vec<String> {
    fn walk(atrace: &psibase::ActionTrace, calls: &mut Vec<String>) {
        let action = &atrace.action;
        if action.sender == Wrapper::SERVICE && action.service == Tokens::SERVICE {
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
    pub ui: Vec<(
        Vec<AccountNumber>,
        psibase::services::virtual_server::Billed,
    )>,
    pub history: usize,
    /// The UI events of the blocks' starts, to everybody.
    pub summaries: Vec<psibase::services::virtual_server::Summary>,
}

pub(super) fn billing_events(chain: &psibase::Chain) -> BillingEvents {
    use psibase::services::virtual_server::{Billed, Summary, UI_EVENT_BILLED, UI_EVENT_SUMMARY};
    chain.finish_block();
    let u16_at = |bytes: &[u8], at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]) as usize;
    let u64_at =
        |bytes: &[u8], at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
    let mut events = BillingEvents {
        ui: Vec::new(),
        history: 0,
        summaries: Vec::new(),
    };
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
        if emitted.kind == 0 && event_bit == UI_EVENT_SUMMARY {
            assert_eq!(event[6], 1, "the summary of a block is for everybody");
            events
                .summaries
                .push(Summary::unpack(data).expect("a summary"));
        } else if emitted.kind == 0 {
            assert_eq!(event_bit, UI_EVENT_BILLED);
            assert_eq!(event[6], 0, "a billing event is never public");
            let readers = event[11..body]
                .chunks(8)
                .map(|account| AccountNumber::new(u64::from_le_bytes(account.try_into().unwrap())))
                .collect();
            events
                .ui
                .push((readers, Billed::unpack(data).expect("a billing event")));
        } else if u64_at(data, 0) == psibase::MethodNumber::from("billed").value {
            events.history += 1;
        }
    }
    events
}

/// THE SETTLEMENT'S NAME as a trace says it: what [`refused_at`] answers
/// for a charge refused when the transaction is settled. Every charge is
/// asked for there: the size, the time and the disk.
pub(super) fn at_settlement() -> String {
    psibase::MethodNumber::from("endTransaction").to_string()
}

/// `transact` IS TOLD THAT NOBODY BILLS (the null account), by a
/// transaction the producer stages as `transact`. From here on `transact`
/// makes no call of the billing interface on this chain, and the service
/// is called only by hand ([`billed_by_hand`]). What transactions store
/// after this is told to nobody, so the books of disk are not looked at
/// on such a chain.
pub(super) fn transact_names_nobody(chain: &psibase::Chain) {
    chain
        .propose::<psibase::services::transact::Wrapper>(
            PRODUCER_ACCOUNT,
            psibase::services::transact::SERVICE,
        )
        .setBillingService(AccountNumber::new(0))
        .get()
        .unwrap();
}

/// THE TWO CALLS OF THE BILLING INTERFACE, SENT BY HAND AS `transact`, in
/// one transaction the producer stages: a transaction of `payer`'s that
/// is `net_bytes` long, states `claim_gas` for its proofs, ran `cpu_ns`
/// nanoseconds and stored nothing. `startTransaction` and `endTransaction`
/// and nothing between them.
///
/// ONLY ON A CHAIN WHOSE `transact` NAMES NOBODY
/// ([`transact_names_nobody`]): there these two are the only calls the
/// service gets in the transaction. Where `transact` names the service it
/// makes the two calls itself, for the producer's staged transaction, and
/// a second settlement in one transaction is refused by the service.
///
/// What it is for: a charge of a time and a stated gas chosen to the
/// unit. A transaction a tester really runs is billed the time its run
/// took, which is never the same twice.
pub(super) fn billed_by_hand(
    chain: &psibase::Chain,
    payer: AccountNumber,
    net_bytes: u32,
    cpu_ns: u64,
    claim_gas: u64,
) -> ChainEmptyResult {
    use psibase::services::billing::{TransactionStart, TransactionUsage};
    let as_transact = |method: &str, arguments: Vec<u8>| psibase::Action {
        sender: psibase::services::transact::SERVICE,
        service: Wrapper::SERVICE,
        method: psibase::MethodNumber::from(method),
        rawData: arguments.into(),
    };
    // (The service reads the block from the node's status row, not from
    // the record: the two members that name it are not looked at.)
    let start = TransactionStart {
        payer,
        actor: payer,
        netBytes: net_bytes,
        claimGas: claim_gas,
        blockNum: 0,
        blockTime: psibase::BlockTime::from_ticks(0),
    };
    let usage = TransactionUsage {
        cpuNs: cpu_ns,
        systemStored: Default::default(),
        storedByAction: Vec::new(),
        calledServices: Vec::new(),
    };
    let result = psibase::services::staged_tx::Wrapper::push_from(chain, PRODUCER_ACCOUNT).propose(
        vec![
            as_transact("startTransaction", psio::to_pssz(&(start,))),
            as_transact("endTransaction", psio::to_pssz(&(usage,))),
        ],
        true,
    );
    ChainEmptyResult {
        trace: result.trace,
    }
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
/// were made inside its own action `within` (the action's name as it is
/// declared: `startTransaction`, `endTransaction`).
pub(super) fn called_in(trace: &psibase::TransactionTrace, within: &str, method: &str) -> usize {
    fn walk(atrace: &psibase::ActionTrace, inside: bool, within: &str, method: &str) -> usize {
        let action = &atrace.action;
        let inside = inside
            || (action.service == Wrapper::SERVICE
                && action.method == psibase::MethodNumber::from(within));
        let own = (inside
            && action.sender == Wrapper::SERVICE
            && action.service == Tokens::SERVICE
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
    trace
        .action_traces
        .iter()
        .map(|atrace| walk(atrace, false, within, method))
        .sum()
}

/// `sender` stores `bytes` billed bytes of new objective state in one
/// transaction: rows of the test service `t-storage` (the package
/// TestStorage), each a stored key of 20 bytes and a value of at most 8 MB,
/// numbered from `first`. What the node's notice of a write used to be
/// sent by hand for (gofractally/psibase#2437: there is no such notice;
/// storage is what a transaction really stored).
pub(super) fn store(
    chain: &psibase::Chain,
    sender: AccountNumber,
    first: u8,
    bytes: u64,
) -> psibase::TransactionTrace {
    const KEY: u64 = 20;
    const MOST: u64 = 8_000_000;
    // The least row whose every byte more is one byte more billed: 159
    // bytes of value, 179 with its key, billed 315.
    const LINEAR: u64 = 315;
    // A row of `value` bytes of value there costs 136 + 20 + its value.
    let value_of = |row: u64| -> u64 {
        if row >= LINEAR {
            row - 136 - KEY
        } else {
            // Below that the figure is the curve's and not every number
            // of bytes is a row's (256 is: a value of 133).
            (0..159)
                .find(|value| psibase::storage_cost(KEY, *value) == row)
                .unwrap_or_else(|| panic!("no row of the test service is billed {row} bytes"))
        }
    };
    let mut actions = Vec::new();
    let (mut left, mut id) = (bytes, first);
    while left > 0 {
        let mut row = left.min(136 + KEY + MOST);
        // (Never leave less than a row that is exact for any size.)
        if left - row != 0 && left - row < LINEAR {
            row -= LINEAR;
        }
        let value = value_of(row);
        assert_eq!(psibase::storage_cost(KEY, value), row);
        actions.push(t_storage::Wrapper::pack_from(sender).put(id, KEY as u32, value as u32));
        left -= row;
        id += 1;
    }
    push_actions(chain, actions)
}

/// `sender` removes the rows `store` wrote, numbered `first..first + count`.
pub(super) fn unstore(
    chain: &psibase::Chain,
    sender: AccountNumber,
    first: u8,
    count: u8,
) -> psibase::TransactionTrace {
    push_actions(
        chain,
        (first..first + count)
            .map(|id| t_storage::Wrapper::pack_from(sender).remove(id, 20))
            .collect(),
    )
}

pub(super) fn push_actions(
    chain: &psibase::Chain,
    actions: Vec<psibase::Action>,
) -> psibase::TransactionTrace {
    let mut trx = psibase::Transaction {
        tapos: Default::default(),
        actions,
        claims: vec![],
    };
    chain.fill_tapos(&mut trx, 2);
    chain.push(&psibase::SignedTransaction {
        transaction: psio::pssz::Nested::new(&trx).unwrap(),
        proofs: Default::default(),
        subjectiveData: None,
    })
}
