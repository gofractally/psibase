//! Backed 10-gwei-unit token, deterministic 2-of-3 vault batches and proof-only settlement.
//!
//! The token is a `tokens` token the bridge controls. Where funds are:
//!
//! - `eth.<account>.16`: what the bridge HOLDS FOR an account. The
//!   bridge offers this escrow (deposits land, it moves in part, and its
//!   beneficiary may withdraw from it), so a user puts a withdrawal's
//!   allowance into it with one `tokens.transfer`, and everything the
//!   bridge pays anybody (a deposit's credit, the treasury's fee, the
//!   publisher's bounty, a cancelled allowance) is paid INTO it: a
//!   trustee's deposit into its own escrow lands whatever the account has
//!   said about the token, so no payment waits to be accepted and none can
//!   make a proof fail.
//! - `eth.eth` (the bridge's own balance): exactly the
//!   allowances LOCKED for withdrawals that were asked for (`Config::escrow`).
//!   The bridge rejects the token for its own balance, so nobody else can
//!   put anything there; what it mints leaves in the same action.
use ethbridge_core as bridge;
use ethrelay_core as eth;
use psibase::services::tokens::{self, Address, Wrapper as Tokens};
use psibase::*;

/// The type of the escrow the bridge holds for an account
/// (`eth.<account>.16`): the first a trustee may give a meaning.
pub const HELD: tokens::Kind = tokens::Kind::FIRST_FREE;
/// The terms of the bridge's offer for it: the account (its beneficiary)
/// may withdraw what is not locked, the bridge (its trustee) takes a
/// withdrawal's allowance out of it, and any part may leave. Its trustee
/// and its beneficiary deposit into it; nobody else does.
pub const HELD_SETTINGS: tokens::Terms =
    tokens::Terms::TRUSTEE_WITHDRAWS.with(tokens::Terms::BENEFICIARY_WITHDRAWS);
/// The token's name: with the bridge's account `eth` as its issuer the
/// token is called `eth` (a name that is its issuer's account name is
/// shown alone).
pub const TOKEN_NAME: &str = "eth";

