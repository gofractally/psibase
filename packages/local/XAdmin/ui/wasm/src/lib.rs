#[allow(warnings)]
mod bindings;
use std::{io::Cursor, str::FromStr};

use bindings::*;

use exports::psibase::x_admin::boot::{Guest as Boot, *};
use exports::psibase::x_admin::packages::Guest as Packages;
use exports::psibase::x_admin::transactions::{Guest as Transactions, Head};
use exports::psibase::x_admin::util::Guest as Util;

use ::psibase::*;

const DEBUG_PRINT: bool = false;

fn parse_public_key_pem(public_key_pem: Option<String>) -> Result<Option<AnyPublicKey>, String> {
    public_key_pem
        .map(|k| -> Result<AnyPublicKey, String> {
            let data = pem::parse(k.trim()).map_err(|e| e.to_string())?;

            if data.tag() != "PUBLIC KEY" {
                return Err("Invalid public key".to_string());
            }

            spki::SubjectPublicKeyInfoRef::try_from(data.contents())
                .map_err(|e| format!("Invalid SPKI format: {}", e))?;

            AnyPublicKey::from_spki(data.contents().to_vec()).map_err(|e| e.to_string())
        })
        .transpose()
}

struct XAdminPlugin;

impl Boot for XAdminPlugin {
    fn boot_transactions(
        producer: String,
        js_packages: Vec<PackageContents>,
        block_signing_key: Option<Pem>,
        producer_account_key: Option<Pem>,
        compression_level: u32,
        opening: Option<Opening>,
    ) -> Result<(Tx, Vec<(Tx, u32, u32)>, Vec<String>), String> {
        let initial_key = parse_public_key_pem(block_signing_key)?;
        let tx_key = parse_public_key_pem(producer_account_key)?;

        // (Every package's archive is read through a reader that says where
        // the building is: `Prepared`, below.)
        let prepared = Prepared::new(js_packages.len(), |done, of| {
            bindings::psibase::x_admin::progress::prepared(done, of)
        });
        let mut ops = Vec::new();
        let mut names = Vec::new();
        for s in js_packages {
            let package = PackagedService::new(prepared.reader(s)).map_err(|e| e.to_string())?;
            names.push(package.name().to_string());
            ops.push(PackageOpFull::Install(package));
        }
        let mut schemas = SchemaMap::new();
        for op in &mut ops {
            op.new().unwrap().get_all_schemas(&mut schemas);
        }
        let essential = EssentialServices::with_key(&initial_key);
        sort_package_ops(&mut ops, &PackageList::new(), &schemas, &essential)
            .map_err(|e| e.to_string())?;

        let mut packages: Vec<_> = ops
            .into_iter()
            .map(|op| {
                if let PackageOpFull::Install(package) = op {
                    package
                } else {
                    panic!("Only install is expected when there are no existing packages")
                }
            })
            .collect();

        // ONE EXPIRATION FOR ALL OF THEM, FAR AHEAD. The first block names
        // the hash of every transaction after it (`startBoot`), so none of
        // them can be built again later with a fresh expiration: its hash
        // would be another, and the chain would refuse it. The chain does
        // not hold a boot's transactions to the short window of ordinary
        // ones (Transact, `check_tapos`: "their expiration is not held to
        // the hash window"); it only refuses one whose time has passed. Two
        // minutes was outrun by an install over a slow connection, which
        // left a chain that could not be finished. A day leaves room for
        // the slowest upload and for somebody to read a failure and press
        // "Try again" (ui/src/lib/boot-run.ts).
        let far_ahead = chrono::Utc::now() + chrono::Duration::hours(24);
        let expiration = TimePointSec::from_chrono_floor(far_ahead).unwrap();
        let prod = AccountName::from_str(&producer).map_err(|e| e.to_string())?;

        // THE PRODUCER'S ACCOUNT IS HELD BY THE NODE: with a key given
        // (the vault's `node.account.producer`), the account is left on
        // auth-delegate, owned by the account `fndrkey`, which is on
        // auth-sig with that key (`ProducerAccount::HeldByNode`). The
        // person later moves the account to a key of their own with one
        // transaction signed by that key. With no key: anybody acts as it
        // (auth-any), a chain for tests.
        let producer_account = match &tx_key {
            Some(key) => ProducerAccount::HeldByNode(key),
            None => ProducerAccount::Open,
        };
        // WHAT THE BOOT DOES LAST, as the producer's account (world.wit,
        // `opening`): the sign-up account made and given fuel, its
        // acceptance of the network's token (its own act), its balance, and
        // the miner's pot. After every package's own last step, so the
        // token exists and the producer's account holds the treasury.
        let last_actions = match opening {
            Some(opening) => opening_actions(prod.number(), opening)?,
            None => Vec::new(),
        };
        // From here the packages are read in the order they are in now.
        prepared.begin(&names, packages.iter().map(|package| package.name()));
        let (boot_transactions, groups) = create_boot_transactions_with(
            &initial_key,
            producer_account,
            prod,
            true,
            expiration,
            &mut packages[..],
            &essential,
            compression_level,
            last_actions,
        )
        .map_err(|e| e.to_string())?;

        if DEBUG_PRINT {
            let mut tx_sizes: Vec<String> = Vec::new();
            for (_, transactions, _) in &groups {
                for tx in transactions {
                    tx_sizes.push(format!("{:?} kb", psio::to_pssz(&tx).len() / 1024));
                }
            }
            println!("{:?}", tx_sizes);
        }

        prepared.end();
        let boot_transactions = psio::to_pssz(&boot_transactions);

        let mut labels = Vec::new();
        let mut transactions = Vec::new();
        let mut completed: u32 = 0;
        let mut idx: u32 = 0;
        for (label, group, carry) in groups {
            labels.push(label);
            if !carry {
                completed = idx;
            }
            for tx in group {
                transactions.push((Tx::from(psio::to_pssz(&tx)), completed, idx + 1));
                completed = idx;
            }
            idx += 1;
        }

        Ok((boot_transactions, transactions, labels))
    }
}

