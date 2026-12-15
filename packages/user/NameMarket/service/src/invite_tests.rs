//! A name that is sold, taken with an invite: the invite service
//! (packages/user/Invite, `redeem`) buys it here out of the invite's gift
//! and hands on what is left.
//!
//! On a booted chain: the network's token (`Genesis`: PSI, 4 decimal
//! places, billing on) is the token gifts are in and the token names are
//! sold for; the invite service and its credentials as packaged, this
//! service as built from this tree. An invite is used the way a sign-up
//! uses it: a transaction signed with the invite's key alone.

use crate::Wrapper;
use p256::ecdsa::{signature::hazmat::PrehashSigner, Signature, SigningKey};
use p256::pkcs8::DecodePrivateKey;
use psibase::services::accounts::{NewAccountMode, Wrapper as Accounts};
use psibase::services::auth_sig::{KeySpec, SubjectPublicKeyInfo};
use psibase::services::credentials::CREDENTIAL_SENDER;
use psibase::services::invite::{self, InvPayload, Wrapper as Invite};
use psibase::services::token_types::Quantity;
use psibase::services::tokens::{self, Address, AddressRow, Wrapper as Tokens, KIND_PENDING};
use psibase::services::virtual_server::{fuel_address, Wrapper as VirtualServer};
use psibase::tester::PRODUCER_ACCOUNT;
use psibase::*;

const INVITER: AccountNumber = account!("inviter1");
const INVITE: AccountNumber = account!("invite");
const MARKET: AccountNumber = Wrapper::SERVICE;
/// One PSI in the token's smallest unit.
const PSI: u64 = 1_0000;
const FUEL: u64 = 100 * PSI;
const GIFT: u64 = 100 * PSI;
/// What a name of five characters, and one of eleven, costs.
const PRICE: u64 = 25 * PSI;
/// What a name of six characters costs: more than the gift.
const DEAR: u64 = 150 * PSI;

const NO_GIFT: &str =
    "This name is sold at the name market and this invite carries no gift to buy it with";
const TOO_SMALL: &str =
    "This name is sold at the name market and this invite's gift does not cover its price";

/// A P-256 key pair: the public key as DER, and the signing key.
struct Key {
    public: Vec<u8>,
    secret: SigningKey,
}
impl Key {
    fn new() -> Key {
        let (public, private) = psibase::generate_keypair().unwrap();
        Key {
            public: pem::parse(public.trim()).unwrap().into_contents(),
            secret: SigningKey::from_pkcs8_pem(&private).unwrap(),
        }
    }
    fn spec(&self) -> KeySpec {
        KeySpec {
            key: SubjectPublicKeyInfo(self.public.clone()),
            seq: 0,
            verifier: None,
        }
    }
}

#[track_caller]
fn rpc<T: psio::pssz::PsszUnpack<psio::Pssz> + psio::pssz::PsszPack<psio::Pssz>>(
    chain: &Chain,
    action: Action,
) -> T {
    let trace = chain.run_action(RunMode::RPC, false, action);
    assert!(trace.error.is_none(), "{:?}", trace.error_text());
    psio::from_pssz::<T>(&trace.action_traces[0].raw_retval).unwrap()
}

struct World {
    chain: Chain,
    token: u32,
    /// What `giftInvite` takes beyond the fuel and the gift.
    cost: u64,
}

