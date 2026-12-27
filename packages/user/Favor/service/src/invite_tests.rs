//! A gift invite from end to end on a booted chain: the network's token
//! (`Genesis`: PSI, 4 decimal places, billing on), the invite service
//! (with its pql door, `invite+2`) and its credentials as packaged, this
//! service as built from this tree. (`InviteService`, not `Invite`: the app's
//! package declares Favor, which would put the packaged `favor` where these
//! tests deploy their own.)
//!
//! An inviter makes an invite of 100 PSI of fuel and a gift of 100 PSI and
//! pays 200 PSI for it (and what the creating transaction is expected to
//! cost). Whoever holds the invite's key creates an account with it: the
//! account has the fuel, the gift waits for it, and this service has the
//! line the inviter's good will amounts to: 200 PSI, drawn in full.
use super::*;

use p256::ecdsa::{signature::hazmat::PrehashSigner, Signature, SigningKey};
use p256::pkcs8::DecodePrivateKey;
use psibase::services::accounts::{NewAccountMode, Wrapper as Accounts};
use psibase::services::auth_sig::{KeySpec, SubjectPublicKeyInfo};
use psibase::services::credentials::CREDENTIAL_SENDER;
use psibase::services::invite::{self, InvPayload, Wrapper as Invite};
use psibase::services::token_types::Quantity;
use psibase::services::tokens::{self, Address, AddressRow, Kind, Wrapper as Tokens, STATE_ACCEPT};
use psibase::services::virtual_server::{fuel_address, Wrapper as VirtualServer};
use psibase::tester::PRODUCER_ACCOUNT;
use psibase::*;

const INVITER: AccountNumber = account!("dantheman");
const INVITE: AccountNumber = account!("invite");
const FAVOR_QUERIES: AccountNumber = account!("favor+1");
/// One PSI in the token's smallest unit, and in this service's.
const PSI: u64 = 1_0000;
const FUEL: u64 = 100 * PSI;
const GIFT: u64 = 100 * PSI;
/// 200 PSI as Favor counts it: its unit `PSI` has the token's own 4 places,
/// so this is the token's own number, and the number the invite service
/// passes: its `favorDecimals` is the places of `PSI` in Favor's table of
/// units, so a token of 4 places is passed as it is. Favor scales nothing.
/// (The tests below that read an amount the REAL invite service passed or
/// printed need an `InviteService` package built with that: the README's
/// "The tests that read what the real invite service passed" names them.)
const FAVOR_200: u64 = 200 * PSI;
const WEEK: i64 = 7 * 24 * 60 * 60;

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

struct World {
    chain: Chain,
    token: u32,
    /// What a sender of `giftInvite` is quoted for its reserve
    /// (`getGiftCost`): what the invite takes beyond the fuel and the gift.
    cost: u64,
}

fn rpc<T: psio::pssz::PsszUnpack<psio::Pssz> + psio::pssz::PsszPack<psio::Pssz>>(
    chain: &Chain,
    action: Action,
) -> T {
    let trace = chain.run_action(RunMode::RPC, false, action);
    assert!(trace.error.is_none(), "{:?}", trace.error_text());
    psio::from_pssz::<T>(&trace.action_traces[0].raw_retval).unwrap()
}

impl World {
    fn new(chain: Chain) -> World {
        // This service as built from this tree; before billing is on, so
        // that nobody needs fuel for it.
        chain
            .deploy_service(Wrapper::SERVICE, include_bytes!(env!("FAVOR_TEST_SERVICE")))
            .unwrap();
        // Its queries (`favor+1`), registered as the package registers
        // them, and the key quotes are sealed with.
        Accounts::push_from(&chain, Wrapper::SERVICE)
            .newAccount(
                FAVOR_QUERIES,
                account!("auth-any"),
                NewAccountMode::RequireNew,
            )
            .get()
            .unwrap();
        psibase::services::setcode::Wrapper::push_from(&chain, FAVOR_QUERIES)
            .setCode(
                FAVOR_QUERIES,
                0,
                0,
                include_bytes!(env!("FAVOR_TEST_QUERY_SERVICE"))
                    .to_vec()
                    .into(),
            )
            .get()
            .unwrap();
        psibase::services::http_server::Wrapper::push_from(&chain, Wrapper::SERVICE)
            .registerServer(FAVOR_QUERIES)
            .get()
            .unwrap();
        Wrapper::push(&chain)
            .rotate_key(psio::pssz::BoundedList(vec![7; 32]))
            .get()
            .unwrap();
        // (The invite service's pql door, `invite+2`, is in the InviteService
        // package the chain was made with: nothing of it is deployed here.)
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
        World::funded(chain)
    }

    /// A chain as its BOOT left it: nothing is deployed and nothing is
    /// started here, so what the invite's path calls is there only if the
    /// booted package set brought it, and billing is on only if the boot
    /// turned it on.
    fn as_booted(chain: Chain) -> World {
        World::funded(chain)
    }

    /// The inviter, with fuel and 1,000 PSI, on a chain that bills.
    fn funded(chain: Chain) -> World {
        assert!(VirtualServer::push_from(&chain, PRODUCER_ACCOUNT)
            .is_billing_enabled()
            .get()
            .unwrap());
        let token = VirtualServer::push_from(&chain, PRODUCER_ACCOUNT)
            .get_billing_token()
            .get()
            .unwrap()
            .unwrap();

        // The inviter: an account with fuel that holds 1,000 PSI.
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
                    tokens::TransferFlags::NONE,
                    tokens::Terms::NONE,
                )
                .get()
                .unwrap()
        };
        pay(fuel_address(INVITER, None), 1000 * PSI);
        Tokens::push_from(&chain, INVITER)
            .accept(token)
            .get()
            .unwrap();
        Tokens::push_from(&chain, INVITER)
            .setState(token, STATE_ACCEPT)
            .get()
            .unwrap();
        pay(Address::own(INVITER), 1000 * PSI);

        Invite::push_from(&chain, INVITER)
            .openDeposits()
            .get()
            .unwrap();
        let cost = Invite::push_from(&chain, INVITER)
            .getGiftCost()
            .get()
            .unwrap()
            .value;
        assert!(
            cost > 0 && cost < 2 * PSI,
            "what the creating transaction is expected to cost: {cost}"
        );
        println!("giftInvite takes {cost} (1/10000 PSI) beyond the fuel and the gift");
        World { chain, token, cost }
    }

    fn balance(&self, account: AccountNumber) -> u64 {
        rpc::<Quantity>(
            &self.chain,
            Tokens::pack_from(account).getBalance(self.token, account),
        )
        .value
    }
    /// The account's fuel: what it has and what waits in its fuel escrow.
    fn fuel(&self, account: AccountNumber) -> u64 {
        let has: psibase::services::virtual_server::Fuel = rpc(
            &self.chain,
            VirtualServer::pack_from(account).get_resources(account),
        );
        has.fuel + has.escrow
    }
    /// The inviter's deposit with the invite service.
    fn deposit(&self) -> u64 {
        let address = Address::held(INVITE, INVITER, invite::KIND_DEPOSIT);
        rpc::<tokens::Escrow>(
            &self.chain,
            Tokens::pack_from(INVITER).getEscrow(self.token, address),
        )
        .amount
        .value
    }
    fn accepted(&self, account: AccountNumber) -> bool {
        rpc::<tokens::Escrow>(
            &self.chain,
            Tokens::pack_from(account).getEscrow(self.token, Address::own(account)),
        )
        .exists
    }
    /// The payments that wait for `account`, sent by the invite service.
    fn waiting(&self, account: AccountNumber) -> Vec<AddressRow> {
        self.chain.select_chain();
        let mut range = psio::to_key(&(tokens::SERVICE, tokens::ADDRESS_TABLE));
        range.extend_from_slice(&psio::to_key(&0u8));
        range.extend_from_slice(&psio::to_key(&(account, self.token, INVITE, Kind::WAITING)));
        // The handle is the range: a key is what follows it, and the
        // handle's end is the range's end.
        let handle = KvHandle::new(DbId::Service, &range, KvMode::Read);
        let mut from = Vec::new();
        let mut rows = Vec::new();
        while let Some((key, value)) = psibase::kv_first(&handle, &from, &[]) {
            rows.push(psio::from_pssz::<AddressRow>(&value).unwrap());
            from = key;
            from.push(0);
        }
        rows
    }
    fn line(&self, a: AccountNumber, b: AccountNumber) -> Option<Line> {
        self.chain
            .open::<Line, Lines>()
            .get_index_by_pair()
            .get(&pair_key(INVITE_UNIT, a, b))
    }
    /// The PSI balance between the two, in `whose` favor, and the two limits
    /// (`whose`, `peer`'s).
    fn favor(&self, whose: AccountNumber, peer: AccountNumber) -> (i64, u64, u64) {
        let l = self.line(whose, peer).expect("a line between the two");
        if whose == l.low {
            (l.balance, l.low_limit, l.high_limit)
        } else {
            (-l.balance, l.high_limit, l.low_limit)
        }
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
                tokens::TransferFlags::NONE,
                tokens::Terms::NONE,
            )
            .get()
            .unwrap();
    }
    /// The inviter's `giftInvite` of the invite `id`, with the reserve it
    /// was quoted.
    fn gift_invite_action(&self, id: u32, key: &Key) -> Action {
        self.gift_invite_reserving(id, key, self.cost)
    }
    /// ... with the reserve its sender names.
    fn gift_invite_reserving(&self, id: u32, key: &Key, reserve: u64) -> Action {
        let payload = psio::to_pssz(&InvPayload {
            fingerprint: psibase::sha256(&key.public).to_vec(),
            secret: "".to_string(),
        });
        Invite::pack_from(INVITER).giftInvite(
            id,
            payload,
            Quantity::new(FUEL),
            Quantity::new(GIFT),
            Quantity::new(reserve),
        )
    }
    /// The action of an invite `id` as a host's sign-up makes it:
    /// `hostInvite`, with the reserve its sender names.
    fn host_invite_action(&self, id: u32, key: &Key, reserve: u64) -> Action {
        let payload = psio::to_pssz(&InvPayload {
            fingerprint: psibase::sha256(&key.public).to_vec(),
            secret: "".to_string(),
        });
        Invite::pack_from(INVITER).hostInvite(
            id,
            payload,
            Quantity::new(FUEL),
            Quantity::new(GIFT),
            Quantity::new(reserve),
        )
    }
    /// The inviter pays for and makes the invite `id` as a host's sign-up
    /// does, with the reserve it was quoted.
    fn host_invite(&self, id: u32, key: &Key) {
        self.pay_in(FUEL + GIFT + self.cost);
        let trace = self.push(vec![self.host_invite_action(id, key, self.cost)], &[]);
        assert!(trace.error.is_none(), "{:?}", trace.error_text());
    }
    /// The inviter pays for and makes the invite `id`, whose key is `key`.
    fn gift_invite(&self, id: u32, key: &Key) {
        self.pay_in(FUEL + GIFT + self.cost);
        let trace = self.push(vec![self.gift_invite_action(id, key)], &[]);
        assert!(trace.error.is_none(), "{:?}", trace.error_text());
    }
    /// Every row of the two billed objective databases: its key and the
    /// size of its value.
    fn rows(&self) -> std::collections::BTreeMap<(u8, Vec<u8>), usize> {
        let mut all = std::collections::BTreeMap::new();
        for (tag, db) in [(0u8, DbId::Service), (1, DbId::Native)] {
            for (key, value) in self.chain.database_rows(db) {
                all.insert((tag, key), value);
            }
        }
        all
    }
    /// The action that uses an invite: an account with an owner and an
    /// active key, as a sign-up makes it.
    fn new_account_action(&self, account: AccountNumber, owner: &Key, active: &Key) -> Action {
        Invite::pack_from(CREDENTIAL_SENDER).newAccount(account, owner.spec(), active.spec())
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
        // A query reads the committed head, and a second transaction of the
        // same actions is another transaction.
        self.chain.start_block();
        trace
    }
    #[track_caller]
    fn refused(&self, actions: Vec<Action>, keys: &[&Key], expected: &str) {
        let trace = self.push(actions, keys);
        assert!(
            trace
                .error_text()
                .as_deref()
                .is_some_and(|e| e.contains(expected)),
            "expected {expected:?}; got {:?}",
            trace.error_text()
        );
    }

    /// The invite's pql door, at the invite service's own host (`invite+1`
    /// hands `/pql` and `/pql-schema` to `invite+2`): what a preview page
    /// reads, as nobody.
    fn preview(&self, id: u32) -> serde_json::Value {
        self.preview_of(id, "id inviter token precision fuel fuelUnits gift giftUnits favor favorUnits favorSymbol expires state account")
    }
    /// The same, of these fields.
    fn preview_of(&self, id: u32, fields: &str) -> serde_json::Value {
        let door = |post: psio::graphql::Post| -> Result<Vec<u8>, String> {
            let reply = match post {
                psio::graphql::Post::Schema => self.chain.get(INVITE, "/pql-schema"),
                psio::graphql::Post::Query(body) => self.chain.post(
                    INVITE,
                    "/pql",
                    HttpBody {
                        contentType: "application/octet-stream".into(),
                        body: body.to_vec().into(),
                    },
                ),
            }
            .map_err(|error| error.to_string())?;
            if reply.status != 200 {
                return Err(format!(
                    "status {}: {}",
                    reply.status,
                    String::from_utf8_lossy(&reply.body)
                ));
            }
            Ok(reply.body.to_vec())
        };
        let query = format!("{{ giftInvite(id: {id}) {{ {fields} }} }}");
        let handlers = psibase::schema_handlers();
        let answer = psio::graphql::Client::plain_json()
            .graphql::<String>(
                &query,
                &psio::graphql::Variables::new(),
                Some(&handlers),
                door,
            )
            .unwrap_or_else(|error| panic!("{query}: {error}"));
        let reply: serde_json::Value = serde_json::from_str(&answer).unwrap();
        assert!(reply.get("errors").is_none(), "{reply}");
        reply["data"]["giftInvite"].clone()
    }
}