/// What the bridge holds for `account`.
pub fn held_for(account: AccountNumber) -> Address {
    Address::held(SERVICE, account, HELD)
}
#[psibase::service_tables]
pub mod tables {
    use super::*;
    #[table(name = "ConfigTable", index = 0)]
    #[derive(
        Clone,
        Debug,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Config {
        pub chain_id: u64,
        pub deployment: String,
        pub vault: String,
        pub code_hash: String,
        pub token: u32,
        pub treasury: AccountNumber,
        pub fee_bps: u16,
        pub publisher_bps: u16,
        pub withdrawal_fee: u64,
        pub batch_size: u32,
        pub next_request: u64,
        pub next_batch: u64,
        pub active: Option<u64>,
        pub reserve: u64,
        pub liability: u64,
        pub escrow: u64,
        pub paused: bool,
    }
    impl Config {
        #[primary_key]
        fn pk(&self) {}
    }
    #[table(name = "CustodyTable", index = 1)]
    #[derive(
        Clone,
        Debug,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Custody {
        #[primary_key]
        pub index: u8,
        pub key: u32,
        pub provider: AccountNumber,
        pub public: String,
        pub address: String,
    }
    #[table(name = "DepositTable", index = 2)]
    #[derive(
        Clone,
        Debug,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Deposit {
        #[primary_key]
        pub id: u64,
        pub owner: AccountNumber,
        pub amount: u64,
        pub credited: u64,
        pub fee: u64,
        pub bounty: u64,
        pub publisher: AccountNumber,
        pub block: String,
        pub transaction_index: u64,
        pub log_index: u32,
    }
    impl Deposit {
        #[secondary_key(1)]
        fn by_owner(&self) -> (AccountNumber, u64) {
            (self.owner, self.id)
        }
    }
    #[table(name = "RequestTable", index = 3)]
    #[derive(
        Clone,
        Debug,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Request {
        #[primary_key]
        pub id: u64,
        pub owner: AccountNumber,
        pub address: String,
        pub amount: u64,
        pub fee: u64,
        pub created: u64,
        pub status: u8,
        pub batch: Option<u64>,
    }
    impl Request {
        #[secondary_key(1)]
        fn by_status(&self) -> (u8, u64) {
            (self.status, self.id)
        }
        #[secondary_key(2)]
        fn by_owner(&self) -> (AccountNumber, u64) {
            (self.owner, self.id)
        }
    }
    #[table(name = "BatchTable", index = 4)]
    #[derive(
        Clone,
        Debug,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Batch {
        #[primary_key]
        pub nonce: u64,
        pub payments: String,
        pub payments_hash: String,
        pub digest: String,
        pub total: u64,
        pub requests: Vec<u64>,
        pub signing_requests: Vec<u64>,
        pub signatures: Vec<String>,
        pub calldata: String,
        pub status: u8,
        pub block: String,
    }
}
pub use tables::*;
fn must<T>(r: eth::Result<T>) -> T {
    ethrelay::must(r)
}
fn plus(a: u64, b: u64) -> u64 {
    a.checked_add(b).expect("ETH accounting overflow")
}
pub fn config() -> Config {
    ConfigTable::read()
        .get_index_pk()
        .get(&())
        .expect("ETH bridge not initialized")
}
fn audit(c: &Config) {
    assert_eq!(c.reserve, c.liability, "ETH reserve/liability mismatch");
    // The bridge's own balance is the locked allowances and nothing else.
    assert_eq!(
        Tokens::call().getBalance(c.token, SERVICE).value,
        c.escrow,
        "ETH withdrawal escrow mismatch"
    );
    let t = Tokens::call().getToken(c.token).expect("ETH bridge token");
    assert!(
        t.issued - t.retired <= c.liability,
        "Unbacked ETH token supply"
    );
}
fn save(c: &Config) {
    audit(c);
    ConfigTable::read_write().put(c).unwrap();
    // Every action that changes the bridge's totals ends here.
    Wrapper::emit().history().stateChanged(
        Audience::public(),
        c.reserve,
        c.escrow,
        c.active,
        c.paused,
    );
}
/// To the account a row is of, and nobody else.
fn to(owner: AccountNumber) -> Audience {
    Audience::of(&[owner])
}
fn batch_changed(b: &Batch) {
    Wrapper::emit().history().batchChanged(
        Audience::public(),
        b.nonce,
        b.status,
        b.signatures.iter().filter(|s| !s.is_empty()).count() as u8,
        !b.calldata.is_empty(),
    );
}
fn live() -> Config {
    let c = config();
    assert!(!c.paused, "ETH bridge paused");
    let _ = ethrelay::Wrapper::call().assertLive();
    audit(&c);
    c
}
/// Pays `n` out of the bridge's own balance into what it holds for
/// `owner`: it lands whatever `owner` has said about the token, and is
/// theirs to withdraw.
fn credit(c: &Config, owner: AccountNumber, n: u64, memo: &str) {
    if n > 0 {
        Tokens::call().transfer(
            c.token,
            Address::own(SERVICE),
            held_for(owner),
            n.into(),
            memo.into(),
            vec![],
            tokens::TransferFlags::NONE,
            tokens::Terms::NONE,
        );
    }
}
fn receipt(block: &str, fact: &str) -> eth::ReceiptFact {
    let h = ethrelay::Wrapper::call().check(block.into());
    let eth::Fact::Receipt(f) = ethrelay::evidence(fact) else {
        panic!("Receipt evidence required")
    };
    assert_eq!(
        h.receipts_root, f.receipts_root,
        "Receipt does not belong to authenticated Ethereum block"
    );
    f
}
// Runtime hash generated reproducibly from the pinned Solidity compiler.
pub const VAULT_CODE_HASH: &str = include_str!("../../offchain/contracts/runtime.keccak");
#[psibase::service(name = "eth", tables = "tables")]
#[allow(non_snake_case)]
pub mod service {
    use super::*;
    #[action]
    fn requestKeys(providers: Vec<AccountNumber>) -> Vec<u32> {
        assert_eq!(get_sender(), Wrapper::SERVICE, "ETH key request authority");
        assert_eq!(providers.len(), 3, "Three ETH custody providers required");
        assert!(
            ConfigTable::read().get_index_pk().get(&()).is_none(),
            "ETH bridge already initialized"
        );
        let mut distinct = providers.clone();
        distinct.sort_by_key(|a| a.value);
        distinct.dedup();
        assert_eq!(distinct.len(), 3, "Independent ETH providers required");
        providers
            .into_iter()
            .enumerate()
            .map(|(i, provider)| {
                assert!(
                    CustodyTable::read()
                        .get_index_pk()
                        .get(&(i as u8))
                        .is_none(),
                    "Custody keys already requested"
                );
                let key = signing::Wrapper::call().newKey(provider);
                CustodyTable::read_write()
                    .put(&Custody {
                        index: i as u8,
                        key,
                        provider,
                        public: String::new(),
                        address: String::new(),
                    })
                    .unwrap();
                key
            })
            .collect()
    }
    #[action]
    fn init(
        chain_id: u64,
        deployment: String,
        vault: String,
        block: String,
        account_fact: String,
        configured_fact: String,
        treasury: AccountNumber,
        batch_size: u32,
        withdrawal_fee: u64,
    ) {
        assert_eq!(
            get_sender(),
            Wrapper::SERVICE,
            "ETH bridge initialization authority"
        );
        assert!(
            ConfigTable::read().get_index_pk().get(&()).is_none(),
            "ETH bridge already initialized"
        );
        assert!(
            chain_id > 0 && (1..=32).contains(&batch_size),
            "ETH initialization policy"
        );
        let deployment = eth::hex(must(eth::bytes::<32>(&deployment)));
        assert_ne!(
            deployment,
            "00".repeat(32),
            "ETH deployment identity required"
        );
        let vault = must(bridge::address(&vault));
        let h = ethrelay::Wrapper::call().check(block.clone());
        let eth::Fact::Account(a) = ethrelay::evidence(&account_fact) else {
            panic!("Vault account evidence required")
        };
        assert_eq!(
            (a.state_root, a.address),
            (h.state_root, vault.clone()),
            "Vault account anchor mismatch"
        );
        assert_eq!(
            a.code_hash,
            VAULT_CODE_HASH.trim(),
            "Unreviewed ETH vault runtime"
        );
        let f = receipt(&block, &configured_fact);
        let (identity, chain, addresses) = must(bridge::configured(&f, &vault));
        assert_eq!(
            (identity, chain),
            (deployment.clone(), chain_id),
            "ETH vault deployment/network mismatch"
        );
        for i in 0..3u8 {
            let mut custody = CustodyTable::read()
                .get_index_pk()
                .get(&i)
                .expect("Request ETH custody keys first");
            let key = signing::Wrapper::call().getKey(custody.key);
            assert_eq!(
                (key.owner, key.provider),
                (Wrapper::SERVICE, custody.provider),
                "ETH signing key owner/provider mismatch"
            );
            custody.public = must(signing_core::child_public(&key.public_root, &[0, 0]));
            custody.address = must(bridge::public_address(&custody.public));
            assert_eq!(
                custody.address, addresses[i as usize],
                "Vault signer differs from bridge-owned key"
            );
            CustodyTable::read_write().put(&custody).unwrap();
        }
        let t = Tokens::call();
        // The bridge is the token's issuer, for good: it creates it, with
        // its name. Unrecallable; it routes nothing of the token to
        // itself; nobody but the bridge puts the token into the bridge's
        // own balance; and the escrow it holds for each account.
        let token = t.createNamed(
            8.try_into().unwrap(),
            u64::MAX.into(),
            tokens::TokenSettings::UNRECALLABLE,
            tokens::Proxies::NONE,
            psibase::services::token_types::TokenName::from_exact(TOKEN_NAME).unwrap(),
        );
        t.setState(token, tokens::STATE_REJECT);
        t.setOffer(token, HELD, Some(HELD_SETTINGS));
        let c = Config {
            chain_id,
            deployment,
            vault,
            code_hash: a.code_hash,
            token,
            treasury,
            fee_bps: 10,
            publisher_bps: 5000,
            withdrawal_fee,
            batch_size,
            next_request: 1,
            next_batch: 0,
            active: None,
            reserve: 0,
            liability: 0,
            escrow: 0,
            paused: false,
        };
        save(&c);
    }
    #[action]
    fn deposit(block: String, fact_json: String) {
        let mut c = live();
        let f = receipt(&block, &fact_json);
        let (id, owner, amount) = must(bridge::deposit(&f, &c.vault));
        assert!(
            DepositTable::read().get_index_pk().get(&id).is_none(),
            "ETH deposit already credited"
        );
        let owner = AccountNumber::new(owner);
        let (net, treasury, bounty) = must(bridge::split(amount, c.fee_bps, c.publisher_bps));
        c.reserve = plus(c.reserve, amount);
        c.liability = plus(c.liability, amount);
        Tokens::call().mint(c.token, amount.into(), "Proven ETH vault deposit".into());
        credit(&c, owner, net, "ETH deposit net of fee");
        credit(&c, c.treasury, treasury, "ETH deposit service fee");
        credit(&c, get_sender(), bounty, "ETH deposit proof bounty");
        DepositTable::read_write()
            .put(&Deposit {
                id,
                owner,
                amount,
                credited: net,
                fee: amount - net,
                bounty,
                publisher: get_sender(),
                block,
                transaction_index: f.transaction_index,
                log_index: f.log_index,
            })
            .unwrap();
        Wrapper::emit()
            .history()
            .depositCredited(to(owner), id, owner, net);
        save(&c);
    }
    #[action]
    fn withdraw(address: String, amount: u64) -> u64 {
        let mut c = live();
        let address = must(bridge::address(&address));
        assert_ne!(address, c.vault, "Use an external ETH recipient");
        assert!(amount > 0, "Empty ETH withdrawal");
        let locked = plus(amount, c.withdrawal_fee);
        // Taken here, in the action that records the lock, out of what the
        // sender put up with the bridge: it fails if that is not enough.
        Tokens::call().transfer(
            c.token,
            held_for(get_sender()),
            Address::own(SERVICE),
            locked.into(),
            "ETH withdrawal authorization".into(),
            vec![],
            tokens::TransferFlags::NONE,
            tokens::Terms::NONE,
        );
        c.escrow = plus(c.escrow, locked);
        let id = c.next_request;
        c.next_request = plus(id, 1);
        RequestTable::read_write()
            .put(&Request {
                id,
                owner: get_sender(),
                address,
                amount,
                fee: c.withdrawal_fee,
                created: ethrelay::now(),
                status: 0,
                batch: None,
            })
            .unwrap();
        Wrapper::emit()
            .history()
            .withdrawalChanged(to(get_sender()), id, get_sender(), 0, None);
        save(&c);
        id
    }
    #[action]
    fn cancel(request: u64) {
        let mut c = config();
        audit(&c);
        let mut r = RequestTable::read()
            .get_index_pk()
            .get(&request)
            .expect("Unknown ETH request");
        assert_eq!(r.owner, get_sender(), "ETH request owner required");
        assert_eq!(r.status, 0, "Committed ETH withdrawal cannot be cancelled");
        let locked = plus(r.amount, r.fee);
        credit(&c, r.owner, locked, "Cancelled queued ETH withdrawal");
        c.escrow -= locked;
        r.status = 3;
        RequestTable::read_write().put(&r).unwrap();
        Wrapper::emit()
            .history()
            .withdrawalChanged(to(r.owner), r.id, r.owner, 3, None);
        save(&c);
    }
    #[action]
    fn makeBatch() -> u64 {
        let mut c = live();
        assert!(c.active.is_none(), "Prior ETH batch must finalize first");
        let requests: Vec<_> = RequestTable::read()
            .get_index_by_status()
            .range((0, 0)..=(0, u64::MAX))
            .take(c.batch_size as usize)
            .collect();
        assert!(!requests.is_empty(), "No queued ETH withdrawals");
        assert!(
            requests.len() == c.batch_size as usize
                || ethrelay::now() >= plus(requests[0].created, 300),
            "ETH batch waits five minutes or request threshold"
        );
        let payments: Vec<_> = requests
            .iter()
            .map(|r| bridge::Payment {
                request: r.id,
                address: r.address.clone(),
                amount: r.amount,
            })
            .collect();
        let total = payments.iter().fold(0, |n, p| plus(n, p.amount));
        let nonce = c.next_batch;
        assert!(nonce < u64::MAX, "ETH batch nonce exhausted");
        let digest = eth::hex(must(bridge::digest(
            c.chain_id,
            &c.vault,
            &c.deployment,
            nonce,
            &payments,
        )));
        let mut signing_requests = vec![];
        for i in 0..3u8 {
            let key = CustodyTable::read().get_index_pk().get(&i).unwrap();
            signing_requests.push(signing::Wrapper::call().requestHash(
                key.key,
                vec![0, 0],
                digest.clone(),
            ));
        }
        for mut r in requests.clone() {
            r.status = 1;
            r.batch = Some(nonce);
            RequestTable::read_write().put(&r).unwrap();
            Wrapper::emit()
                .history()
                .withdrawalChanged(to(r.owner), r.id, r.owner, 1, Some(nonce));
        }
        let batch = Batch {
            nonce,
            payments: serde_json::to_string(&payments).unwrap(),
            payments_hash: eth::hex(must(bridge::payments_hash(&payments))),
            digest,
            total,
            requests: requests.iter().map(|r| r.id).collect(),
            signing_requests,
            signatures: vec![String::new(); 3],
            calldata: String::new(),
            status: 0,
            block: String::new(),
        };
        BatchTable::read_write().put(&batch).unwrap();
        batch_changed(&batch);
        c.active = Some(nonce);
        save(&c);
        nonce
    }
    #[action]
    fn gather(batch: u64, signer: u8) {
        let c = live();
        assert!(signer < 3, "ETH signer index");
        let mut b = BatchTable::read()
            .get_index_pk()
            .get(&batch)
            .expect("Unknown ETH batch");
        assert_eq!(b.status, 0, "ETH batch already finalized");
        let key = CustodyTable::read().get_index_pk().get(&signer).unwrap();
        let r = signing::Wrapper::call().getRequest(b.signing_requests[signer as usize]);
        assert!(
            r.complete
                && r.key == key.key
                && r.path == vec![0, 0]
                && r.public_key == key.public
                && r.hash == b.digest,
            "ETH signature request binding"
        );
        b.signatures[signer as usize] =
            must(bridge::recoverable(&key.public, &b.digest, &r.signature));
        let mut ready: Vec<_> = b
            .signatures
            .iter()
            .enumerate()
            .filter(|(_, s)| !s.is_empty())
            .map(|(i, s)| {
                (
                    CustodyTable::read()
                        .get_index_pk()
                        .get(&(i as u8))
                        .unwrap()
                        .address,
                    s.clone(),
                )
            })
            .collect();
        ready.sort_by(|a, b| a.0.cmp(&b.0));
        if ready.len() >= 2 {
            let p: Vec<bridge::Payment> = serde_json::from_str(&b.payments).unwrap();
            b.calldata = must(bridge::calldata(
                b.nonce,
                &p,
                &ready[..2].iter().map(|s| s.1.clone()).collect::<Vec<_>>(),
            ));
        }
        BatchTable::read_write().put(&b).unwrap();
        batch_changed(&b);
        save(&c);
    }
    #[action]
    fn complete(batch: u64, block: String, fact_json: String) {
        let mut c = live();
        let mut b = BatchTable::read()
            .get_index_pk()
            .get(&batch)
            .expect("Unknown ETH batch");
        assert_eq!(b.status, 0, "ETH batch already completed");
        assert_eq!(c.active, Some(batch), "ETH batch nonce mismatch");
        let f = receipt(&block, &fact_json);
        let (nonce, hash, total) = must(bridge::completed(&f, &c.vault));
        assert_eq!(
            (nonce, hash, total),
            (batch, b.payments_hash.clone(), b.total),
            "ETH vault executed different payments"
        );
        for id in &b.requests {
            let mut r = RequestTable::read().get_index_pk().get(id).unwrap();
            assert_eq!(
                (r.status, r.batch),
                (1, Some(batch)),
                "ETH withdrawal reservation mismatch"
            );
            let locked = plus(r.amount, r.fee);
            Tokens::call().burn(
                c.token,
                r.amount.into(),
                "Finalized ETH allocated to recipient".into(),
            );
            credit(&c, c.treasury, r.fee, "ETH withdrawal service fee");
            c.escrow -= locked;
            r.status = 2;
            RequestTable::read_write().put(&r).unwrap();
            Wrapper::emit()
                .history()
                .withdrawalChanged(to(r.owner), r.id, r.owner, 2, Some(batch));
        }
        c.reserve -= total;
        c.liability -= total;
        c.active = None;
        c.next_batch = plus(batch, 1);
        b.status = 1;
        b.block = block;
        BatchTable::read_write().put(&b).unwrap();
        batch_changed(&b);
        save(&c);
    }
    /// Permissionless relay coordination under this app's native wallet namespace.
    #[action]
    fn relay(fact_json: String, child: Option<String>) {
        match ethrelay::evidence(&fact_json) {
            eth::Fact::Update(_) => {
                assert!(child.is_none(), "Unexpected relay child");
                ethrelay::Wrapper::call().update(fact_json);
            }
            eth::Fact::Header(_) => ethrelay::Wrapper::call()
                .backfill(child.expect("Authenticated child required"), fact_json),
            _ => panic!("Unsupported relay evidence"),
        }
    }