/// HOW FAR THE BUILDING OF A BOOT'S TRANSACTIONS IS, IN PACKAGES
/// (gofractally/psibase#2552: a page that showed nothing moving while this
/// ran).
///
/// The building is ONE call of the boot library
/// (`create_boot_transactions_with`), which returns when everything is
/// built and says nothing on the way. What can be seen of it from here is
/// what it READS: every package's archive is given to it behind a reader
/// of ours, and the library reads a package's files when it works on that
/// package (its services' code, the files it serves, its site: read,
/// compressed or cut into chunks, and packed, before the next is read).
///
/// THE LIBRARY GOES OVER THE PACKAGES SEVERAL TIMES, each time in their
/// order: the code of the services, then each package's installing (its
/// files), then the sites kept in Files. A read of a package that is
/// EARLIER in the order than the one read before it is therefore the start
/// of another round. `ROUNDS` is how many of them read anything (measured
/// once, on the 71 packages of this tree's ProdDefault: three; no other
/// set was measured). The count that is told is the packages gone over, in all
/// the rounds, divided by `ROUNDS`: the building's work in whole packages.
/// It is told only when it grows, never past `of - 1` before the building
/// has returned, and `of` when it has: a library that one day makes more
/// or fewer rounds makes the count wait at the end or jump there, not lie
/// about being done.
struct Prepared<F: Fn(u32, u32)> {
    state: std::rc::Rc<std::cell::RefCell<PreparedState<F>>>,
}

const ROUNDS: usize = 3;

struct PreparedState<F: Fn(u32, u32)> {
    tell: F,
    of: usize,
    /// The place in the order of each reader (by the number it was made
    /// with); empty until the order is known: nothing is counted before.
    place: Vec<usize>,
    /// How many readers were made.
    made: usize,
    round: usize,
    /// The place that was read last.
    at: usize,
    told: usize,
}

impl<F: Fn(u32, u32)> PreparedState<F> {
    fn read(&mut self, reader: usize) {
        let Some(&place) = self.place.get(reader) else {
            return;
        };
        if place < self.at {
            self.round += 1;
        }
        self.at = place;
        // (The packages before this one are gone over in this round.)
        let done = ((self.round * self.of + place) / ROUNDS).min(self.of.saturating_sub(1));
        self.say(done);
    }
    fn say(&mut self, done: usize) {
        if done > self.told {
            self.told = done;
            (self.tell)(done as u32, self.of as u32);
        }
    }
}