/// Make, accept; the balances, the fuel and the line; what the newcomer can
/// do with its own key from its first minute; a second use.
#[psibase::test_case(packages("Genesis", "StagedTx", "InviteService", "Credentials"))]
fn a_gift_invite_creates_a_funded_account_and_records_the_favor(chain: Chain) -> Result<(), Error> {
    let w = World::new(chain);
    let newcomer = account!("newcomer");
    let (invite_key, owner, active) = (Key::new(), Key::new(), Key::new());

    // THE INVITER PAYS UP FRONT: the fuel, the gift and the expected cost of
    // the creating transaction leave its balance; nothing stays in its deposit.
    let before = w.balance(INVITER);
    w.gift_invite(1, &invite_key);
    assert_eq!(before - w.balance(INVITER), FUEL + GIFT + w.cost);
    assert_eq!(w.deposit(), 0);

    // What a preview page is told, by anybody: no secret is in it.
    let preview = w.preview(1);
    println!("{preview}");
    assert_eq!(preview["inviter"], "dantheman");
    assert_eq!(
        (preview["fuel"].as_str(), preview["gift"].as_str()),
        (Some("100.0000"), Some("100.0000"))
    );
    assert_eq!(
        (preview["fuelUnits"].as_str(), preview["giftUnits"].as_str()),
        (Some("1000000"), Some("1000000"))
    );
    assert_eq!(
        (preview["favor"].as_str(), preview["favorSymbol"].as_str()),
        (Some("200.0000"), Some("PSI"))
    );
    assert_eq!(preview["favorUnits"], FAVOR_200.to_string());
    assert_eq!(
        (preview["token"].as_u64(), preview["precision"].as_u64()),
        (Some(w.token as u64), Some(4))
    );
    assert_eq!(
        (preview["state"].as_str(), preview["account"].as_str()),
        (Some("open"), Some(""))
    );
    assert!(
        w.preview(999).is_null(),
        "an id that never was a gift invite"
    );
    let record = Invite::push_from(&w.chain, INVITER)
        .getGift(1)
        .get()?
        .unwrap();
    assert_eq!(preview["expires"].as_i64(), Some(record.expires.ticks()));

    // Nobody but the invite service records an invite's favor here.
    w.refused(
        vec![Wrapper::pack_from(INVITER).invite_favor(PRODUCER_ACCOUNT, INVITER, FAVOR_200)],
        &[],
        "Only the invite service records an invite's favor",
    );
    assert!(w.line(INVITER, PRODUCER_ACCOUNT).is_none());

    // WHOEVER HOLDS THE INVITE'S KEY CREATES THE ACCOUNT, with an owner key
    // and an active key of its own choosing. The transaction is signed with
    // the invite's key alone and paid for by the invite's credential.
    let inviter_before = (w.balance(INVITER), w.fuel(INVITER));
    let rows_before = w.rows();
    let created = w.push(
        vec![w.new_account_action(newcomer, &owner, &active)],
        &[&invite_key],
    );
    assert!(created.error.is_none(), "{:?}", created.error_text());
    println!(
        "the creating transaction: {}",
        w.chain.trace_disk_usage(&created)
    );
    // WHAT THAT FIGURE IS MADE OF: every row that is there, gone or another
    // size afterwards, each counted as the node counts it
    // (`psibase::storage_cost`, gofractally/psibase#2509). `Invite::getGiftCost`
    // takes its disk figure from here.
    let rows_after = w.rows();
    let cost = |key: &[u8], value: usize| psibase::storage_cost(key.len() as u64, value as u64);
    let (mut added, mut removed) = (0u64, 0u64);
    for ((db, key), value) in &rows_after {
        let was = rows_before
            .get(&(*db, key.clone()))
            .map_or(0, |old| cost(key, *old));
        let is = cost(key, *value);
        if is != was {
            let head: String = key
                .iter()
                .take(12)
                .map(|byte| format!("{byte:02x}"))
                .collect();
            println!(
                "  row db {db} key {} ({head}) value {value}: {was} -> {is}",
                key.len()
            );
            added += is.saturating_sub(was);
            removed += was.saturating_sub(is);
        }
    }
    for ((db, key), value) in &rows_before {
        if !rows_after.contains_key(&(*db, key.clone())) {
            println!(
                "  row db {db} key {} value {value}: {} -> gone",
                key.len(),
                cost(key, *value)
            );
            removed += cost(key, *value);
        }
    }
    println!("  rows: added {added}, removed {removed}");
    assert_eq!(
        (w.balance(INVITER), w.fuel(INVITER)),
        inviter_before,
        "the inviter paid when it made the invite, not now"
    );
    assert_eq!(w.deposit(), 0, "nothing of the fuel or the gift goes back");
    // The billing service knows who invited the account (the inviter's
    // commission); the inviter itself was invited by nobody.
    assert_eq!(
        rpc::<Option<AccountNumber>>(
            &w.chain,
            VirtualServer::pack_from(newcomer).get_inviter(newcomer)
        ),
        Some(INVITER)
    );
    assert_eq!(
        rpc::<Option<AccountNumber>>(
            &w.chain,
            VirtualServer::pack_from(INVITER).get_inviter(INVITER)
        ),
        None
    );

    // The account has ALL of the fuel, whatever a standard buffer costs.
    assert_eq!(w.fuel(newcomer), FUEL);
    // The gift WAITS for it: nothing was accepted for it and nothing landed.
    assert!(!w.accepted(newcomer));
    assert_eq!(w.balance(newcomer), 0);
    let waits = w.waiting(newcomer);
    assert_eq!(waits.len(), 1, "{waits:?}");
    assert_eq!(
        (
            waits[0].trustee,
            waits[0].beneficiary,
            waits[0].kind,
            waits[0].amount
        ),
        (INVITE, newcomer, Kind::WAITING.value(), GIFT)
    );

    // THE FAVOR: an ordinary line in PSI, the inviter's limit 200, the
    // balance 200 in the inviter's favor, the newcomer's own limit 0.
    assert_eq!(w.favor(INVITER, newcomer), (FAVOR_200 as i64, FAVOR_200, 0));
    let line = w.line(INVITER, newcomer).unwrap();
    // The invite is the inviter's act: its side passes favors on. The
    // newcomer's side is not set by it, and passes nothing on.
    let (of_inviter, of_newcomer) = if line.low == INVITER {
        (line.low_forward, line.high_forward)
    } else {
        (line.high_forward, line.low_forward)
    };
    assert_eq!(
        (
            line.low_fee,
            line.high_fee,
            of_inviter,
            of_newcomer,
            line.revision
        ),
        (0, 0, true, false, 1)
    );

    // What became of it, for anybody: that it was used, and not by whom
    // (`which_account_an_invite_made_is_told_to_its_inviter_alone`).
    let preview = w.preview(1);
    assert_eq!(
        (preview["state"].as_str(), preview["account"].as_str()),
        (Some("used"), Some(""))
    );

    // A SECOND USE is refused: the invite made its one account.
    let (owner2, active2) = (Key::new(), Key::new());
    w.refused(
        vec![w.new_account_action(account!("latecomer"), &owner2, &active2)],
        &[&invite_key],
        "Invite cannot be used to create more accounts",
    );
    assert!(!Accounts::push_from(&w.chain, PRODUCER_ACCOUNT)
        .exists(account!("latecomer"))
        .get()?);

    // FROM ITS FIRST MINUTE the newcomer acts with its own active key and its
    // own fuel: it accepts PSI, takes the gift, and (its own choice, an
    // ordinary `set_line`) extends the inviter 200 PSI of good will in return.
    let claim = Address {
        trustee: waits[0].trustee,
        beneficiary: waits[0].beneficiary,
        kind: tokens::Kind(waits[0].kind),
        tag: tokens::Tag(waits[0].tag),
    };
    let first = w.push(
        vec![
            Tokens::pack_from(newcomer).accept(w.token),
            Tokens::pack_from(newcomer).transfer(
                w.token,
                claim,
                Address::own(newcomer),
                Quantity::new(GIFT),
                "".into(),
                vec![],
                tokens::TransferFlags::NONE,
                tokens::Terms::NONE,
            ),
            Wrapper::pack_from(newcomer).set_line(INVITER, INVITE_UNIT, FAVOR_200, 0, true),
        ],
        &[&active],
    );
    assert!(first.error.is_none(), "{:?}", first.error_text());
    assert_eq!(
        w.balance(newcomer),
        GIFT,
        "the gift is the newcomer's to spend"
    );
    assert!(w.waiting(newcomer).is_empty());
    let left = w.fuel(newcomer);
    assert!(
        left < FUEL && left > FUEL - 5 * PSI,
        "its own fuel paid for its first transaction: {left}"
    );
    println!(
        "the newcomer's first transaction (accept, take the gift, set_line) cost {} (1/10000 PSI)",
        FUEL - left
    );
    // `set_line` set the newcomer's limit and moved nothing.
    assert_eq!(
        w.favor(INVITER, newcomer),
        (FAVOR_200 as i64, FAVOR_200, FAVOR_200)
    );
    // The gift can be spent.
    let spent = w.push(
        vec![Tokens::pack_from(newcomer).transfer(
            w.token,
            Address::own(newcomer),
            Address::own(INVITER),
            Quantity::new(PSI),
            "".into(),
            vec![],
            tokens::TransferFlags::NONE,
            tokens::Terms::NONE,
        )],
        &[&active],
    );
    assert!(spent.error.is_none(), "{:?}", spent.error_text());
    assert_eq!(w.balance(newcomer), GIFT - PSI);
    // The owner key authorizes too; a key that is neither does not.
    let by_owner = w.push(
        vec![Wrapper::pack_from(newcomer).set_receiving(false)],
        &[&owner],
    );
    assert!(by_owner.error.is_none(), "{:?}", by_owner.error_text());
    assert!(w
        .push(
            vec![Wrapper::pack_from(newcomer).set_receiving(true)],
            &[&invite_key]
        )
        .error
        .is_some());
    Ok(())
}