impl World {
    /// Billing on, an inviter with fuel and 10,000 PSI, and the market
    /// selling for PSI: five and eleven characters at `PRICE`, six at
    /// `DEAR`, and seven at `PRICE` rising 5% with every sale.
    fn new(chain: Chain) -> World {
        // The end of a boot: the treasury, fuel, billing on.
        // (`genesis::start`, sent as `vserver`: what the boot's last script does.)
        psibase::services::staged_tx::Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
            .propose(
                vec![Action {
                    sender: VirtualServer::SERVICE,
                    service: account!("genesis"),
                    method: MethodNumber::new(method_raw!("start")),
                    rawData: psio::to_pssz(&()).into(),
                }],
                true,
            )
            .get()
            .unwrap();
        assert!(VirtualServer::push_from(&chain, PRODUCER_ACCOUNT)
            .is_billing_enabled()
            .get()
            .unwrap());
        let token = VirtualServer::push_from(&chain, PRODUCER_ACCOUNT)
            .get_billing_token()
            .get()
            .unwrap()
            .unwrap();

        Accounts::push_from(&chain, PRODUCER_ACCOUNT)
            .newAccount(INVITER, account!("auth-any"), NewAccountMode::KeepExisting)
            .get()
            .unwrap();
        let pay = |to: Address, amount: u64| {
            Tokens::push_from(&chain, PRODUCER_ACCOUNT)
                .transfer(
                    token,
                    Address::own(PRODUCER_ACCOUNT),
                    to,
                    Quantity::new(amount),
                    "".into(),
                    vec![],
                    0,
                    0,
                )
                .get()
                .unwrap()
        };
        pay(fuel_address(INVITER, None), 1000 * PSI);
        pay(fuel_address(MARKET, None), 1000 * PSI);
        Tokens::push_from(&chain, INVITER)
            .accept(token)
            .get()
            .unwrap();
        Tokens::push_from(&chain, INVITER)
            .setState(token, tokens::STATE_ACCEPT)
            .get()
            .unwrap();
        pay(Address::own(INVITER), 10_000 * PSI);

        Invite::push_from(&chain, INVITER)
            .openDeposits()
            .get()
            .unwrap();
        let cost = Invite::push_from(&chain, INVITER)
            .getGiftCost()
            .get()
            .unwrap()
            .value;

        let own = Wrapper::push_from(&chain, MARKET);
        own.setSaleToken(token).get().unwrap();
        for (length, price, target) in [
            (5, PRICE, 24),
            (11, PRICE, 24),
            (6, DEAR, 24),
            (7, PRICE, 0),
        ] {
            own.sellLength(length, price.into(), target, price.into())
                .get()
                .unwrap();
        }
        World { chain, token, cost }
    }

    fn balance(&self, account: AccountNumber) -> u64 {
        // (Asked in a transaction of the account's own: the market's account
        // answers to its owner, and a query run as it is not authorized.)
        Tokens::push_from(&self.chain, account)
            .getBalance(self.token, account)
            .get()
            .unwrap()
            .value
    }
    fn at(&self, address: Address) -> u64 {
        // (An address is answered to its own parties.)
        rpc::<tokens::Escrow>(
            &self.chain,
            Tokens::pack_from(address.beneficiary).getEscrow(self.token, address),
        )
        .amount
        .value
    }
    /// What the invite service has paid in to the market and not spent.
    fn invite_paid_in(&self) -> u64 {
        self.at(Address::held(MARKET, INVITE, crate::PAYMENT))
    }
    /// The account's fuel: what it has and what waits in its fuel escrow.
    fn fuel(&self, account: AccountNumber) -> u64 {
        let has: psibase::services::virtual_server::Fuel = rpc(
            &self.chain,
            VirtualServer::pack_from(account).get_resources(account),
        );
        has.fuel + has.escrow
    }
    /// What waits for `account`, sent by the invite service: the gift.
    fn waiting(&self, account: AccountNumber) -> Vec<u64> {
        self.chain.select_chain();
        let mut range = psio::to_key(&(tokens::SERVICE, tokens::ADDRESS_TABLE));
        range.extend_from_slice(&psio::to_key(&0u8));
        range.extend_from_slice(&psio::to_key(&(account, self.token, INVITE, KIND_PENDING)));
        let handle = KvHandle::new(DbId::Service, &range, KvMode::Read);
        let mut from = Vec::new();
        let mut rows = Vec::new();
        while let Some((key, value)) = psibase::kv_first(&handle, &from, &[]) {
            rows.push(psio::from_pssz::<AddressRow>(&value).unwrap().amount);
            from = key;
            from.push(0);
        }
        rows
    }
    fn exists(&self, name: &str) -> bool {
        rpc(
            &self.chain,
            Accounts::pack_from(INVITER).exists(AccountNumber::from_exact(name).unwrap()),
        )
    }
    fn quote(&self, name: &str) -> crate::Quote {
        rpc(&self.chain, Wrapper::pack_from(INVITER).quote(name.into()))
    }
    fn gift_left(&self, id: u32) -> (u8, u64) {
        let record: Option<invite::GiftRecord> =
            rpc(&self.chain, Invite::pack_from(INVITER).getGift(id));
        let record = record.unwrap();
        (record.state, record.gift.value)
    }