impl<F: Fn(u32, u32)> Prepared<F> {
    fn new(of: usize, tell: F) -> Self {
        Prepared {
            state: std::rc::Rc::new(std::cell::RefCell::new(PreparedState {
                tell,
                of,
                place: Vec::new(),
                made: 0,
                round: 0,
                at: 0,
                told: 0,
            })),
        }
    }
    /// The reader of the next package's archive.
    fn reader(&self, bytes: Vec<u8>) -> PreparedReader<F> {
        let number = {
            let mut state = self.state.borrow_mut();
            state.made += 1;
            state.made - 1
        };
        PreparedReader {
            inner: Cursor::new(bytes),
            number,
            state: self.state.clone(),
        }
    }
    /// The building starts. `made`: the name of each reader's package, in
    /// the order the readers were made; `order`: the packages' names in the
    /// order they are built in. Reads before this are not counted.
    fn begin<'a>(&self, made: &[String], order: impl Iterator<Item = &'a str>) {
        let order: Vec<&str> = order.collect();
        let mut state = self.state.borrow_mut();
        state.place = made
            .iter()
            .map(|name| order.iter().position(|n| n == name).unwrap_or(0))
            .collect();
        state.round = 0;
        state.at = 0;
    }
    /// Everything is built.
    fn end(&self) {
        let mut state = self.state.borrow_mut();
        let of = state.of;
        state.say(of);
    }
}

struct PreparedReader<F: Fn(u32, u32)> {
    inner: Cursor<Vec<u8>>,
    number: usize,
    state: std::rc::Rc<std::cell::RefCell<PreparedState<F>>>,
}

impl<F: Fn(u32, u32)> std::io::Read for PreparedReader<F> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.state.borrow_mut().read(self.number);
        self.inner.read(buf)
    }
}

impl<F: Fn(u32, u32)> std::io::Seek for PreparedReader<F> {
    fn seek(&mut self, pos: std::io::SeekFrom) -> std::io::Result<u64> {
        self.inner.seek(pos)
    }
}

/// THE OPENING'S ACTIONS, in their order (world.wit, `opening`). They are
/// one group of the boot, so one transaction (psibase boot).
///
/// THE SIGN-UP ACCOUNT IS APPROVED BY `accounts` ITSELF AND THEN MADE, as
/// the producers' authority makes any account: `accounts` sends
/// `preapproveAcc` for the name (a name is the accounts service's own to
/// give, whatever the rule for names anybody may take is or becomes:
/// eight characters today), and the producer's account then makes it on
/// the node's key with ITSELF AS ITS RECOVERY PARTNER, as "Open sign-up"
/// by hand does (`auth-sig::newAccount`). The approval lasts for the
/// transaction it is given in: the two are in one.
fn opening_actions(prod: AccountNumber, opening: Opening) -> Result<Vec<Action>, String> {
    let signup = account(&opening.signup_account)?;
    let key = public_key(opening.signup_key)?;
    let mut actions = vec![
        services::accounts::Wrapper::pack().preapproveAcc(signup),
        new_account_key_action(prod, signup, &key),
        payment(
            prod,
            services::virtual_server::fuel_address(signup, None),
            opening.token,
            opening.fuel,
            "fuel for the sign-up account",
        )?,
        services::tokens::Wrapper::pack_from(signup).accept(opening.token),
        services::tokens::Wrapper::pack_from(signup)
            .setState(opening.token, services::tokens::STATE_ACCEPT),
    ];
    if opening.balance > 0 {
        actions.push(payment(
            prod,
            services::tokens::Address::own(signup),
            opening.token,
            opening.balance,
            "for the sign-up account to give",
        )?);
    }
    if opening.pot > 0 {
        actions.push(payment(
            prod,
            services::tokens::Address::own(account("mining")?),
            opening.token,
            opening.pot,
            "for the miner's pot",
        )?);
    }
    Ok(actions)
}

fn account(name: &str) -> Result<AccountNumber, String> {
    AccountNumber::from_exact(name).map_err(|e| format!("{name}: {e}"))
}

fn public_key(pem: String) -> Result<AnyPublicKey, String> {
    parse_public_key_pem(Some(pem))?.ok_or_else(|| "no key".to_string())
}

/// What a builder says where the chain's limit does not cover the check of
/// one signature: nothing is built, and never a transaction with a claim
/// and the budget 0.
const LIMIT_TOO_SMALL: &str = "the chain's limit for proofs does not cover one signature";