/// Making an account for oneself is the same thing: the inviter makes an
/// invite and uses it at once, with the invite's key it has just made.
#[psibase::test_case(packages("Genesis", "StagedTx", "InviteService", "Credentials"))]
fn an_inviter_uses_its_own_invite_at_once(chain: Chain) -> Result<(), Error> {
    let w = World::new(chain);
    let second = account!("dansecond");
    let (invite_key, key) = (Key::new(), Key::new());
    let before = w.balance(INVITER);
    w.gift_invite(7, &invite_key);
    // (One key as both: `createAccount`, as a caller with a single key sends it.)
    let created = w.push(
        vec![Invite::pack_from(CREDENTIAL_SENDER)
            .createAccount(second, SubjectPublicKeyInfo(key.public.clone()))],
        &[&invite_key],
    );
    assert!(created.error.is_none(), "{:?}", created.error_text());
    assert_eq!(before - w.balance(INVITER), FUEL + GIFT + w.cost);
    assert_eq!(w.fuel(second), FUEL);
    assert_eq!(
        w.waiting(second)
            .iter()
            .map(|row| row.amount)
            .collect::<Vec<_>>(),
        vec![GIFT]
    );
    assert_eq!(w.favor(INVITER, second), (FAVOR_200 as i64, FAVOR_200, 0));
    assert_eq!(w.preview(7)["state"], "used");
    // The one key is the account's owner key and its active key.
    let acted = w.push(vec![Tokens::pack_from(second).accept(w.token)], &[&key]);
    assert!(acted.error.is_none(), "{:?}", acted.error_text());
    Ok(())
}

/// An invite nobody used gives the fuel and the gift back to the inviter:
/// when the inviter cancels it, or, once it has expired, when anybody
/// reclaims it for the inviter. Neither can then be used, and no line is
/// made for either.
#[psibase::test_case(packages("Genesis", "StagedTx", "InviteService", "Credentials"))]
fn an_unused_gift_invite_returns_the_fuel_and_the_gift(chain: Chain) -> Result<(), Error> {
    let w = World::new(chain);
    let (cancelled_key, expired_key, owner, active) =
        (Key::new(), Key::new(), Key::new(), Key::new());
    let start = w.balance(INVITER);

    // CANCELLED by the inviter, and by nobody else.
    w.gift_invite(1, &cancelled_key);
    w.gift_invite(2, &expired_key);
    assert_eq!(start - w.balance(INVITER), 2 * (FUEL + GIFT + w.cost));
    w.refused(
        vec![Invite::pack_from(PRODUCER_ACCOUNT).delInvite(1)],
        &[],
        "Only the inviter can delete an invite",
    );
    w.refused(
        vec![Invite::pack_from(PRODUCER_ACCOUNT).reclaim(1)],
        &[],
        "The invite has not expired",
    );
    assert_eq!(
        Invite::push_from(&w.chain, INVITER)
            .delInvite(1)
            .get()?
            .value,
        FUEL + GIFT
    );
    assert_eq!(
        w.deposit(),
        FUEL + GIFT,
        "back in the inviter's deposit, the inviter's to take out"
    );
    assert_eq!(w.preview(1)["state"], "cancelled");
    assert!(w
        .push(
            vec![w.new_account_action(account!("toolate"), &owner, &active)],
            &[&cancelled_key]
        )
        .error
        .is_some());

    // EXPIRED after a week: it cannot be used, and a preview says so before
    // anybody has done anything about it.
    assert_eq!(w.preview(2)["state"], "open");
    w.chain
        .start_block_after(psibase::MicroSeconds::from_ticks((WEEK + 1) * 1_000_000));
    assert_eq!(w.preview(2)["state"], "expired");
    w.refused(
        vec![w.new_account_action(account!("toolate"), &owner, &active)],
        &[&expired_key],
        "Credential expired",
    );
    // Anybody sends `reclaim`; what comes back is the inviter's.
    assert_eq!(
        Invite::push_from(&w.chain, PRODUCER_ACCOUNT)
            .reclaim(2)
            .get()?
            .value,
        FUEL + GIFT
    );
    assert_eq!(w.deposit(), 2 * (FUEL + GIFT));
    assert_eq!(w.preview(2)["state"], "expired");
    w.refused(
        vec![Invite::pack_from(PRODUCER_ACCOUNT).reclaim(2)],
        &[],
        "Invite does not exist",
    );

    // The inviter takes its deposit out: of each invite it is out what was
    // set aside for the creating transaction, and nothing else.
    Tokens::push_from(&w.chain, INVITER)
        .transfer(
            w.token,
            Address::held(INVITE, INVITER, invite::KIND_DEPOSIT),
            Address::own(INVITER),
            Quantity::new(2 * (FUEL + GIFT)),
            "".into(),
            vec![],
            tokens::TransferFlags::NONE,
            tokens::Terms::NONE,
        )
        .get()?;
    assert_eq!(start - w.balance(INVITER), 2 * w.cost);
    assert!(!Accounts::push_from(&w.chain, PRODUCER_ACCOUNT)
        .exists(account!("toolate"))
        .get()?);
    assert!(w.line(INVITER, account!("toolate")).is_none());
    Ok(())
}

/// The same in ONE transaction: the inviter's `giftInvite` and the invite's
/// `createAccount`, signed with the invite's key. (The inviter here needs no
/// claim of its own. The credential's authorization takes a transaction
/// with exactly one claim, so an inviter that signs with a key of its own
/// sends the two as two transactions, as above.)
#[psibase::test_case(packages("Genesis", "StagedTx", "InviteService", "Credentials"))]
fn an_inviter_makes_and_uses_an_invite_in_one_transaction(chain: Chain) -> Result<(), Error> {
    let w = World::new(chain);
    let third = account!("danthird");
    let (invite_key, key) = (Key::new(), Key::new());
    w.pay_in(FUEL + GIFT + w.cost);
    let trace = w.push(
        vec![
            w.gift_invite_action(9, &invite_key),
            Invite::pack_from(CREDENTIAL_SENDER)
                .createAccount(third, SubjectPublicKeyInfo(key.public.clone())),
        ],
        &[&invite_key],
    );
    assert!(trace.error.is_none(), "{:?}", trace.error_text());
    assert_eq!(w.deposit(), 0);
    assert_eq!(w.fuel(third), FUEL);
    assert_eq!(
        w.waiting(third)
            .iter()
            .map(|row| row.amount)
            .collect::<Vec<_>>(),
        vec![GIFT]
    );
    assert_eq!(w.favor(INVITER, third), (FAVOR_200 as i64, FAVOR_200, 0));
    assert_eq!(w.preview(9)["state"], "used");
    Ok(())
}

/// An ordinary invite (`createInvite`) is what it was: its account gets one
/// standard buffer of fuel at most, the rest goes back to the inviter's
/// deposit, nothing waits for it and this service records nothing.
#[psibase::test_case(packages("Genesis", "StagedTx", "InviteService", "Credentials"))]
fn an_ordinary_invite_records_no_favor(chain: Chain) -> Result<(), Error> {
    let w = World::new(chain);
    let plain = account!("plainjoe");
    let (invite_key, key) = (Key::new(), Key::new());
    let least = Invite::push_from(&w.chain, INVITER)
        .getInvCost(1)
        .get()?
        .value;
    let buffer = VirtualServer::push_from(&w.chain, INVITER)
        .std_buffer_cost()
        .get()?
        .value;
    // Twice the least: room for the creating transaction, and an excess to see returned.
    let resources = 2 * least;
    w.pay_in(resources);
    let payload = psio::to_pssz(&InvPayload {
        fingerprint: psibase::sha256(&invite_key.public).to_vec(),
        secret: "".to_string(),
    });
    Invite::push_from(&w.chain, INVITER)
        .createInvite(3, payload, 1, false, Quantity::new(resources))
        .get()?;
    assert_eq!(w.deposit(), 0);
    assert!(Invite::push_from(&w.chain, INVITER)
        .getGift(3)
        .get()?
        .is_none());
    assert!(w.preview(3).is_null());

    let created = w.push(
        vec![Invite::pack_from(CREDENTIAL_SENDER)
            .createAccount(plain, SubjectPublicKeyInfo(key.public.clone()))],
        &[&invite_key],
    );
    assert!(created.error.is_none(), "{:?}", created.error_text());
    let fuel = w.fuel(plain);
    assert!(fuel > 0 && fuel <= buffer + buffer / 10, "{fuel} {buffer}");
    assert!(w.waiting(plain).is_empty());
    assert!(w.line(INVITER, plain).is_none());
    Ok(())
}