    /// The inviter puts `amount` into its deposit with the invite service.
    fn pay_in(&self, amount: u64) {
        Tokens::push_from(&self.chain, INVITER)
            .transfer(
                self.token,
                Address::own(INVITER),
                Address::held(INVITE, INVITER, invite::KIND_DEPOSIT),
                Quantity::new(amount),
                "".into(),
                vec![],
                0,
                0,
            )
            .get()
            .unwrap();
    }
    fn payload(key: &Key) -> Vec<u8> {
        psio::to_pssz(&InvPayload {
            fingerprint: psibase::sha256(&key.public).to_vec(),
            secret: "".to_string(),
        })
    }
    /// The inviter pays for and makes the gift invite `id`, whose key is
    /// `key`: `FUEL` of fuel and `gift` to spend.
    fn gift_invite(&self, id: u32, key: &Key, gift: u64) {
        self.pay_in(FUEL + gift + self.cost);
        let trace = self.push(
            vec![Invite::pack_from(INVITER).giftInvite(
                id,
                Self::payload(key),
                Quantity::new(FUEL),
                Quantity::new(gift),
            )],
            &[],
        );
        assert!(trace.error.is_none(), "{:?}", trace.error_text());
    }
    /// The inviter makes the plain invite `id`: one account, no gift.
    fn plain_invite(&self, id: u32, key: &Key) {
        // Twice what one account costs: what is beyond the account's own
        // fuel is the credential's, which a refused use is billed to as well.
        let cost = Invite::push_from(&self.chain, INVITER)
            .getInvCost(1)
            .get()
            .unwrap();
        let cost = Quantity::new(2 * cost.value);
        self.pay_in(cost.value);
        let trace = self.push(
            vec![Invite::pack_from(INVITER).createInvite(id, Self::payload(key), 1, false, cost)],
            &[],
        );
        assert!(trace.error.is_none(), "{:?}", trace.error_text());
    }
    /// The inviter buys `name` at the market for itself, as anybody does.
    fn sell(&self, name: &str) {
        let price = self.quote(name).price;
        Tokens::push_from(&self.chain, INVITER)
            .transfer(
                self.token,
                Address::own(INVITER),
                Address::held(MARKET, INVITER, crate::PAYMENT),
                Quantity::new(price),
                "".into(),
                vec![],
                0,
                0,
            )
            .get()
            .unwrap();
        let trace = self.push(
            vec![Wrapper::pack_from(INVITER).buyAccount(name.into(), price.into())],
            &[],
        );
        assert!(trace.error.is_none(), "{:?}", trace.error_text());
    }

    /// The transaction that uses an invite, signed with the invite's key:
    /// an account named `name` with keys of its own. A name whose number
    /// is a hash of it goes by its spelling (`newNamed`).
    fn redeem(&self, name: &str, invite_key: &Key) -> TransactionTrace {
        let (owner, active) = (Key::new(), Key::new());
        let account = AccountNumber::from_exact(name).unwrap();
        let action = if account.is_hashed() {
            Invite::pack_from(CREDENTIAL_SENDER).newNamed(name.into(), owner.spec(), active.spec())
        } else {
            Invite::pack_from(CREDENTIAL_SENDER).newAccount(account, owner.spec(), active.spec())
        };
        self.push(vec![action], &[invite_key])
    }
    #[track_caller]
    fn refused(&self, name: &str, invite_key: &Key, expected: &str) {
        let trace = self.redeem(name, invite_key);
        assert!(
            trace
                .error_text()
                .as_deref()
                .is_some_and(|e| e.contains(expected)),
            "expected {expected:?}; got {:?}",
            trace.error_text()
        );
        assert!(!self.exists(name));
    }