/// THE ID A CLAIM FOR `key` NAMES, from the bytes the page hands a builder
/// (world.wit, `key-checker`): the id of the code that checks the key, as
/// the page read it from the node for this one signing
/// (doc/consensus/claims-build.md, 3.4). The chain counts a claim for a
/// key only where its 8 bytes are that id, so nothing else is taken in its
/// place and nothing is built from it: not bytes that are not 8, not 8
/// zero bytes (they name no code), and not the number of the key's checker
/// ACCOUNT, which is what a claim carried before and what the chain
/// refuses (gofractally/psibase#3412).
fn checker_of(given: &[u8], key: &AnyPublicKey) -> Result<CodeId, String> {
    const WHAT: &str = "the id of the code that checks the producer's key";
    let id: CodeId = given
        .try_into()
        .map_err(|_| format!("{WHAT} is {} bytes: an id is 8 bytes", given.len()))?;
    if id == [0; 8] {
        return Err(format!("{WHAT} is 8 zero bytes, which name no code"));
    }
    // (`key.key` is the claim `AnyPublicKey::from_spki` forms: it names the
    // default checker account of the key's type.)
    if id == key.key.service.value.to_le_bytes() {
        return Err(format!(
            "{WHAT} is the number of the account {}: a claim names the code, never the account",
            key.key.service
        ));
    }
    Ok(id)
}

/// A sequenced transaction of `sender` (the sender of its first action)
/// with one claim, the sender's key, in the form of
/// doc/consensus/claims.md (section 2): it names the block the head gives,
/// its sequence is the head's time in seconds, and its budget for proofs is
/// the smallest that covers one setup and the check of one signature under
/// the pair the head gives (never a pair of the page's own). The claim
/// names the code that checks the key by its id, `checker`
/// ([`checker_of`]; formed by the library's `key_claim`, as every signer's
/// is), and nothing of the id is kept: each building is given its own.
fn sequenced(
    sender: AccountNumber,
    key: &AnyPublicKey,
    checker: &[u8],
    actions: Vec<Action>,
    at: &Head,
) -> Result<Vec<u8>, String> {
    // (Before a sequence is taken: a transaction that is not built uses none.)
    let checker = checker_of(checker, key)?;
    let budget = claim_gas::budget(
        claim_gas::Pair {
            limit: at.claim_gas_limit,
            setup: at.claim_gas_setup,
        },
        &[claim_gas::SIGNATURE_CHECK],
    )
    .ok_or_else(|| LIMIT_TOO_SMALL.to_string())?;
    let transaction = Transaction {
        tapos: Tapos {
            claimBudget: budget,
            ..Tapos::sequenced(
                next_sequence(sender, TimePointSec::from_ticks(at.time_seconds as i64)),
                at.ref_block_index,
            )
        },
        actions,
        claims: vec![key_claim(checker, &key.key.rawData[..])],
    };
    Ok(psio::to_pssz(&transaction))
}

fn payment(
    from: AccountNumber,
    to: services::tokens::Address,
    token: u32,
    amount: u64,
    memo: &str,
) -> Result<Action, String> {
    Ok(services::tokens::Wrapper::pack_from(from).transfer(
        token,
        services::tokens::Address::own(from),
        to,
        services::token_types::Quantity::new(amount),
        Memo::new(memo.to_string()).map_err(|e| e.to_string())?,
        Vec::new(),
        services::tokens::TransferFlags::NONE,
        services::tokens::Terms::NONE,
    ))
}

impl Transactions for XAdminPlugin {
    fn make_signup_account(
        producer: String,
        producer_key: String,
        key_checker: Vec<u8>,
        new_account: String,
        account_key: String,
        token: u32,
        fuel: u64,
        at: Head,
    ) -> Result<Vec<u8>, String> {
        let producer = account(&producer)?;
        let new_account = AccountName::from_str(&new_account).map_err(|e| e.to_string())?;
        let actions = vec![
            new_account_key_action(producer, new_account, &public_key(account_key)?),
            payment(
                producer,
                services::virtual_server::fuel_address(new_account.number(), None),
                token,
                fuel,
                "fuel for the sign-up account",
            )?,
        ];
        sequenced(
            producer,
            &public_key(producer_key)?,
            &key_checker,
            actions,
            &at,
        )
    }

    fn pay(
        producer: String,
        producer_key: String,
        key_checker: Vec<u8>,
        to: String,
        token: u32,
        amount: u64,
        memo: String,
        at: Head,
    ) -> Result<Vec<u8>, String> {
        let producer = account(&producer)?;
        let to = account(&to)?;
        let actions = vec![payment(
            producer,
            services::tokens::Address::own(to),
            token,
            amount,
            &memo,
        )?];
        sequenced(
            producer,
            &public_key(producer_key)?,
            &key_checker,
            actions,
            &at,
        )
    }

    fn signed(transaction: Vec<u8>, proofs: Vec<Vec<u8>>) -> Result<Vec<u8>, String> {
        // (Read back first: bytes that are no transaction are not sent.)
        psio::from_pssz::<Transaction>(&transaction).map_err(|e| e.to_string())?;
        Ok(psio::to_pssz(&SignedTransaction {
            transaction: psio::pssz::Nested::unchecked(transaction),
            proofs,
            subjectiveData: None,
        }))
    }
}