/// One request to the invite service's own host, as anybody.
fn ask(chain: &Chain, method: &str, target: &str, headers: Vec<HttpHeader>) -> HttpReply {
    chain
        .http(&HttpRequest {
            host: "invite.psibase.io".into(),
            method: method.into(),
            target: target.into(),
            contentType: "".into(),
            body: <Vec<u8>>::new().into(),
            headers,
        })
        .unwrap()
}
fn header_of(reply: &HttpReply, name: &str) -> Option<String> {
    reply
        .headers
        .iter()
        .find(|header| header.matches(name))
        .map(|header| header.value.to_string_lossy().to_string())
}
/// One query of the invite service's pql door, as text.
fn pql(chain: &Chain, query: &str) -> serde_json::Value {
    let door = |post: psio::graphql::Post| -> Result<Vec<u8>, String> {
        let reply = match post {
            psio::graphql::Post::Schema => chain.get(INVITE, "/pql-schema"),
            psio::graphql::Post::Query(body) => chain.post(
                INVITE,
                "/pql",
                HttpBody {
                    contentType: "application/octet-stream".into(),
                    body: body.to_vec().into(),
                },
            ),
        }
        .map_err(|error| error.to_string())?;
        if reply.status != 200 {
            return Err(format!(
                "status {}: {}",
                reply.status,
                String::from_utf8_lossy(&reply.body)
            ));
        }
        Ok(reply.body.to_vec())
    };
    let handlers = psibase::schema_handlers();
    let answer = psio::graphql::Client::plain_json()
        .graphql::<String>(
            query,
            &psio::graphql::Variables::new(),
            Some(&handlers),
            door,
        )
        .unwrap_or_else(|error| panic!("{query}: {error}"));
    let reply: serde_json::Value = serde_json::from_str(&answer).unwrap();
    assert!(reply.get("errors").is_none(), "{reply}");
    reply["data"].clone()
}
/// One query of the invite service's pql door as `token`'s account (nobody,
/// for an empty token): the whole reply, refusals and all.
fn pql_as(chain: &Chain, query: &str, token: &str) -> serde_json::Value {
    pql_through(chain, query, token, None)
}
/// A request with `token`'s session to the invite service's own host, or,
/// where `through` names an app, to that app's host for the node to pass on
/// (`/proxy/invite/...`).
fn ask_through(
    chain: &Chain,
    method: &str,
    target: &str,
    body: Vec<u8>,
    token: &str,
    through: Option<AccountNumber>,
) -> HttpReply {
    let mut headers = Vec::new();
    if !token.is_empty() {
        headers.push(HttpHeader::new("Authorization", &format!("Bearer {token}")));
    }
    chain
        .http(&HttpRequest {
            host: format!("{}.psibase.io", through.unwrap_or(INVITE)),
            method: method.into(),
            target: match through {
                Some(_) => format!("/proxy/{INVITE}{target}"),
                None => target.to_string(),
            }
            .into(),
            contentType: if body.is_empty() {
                "".into()
            } else {
                "application/octet-stream".into()
            },
            body: body.into(),
            headers,
        })
        .unwrap()
}
/// As [`pql_as`]; through another app's host where `through` names one.
fn pql_through(
    chain: &Chain,
    query: &str,
    token: &str,
    through: Option<AccountNumber>,
) -> serde_json::Value {
    let door = |post: psio::graphql::Post| -> Result<Vec<u8>, String> {
        let reply = match post {
            psio::graphql::Post::Schema => chain
                .get(INVITE, "/pql-schema")
                .map_err(|error| error.to_string())?,
            psio::graphql::Post::Query(body) => {
                ask_through(chain, "POST", "/pql", body.to_vec(), token, through)
            }
        };
        if reply.status != 200 {
            return Err(format!(
                "status {}: {}",
                reply.status,
                String::from_utf8_lossy(&reply.body)
            ));
        }
        Ok(reply.body.to_vec())
    };
    let handlers = psibase::schema_handlers();
    let answer = psio::graphql::Client::plain_json()
        .graphql::<String>(
            query,
            &psio::graphql::Variables::new(),
            Some(&handlers),
            door,
        )
        .unwrap_or_else(|error| panic!("{query}: {error}"));
    serde_json::from_str(&answer).unwrap()
}

/// THE INVITER IS THE NEW ACCOUNT'S RECOVERY PARTNER, AND ALONE IS TOLD THAT
/// ITS INVITE WAS USED (gofractally/psibase#2532).
///
/// The account an invite makes has the invite's maker as its recovery
/// partner: not the invite service (which cannot act as one), and nobody
/// the accepting person could name, for `newAccount` takes no such argument.
/// When the invite is used the service emits `consumed` (the invite, its
/// inviter, the new account); the query `consumed` answers it to the
/// inviter's own session and refuses everybody else.
#[psibase::test_case(packages("Genesis", "StagedTx", "InviteService", "Credentials"))]
fn the_inviter_is_the_recovery_partner_and_alone_reads_that_its_invite_was_used(
    chain: Chain,
) -> Result<(), Error> {
    use psibase::services::auth_sig;
    let w = World::new(chain);
    let newcomer = account!("newcomer");
    let (invite_key, owner, active) = (Key::new(), Key::new(), Key::new());
    w.gift_invite(7, &invite_key);

    let consumed = r#"{ consumed(inviter: "dantheman", last: 10) { edges { node { inviteId inviter account } } } }"#;
    let inviter_token = w.chain.login(INVITER, INVITE)?;
    let other_token = w.chain.login(PRODUCER_ACCOUNT, INVITE)?;
    let edges = |reply: &serde_json::Value| {
        reply["data"]["consumed"]["edges"]
            .as_array()
            .cloned()
            .unwrap_or_default()
    };
    // Nothing yet, for the inviter.
    let before = pql_as(&w.chain, consumed, &inviter_token);
    assert!(
        before.get("errors").is_none() && edges(&before).is_empty(),
        "{before}"
    );

    let created = w.push(
        vec![w.new_account_action(newcomer, &owner, &active)],
        &[&invite_key],
    );
    assert!(created.error.is_none(), "{:?}", created.error_text());

    // THE RECOVERY PARTNER is the invite's maker.
    let record: Option<auth_sig::AuthRecord> = rpc(
        &w.chain,
        auth_sig::Wrapper::pack_from(newcomer).getRecord(newcomer),
    );
    assert_eq!(record.expect("an auth-sig account").partner, Some(INVITER));
    // It acts as one: the newcomer pauses itself with its owner key, and the
    // inviter ends the pause; a stranger cannot.
    let paused = w.push(
        vec![auth_sig::Wrapper::pack_from(newcomer).pause()],
        &[&owner],
    );
    assert!(paused.error.is_none(), "{:?}", paused.error_text());
    w.refused(
        vec![auth_sig::Wrapper::pack_from(PRODUCER_ACCOUNT).endPause(newcomer)],
        &[],
        "sender is not the recovery partner",
    );
    let ended = w.push(
        vec![auth_sig::Wrapper::pack_from(INVITER).endPause(newcomer)],
        &[],
    );
    assert!(ended.error.is_none(), "{:?}", ended.error_text());

    // THE EVENT, to the inviter: which invite, and the account it made.
    let told = pql_as(&w.chain, consumed, &inviter_token);
    assert!(told.get("errors").is_none(), "{told}");
    let rows = edges(&told);
    assert_eq!(rows.len(), 1, "{told}");
    let node = &rows[0]["node"];
    assert_eq!(
        (
            node["inviteId"].as_u64(),
            node["inviter"].as_str(),
            node["account"].as_str()
        ),
        (Some(7), Some("dantheman"), Some("newcomer"))
    );

    // NOBODY ELSE is told: another account's session, the new account's own,
    // and no session at all are refused, and get no row.
    for (who, token) in [("another account", other_token.as_str()), ("nobody", "")] {
        let reply = pql_as(&w.chain, consumed, token);
        assert!(
            reply["errors"].to_string().contains("permission denied"),
            "{who}: {reply}"
        );
        assert!(edges(&reply).is_empty(), "{who}: {reply}");
    }
    // (Another account asking for its OWN invites is answered: it made none.)
    let own = pql_as(
        &w.chain,
        r#"{ consumed(inviter: "prod", last: 10) { edges { node { inviteId } } } }"#,
        &other_token,
    );
    assert!(
        own.get("errors").is_none() && edges(&own).is_empty(),
        "{own}"
    );
    Ok(())
}