    /// A transaction of these actions, with a claim and a signature for each key.
    fn push(&self, actions: Vec<Action>, keys: &[&Key]) -> TransactionTrace {
        let mut trx = Transaction {
            tapos: Default::default(),
            actions,
            claims: keys
                .iter()
                .map(|key| Claim {
                    service: psibase::verifier_for(&key.public).unwrap(),
                    rawData: key.public.clone().into(),
                })
                .collect(),
        };
        self.chain.fill_tapos(&mut trx, 2);
        let packed = psio::to_pssz(&trx);
        let digest = psibase::sha256(&packed);
        let proofs = keys
            .iter()
            .map(|key| {
                let signature: Signature = key.secret.sign_prehash(&digest).unwrap();
                // The verifiers only accept the low-S form.
                signature
                    .normalize_s()
                    .unwrap_or(signature)
                    .to_bytes()
                    .to_vec()
                    .into()
            })
            .collect();
        let trace = self.chain.push(&SignedTransaction {
            transaction: psio::pssz::Nested::unchecked(packed),
            proofs,
            subjectiveData: None,
        });
        self.chain.start_block();
        trace
    }
}

/// The gift covers the price: the account is made, the market has the
/// price, and the gift that waits for the account is less by it.
#[psibase::test_case(packages("NameMarket", "Genesis", "StagedTx", "Invite", "Credentials"))]
fn a_gift_invite_buys_a_name_that_is_sold_and_hands_on_the_rest(chain: Chain) -> Result<(), Error> {
    let w = World::new(chain);
    let key = Key::new();
    w.gift_invite(1, &key, GIFT);
    assert_eq!(w.quote("carol").price, PRICE);
    let market_before = w.balance(MARKET);
    let inviter_before = w.balance(INVITER);

    let created = w.redeem("carol", &key);
    assert!(created.error.is_none(), "{:?}", created.error_text());
    assert!(w.exists("carol"));
    let carol = account!("carol");
    assert_eq!(w.balance(MARKET) - market_before, PRICE);
    assert_eq!(w.invite_paid_in(), 0, "nothing stays paid in at the market");
    assert_eq!(w.waiting(carol), vec![GIFT - PRICE]);
    assert_eq!(
        w.fuel(carol),
        FUEL,
        "the fuel is not what a name is bought with"
    );
    assert_eq!(w.gift_left(1), (invite::GIFT_USED, GIFT - PRICE));
    assert_eq!(w.balance(INVITER), inviter_before);
    assert!(w.quote("carol").taken);
    Ok(())
}

/// The gift does not cover the price: refused in words, nothing moved,
/// and the invite makes an account with a free name afterwards.
#[psibase::test_case(packages("NameMarket", "Genesis", "StagedTx", "Invite", "Credentials"))]
fn a_gift_below_the_price_is_refused_and_the_invite_stays_usable(
    chain: Chain,
) -> Result<(), Error> {
    let w = World::new(chain);
    let key = Key::new();
    w.gift_invite(1, &key, GIFT);
    assert_eq!(w.quote("carols").price, DEAR);
    let market_before = w.balance(MARKET);

    w.refused("carols", &key, TOO_SMALL);
    assert_eq!(w.balance(MARKET), market_before);
    assert_eq!(w.invite_paid_in(), 0);
    assert_eq!(w.gift_left(1), (invite::GIFT_OPEN, GIFT));
    assert!(!w.quote("carols").taken);

    let created = w.redeem("carol7", &key);
    assert!(created.error.is_none(), "{:?}", created.error_text());
    assert!(w.exists("carol7"));
    assert_eq!(w.waiting(account!("carol7")), vec![GIFT]);
    assert_eq!(w.balance(MARKET), market_before);
    Ok(())
}

/// An invite with nothing to spend buys no name: a plain invite, and a
/// gift invite that gives fuel alone.
#[psibase::test_case(packages("NameMarket", "Genesis", "StagedTx", "Invite", "Credentials"))]
fn an_invite_with_no_gift_is_refused_a_name_that_is_sold(chain: Chain) -> Result<(), Error> {
    let w = World::new(chain);
    let market_before = w.balance(MARKET);

    let plain = Key::new();
    w.plain_invite(1, &plain);
    w.refused("carol", &plain, NO_GIFT);
    let created = w.redeem("carol7", &plain);
    assert!(created.error.is_none(), "{:?}", created.error_text());
    assert!(w.exists("carol7"));

    let fuel_only = Key::new();
    w.gift_invite(2, &fuel_only, 0);
    w.refused("carol", &fuel_only, TOO_SMALL);
    assert_eq!(w.fuel(account!("carol")), 0);

    assert_eq!(w.balance(MARKET), market_before);
    assert_eq!(w.invite_paid_in(), 0);
    Ok(())
}