impl Util for XAdminPlugin {
    fn deserialize_trace(buffer: Vec<u8>) -> Result<String, String> {
        let trace = psio::from_pssz::<TransactionTrace>(&buffer).map_err(|e| e.to_string())?;
        Ok(serde_json::to_string(&trace).map_err(|e| e.to_string())?)
    }
}

impl Packages for XAdminPlugin {
    /// `index_json_str`: entries of the node's package index (index.json),
    /// as the node serves them. What comes back is `{"Install": <entry>}`
    /// for each package to install, the entry as it was given.
    fn resolve_packages(index_json_str: String, packages: Vec<String>) -> Result<String, String> {
        let given: Vec<serde_json::Value> =
            serde_json::from_str(&index_json_str).map_err(|e| e.to_string())?;
        let entries: Vec<PackageIndexEntry> =
            serde_json::from_str(&index_json_str).map_err(|e| e.to_string())?;
        let (index, _) = read_package_index(entries).map_err(|e| e.to_string())?;
        let offered = index.clone();
        let pinned: Vec<(Meta, PackageDisposition)> = vec![];
        let refs = make_refs(&packages).map_err(|e| e.to_string())?;

        let solved = solve_dependencies(
            index,
            refs,
            pinned,
            false,
            PackagePreference::Latest,
            PackagePreference::Latest,
        )
        .map_err(|e| e.to_string())?;

        let mut result = Vec::new();
        for op in solved {
            let PackageOp::Install(info) = op else {
                return Err("only installs are expected of a new chain".to_string());
            };
            let at = offered
                .iter()
                .position(|o| o == &info)
                .ok_or_else(|| format!("{} is not in the index", info.name))?;
            result.push(serde_json::json!({ "Install": given[at] }));
        }
        Ok(serde_json::to_string(&result).map_err(|e| e.to_string())?)
    }
}

bindings::export!(XAdminPlugin with_types_in bindings);

#[cfg(test)]
mod tests {
    use super::*;

    /// THE SIGN-UP ACCOUNT IS MADE AS `accounts`, and before anything is
    /// sent as it or paid to it. (The faults: an account made as the
    /// producer's account, which the rule for the names anybody may take
    /// can refuse, leaving a chain that cannot be finished; an action as
    /// the account before it exists.)
    #[test]
    fn the_opening_approves_the_signup_account_as_accounts_then_makes_it_with_the_producer_as_partner(
    ) {
        let prod: AccountNumber = "prod".parse().unwrap();
        let pair = p256_pem();
        let actions = opening_actions(
            prod,
            Opening {
                signup_account: "signupsvc".into(),
                signup_key: pair,
                token: 1,
                fuel: 10,
                balance: 20,
                pot: 30,
            },
        )
        .unwrap();
        let signup: AccountNumber = "signupsvc".parse().unwrap();
        let said: Vec<(String, String, String)> = actions
            .iter()
            .map(|a| {
                (
                    a.sender.to_string(),
                    a.service.to_string(),
                    a.method.to_string(),
                )
            })
            .collect();
        let s = |a: &str, b: &str, c: &str| (a.to_string(), b.to_string(), c.to_string());
        assert_eq!(
            said,
            vec![
                s("accounts", "accounts", "preapproveacc"),
                s("prod", "auth-sig", "newaccount"),
                s("prod", "tokens", "transfer"),
                s("signupsvc", "tokens", "accept"),
                s("signupsvc", "tokens", "setstate"),
                s("prod", "tokens", "transfer"),
                s("prod", "tokens", "transfer"),
            ]
        );
        // THE RECOVERY PARTNER is the producer's account: the making is the
        // one the by-hand path sends, with the producer named as partner.
        let made = new_account_key_action(prod, signup, &public_key(p256_pem()).unwrap());
        assert_eq!(actions[1].rawData, made.rawData);
        let other = new_account_key_action(
            "someone-else".parse().unwrap(),
            signup,
            &public_key(p256_pem()).unwrap(),
        );
        assert_ne!(actions[1].rawData, other.rawData);
        // The approval is for that name, sent by the accounts service, and comes first.
        assert_eq!(
            actions[0].rawData,
            services::accounts::Wrapper::pack()
                .preapproveAcc(signup)
                .rawData
        );
        assert!(actions.iter().position(|a| a.sender == signup).unwrap() > 0);
        // (No balance and no pot: neither payment.)
        let bare = opening_actions(
            prod,
            Opening {
                signup_account: "signupsvc".into(),
                signup_key: p256_pem(),
                token: 1,
                fuel: 10,
                balance: 0,
                pot: 0,
            },
        )
        .unwrap();
        assert_eq!(bare.len(), 5);
    }