/// WHICH ACCOUNT AN INVITE MADE IS TOLD TO ITS INVITER ALONE
/// (gofractally/psibase#2532).
///
/// That an invite was used is anybody's to know, and what it carried. The
/// account it made is told to the inviter's own session with the invite
/// service and to nobody else: not to a request with no session, not to
/// another account's session, and not to a request another app's page makes
/// through the node (`/proxy/invite/...`), whoever is signed in there. So
/// say the invite's record (`giftInvite`), the inviter's list
/// (`giftInvites`, which is the inviter's alone as a whole), the invite's
/// page, and the service's own actions `getGift` and `getGifts`. The gift
/// that waits is asked for BY NAME (`claim(id, account)`): who names the
/// account is told nothing it did not say. Whether an invite made a named
/// account (`made`) is answered to that account and to the inviter: the
/// cases after this one.
#[psibase::test_case(packages("Genesis", "StagedTx", "InviteService", "Credentials"))]
fn which_account_an_invite_made_is_told_to_its_inviter_alone(chain: Chain) -> Result<(), Error> {
    let w = World::new(chain);
    let newcomer = account!("newcomer");
    let (invite_key, owner, active) = (Key::new(), Key::new(), Key::new());
    w.gift_invite(7, &invite_key);
    let created = w.push(
        vec![w.new_account_action(newcomer, &owner, &active)],
        &[&invite_key],
    );
    assert!(created.error.is_none(), "{:?}", created.error_text());

    let inviter_token = w.chain.login(INVITER, INVITE)?;
    let other_token = w.chain.login(PRODUCER_ACCOUNT, INVITE)?;
    let via = Some(account!("tokens"));
    // Who asks: (who, the session, through which app's host).
    let strangers = [
        ("nobody", "", None),
        ("another account", other_token.as_str(), None),
        ("nobody, through another app", "", via),
        (
            "the inviter, through another app",
            inviter_token.as_str(),
            via,
        ),
    ];

    // THE RECORD: what became of it for everybody, the account for the inviter.
    let record = "{ giftInvite(id: 7) { state inviter gift account } }";
    for (who, token, through) in strangers {
        let reply = pql_through(&w.chain, record, token, through);
        assert!(reply.get("errors").is_none(), "{who}: {reply}");
        let gift = &reply["data"]["giftInvite"];
        assert_eq!(
            (
                gift["state"].as_str(),
                gift["inviter"].as_str(),
                gift["gift"].as_str(),
                gift["account"].as_str()
            ),
            (Some("used"), Some("dantheman"), Some("100.0000"), Some("")),
            "{who}: {reply}"
        );
        assert!(!reply.to_string().contains("newcomer"), "{who}: {reply}");
    }
    let told = pql_as(&w.chain, record, &inviter_token);
    assert_eq!(
        (
            told["data"]["giftInvite"]["state"].as_str(),
            told["data"]["giftInvite"]["account"].as_str()
        ),
        (Some("used"), Some("newcomer")),
        "{told}"
    );

    // THE INVITER'S LIST is the inviter's: anybody else is refused, and gets no row.
    let list = r#"{ giftInvites(inviter: "dantheman") { id state account } }"#;
    for (who, token, through) in strangers {
        let reply = pql_through(&w.chain, list, token, through);
        assert!(
            reply["errors"].to_string().contains("permission denied"),
            "{who}: {reply}"
        );
        assert!(
            reply["data"]["giftInvites"]
                .as_array()
                .is_none_or(|rows| rows.is_empty()),
            "{who}: {reply}"
        );
        assert!(!reply.to_string().contains("newcomer"), "{who}: {reply}");
    }
    let told = pql_as(&w.chain, list, &inviter_token);
    assert!(told.get("errors").is_none(), "{told}");
    assert_eq!(
        told["data"]["giftInvites"],
        serde_json::json!([{ "id": 7, "state": "used", "account": "newcomer" }])
    );
    // (Another account asking for its OWN list is answered: it made none.)
    let own = pql_as(
        &w.chain,
        r#"{ giftInvites(inviter: "prod") { id } }"#,
        &other_token,
    );
    assert!(
        own.get("errors").is_none() && own["data"]["giftInvites"] == serde_json::json!([]),
        "{own}"
    );

    // THE PAGE says the invite was used, and to whom only for the inviter.
    for (who, token, through) in strangers {
        let page = ask_through(&w.chain, "GET", "/i/7", vec![], token, through);
        let html = String::from_utf8_lossy(&page.body).to_string();
        assert!(!html.contains("newcomer"), "{who}: {html}");
        if through.is_none() {
            assert!(
                page.status == 200
                    && html.contains(r#""state":"used""#)
                    && html.contains(r#""inviter":"dantheman""#)
                    && html.contains(r#""account":"""#),
                "{who}: {html}"
            );
        }
    }
    let page = ask_through(&w.chain, "GET", "/i/7", vec![], &inviter_token, None);
    let html = String::from_utf8_lossy(&page.body).to_string();
    assert!(
        html.contains(r#""state":"used""#) && html.contains(r#""account":"newcomer""#),
        "{html}"
    );

    // THE GIFT THAT WAITS is asked for by the account's name: who does not
    // know the name is told nothing, whoever they are; who knows it is told
    // nothing new.
    let claim = |account: &str, token: &str| {
        pql_as(
            &w.chain,
            &format!(r#"{{ claim(id: 7, account: "{account}") {{ token amount accept take }} }}"#),
            token,
        )
    };
    for (who, token) in [
        ("nobody", ""),
        ("another account", other_token.as_str()),
        ("the inviter", inviter_token.as_str()),
    ] {
        for name in ["dantheman", "prod", "newcomes", "invite"] {
            let reply = claim(name, token);
            assert!(
                reply.get("errors").is_none() && reply["data"]["claim"].is_null(),
                "{who}, naming {name}: {reply}"
            );
        }
    }
    let waits = claim("newcomer", "");
    assert_eq!(
        (
            waits["data"]["claim"]["amount"].as_str(),
            waits["data"]["claim"]["token"].as_u64()
        ),
        (Some("100.0000"), Some(w.token as u64)),
        "{waits}"
    );
    // (`made` has its own cases below: it is answered to the account named and to the inviter.)

    // THE SERVICE'S OWN ACTIONS say the same to whoever calls them: the
    // record with the account for the inviter, without it for anybody else.
    let by_inviter = Invite::push_from(&w.chain, INVITER)
        .getGift(7)
        .get()?
        .unwrap();
    let by_other = Invite::push_from(&w.chain, PRODUCER_ACCOUNT)
        .getGift(7)
        .get()?
        .unwrap();
    assert_eq!(
        (by_inviter.state, by_inviter.account),
        (psibase::services::invite::GIFT_USED, newcomer)
    );
    assert_eq!(
        (by_other.state, by_other.inviter, by_other.account.value),
        (psibase::services::invite::GIFT_USED, INVITER, 0)
    );
    let list_of = |sender: AccountNumber| {
        Invite::push_from(&w.chain, sender)
            .getGifts(INVITER, None, 100)
            .get()
            .unwrap()
            .into_iter()
            .map(|gift| (gift.id, gift.account.to_string()))
            .collect::<Vec<_>>()
    };
    assert_eq!(list_of(INVITER), [(7, "newcomer".to_string())]);
    assert_eq!(list_of(PRODUCER_ACCOUNT), [(7, String::new())]);
    Ok(())
}

/// `made(id, account)`: WHETHER THE INVITE `id` MADE `account` IS ANSWERED
/// TO THAT ACCOUNT'S OWN SESSION AND TO THE INVITER'S, with the invite
/// service's own host (gofractally/psibase#2532). Invite ids are small
/// numbers and account names are public, so anybody else (no session,
/// another account's session, a request another app's page makes through the
/// node) is answered what an invite that made nobody is answered: `false`,
/// and no error.
///
/// What the cases below share: the invite 7 of `dantheman` made `newcomer`.
struct Made {
    w: World,
    /// Sessions with the invite service: the account the invite made, its
    /// inviter, and an account that is neither.
    newcomer: String,
    inviter: String,
    other: String,
}
impl Made {
    fn new(chain: Chain) -> Made {
        let w = World::new(chain);
        let (invite_key, owner, active) = (Key::new(), Key::new(), Key::new());
        w.gift_invite(7, &invite_key);
        let created = w.push(
            vec![w.new_account_action(account!("newcomer"), &owner, &active)],
            &[&invite_key],
        );
        assert!(created.error.is_none(), "{:?}", created.error_text());
        let newcomer = w.session_with(account!("newcomer"), Some(&active), INVITE);
        let inviter = w.chain.login(INVITER, INVITE).unwrap();
        let other = w.chain.login(PRODUCER_ACCOUNT, INVITE).unwrap();
        Made {
            w,
            newcomer,
            inviter,
            other,
        }
    }
    /// The whole reply to `made(id, account)` asked with `token`'s session
    /// (none, for an empty token), through `through`'s host where one is named.
    fn reply(
        &self,
        id: u32,
        account: &str,
        token: &str,
        through: Option<AccountNumber>,
    ) -> serde_json::Value {
        pql_through(
            &self.w.chain,
            &format!(r#"{{ made(id: {id}, account: "{account}") }}"#),
            token,
            through,
        )
    }
    /// What an invite that made nobody is answered, by the same asker.
    fn nobody(&self, token: &str, through: Option<AccountNumber>) -> serde_json::Value {
        let reply = self.reply(8, "newcomer", token, through);
        assert_eq!(reply, serde_json::json!({ "data": { "made": false } }));
        reply
    }
}

/// Fault caught: `made` has no gate at all (it answers the record's word to
/// whoever asks), so a bystander with no session learns the account by
/// trying names.
#[psibase::test_case(packages("Genesis", "StagedTx", "InviteService", "Credentials"))]
fn made_is_false_with_no_session_for_a_true_pair(chain: Chain) -> Result<(), Error> {
    let m = Made::new(chain);
    assert_eq!(m.reply(7, "newcomer", "", None), m.nobody("", None));
    Ok(())
}

/// Fault caught: the gate asks only that SOMEBODY is signed in, not who.
#[psibase::test_case(packages("Genesis", "StagedTx", "InviteService", "Credentials"))]
fn made_is_false_for_another_signed_in_account(chain: Chain) -> Result<(), Error> {
    let m = Made::new(chain);
    assert_eq!(
        m.reply(7, "newcomer", &m.other, None),
        m.nobody(&m.other, None)
    );
    // (Nor is it told of itself what is not so.)
    assert_eq!(m.reply(7, "prod", &m.other, None), m.nobody(&m.other, None));
    Ok(())
}

/// Fault caught: the gate admits the inviter alone (as the other gated
/// queries do), so a new account's welcome is never told it was invited.
#[psibase::test_case(packages("Genesis", "StagedTx", "InviteService", "Credentials"))]
fn made_is_true_for_the_named_account_itself(chain: Chain) -> Result<(), Error> {
    let m = Made::new(chain);
    assert_eq!(
        m.reply(7, "newcomer", &m.newcomer, None),
        serde_json::json!({ "data": { "made": true } })
    );
    // Its session answers for ITS name only: not for another name, another invite.
    for (id, name) in [(7, "dantheman"), (7, "prod"), (7, ""), (8, "newcomer")] {
        assert_eq!(
            m.reply(id, name, &m.newcomer, None),
            serde_json::json!({ "data": { "made": false } }),
            "{id} {name}"
        );
    }
    Ok(())
}

/// Fault caught: the gate admits the named account alone, so the inviter,
/// who is told the account everywhere else, is told `false` here.
#[psibase::test_case(packages("Genesis", "StagedTx", "InviteService", "Credentials"))]
fn made_is_true_for_the_inviter(chain: Chain) -> Result<(), Error> {
    let m = Made::new(chain);
    assert_eq!(
        m.reply(7, "newcomer", &m.inviter, None),
        serde_json::json!({ "data": { "made": true } })
    );
    assert_eq!(
        m.reply(7, "prod", &m.inviter, None),
        serde_json::json!({ "data": { "made": false } })
    );
    Ok(())
}

/// Fault caught: the session of a request the node passes on from another
/// app's host (`/proxy/invite/...`) is taken for the invite service's own.
#[psibase::test_case(packages("Genesis", "StagedTx", "InviteService", "Credentials"))]
fn made_is_false_for_a_request_passed_on_from_another_app(chain: Chain) -> Result<(), Error> {
    let m = Made::new(chain);
    let via = Some(account!("tokens"));
    for (who, token) in [
        ("nobody", ""),
        ("the named account", m.newcomer.as_str()),
        ("the inviter", m.inviter.as_str()),
    ] {
        assert_eq!(
            m.reply(7, "newcomer", token, via),
            m.nobody(token, via),
            "{who}"
        );
    }
    Ok(())
}

/// The size a PNG file says it has.
fn png_size(file: &[u8]) -> (u32, u32) {
    assert_eq!(&file[..8], b"\x89PNG\r\n\x1a\n");
    assert_eq!(&file[12..16], b"IHDR");
    (
        u32::from_be_bytes(file[16..20].try_into().unwrap()),
        u32::from_be_bytes(file[20..24].try_into().unwrap()),
    )
}

/// THE INVITE'S ADDRESS, through the invite service's host: the document a
/// link preview reads and its picture, before and after the invite is used;
/// what the app's screens and the accept page ask the pql door.
#[psibase::test_case(packages("Genesis", "StagedTx", "InviteService", "Credentials"))]
fn an_invite_has_a_page_and_a_picture_at_its_address(chain: Chain) -> Result<(), Error> {
    let w = World::new(chain);
    let newcomer = account!("newcomer");
    let (invite_key, owner, active) = (Key::new(), Key::new(), Key::new());

    // What making one takes, before there is any.
    let quote = pql(&w.chain, r#"{ quote(inviter: "dantheman") { billing token precision label cost costUnits deposit depositUnits } }"#)["quote"].clone();
    println!("{quote}");
    assert_eq!(quote["billing"], true);
    assert_eq!(
        (quote["token"].as_u64(), quote["precision"].as_u64()),
        (Some(w.token as u64), Some(4))
    );
    assert_eq!(quote["costUnits"], w.cost.to_string());
    assert_eq!(quote["depositUnits"], "0");
    w.pay_in(5 * PSI);
    let quote = pql(
        &w.chain,
        r#"{ quote(inviter: "dantheman") { deposit depositUnits } }"#,
    )["quote"]
        .clone();
    assert_eq!(
        (quote["deposit"].as_str(), quote["depositUnits"].as_str()),
        (Some("5.0000"), Some("50000"))
    );

    // The invite, with the key its link's secret opens stored beside it.
    w.pay_in(FUEL + GIFT + w.cost - 5 * PSI);
    let payload = psio::to_pssz(&InvPayload {
        fingerprint: psibase::sha256(&invite_key.public).to_vec(),
        secret: "c2VhbGVk".to_string(),
    });
    let made = w.push(
        vec![Invite::pack_from(INVITER).giftInvite(
            46,
            payload,
            Quantity::new(FUEL),
            Quantity::new(GIFT),
            Quantity::new(w.cost),
        )],
        &[],
    );
    assert!(made.error.is_none(), "{:?}", made.error_text());

    // THE DOCUMENT, at `/i/<id in base 36>` (46 is `1a`).
    let page = ask(&w.chain, "GET", "/i/1a", vec![]);
    assert_eq!((page.status, page.contentType.as_str()), (200, "text/html"));
    let html = String::from_utf8(page.body.to_vec()).unwrap();
    println!("{html}");
    let label = pql(&w.chain, "{ giftInvite(id: 46) { label address } }")["giftInvite"].clone();
    assert_eq!(label["address"], "1a");
    let label = label["label"].as_str().unwrap().to_string();
    assert!(
        html.contains(
            r#"<meta property="og:title" content="@dantheman invited you to psibase.io">"#
        ),
        "{html}"
    );
    assert!(
        html.contains(&format!(
            "comes with 100 {label} fuel to get started and 100 {label} as a welcome gift"
        )),
        "{html}"
    );
    assert!(html.contains(r#"<meta name="twitter:card" content="summary_large_image">"#));
    assert!(html.contains(r#""secret":"c2VhbGVk""#) && html.contains(r#""state":"open""#));
    assert_eq!(
        header_of(&page, "Cache-Control").as_deref(),
        Some("no-store")
    );
    assert!(header_of(&page, "Content-Security-Policy")
        .unwrap()
        .contains("frame-ancestors 'none'"));
    let picture_at = |html: &str| -> String {
        let start = html
            .find(r#"<meta property="og:image" content=""#)
            .expect("og:image")
            + 35;
        let address = &html[start..start + html[start..].find('"').unwrap()];
        address
            .strip_prefix("https://invite.psibase.io")
            .expect(address)
            .to_string()
    };
    let at = picture_at(&html);
    assert!(at.starts_with("/i/1a.png?v="), "{at}");

    // THE PICTURE: a PNG of 1200 by 630, kept for good under the address that names its version.
    let picture = ask(&w.chain, "GET", &at, vec![]);
    assert_eq!(
        (picture.status, picture.contentType.as_str()),
        (200, "image/png")
    );
    assert_eq!(png_size(&picture.body), (1200, 630));
    println!("the picture: {} bytes", picture.body.len());
    assert!(picture.body.len() < 100_000);
    assert_eq!(
        header_of(&picture, "Cache-Control").as_deref(),
        Some("public, max-age=31536000, immutable")
    );
    let etag = header_of(&picture, "ETag").unwrap();
    assert_eq!(etag, format!("\"{}\"", at.split_once("?v=").unwrap().1));
    // Without a version it is asked about each time, and not sent again while it stands.
    let plain = ask(&w.chain, "GET", "/i/1a.png", vec![]);
    assert_eq!(
        (
            plain.status,
            header_of(&plain, "Cache-Control").as_deref(),
            header_of(&plain, "ETag")
        ),
        (200, Some("public, no-cache"), Some(etag.clone()))
    );
    assert_eq!(plain.body, picture.body);
    let again = ask(
        &w.chain,
        "GET",
        "/i/1a.png",
        vec![HttpHeader::new("If-None-Match", &etag)],
    );
    assert_eq!(
        (again.status, again.body.len(), header_of(&again, "ETag")),
        (304, 0, Some(etag.clone()))
    );
    let other = ask(
        &w.chain,
        "GET",
        "/i/1a.png",
        vec![HttpHeader::new("If-None-Match", "\"0000\"")],
    );
    assert_eq!(other.status, 200);
    // What is no invite's address: a page that says so and no picture.
    let none = ask(&w.chain, "GET", "/i/zz", vec![]);
    let none_html = String::from_utf8(none.body.to_vec()).unwrap();
    assert!(
        none.status == 200
            && none_html.contains(r#""state":"unknown""#)
            && !none_html.contains("og:image"),
        "{none_html}"
    );
    assert_eq!(ask(&w.chain, "GET", "/i/zz.png", vec![]).status, 404);

    // The inviter's list (the inviter's own to ask for), and a name's standing.
    let list = pql_as(
        &w.chain,
        r#"{ giftInvites(inviter: "dantheman") { id address state reclaimable } }"#,
        &w.chain.login(INVITER, INVITE)?,
    )["data"]["giftInvites"]
        .clone();
    assert_eq!(list.as_array().unwrap().len(), 1, "{list}");
    assert_eq!(
        (list[0]["id"].as_u64(), list[0]["state"].as_str()),
        (Some(46), Some("open"))
    );
    let name = |name: &str| {
        pql(
            &w.chain,
            &format!(r#"{{ nameCheck(name: "{name}") {{ ok problem taken }} }}"#),
        )["nameCheck"]
            .clone()
    };
    assert_eq!(name("newcomer")["ok"], true);
    assert_eq!(
        (
            name("dantheman")["ok"].as_bool(),
            name("dantheman")["taken"].as_bool()
        ),
        (Some(false), Some(true))
    );
    assert_eq!(
        (
            name("short")["ok"].as_bool(),
            name("short")["taken"].as_bool()
        ),
        (Some(false), Some(false))
    );
    assert!(
        pql(
            &w.chain,
            r#"{ claim(id: 46, account: "newcomer") { amount } }"#
        )["claim"]
            .is_null(),
        "nothing waits before it is used"
    );

    // USED: the document and the picture say so, and the key is no longer handed out.
    // (The creating action as the accept page is given it: the bytes this test packs itself.)
    let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let creation = pql(&w.chain, &format!(r#"{{ creation(account: "newcomer", owner: "{}", ownerSeq: "0", active: "{}", activeSeq: "0") {{ sender service method data }} }}"#, hex(&owner.public), hex(&active.public)))["creation"].clone();
    let expected = w.new_account_action(newcomer, &owner, &active);
    assert_eq!(
        (
            creation["sender"].as_str(),
            creation["service"].as_str(),
            creation["method"].as_str()
        ),
        (Some("cred-sys"), Some("invite"), Some("newAccount")),
        "{creation}"
    );
    assert_eq!(creation["data"], hex(&expected.rawData));
    assert!(pql(&w.chain, r#"{ creation(account: "newcomer", owner: "00", ownerSeq: "0", active: "00", activeSeq: "0") { data } }"#)["creation"].is_null());
    let created = w.push(vec![expected], &[&invite_key]);
    assert!(created.error.is_none(), "{:?}", created.error_text());
    assert_eq!(name("newcomer")["taken"], true);
    let html = String::from_utf8(ask(&w.chain, "GET", "/i/1a", vec![]).body.to_vec()).unwrap();
    assert!(
        html.contains(r#""state":"used""#)
            && html.contains(r#""secret":"""#)
            && html.contains(r#""account":"""#)
            && !html.contains("newcomer"),
        "{html}"
    );
    let used_at = picture_at(&html);
    assert_ne!(used_at, at);
    let used = ask(&w.chain, "GET", &used_at, vec![]);
    assert_eq!((used.status, png_size(&used.body)), (200, (1200, 630)));
    assert_ne!(used.body, picture.body);
    // The picture a cache has under no version is not the picture any more.
    assert_eq!(
        ask(
            &w.chain,
            "GET",
            "/i/1a.png",
            vec![HttpHeader::new("If-None-Match", &etag)]
        )
        .status,
        200
    );
    // The old versioned address gives the picture as it is now, to be asked about again.
    let old = ask(&w.chain, "GET", &at, vec![]);
    assert_eq!(
        (
            old.body == used.body,
            header_of(&old, "Cache-Control").as_deref()
        ),
        (true, Some("public, no-cache"))
    );

    // THE NEWCOMER'S FIRST TRANSACTION, as the accept page is told it: it
    // accepts the token and takes the gift that waits, with its own key.
    let claim = pql(
        &w.chain,
        r#"{ claim(id: 46, account: "newcomer") { token amount accept take } }"#,
    )["claim"]
        .clone();
    println!("{claim}");
    assert_eq!(
        (claim["amount"].as_str(), claim["token"].as_u64()),
        (Some("100.0000"), Some(w.token as u64))
    );
    let unhex = |text: &serde_json::Value| -> Vec<u8> {
        let text = text.as_str().unwrap();
        (0..text.len() / 2)
            .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
            .collect()
    };
    let action = |method: &str, data: Vec<u8>| Action {
        sender: newcomer,
        service: tokens::SERVICE,
        method: MethodNumber::from(method),
        rawData: data.into(),
    };
    let first = w.push(
        vec![
            action("accept", unhex(&claim["accept"])),
            action("transfer", unhex(&claim["take"])),
        ],
        &[&active],
    );
    assert!(first.error.is_none(), "{:?}", first.error_text());
    assert_eq!(w.balance(newcomer), GIFT);
    assert!(
        pql(
            &w.chain,
            r#"{ claim(id: 46, account: "newcomer") { amount } }"#
        )["claim"]
            .is_null(),
        "nothing waits once it is taken"
    );
    Ok(())
}

// ---- After an invite: what Favor's queries tell the two ------------------

impl World {
    /// A session of `account` with Favor: a login signed with its key
    /// (none: an account anybody may act for), exchanged for a token.
    ///
    /// A LOGIN IS NOT A TRANSACTION OF EITHER MODE (gofractally/psibase#2512):
    /// it is never broadcast, transact's `/login` reads its expiration
    /// against the node's clock (not a block's time) and takes one up to
    /// 600 seconds ahead. So this is the clock, as `Chain::login` has it,
    /// and each login gets its own second so that no two are the same bytes
    /// ("Login already used"). Everything this file sends to the CHAIN goes
    /// through `push`, which fills the header with the tester's `fill_tapos`.
    fn session(&self, account: AccountNumber, key: Option<&Key>) -> String {
        self.session_with(account, key, Wrapper::SERVICE)
    }
    /// The same, with `app`.
    fn session_with(
        &self,
        account: AccountNumber,
        key: Option<&Key>,
        app: AccountNumber,
    ) -> String {
        static LOGINS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = LOGINS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 500;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        let trx = Transaction {
            tapos: Tapos {
                expiration: TimePointSec::epoch() + Seconds::from_ticks(now + 10 + n as i64),
                refBlockSuffix: 0,
                flags: Tapos::DO_NOT_BROADCAST_FLAG,
                refBlockIndex: 0,
            },
            actions: vec![psibase::login_action(account, app, "psibase.io")],
            claims: key
                .iter()
                .map(|key| Claim {
                    service: psibase::verifier_for(&key.public).unwrap(),
                    rawData: key.public.clone().into(),
                })
                .collect(),
        };
        let packed = psio::to_pssz(&trx);
        let digest = psibase::sha256(&packed);
        let proofs = key
            .iter()
            .map(|key| {
                let signature: Signature = key.secret.sign_prehash(&digest).unwrap();
                signature
                    .normalize_s()
                    .unwrap_or(signature)
                    .to_bytes()
                    .to_vec()
                    .into()
            })
            .collect();
        let signed = SignedTransaction {
            transaction: psio::pssz::Nested::unchecked(packed),
            proofs,
            subjectiveData: None,
        };
        let reply = self
            .chain
            .post(
                account!("transact"),
                "/login",
                HttpBody {
                    contentType: "application/octet-stream".into(),
                    body: psio::to_pssz(&signed).into(),
                },
            )
            .unwrap();
        assert_eq!(
            reply.status,
            200,
            "{}",
            String::from_utf8_lossy(&reply.body)
        );
        let reply: serde_json::Value = serde_json::from_slice(&reply.body).unwrap();
        reply["access_token"].as_str().expect("a token").to_string()
    }
}

/// (a)(b)(c)(d) with the real invite service, billing and keys: an inviter
/// makes a gift invite of 200 PSI, somebody makes an account with it, and
/// Favor's queries tell each of the two what stands between them.
#[psibase::test_case(packages("Genesis", "StagedTx", "InviteService", "Credentials"))]
fn after_an_invite_both_are_told_the_favor_and_good_will_flows_back(
    chain: Chain,
) -> Result<(), Error> {
    use super::contract_tests::{ask_as, refer};
    use serde_json::{json, Value};
    let w = World::new(chain);
    let newcomer = account!("newcomer");
    let (invite_key, owner, active) = (Key::new(), Key::new(), Key::new());
    w.gift_invite(1, &invite_key);
    let trace = w.push(
        vec![w.new_account_action(newcomer, &owner, &active)],
        &[&invite_key],
    );
    assert!(trace.error.is_none(), "{:?}", trace.error_text());

    let ask = |login: &str, query: &str| -> Value {
        let reply = ask_as(&w.chain, login, &[], query);
        assert!(reply.get("errors").is_none(), "{query}: {reply}");
        reply["data"].clone()
    };
    const TIE: &str = crate::answers::TIE;
    let people = format!("{{ people {{ nodes {{ {TIE} }} }} }}");
    let history = "{ history(last: 10) { nodes { kind unit peer amount from to received sent earned memo } } }";
    // Every figure is a whole number of PSI's smallest steps (4 places):
    // these are in PSI, to be read.
    const P: u64 = PSI;
    // The invite's favor lands in the unit PSI, by its code.
    assert_eq!((INVITE_UNIT, favor_core::PSI), (Unit(1002), Unit(1002)));
    assert_eq!(
        w.line(INVITER, newcomer).map(|line| line.unit),
        Some(Unit(1002))
    );
    // `passing`: whether you pass favors on toward them, and they toward you.
    let tie_passing = |peer: &str, figures: [u64; 6], passing: [bool; 2]| {
        let figures = figures.map(|psi| psi * P);
        json!({
            "peer": peer, "unit": 1002,
            "shownToYou": figures[0], "shownByYou": figures[1], "youExtend": figures[2], "theyExtend": figures[3],
            "canFlowToYou": figures[4], "canFlowToThem": figures[5],
            "yourFeePpm": 0, "theirFeePpm": 0, "yourForwarding": passing[0], "theirForwarding": passing[1],
        })
    };
    // Once both have set their own side.
    let tie = |peer: &str, figures: [u64; 6]| tie_passing(peer, figures, [true, true]);

    // (a) BOTH list the other with the five figures, and both histories
    // show the invite's entry, as an invite's.
    let (as_inviter, as_newcomer) = (w.session(INVITER, None), w.session(newcomer, Some(&active)));
    assert_eq!(
        ask(&as_newcomer, &people)["people"]["nodes"],
        // The newcomer has not set its own side: it passes nothing on.
        json!([tie_passing(
            "dantheman",
            [200, 0, 0, 200, 0, 200],
            [false, true]
        )])
    );
    assert_eq!(
        ask(&as_inviter, &people)["people"]["nodes"],
        json!([tie_passing(
            "newcomer",
            [0, 200, 200, 0, 200, 0],
            [true, false]
        )])
    );
    assert_eq!(
        ask(&as_newcomer, history)["history"]["nodes"],
        json!([{"kind": 6, "unit": 1002, "peer": "dantheman", "amount": FAVOR_200, "from": null, "to": "dantheman", "received": FAVOR_200, "sent": FAVOR_200, "earned": 0, "memo": ""}])
    );
    assert_eq!(
        ask(&as_inviter, history)["history"]["nodes"],
        json!([{"kind": 7, "unit": 1002, "peer": "newcomer", "amount": FAVOR_200, "from": "newcomer", "to": null, "received": FAVOR_200, "sent": 0, "earned": 0, "memo": ""}])
    );
    // Nobody, and a third account, are told nothing of it.
    let nobody = ask_as(&w.chain, "", &[], &people);
    assert!(
        nobody["data"]["people"].is_null()
            && nobody["errors"][0]["message"]
                .as_str()
                .is_some_and(|m| m.starts_with("Sign in")),
        "{nobody}"
    );
    assert_eq!(
        ask(&w.session(PRODUCER_ACCOUNT, None), &people)["people"]["nodes"],
        json!([])
    );

    // (b) The newcomer extends the same good will back, with its own key
    // and its own fuel: both see it at once, and twice as much can flow back.
    let trace = w.push(
        vec![Wrapper::pack_from(newcomer).set_line(INVITER, INVITE_UNIT, FAVOR_200, 0, true)],
        &[&active],
    );
    assert!(trace.error.is_none(), "{:?}", trace.error_text());
    assert_eq!(
        ask(&as_newcomer, &people)["people"]["nodes"],
        json!([tie("dantheman", [200, 0, 200, 200, 0, 400])])
    );
    assert_eq!(
        ask(&as_inviter, &people)["people"]["nodes"],
        json!([tie("newcomer", [0, 200, 200, 200, 400, 0])])
    );
    assert_eq!(
        ask(
            &as_inviter,
            "{ tie(peer: \"newcomer\", unit: 1002) { theyExtend canFlowToYou } }"
        )["tie"],
        json!({"theyExtend": FAVOR_200, "canFlowToYou": 2 * FAVOR_200})
    );

    // (c) The inviter can record a favor of 400 flowing back; 401 is refused.
    let quote = |amount: u64, reference: &str| {
        ask_as(&w.chain, &as_inviter, &[], &format!("{{ quote(payee: \"newcomer\", unit: 1002, amount: {amount}, reference: {}) {{ payee unit amount fee total reference encodedRoute }} }}", crate::answers::bytes(&refer(reference))))
    };
    let refused = quote(2 * FAVOR_200 + 1, "one-too-many-1");
    assert_eq!(
        refused["errors"][0]["message"],
        crypto::INVALID,
        "{refused}"
    );
    assert!(refused["data"]["quote"].is_null());
    let quoted = quote(2 * FAVOR_200, "flows-back-001");
    assert!(quoted.get("errors").is_none(), "{quoted}");
    let q = &quoted["data"]["quote"];
    assert_eq!(
        (q["unit"].as_u64(), q["fee"].as_u64(), q["total"].as_u64()),
        (Some(1002), Some(0), Some(2 * FAVOR_200))
    );
    // The sealed way, as the bytes the answer gave.
    let sealed: Vec<u8> = serde_json::from_value(q["encodedRoute"].clone()).unwrap();
    assert_eq!(sealed.len(), crypto::ENVELOPE);
    let pay = |memo: &str| {
        Wrapper::pack_from(INVITER).pay(
            newcomer,
            INVITE_UNIT,
            2 * FAVOR_200,
            2 * FAVOR_200,
            psio::pssz::BoundedList(sealed.clone()),
            refer("flows-back-001"),
            psio::pssz::BoundedString(memo.to_string()),
        )
    };
    // (d) No note is reserved: the words an invite's favor once carried
    // as its note are an ordinary note, and make an ordinary entry.
    let trace = w.push(vec![pay("Invite: fuel and welcome gift")], &[]);
    assert!(trace.error.is_none(), "{:?}", trace.error_text());
    assert_eq!(
        w.favor(newcomer, INVITER),
        (FAVOR_200 as i64, FAVOR_200, FAVOR_200),
        "200 now stands in the newcomer's favor"
    );
    assert_eq!(
        ask(&as_inviter, &people)["people"]["nodes"],
        json!([tie("newcomer", [200, 0, 200, 200, 0, 400])])
    );
    assert_eq!(
        ask(&as_newcomer, &people)["people"]["nodes"],
        json!([tie("dantheman", [0, 200, 200, 200, 400, 0])])
    );
    // Both histories: the invite's entry, then the favor that flowed back.
    // (A kind is its number: 6 and 7 the invite's two, 1 and 2 a favor's.)
    let kinds = |login: &str| -> Vec<(u64, u64)> {
        ask(login, history)["history"]["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| (n["kind"].as_u64().unwrap(), n["amount"].as_u64().unwrap()))
            .collect()
    };
    assert_eq!(kinds(&as_inviter), [(7, FAVOR_200), (1, 2 * FAVOR_200)]);
    assert_eq!(kinds(&as_newcomer), [(6, FAVOR_200), (2, 2 * FAVOR_200)]);
    Ok(())
}

/// A chain BOOTED from the default package set `set` (the tester's own
/// registry: the packages as this build made them) runs the one way a person
/// gets an account: an inviter makes a gift invite, the invite's key creates
/// the account, and the account acts with its own key.
///
/// Nothing is deployed on top of the boot (`World::as_booted`), so this
/// fails when the set, with what its members declare, lacks a package the
/// invite's path calls: `favor` ("favor service does not exist", the fault
/// ProdDefault and PrivDefault had), `invite`, `cred-sys`, the network token
/// and billing of `Genesis`, `auth-sig` and its verifiers; and when a member
/// of the set or one of its declared dependencies is not in the index (the
/// boot does not resolve).
///
/// `AuthAny` is added for the tester alone: it boots without a key
/// (`boot_with`, rust/psibase/src/boot.rs: the producer is put on `auth-any`)
/// and pushes as the producer and the inviter unsigned. No production set
/// has it, and nothing of the invite's path uses it.
fn a_booted_default_set_signs_up_by_invite(set: &str) {
    let chain = Chain::new();
    chain
        .boot_with(
            &Chain::test_registry(),
            &[set.to_string(), "AuthAny".to_string()],
        )
        .unwrap_or_else(|error| panic!("{set} does not boot: {error:?}"));
    let w = World::as_booted(chain);
    let newcomer = account!("newcomer");
    let (invite_key, owner, active) = (Key::new(), Key::new(), Key::new());

    w.gift_invite(1, &invite_key);
    let created = w.push(
        vec![w.new_account_action(newcomer, &owner, &active)],
        &[&invite_key],
    );
    assert!(created.error.is_none(), "{:?}", created.error_text());
    assert!(Accounts::push_from(&w.chain, PRODUCER_ACCOUNT)
        .exists(newcomer)
        .get()
        .unwrap());
    assert_eq!(w.fuel(newcomer), FUEL);
    assert_eq!(w.favor(INVITER, newcomer), (FAVOR_200 as i64, FAVOR_200, 0));

    // The new account's first transaction, signed with its own active key:
    // it accepts the network's token and takes the gift that waits for it.
    let waits = w.waiting(newcomer);
    assert_eq!(waits.len(), 1, "{waits:?}");
    let claim = Address {
        trustee: waits[0].trustee,
        beneficiary: waits[0].beneficiary,
        kind: tokens::Kind(waits[0].kind),
        tag: tokens::Tag(waits[0].tag),
    };
    let first = w.push(
        vec![
            Tokens::pack_from(newcomer).accept(w.token),
            Tokens::pack_from(newcomer).transfer(
                w.token,
                claim,
                Address::own(newcomer),
                Quantity::new(GIFT),
                "".into(),
                vec![],
                tokens::TransferFlags::NONE,
                tokens::Terms::NONE,
            ),
        ],
        &[&active],
    );
    assert!(first.error.is_none(), "{:?}", first.error_text());
    assert_eq!(w.balance(newcomer), GIFT);
}

/// THE PRICE RISES BETWEEN THE QUOTE AND THE BLOCK (gofractally/psibase#2673).
/// An inviter is quoted what an invite takes, pays exactly that into its
/// deposit, and its `giftInvite` is applied a block or more later, at that
/// block's prices: here the network billing unit was halved in between,
/// which puts the cost up by a quarter. The invite is made, and it takes
/// what the inviter was quoted, to the unit.
/// (The fault: the invite service took the price again when the action was
/// applied, the deposit was short by the rise, and no invite was made.)
#[psibase::test_case(packages("Genesis", "StagedTx", "InviteService", "Credentials"))]
fn a_gift_invite_is_made_although_the_price_rose_since_its_quote(
    chain: Chain,
) -> Result<(), Error> {
    let w = World::new(chain);
    let before = w.balance(INVITER);
    // Quoted (`w.cost`) and paid in.
    w.pay_in(FUEL + GIFT + w.cost);

    // The price rises. (Sent with an action of the producer's first: a
    // transaction is billed to the sender of its first action.)
    let raised = w.push(
        vec![
            VirtualServer::pack_from(PRODUCER_ACCOUNT).is_billing_enabled(),
            VirtualServer::pack_from(account!("vserver")).net_min_unit(4),
        ],
        &[],
    );
    assert!(raised.error.is_none(), "{:?}", raised.error_text());
    let now = Invite::push_from(&w.chain, INVITER)
        .getGiftCost()
        .get()
        .unwrap()
        .value;
    println!(
        "the invite's cost when quoted: {}, when applied: {now}",
        w.cost
    );
    // Higher than the quote, and not by more than the half a quote has
    // over the expected cost.
    assert!(
        now > w.cost && now - now / 3 <= w.cost,
        "{} -> {now}",
        w.cost
    );

    let made = w.push(vec![w.gift_invite_action(1, &Key::new())], &[]);
    assert!(
        made.error.is_none(),
        "cost {} when quoted, {now} when applied: {:?}",
        w.cost,
        made.error_text()
    );
    assert_eq!(before - w.balance(INVITER), FUEL + GIFT + w.cost);
    assert_eq!(w.deposit(), 0);

    // THE BOUNDS, at the prices of the block that applies the action. The
    // least that covers the creating transaction now is taken as named ...
    let floor = now - now / 3;
    let before = w.balance(INVITER);
    w.pay_in(FUEL + GIFT + floor);
    let least = w.push(vec![w.gift_invite_reserving(2, &Key::new(), floor)], &[]);
    assert!(least.error.is_none(), "{:?}", least.error_text());
    assert_eq!(before - w.balance(INVITER), FUEL + GIFT + floor);
    assert_eq!(w.deposit(), 0);
    // ... a unit less is refused, and more than twice the quote: in the
    // invite service's words about the reserve, before it looks at the
    // deposit.
    // (The faults: an invite made with a reserve that pays for no account;
    // a mistaken reserve, which nobody gets back, taken whole.)
    for (reserve, why) in [
        (floor - 1, "is less than"),
        (2 * now + 1, "more than twice"),
    ] {
        let trace = w.push(vec![w.gift_invite_reserving(3, &Key::new(), reserve)], &[]);
        let said = trace.error_text().unwrap_or_default();
        assert!(said.contains(why), "reserve {reserve}: {said:?}");
    }
    Ok(())
}

/// AN INVITE A HOST'S SIGN-UP MAKES (`hostInvite`) gives the new account
/// what a gift invite gives, says of itself that it is a host's, and
/// records NO favor: a favor is good will between people, and the account a
/// host's sign-up invites as is not the other side of one.
#[psibase::test_case(packages("Genesis", "StagedTx", "InviteService", "Credentials"))]
fn a_host_invite_creates_a_funded_account_and_records_no_favor(chain: Chain) -> Result<(), Error> {
    let w = World::new(chain);
    let newcomer = account!("newcomer");
    let (invite_key, owner, active) = (Key::new(), Key::new(), Key::new());

    // It costs its maker what a gift invite costs.
    let before = w.balance(INVITER);
    w.host_invite(1, &invite_key);
    assert_eq!(before - w.balance(INVITER), FUEL + GIFT + w.cost);

    // WHAT A PAGE READS, with no account's name to compare: that the invite
    // is a host's sign-up's, and that no favor comes with it.
    // (The faults: a host's invite that reads as a person's; one that still
    // promises a favor.)
    let said = w.preview_of(1, "fromHost favor favorUnits fuel gift state");
    println!("{said}");
    assert_eq!(said["fromHost"], true);
    assert_eq!(
        (said["favor"].as_str(), said["favorUnits"].as_str()),
        (Some("0.0000"), Some("0"))
    );
    assert_eq!(
        (said["fuel"].as_str(), said["gift"].as_str()),
        (Some("100.0000"), Some("100.0000"))
    );
    // (The fault: every gift invite marked as a host's.)
    w.gift_invite(2, &Key::new());
    assert_eq!(w.preview_of(2, "fromHost")["fromHost"], false);

    // THE RESERVE IS ITS SENDER'S WORD, CHECKED (gofractally/psibase#2673).
    // A reserve other than today's quote is taken as named, to the unit,
    // and nothing stays in the deposit. (The fault: the price taken again
    // when the action is applied, so that a sender who paid in what it was
    // quoted a block before was short by a unit, or left one behind.)
    let floor = w.cost - w.cost / 3;
    for (id, reserve) in [(10, floor), (11, 2 * w.cost)] {
        let before = w.balance(INVITER);
        w.pay_in(FUEL + GIFT + reserve);
        let trace = w.push(vec![w.host_invite_action(id, &Key::new(), reserve)], &[]);
        assert!(
            trace.error.is_none(),
            "reserve {reserve}: {:?}",
            trace.error_text()
        );
        assert_eq!(before - w.balance(INVITER), FUEL + GIFT + reserve);
        assert_eq!(w.deposit(), 0);
    }
    // One that does not cover the creating transaction at today's prices is
    // refused, and one beyond twice the quote: in the invite service's words
    // about the reserve, before it looks at the deposit.
    for (reserve, why) in [
        (floor - 1, "is less than"),
        (2 * w.cost + 1, "more than twice"),
    ] {
        let trace = w.push(vec![w.host_invite_action(13, &Key::new(), reserve)], &[]);
        let said = trace.error_text().unwrap_or_default();
        assert!(said.contains(why), "reserve {reserve}: {said:?}");
    }

    let created = w.push(
        vec![w.new_account_action(newcomer, &owner, &active)],
        &[&invite_key],
    );
    assert!(created.error.is_none(), "{:?}", created.error_text());
    // The account has what the invite carried: the fuel, and the gift waiting.
    assert_eq!(w.fuel(newcomer), FUEL);
    let waits = w.waiting(newcomer);
    assert_eq!(waits.len(), 1, "{waits:?}");
    assert_eq!(
        (waits[0].trustee, waits[0].beneficiary, waits[0].amount),
        (INVITE, newcomer, GIFT)
    );
    // NO FAVOR: no line between the two at all.
    // (The fault: a favor recorded toward the account the host signs people up as.)
    assert!(
        w.line(INVITER, newcomer).is_none(),
        "a favor was recorded for a host's invite"
    );
    let after = w.preview_of(1, "fromHost state");
    assert_eq!(
        (after["fromHost"].as_bool(), after["state"].as_str()),
        (Some(true), Some("used"))
    );
    Ok(())
}

/// THE ADDRESSES AN INVITE'S PAGE GIVES OF ITSELF (`og:url`, `og:image`,
/// `twitter:image`) have the scheme the request came by, not one chosen by
/// the host's name: they are what a messenger's preview fetches next. Asked
/// as the fetchers of previews ask, with their own headers, behind a proxy
/// that says which scheme its client used.
#[psibase::test_case(packages("Genesis", "StagedTx", "InviteService", "Credentials"))]
fn an_invites_page_gives_its_addresses_in_the_scheme_it_was_asked_by(
    chain: Chain,
) -> Result<(), Error> {
    let w = World::new(chain);
    w.gift_invite(46, &Key::new());
    // A node whose operator serves plain http too (x-http's transport
    // policy; by default a request a proxy says came by http is sent to
    // https before any service sees it): both schemes reach the page.
    // (Only a test node's own connection may say so: its vault is unlocked as a test node's is.)
    w.chain.unlock_vault();
    let policy = w
        .chain
        .http(&HttpRequest {
            host: "x-http.psibase.io".into(),
            method: "PUT".into(),
            target: "/transport_policy".into(),
            contentType: "application/json".into(),
            body: br#"{"requireHttps":false}"#.to_vec().into(),
            headers: vec![],
        })
        .unwrap();
    assert_eq!(
        policy.status,
        200,
        "{:?}",
        String::from_utf8_lossy(&policy.body)
    );
    // What each fetcher sends (its user agent, and what it accepts).
    let fetchers: [(&str, &[(&str, &str)]); 5] = [
        (
            "Facebook",
            &[
                ("User-Agent", "facebookexternalhit/1.1 (+http://www.facebook.com/externalhit_uatext.php)"),
                ("Accept", "*/*"),
                ("Accept-Encoding", "deflate, gzip"),
                ("Range", "bytes=0-524287"),
            ],
        ),
        ("X", &[("User-Agent", "Twitterbot/1.0"), ("Accept", "*/*")]),
        (
            "Slack",
            &[
                ("User-Agent", "Slackbot-LinkExpanding 1.0 (+https://api.slack.com/robots)"),
                ("Accept", "*/*"),
                ("Accept-Encoding", "gzip, deflate"),
            ],
        ),
        (
            "Messages",
            &[
                ("User-Agent", "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_11_1) AppleWebKit/601.2.4 (KHTML, like Gecko) Version/9.0.1 Safari/601.2.4 facebookexternalhit/1.1 Facebot Twitterbot/1.0"),
                ("Accept", "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8"),
                ("Accept-Language", "en-US,en;q=0.9"),
            ],
        ),
        (
            "Discord",
            &[
                ("User-Agent", "Mozilla/5.0 (compatible; Discordbot/2.0; +https://discordapp.com)"),
                ("Accept", "*/*"),
            ],
        ),
    ];
    let addresses = |html: &str| -> Vec<String> {
        [
            r#"<meta property="og:url" content=""#,
            r#"<meta property="og:image" content=""#,
            r#"<meta name="twitter:image" content=""#,
        ]
        .iter()
        .map(|tag| {
            let start = html.find(tag).unwrap_or_else(|| panic!("{tag}")) + tag.len();
            html[start..start + html[start..].find('"').unwrap()].to_string()
        })
        .collect()
    };
    for (fetcher, sends) in fetchers {
        for scheme in ["https", "http"] {
            let mut headers: Vec<HttpHeader> = sends
                .iter()
                .map(|(name, value)| HttpHeader::new(name, value))
                .collect();
            headers.push(HttpHeader::new("X-Forwarded-Proto", scheme));
            let page = ask(&w.chain, "GET", "/i/1a", headers);
            assert_eq!(page.status, 200, "{fetcher}, asked by {scheme}");
            let html = String::from_utf8(page.body.to_vec()).unwrap();
            // (The fault: the scheme chosen by the host's name, so that a
            // preview is sent to an address the node does not answer at.)
            for address in addresses(&html) {
                assert!(
                    address.starts_with(&format!("{scheme}://invite.psibase.io/i/1a")),
                    "{fetcher}, asked by {scheme}: {address}"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn a_chain_booted_from_prod_default_signs_up_by_invite() {
    a_booted_default_set_signs_up_by_invite("ProdDefault");
}

#[test]
fn a_chain_booted_from_priv_default_signs_up_by_invite() {
    a_booted_default_set_signs_up_by_invite("PrivDefault");
}