    #[action]
    fn getState() -> Config {
        config()
    }
    /// What the bridge holds for `account` (`eth.<account>.16`): what
    /// a withdrawal is taken from. For the bridge's own query service,
    /// which tells it to that account only: an escrow is read by its
    /// trustee, its beneficiary and the token's owner, and nobody else.
    #[action]
    fn heldFor(account: AccountNumber) -> u64 {
        assert_eq!(
            Some(get_sender()),
            AccountNumber::from_exact("eth+1").ok(),
            "For the bridge's query service"
        );
        Tokens::call()
            .getEscrow(config().token, held_for(account))
            .amount
            .value
    }

    // What a client that shows the bridge follows. An event is STREAMED to
    // the audience that is its first argument (`public` below is who may
    // query the stored event, another thing). Each is small and of fixed size (an event carries at most 2,048 bytes; a record of
    // bounded size cannot later be given a member of unbounded size).

    /// A deposit was credited: to its owner, into what the bridge holds
    /// for them. `credited` is net of the fee.
    #[event(history)]
    pub fn depositCredited(who: Audience, id: u64, owner: AccountNumber, credited: u64) {}
    /// A withdrawal request was made or changed: to its owner. `status`:
    /// 0 queued, 1 in a batch, 2 allocated on Ethereum, 3 cancelled.
    #[event(history)]
    pub fn withdrawalChanged(
        who: Audience,
        id: u64,
        owner: AccountNumber,
        status: u8,
        batch: Option<u64>,
    ) {
    }
    /// A batch was made, a signature gathered, or the batch finalized: to
    /// everybody. `signatures`: how many of the three are gathered;
    /// `ready`: its call can be executed on Ethereum.
    #[event(history, public)]
    pub fn batchChanged(who: Audience, nonce: u64, status: u8, signatures: u8, ready: bool) {}
    /// The bridge's totals changed: to everybody.
    #[event(history, public)]
    pub fn stateChanged(
        who: Audience,
        reserve: u64,
        escrow: u64,
        active: Option<u64>,
        paused: bool,
    ) {
    }
}
#[cfg(all(test, target_family = "wasm"))]
mod tests;