/// The price a page read earlier is not what is charged: the price of the
/// moment the invite is used is, and a gift it has outgrown is refused.
#[psibase::test_case(packages("NameMarket", "Genesis", "StagedTx", "Invite", "Credentials"))]
fn a_price_that_rose_since_it_was_read_is_charged_as_it_is_now(chain: Chain) -> Result<(), Error> {
    let w = World::new(chain);
    let (key, small) = (Key::new(), Key::new());
    w.gift_invite(1, &key, GIFT);
    // An invite whose gift is exactly the price read now.
    let read = w.quote("carolyn").price;
    assert_eq!(read, PRICE);
    w.gift_invite(2, &small, read);

    // Names of that length sell, and the price rises.
    w.sell("abcdefg");
    w.sell("bcdefgh");
    let now = w.quote("carolyn").price;
    assert!(now > read, "{now} > {read}");
    assert!(now < GIFT);

    // The gift that covered the price read no longer covers it.
    let market_before = w.balance(MARKET);
    w.refused("carolyn", &small, TOO_SMALL);
    assert_eq!(w.balance(MARKET), market_before);
    assert_eq!(w.gift_left(2), (invite::GIFT_OPEN, read));

    // The larger gift pays the price of now, not the price read.
    let created = w.redeem("carolyn", &key);
    assert!(created.error.is_none(), "{:?}", created.error_text());
    assert!(w.exists("carolyn"));
    assert_eq!(w.balance(MARKET) - market_before, now);
    assert_eq!(w.waiting(account!("carolyn")), vec![GIFT - now]);
    assert_eq!(w.gift_left(1), (invite::GIFT_USED, GIFT - now));
    assert_eq!(w.invite_paid_in(), 0);
    Ok(())
}

/// A free name: the whole gift is handed on and the market has no part.
#[psibase::test_case(packages("NameMarket", "Genesis", "StagedTx", "Invite", "Credentials"))]
fn a_free_name_takes_the_whole_gift(chain: Chain) -> Result<(), Error> {
    let w = World::new(chain);
    let key = Key::new();
    w.gift_invite(1, &key, GIFT);
    let market_before = w.balance(MARKET);

    let created = w.redeem("newcomer1", &key);
    assert!(created.error.is_none(), "{:?}", created.error_text());
    let newcomer = account!("newcomer1");
    assert!(w.exists("newcomer1"));
    assert_eq!(w.waiting(newcomer), vec![GIFT]);
    assert_eq!(w.fuel(newcomer), FUEL);
    assert_eq!(w.gift_left(1), (invite::GIFT_USED, GIFT));
    assert_eq!(w.balance(MARKET), market_before);
    assert_eq!(w.invite_paid_in(), 0);
    Ok(())
}

/// A name whose number is a hash of it (`newNamed`) is bought the same way.
#[psibase::test_case(packages("NameMarket", "Genesis", "StagedTx", "Invite", "Credentials"))]
fn a_hashed_name_that_is_sold_is_bought_by_its_spelling(chain: Chain) -> Result<(), Error> {
    let w = World::new(chain);
    let key = Key::new();
    let name = "abcdefghijk";
    let account = AccountNumber::from_exact(name).unwrap();
    assert!(account.is_hashed());
    w.gift_invite(1, &key, GIFT);
    assert_eq!(w.quote(name).price, PRICE);
    let market_before = w.balance(MARKET);

    let created = w.redeem(name, &key);
    assert!(created.error.is_none(), "{:?}", created.error_text());
    assert!(w.exists(name));
    assert_eq!(w.balance(MARKET) - market_before, PRICE);
    assert_eq!(w.waiting(account), vec![GIFT - PRICE]);
    assert_eq!(w.gift_left(1), (invite::GIFT_USED, GIFT - PRICE));
    Ok(())
}