    /// THE COUNT OF WHAT IS PREPARED (the faults: a count that goes back, or
    /// says everything is done while the building still runs, or is told
    /// again and again without having grown; a round that is not seen).
    #[test]
    fn the_prepared_count_grows_with_the_rounds_and_ends_only_at_the_end() {
        use std::io::Read;
        let told = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let sink = told.clone();
        let prepared = Prepared::new(6, move |done, of| sink.borrow_mut().push((done, of)));
        let mut readers: Vec<_> = (0..6).map(|_| prepared.reader(vec![0u8; 64])).collect();
        let mut buf = [0u8; 8];
        // (Read while the packages are opened and ordered: not the building.)
        readers[3].read(&mut buf).unwrap();
        assert!(told.borrow().is_empty());
        // The readers were made for f, e, d, c, b, a; the building's order is a..f.
        let made: Vec<String> = ["f", "e", "d", "c", "b", "a"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        prepared.begin(&made, ["a", "b", "c", "d", "e", "f"].into_iter());
        let reader_of = |place: usize| 5 - place;
        // Three rounds over the six, each read twice; then one more round than is known of.
        for _round in 0..4 {
            for place in 0..6 {
                for _ in 0..2 {
                    readers[reader_of(place)].read(&mut buf).unwrap();
                }
            }
        }
        let seen = told.borrow().clone();
        assert_eq!(seen, vec![(1, 6), (2, 6), (3, 6), (4, 6), (5, 6)]);
        // Only the end says all of them.
        prepared.end();
        assert_eq!(told.borrow().last(), Some(&(6, 6)));
        assert_eq!(told.borrow().len(), 6);
    }

    /// THE FAULT THIS HOLDS OFF: Create cannot say which packages a new
    /// chain needs, because the index the node serves is not read (it
    /// states each file's IPFS handle as `ipfs` and its SHA-256 as
    /// `sha256`); or what it answers is not the index's own entries, which
    /// the page reads the files by.
    #[test]
    fn the_packages_of_a_new_chain_are_resolved_from_the_nodes_index_and_given_back_as_its_entries()
    {
        let entry = |name: &str, depends: &[&str], ipfs: &str| {
            serde_json::json!({
                "name": name, "version": "1.0.0", "scope": "network", "description": "",
                "depends": depends.iter().map(|d| serde_json::json!({"name": d, "version": "^1.0.0"})).collect::<Vec<_>>(),
                "accounts": [], "services": [], "exports": [],
                "file": format!("{name}.psi"),
                "sha256": "00".repeat(32),
                "ipfs": ipfs,
            })
        };
        // (Content ids of packages/user/Ipfs/vectors: a raw leaf and a node.)
        let a = "bafkreia7yxjfhl547jit4v4dozbgovkttat55e7lxe4ujjuwnxqa3kumfm";
        let b = "bafybeicazqphgjf4g4qf4skxzdrp4q4ggibd5eun436hnrf7iftnvy4pde";
        let index = serde_json::json!([
            entry("A", &[], a),
            entry("B", &["A"], b),
            entry("C", &[], a)
        ]);
        let said =
            XAdminPlugin::resolve_packages(index.to_string(), vec!["B".to_string()]).unwrap();
        let said: serde_json::Value = serde_json::from_str(&said).unwrap();
        let mut installs: Vec<&serde_json::Value> = said
            .as_array()
            .unwrap()
            .iter()
            .map(|op| &op["Install"])
            .collect();
        installs.sort_by_key(|e| e["name"].as_str().unwrap().to_string());
        assert_eq!(installs, vec![&index[0], &index[1]]);

        // An index that states something else than a content id is refused.
        let bad = serde_json::json!([entry("A", &[], &"00".repeat(32))]);
        let refused =
            XAdminPlugin::resolve_packages(bad.to_string(), vec!["A".to_string()]).unwrap_err();
        assert!(refused.contains("not a content id"), "{refused}");
    }

    // A TRANSACTION AS THE PRODUCER'S ACCOUNT, in the form of
    // doc/consensus/claims.md (sections 2 and 6): the four tests below
    // build a payment for a head and read its header back. Each sends as an
    // account of its own, since the sequence of one account goes up with
    // every transaction built for it.

    /// The head of a chain at 2027-01-15T08:00:00Z that names its block at
    /// index 3, under the pair (`limit`, the setup a chain boots with).
    fn head_under(limit: u64) -> Head {
        Head {
            ref_block_index: 3,
            time_seconds: 1_800_000_000,
            claim_gas_limit: limit,
            claim_gas_setup: claim_gas::DEFAULT_SETUP,
        }
    }

    /// The header of a payment of `producer` built for `at`.
    fn header_of_payment(producer: &str, at: Head) -> Tapos {
        let packed = XAdminPlugin::pay(
            producer.into(),
            p256_pem(),
            AN_ID.to_vec(),
            "payee".into(),
            1,
            5,
            "a payment".into(),
            at,
        )
        .unwrap();
        psio::from_pssz::<Transaction>(&packed).unwrap().tapos
    }

    /// (The faults: a block other than the head's named; not sequenced.)
    #[test]
    fn a_payment_is_sequenced_and_names_the_block_the_head_gives() {
        let tapos = header_of_payment("payer-block", head_under(claim_gas::DEFAULT_LIMIT));
        assert_eq!(
            (tapos.flags, tapos.refBlockIndex),
            (Tapos::SEQUENCED_FLAG, 3)
        );
    }

    /// (The fault: a sequence counted from anything but the head's time.)
    #[test]
    fn a_payments_sequence_is_the_heads_time_in_seconds() {
        let tapos = header_of_payment("payer-time", head_under(claim_gas::DEFAULT_LIMIT));
        assert_eq!(tapos.expiration.ticks(), 1_800_000_000);
    }

    /// (The faults: no budget stated, as before the header had one; a
    /// budget counted in a pair that is not the head's.)
    #[test]
    fn a_payments_budget_covers_one_setup_and_one_signature_check_under_the_heads_pair() {
        for (producer, limit) in [
            ("payer-covers-a", claim_gas::DEFAULT_LIMIT),
            ("payer-covers-b", 2 * claim_gas::DEFAULT_LIMIT),
        ] {
            let tapos = header_of_payment(producer, head_under(limit));
            let pair = claim_gas::Pair {
                limit,
                setup: claim_gas::DEFAULT_SETUP,
            };
            assert_eq!(
                claim_gas::settle(pair, tapos.claimBudget, &[claim_gas::SIGNATURE_CHECK]).err(),
                None,
                "limit {limit}"
            );
        }
    }

    /// (The fault: more stated than is needed, which the sender is billed.)
    #[test]
    fn a_payments_budget_is_the_smallest_that_covers_it() {
        for (producer, limit) in [
            ("payer-least-a", claim_gas::DEFAULT_LIMIT),
            ("payer-least-b", 2 * claim_gas::DEFAULT_LIMIT),
        ] {
            let tapos = header_of_payment(producer, head_under(limit));
            let pair = claim_gas::Pair {
                limit,
                setup: claim_gas::DEFAULT_SETUP,
            };
            assert_eq!(
                claim_gas::settle(
                    pair,
                    tapos.claimBudget.saturating_sub(1),
                    &[claim_gas::SIGNATURE_CHECK]
                ),
                Err(claim_gas::Refusal::RunOver),
                "limit {limit}"
            );
        }
    }

    /// (The fault: a transaction with a claim built with the budget 0, or
    /// with the whole limit, where the limit does not cover one signature.)
    #[test]
    fn where_the_chains_limit_does_not_cover_one_signature_nothing_is_built() {
        let refused = XAdminPlugin::pay(
            "payer-limit".into(),
            p256_pem(),
            AN_ID.to_vec(),
            "payee".into(),
            1,
            5,
            "a payment".into(),
            head_under(claim_gas::SIGNATURE_CHECK),
        );
        assert_eq!(
            refused,
            Err("the chain's limit for proofs does not cover one signature".to_string())
        );
    }

    // THE CLAIM NAMES THE CHECKER'S CODE, NEVER ITS ACCOUNT
    // (gofractally/psibase#3412; doc/consensus/claims-build.md, 3.4). The
    // chain counts a claim for a key only where its 8 bytes are the id of
    // the code that checks the key. The page reads that id from the node
    // for each signing and hands it to the builder; the builder puts it
    // into the claim and takes nothing else in its place. Both builders
    // that send as the producer's account are held to it: the payment
    // ("Pay the miner's pot") and the making of the sign-up account ("Open
    // sign-up" pressed by hand).

    /// Two ids of code as a node lists them: any 8 bytes that are not all zero.
    const AN_ID: CodeId = [0xc7, 0x15, 0x9e, 0x02, 0x4b, 0xd3, 0x60, 0xa8];
    const ANOTHER_ID: CodeId = [0x01, 0, 0, 0, 0, 0, 0, 0x80];

    /// What a builder is given beside the producer and the id: the rest is the same every time.
    type Builder = fn(&str, Vec<u8>) -> Result<Vec<u8>, String>;

    /// The two builders of a transaction as the producer's account, by the names world.wit gives them.
    fn builders() -> [(&'static str, Builder); 2] {
        fn payment(producer: &str, checker: Vec<u8>) -> Result<Vec<u8>, String> {
            XAdminPlugin::pay(
                producer.into(),
                p256_pem(),
                checker,
                "payee".into(),
                1,
                5,
                "a payment".into(),
                head_under(claim_gas::DEFAULT_LIMIT),
            )
        }
        fn signup(producer: &str, checker: Vec<u8>) -> Result<Vec<u8>, String> {
            XAdminPlugin::make_signup_account(
                producer.into(),
                p256_pem(),
                checker,
                "signupsvc".into(),
                p256_pem(),
                1,
                5,
                head_under(claim_gas::DEFAULT_LIMIT),
            )
        }
        [("pay", payment), ("make-signup-account", signup)]
    }

    /// The producer's key of these tests: the DER bytes of its SubjectPublicKeyInfo.
    fn producer_spki() -> Vec<u8> {
        public_key(p256_pem()).unwrap().key.rawData.to_vec()
    }

    /// (The fault: the claim named the ACCOUNT of the key's checker, as
    /// `AnyPublicKey::from_spki` forms it, whatever the chain's checker
    /// was. The chain counted it for no key and refused every transaction
    /// of the page as the producer's account: "Authorization for prod ->
    /// tokens::transfer failed". A second fault this holds off: an id kept
    /// from an earlier building.)
    #[test]
    fn a_transaction_as_the_producer_claims_its_key_by_the_id_of_the_checkers_code_it_is_given() {
        let key = producer_spki();
        let checker_account = verifier_for(&key).unwrap();
        for (name, build) in builders() {
            for (producer, id) in [("claims-one", AN_ID), ("claims-two", ANOTHER_ID)] {
                let packed = build(producer, id.to_vec()).unwrap();
                let claims = psio::from_pssz::<Transaction>(&packed).unwrap().claims;
                assert_eq!(claims.len(), 1, "{name}");
                assert_eq!(
                    (claimed_code_id(&claims[0]), &claims[0].rawData[..]),
                    (id, &key[..]),
                    "{name}"
                );
                assert_ne!(claims[0].service, checker_account, "{name}");
            }
        }
    }

    /// (The faults: a claim of 8 zero bytes, which names no code; bytes cut
    /// or padded to 8; the number of the checker's account handed in where
    /// the id belongs, which builds the claim the chain refuses.)
    #[test]
    fn what_is_no_id_of_code_builds_nothing() {
        let account_number = verifier_for(&producer_spki())
            .unwrap()
            .value
            .to_le_bytes()
            .to_vec();
        for (name, build) in builders() {
            for (given, why) in [
                (
                    Vec::new(),
                    "the id of the code that checks the producer's key is 0 bytes: an id is 8 bytes",
                ),
                (
                    AN_ID[..7].to_vec(),
                    "the id of the code that checks the producer's key is 7 bytes: an id is 8 bytes",
                ),
                (
                    [&AN_ID[..], &[0x01]].concat(),
                    "the id of the code that checks the producer's key is 9 bytes: an id is 8 bytes",
                ),
                (
                    vec![0; 8],
                    "the id of the code that checks the producer's key is 8 zero bytes, which name no code",
                ),
                (
                    account_number.clone(),
                    "the id of the code that checks the producer's key is the number of the account verify-r1: a claim names the code, never the account",
                ),
            ] {
                assert_eq!(build("claims-none", given), Err(why.to_string()), "{name}");
            }
        }
    }

    /// A P-256 public key, PEM (a fixed one: the generator point).
    fn p256_pem() -> String {
        "-----BEGIN PUBLIC KEY-----\nMFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEaxfR8uEsQkf4vOblY6RA8ncDfYEt\n6zOg9KE5RdiYwpZP40Li/hp/m47n60p8D54WK84zV2sxXs7LtkBoN79R9Q==\n-----END PUBLIC KEY-----\n".to_string()
    }
}
