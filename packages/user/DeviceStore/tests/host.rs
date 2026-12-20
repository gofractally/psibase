//! The store with a played host: a small plugin that keeps rows, the
//! device's tables, and a vault. No node, no broker, no browser.
//!
//! THE PLAYED VAULT seals for an account, an app's name for the data and a
//! key generation (a changed key, another vault: the generation moves and
//! nothing sealed before opens). THE PLAYED BROKER refuses a sealing or an
//! opening that serves another app's request, as the real one does, with a
//! failure of kind `host`.
//!
//! Two accounts are used throughout: one with a readable name and one
//! whose name is hashed (the text of its number).

use device_store::rows::{self, Sealed};
use device_store::secret::{self, DeviceStoreSecret, Opened};
use device_store::Secret;
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::store::Store;
use psibase_client_plugin::{failure, kind, Error, Incoming, LocalFuture, Result, Row};
use std::cell::RefCell;
use std::collections::BTreeMap;

// ------------------------------------------------------------ the plugin

device_store::sealed_table!(Thing, Other);

const APP: &str = "keeper";
const VIEW: &str = "keeper/view";
const NAME: &str = "keeper.store";
const CHAIN: &str = "0707070707070707070707070707070707070707070707070707070707070707";

/// A readable name and a hashed one (the text of an account's number).
const READABLE: &str = "tkaghnhqw";
const HASHED: &str = "#lahl5g6q6hxia";

thread_local! {
    /// What the plugin holds of its store while it runs.
    static HELD: RefCell<Option<Secret>> = const { RefCell::new(None) };
    /// How often the plugin's `wipe` was run.
    static WIPED: RefCell<usize> = const { RefCell::new(0) };
}

async fn wipe() -> Result<()> {
    WIPED.with(|w| *w.borrow_mut() += 1);
    rows::wipe::<Thing>().await?;
    rows::wipe::<Other>().await
}

async fn opened() -> Result<Opened> {
    let opened = secret::open(NAME, wipe).await?;
    HELD.with(|h| *h.borrow_mut() = Some(opened.secret.clone()));
    Ok(opened)
}

/// The store: as held, or opened now.
async fn store() -> Result<Secret> {
    if let Some(secret) = HELD.with(|h| h.borrow().clone()) {
        return Ok(secret);
    }
    Ok(opened().await?.secret)
}

fn plugin(incoming: Incoming) -> LocalFuture<Result<Vec<u8>>> {
    Box::pin(async move {
        let body = &incoming.body;
        let two = || psio::from_pssz::<(Vec<u8>, Vec<u8>)>(body).map_err(Error::from);
        let one = || psio::from_pssz::<(Vec<u8>,)>(body).map_err(Error::from);
        match incoming.method.as_str() {
            "login" => Ok(Vec::new()),
            // Whether the secret is a new one, and the secret (a test compares two).
            "open" => {
                let opened = opened().await?;
                Ok(psio::to_pssz(&(opened.new, opened.secret.bytes().to_vec())))
            }
            "put" => {
                let (own, plain) = two()?;
                rows::put::<Thing>(&store().await?, &own, &plain).await?;
                Ok(Vec::new())
            }
            "put_other" => {
                let (own, plain) = two()?;
                rows::put::<Other>(&store().await?, &own, &plain).await?;
                Ok(Vec::new())
            }
            "get" => Ok(psio::to_pssz(
                &rows::get::<Thing>(&store().await?, &one()?.0).await?,
            )),
            "get_other" => Ok(psio::to_pssz(
                &rows::get::<Other>(&store().await?, &one()?.0).await?,
            )),
            "erase" => {
                rows::erase::<Thing>(&store().await?, &one()?.0).await?;
                Ok(Vec::new())
            }
            "scan" => {
                let mut all = rows::scan::<Thing>(&store().await?).await?;
                all.sort();
                Ok(psio::to_pssz(&all))
            }
            other => Err(Error::new(format!("no such method: {other}"))),
        }
    })
}

// ------------------------------------------------------------- the world

#[derive(Default)]
struct World {
    /// Each account's tables of this app on the device.
    devices: BTreeMap<String, Store>,
    /// Each account's key generation in the vault.
    generation: BTreeMap<String, u8>,
    locked: bool,
    /// What the vault was asked, in order: "seal <user>", "open <user>".
    vault: Vec<String>,
    /// What the played broker refused before any vault: "refused <method>".
    refused: Vec<String>,
    /// Asks of this host method are not answered until `release`.
    hold: Option<&'static str>,
    kept: Vec<Envelope>,
    next: u64,
    /// Who sent each request made of the plugin.
    senders: BTreeMap<u64, String>,
    replies: BTreeMap<u64, std::result::Result<Vec<u8>, String>>,
}

/// What the played vault makes of `data` for an account, a name and a generation.
fn vault_seal(user: &str, name: &str, generation: u8, data: &[u8]) -> Vec<u8> {
    let mut sealed = format!("{user}\n{name}\n{generation}\n").into_bytes();
    sealed.extend(data.iter().map(|byte| byte ^ 0x5a));
    sealed
}

fn vault_open(user: &str, name: &str, generation: u8, sealed: &[u8]) -> Option<Vec<u8>> {
    let head = format!("{user}\n{name}\n{generation}\n").into_bytes();
    sealed
        .strip_prefix(&head[..])
        .map(|rest| rest.iter().map(|byte| byte ^ 0x5a).collect())
}

impl World {
    /// A module as new, signed in as `user`: it holds nothing.
    fn fresh(&mut self, user: &str) {
        broker::reset();
        HELD.with(|h| *h.borrow_mut() = None);
        WIPED.with(|w| *w.borrow_mut() = 0);
        broker::login(plugin, user, APP, CHAIN);
        self.pump(user);
    }

    fn pump(&mut self, user: &str) {
        loop {
            let sent = broker::sent();
            if sent.is_empty() {
                return;
            }
            for envelope in sent {
                self.handle(user, envelope);
            }
        }
    }

    fn handle(&mut self, user: &str, envelope: Envelope) {
        if let Some(request) = envelope.in_reply_to {
            let answer = if envelope.method == OK {
                Ok(envelope.body)
            } else {
                Err(psio::from_pssz::<String>(&envelope.body).unwrap())
            };
            self.replies.insert(request, answer);
            return;
        }
        assert_eq!(envelope.to, HOST, "the plugin asked {}", envelope.to);
        if self.hold == Some(envelope.method.as_str()) {
            self.kept.push(envelope);
            return;
        }
        let id = envelope.request;
        let fail = |why: String| broker::reply(plugin, id, ERROR, psio::to_pssz(&why));
        let generation = *self.generation.entry(user.to_string()).or_default();
        let body = match envelope.method.as_str() {
            "table_get" => {
                let a: args::table_get = psio::from_pssz(&envelope.body).unwrap();
                psio::to_pssz(&self.device(user).get(&a.table, &a.key))
            }
            "table_range" => {
                let a: args::table_range = psio::from_pssz(&envelope.body).unwrap();
                psio::to_pssz(&self.device(user).range(&a.table, &a.page).unwrap())
            }
            "table_apply" => {
                let a: args::table_apply = psio::from_pssz(&envelope.body).unwrap();
                psio::to_pssz(&self.device(user).apply(&a.writes))
            }
            method @ ("app_seal" | "app_open") => {
                // The broker's rule: only for the app's own view, or a task of the plugin's own.
                let asker = envelope
                    .on_behalf_of
                    .and_then(|request| self.senders.get(&request).cloned());
                if asker.is_some_and(|from| from != VIEW) {
                    self.refused.push(format!("refused {method}"));
                    return fail(failure(
                        kind::HOST,
                        "an app's data is sealed and opened only for its own views",
                    ));
                }
                if self.locked {
                    return fail(failure(kind::VAULT_LOCKED, "the vault is locked"));
                }
                if method == "app_seal" {
                    let a: args::app_seal = psio::from_pssz(&envelope.body).unwrap();
                    self.vault.push(format!("seal {user}"));
                    psio::to_pssz(&vault_seal(user, &a.name, generation, &a.data))
                } else {
                    let a: args::app_open = psio::from_pssz(&envelope.body).unwrap();
                    self.vault.push(format!("open {user}"));
                    match vault_open(user, &a.name, generation, &a.sealed) {
                        Some(data) => psio::to_pssz(&data),
                        None => {
                            return fail(failure(
                                kind::HOST,
                                "it was not sealed for this app, this account and this name",
                            ))
                        }
                    }
                }
            }
            // (The runtime's own word that tables were written: nobody waits for an answer.)
            "card_changed" => return,
            other => panic!("the plugin asked the host for {other}"),
        };
        broker::reply(plugin, id, OK, body);
    }

    fn device(&mut self, user: &str) -> &mut Store {
        self.devices.entry(user.to_string()).or_default()
    }

    /// A request of the plugin from `from`, not waited for. Its number.
    fn start(&mut self, user: &str, from: &str, method: &str, body: Vec<u8>) -> u64 {
        self.next += 1;
        let request = 1000 + self.next;
        self.senders.insert(request, from.to_string());
        rt::deliver(
            Envelope {
                instance: rt::instance(),
                request,
                from: from.to_string(),
                origin: Some(psibase_client_plugin::envelope::app_of(from).to_string()),
                method: method.to_string(),
                body,
                ..Envelope::default()
            },
            plugin,
        );
        self.pump(user);
        request
    }

    fn answer(&mut self, request: u64) -> Option<std::result::Result<Vec<u8>, String>> {
        self.replies.remove(&request)
    }

    /// The same, answered.
    fn ask(
        &mut self,
        user: &str,
        from: &str,
        method: &str,
        body: Vec<u8>,
    ) -> std::result::Result<Vec<u8>, String> {
        let request = self.start(user, from, method, body);
        self.answer(request)
            .unwrap_or_else(|| panic!("no answer to {method}"))
    }

    fn release(&mut self, user: &str) {
        self.hold = None;
        for envelope in std::mem::take(&mut self.kept) {
            self.handle(user, envelope);
        }
        self.pump(user);
    }

    // ---- the plugin's methods, from its own view ----

    fn open(&mut self, user: &str) -> std::result::Result<(bool, Vec<u8>), String> {
        self.ask(user, VIEW, "open", Vec::new())
            .map(|bytes| psio::from_pssz(&bytes).unwrap())
    }
    fn put(&mut self, user: &str, own: &[u8], plain: &[u8]) {
        self.ask(
            user,
            VIEW,
            "put",
            psio::to_pssz(&(own.to_vec(), plain.to_vec())),
        )
        .unwrap();
    }
    fn get(&mut self, user: &str, own: &[u8]) -> std::result::Result<Option<Vec<u8>>, String> {
        self.ask(user, VIEW, "get", psio::to_pssz(&(own.to_vec(),)))
            .map(|bytes| psio::from_pssz(&bytes).unwrap())
    }
    fn scan(&mut self, user: &str) -> Vec<Vec<u8>> {
        psio::from_pssz(&self.ask(user, VIEW, "scan", Vec::new()).unwrap()).unwrap()
    }

    /// How many rows the device holds of a table.
    fn rows(&self, user: &str, table: &str) -> usize {
        self.devices.get(user).map_or(0, |store| store.len(table))
    }
    fn seals(&self) -> usize {
        self.vault
            .iter()
            .filter(|line| line.starts_with("seal"))
            .count()
    }
    fn opens(&self) -> usize {
        self.vault
            .iter()
            .filter(|line| line.starts_with("open"))
            .count()
    }
}

fn world(user: &str) -> World {
    let mut world = World::default();
    world.fresh(user);
    world
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

// -------------------------------------------------------------- the tests

/// A first use seals one new secret; a later start opens it with ONE
/// vault opening and no sealing, and reads what was kept. More uses in one
/// run ask the vault nothing.
#[test]
fn one_vault_opening_a_start_and_what_was_kept_is_read() {
    for user in [READABLE, HASHED] {
        let mut world = world(user);
        world.put(user, b"a", b"first");
        world.put(user, b"b", b"second");
        assert_eq!(world.vault, [format!("seal {user}")], "a first use");
        assert_eq!(
            world.get(user, b"a").unwrap().as_deref(),
            Some(&b"first"[..])
        );
        assert_eq!(world.vault.len(), 1, "more uses ask the vault nothing");

        world.fresh(user);
        assert_eq!(
            world.get(user, b"a").unwrap().as_deref(),
            Some(&b"first"[..])
        );
        assert_eq!(
            world.get(user, b"b").unwrap().as_deref(),
            Some(&b"second"[..])
        );
        assert_eq!(world.get(user, b"c").unwrap(), None);
        assert_eq!(
            world.vault,
            [format!("seal {user}"), format!("open {user}")],
            "a later start"
        );
        assert_eq!(world.scan(user), [b"first".to_vec(), b"second".to_vec()]);
    }
}

/// `new` is said of a secret made now and not of one that was kept, and
/// the tables are emptied only for a new one.
#[test]
fn a_kept_secret_is_the_same_secret_and_is_not_called_new() {
    let user = HASHED;
    let mut world = world(user);
    let (new, first) = world.open(user).unwrap();
    assert!(new);
    assert_eq!(first.len(), 32);
    assert_eq!(WIPED.with(|w| *w.borrow()), 1);
    world.fresh(user);
    let (new, again) = world.open(user).unwrap();
    assert!(!new);
    assert_eq!(again, first);
    assert_eq!(
        WIPED.with(|w| *w.borrow()),
        0,
        "a kept store is not emptied"
    );
}

/// Whoever has the disk reads no key of a row's own and nothing a row
/// holds: keys of 16 bytes, and values that are not the plain bytes. The
/// sealed secret is the vault's bytes, not the secret.
#[test]
fn the_device_holds_neither_a_rows_own_key_nor_what_it_holds() {
    let user = READABLE;
    let own = b"from account 7234 letter 5";
    let plain = b"the letter's text, which nobody else reads";
    let mut world = world(user);
    let (_, secret) = world.open(user).unwrap();
    world.put(user, own, plain);
    let table = &world.devices[user].tables[Thing::NAME];
    assert_eq!(table.len(), 1);
    for (key, row) in table {
        let kept: Thing = psio::from_pssz(row).unwrap();
        let (under, value) = kept.parts();
        assert_eq!(under.len(), 16);
        assert_eq!(value.len(), 12 + plain.len() + 16);
        for bytes in [&key[..], &row[..]] {
            assert!(!contains(bytes, own), "the row's own key is on the device");
            assert!(
                !contains(bytes, &plain[..8]),
                "what the row holds is on the device"
            );
        }
    }
    let sealed = &world.devices[user].tables[DeviceStoreSecret::NAME];
    assert_eq!(sealed.len(), 1);
    for row in sealed.values() {
        assert!(
            !contains(row, &secret),
            "the secret itself is on the device"
        );
    }
}

/// Two writes of the same row do not seal alike (a fresh nonce each).
#[test]
fn the_same_row_written_twice_is_not_sealed_alike() {
    let user = READABLE;
    let mut world = world(user);
    world.put(user, b"a", b"the same");
    let first = world.devices[user].tables[Thing::NAME].clone();
    world.put(user, b"a", b"the same");
    let second = world.devices[user].tables[Thing::NAME].clone();
    assert_eq!(first.len(), 1);
    assert_eq!(
        first.keys().collect::<Vec<_>>(),
        second.keys().collect::<Vec<_>>()
    );
    assert_ne!(first, second);
}

/// A row is its table's: the same key of its own in another table is
/// another row.
#[test]
fn a_row_is_found_in_its_own_table_only() {
    let user = HASHED;
    let mut world = world(user);
    world.put(user, b"a", b"a thing");
    let other = world
        .ask(user, VIEW, "get_other", psio::to_pssz(&(b"a".to_vec(),)))
        .unwrap();
    assert_eq!(psio::from_pssz::<Option<Vec<u8>>>(&other).unwrap(), None);
    assert_eq!(world.rows(user, Thing::NAME), 1);
    assert_eq!(world.rows(user, Other::NAME), 0);
}

#[test]
fn an_erased_row_is_gone() {
    let user = READABLE;
    let mut world = world(user);
    world.put(user, b"a", b"one");
    world.put(user, b"b", b"two");
    world
        .ask(user, VIEW, "erase", psio::to_pssz(&(b"a".to_vec(),)))
        .unwrap();
    assert_eq!(world.get(user, b"a").unwrap(), None);
    assert_eq!(world.get(user, b"b").unwrap().as_deref(), Some(&b"two"[..]));
    assert_eq!(world.rows(user, Thing::NAME), 1);
}

/// A row changed on the device is a failure, not an absence (an absence
/// would have the app read and write it again as if nothing was wrong).
#[test]
fn a_row_changed_on_the_device_fails_and_is_not_taken_for_absent() {
    let user = READABLE;
    let mut world = world(user);
    world.put(user, b"a", b"one");
    let table = world.device(user).tables.get_mut(Thing::NAME).unwrap();
    let row = table.values_mut().next().unwrap();
    let last = row.len() - 1;
    row[last] ^= 1;
    let got = world.get(user, b"a");
    assert_eq!(
        got,
        Err("the store on this device: a row of Thing does not open".to_string())
    );
}

/// THE SECRET NO LONGER OPENS (the account's key changed, another vault):
/// the store starts over. Every row of every table is gone, a new secret
/// is sealed, and the store works again.
#[test]
fn a_secret_that_no_longer_opens_starts_the_store_over() {
    for user in [READABLE, HASHED] {
        let mut world = world(user);
        let (_, first) = world.open(user).unwrap();
        world.put(user, b"a", b"kept under the first secret");
        world
            .ask(
                user,
                VIEW,
                "put_other",
                psio::to_pssz(&(b"x".to_vec(), b"also".to_vec())),
            )
            .unwrap();
        assert_eq!(
            (world.rows(user, Thing::NAME), world.rows(user, Other::NAME)),
            (1, 1)
        );

        *world.generation.get_mut(user).unwrap() += 1;
        world.fresh(user);
        let (new, second) = world.open(user).unwrap();
        assert!(new, "the secret is a new one");
        assert_ne!(second, first);
        assert_eq!(
            (world.rows(user, Thing::NAME), world.rows(user, Other::NAME)),
            (0, 0),
            "the rows sealed under the lost secret are erased"
        );
        assert_eq!(world.get(user, b"a").unwrap(), None);
        world.put(user, b"a", b"again");
        // And the new one is what the next start opens.
        world.fresh(user);
        assert_eq!(world.open(user).unwrap(), (false, second));
        assert_eq!(
            world.get(user, b"a").unwrap().as_deref(),
            Some(&b"again"[..])
        );
    }
}

/// A LOCKED VAULT IS NOT A LOST SECRET: the failure is handed on, no row
/// is erased, no new secret is made, and with the vault open again
/// everything is there.
#[test]
fn a_locked_vault_fails_and_erases_nothing() {
    let user = HASHED;
    let mut world = world(user);
    let (_, first) = world.open(user).unwrap();
    world.put(user, b"a", b"kept");
    let sealed = world.devices[user].tables[DeviceStoreSecret::NAME].clone();

    world.fresh(user);
    world.locked = true;
    assert_eq!(
        world.get(user, b"a"),
        Err(failure(kind::VAULT_LOCKED, "the vault is locked"))
    );
    assert_eq!(world.rows(user, Thing::NAME), 1, "nothing is erased");
    assert_eq!(world.devices[user].tables[DeviceStoreSecret::NAME], sealed);
    assert_eq!(WIPED.with(|w| *w.borrow()), 0);

    world.locked = false;
    assert_eq!(world.open(user).unwrap(), (false, first));
    assert_eq!(
        world.get(user, b"a").unwrap().as_deref(),
        Some(&b"kept"[..])
    );
}

/// ANOTHER APP'S PLUGIN ASKS, and the store is not open: the host would
/// refuse the opening with the same kind of failure a lost secret has. The
/// store must not be started over for it: nothing is asked of the host,
/// nothing is erased, and the answer says why.
#[test]
fn another_apps_request_does_not_open_the_store_and_erases_nothing() {
    let user = READABLE;
    let mut world = world(user);
    world.put(user, b"a", b"kept");
    world.fresh(user);
    world.vault.clear();

    let got = world.ask(user, "home", "get", psio::to_pssz(&(b"a".to_vec(),)));
    assert_eq!(
        got,
        Err(
            "the store on this device is opened only for the app's own page: open the app once"
                .to_string()
        )
    );
    assert_eq!(world.vault, [] as [String; 0], "the vault is not asked");
    assert_eq!(
        world.refused,
        [] as [String; 0],
        "the host is not asked what it refuses"
    );
    assert_eq!(world.rows(user, Thing::NAME), 1, "nothing is erased");
    assert_eq!(WIPED.with(|w| *w.borrow()), 0);
}

/// ANOTHER APP'S PLUGIN ASKS, and the app's own view opened the store
/// before: it is answered from the open store, with no vault opening.
#[test]
fn another_apps_request_is_answered_from_a_store_that_is_open() {
    let user = HASHED;
    let mut world = world(user);
    world.put(user, b"a", b"kept");
    world.fresh(user);
    // The app's own view (the badge on the dock's channel is asked as that) opens it.
    assert_eq!(
        world.get(user, b"a").unwrap().as_deref(),
        Some(&b"kept"[..])
    );
    world.vault.clear();
    let got = world
        .ask(user, "home", "get", psio::to_pssz(&(b"a".to_vec(),)))
        .unwrap();
    assert_eq!(
        psio::from_pssz::<Option<Vec<u8>>>(&got).unwrap().as_deref(),
        Some(&b"kept"[..])
    );
    assert_eq!(world.vault, [] as [String; 0]);
}

/// TWO OPENINGS AT ONCE on a device that has no store (two queries opened
/// together at a first use) end with ONE secret: the one whose row was
/// written first. What the second made is thrown away, not written over
/// the first.
#[test]
fn two_first_openings_at_once_end_with_one_secret() {
    let user = READABLE;
    let mut world = world(user);
    world.hold = Some("app_seal");
    let first = world.start(user, VIEW, "open", Vec::new());
    let second = world.start(user, VIEW, "open", Vec::new());
    assert_eq!(world.kept.len(), 2, "both found no store and made a secret");
    world.release(user);
    let (first_new, first_secret): (bool, Vec<u8>) =
        psio::from_pssz(&world.answer(first).unwrap().unwrap()).unwrap();
    let (second_new, second_secret): (bool, Vec<u8>) =
        psio::from_pssz(&world.answer(second).unwrap().unwrap()).unwrap();
    assert_eq!(first_secret, second_secret);
    assert_eq!((first_new, second_new), (true, false));
    assert_eq!((world.seals(), world.opens()), (2, 1));
    // And it is the one a later start opens.
    world.fresh(user);
    assert_eq!(world.open(user).unwrap(), (false, first_secret));
}

/// Each account has its own store on a device: its own rows, its own
/// secret, and the other's sealed secret does not open for it.
#[test]
fn another_account_on_the_device_has_its_own_store() {
    let mut world = world(READABLE);
    let (_, one) = world.open(READABLE).unwrap();
    world.put(READABLE, b"a", b"the first account's");
    world.fresh(HASHED);
    let (new, two) = world.open(HASHED).unwrap();
    assert!(new);
    assert_ne!(one, two);
    assert_eq!(world.get(HASHED, b"a").unwrap(), None);
    // (Were the first account's sealed secret put before the second: the vault refuses it, and the
    // second account's store starts over rather than use it.)
    let stolen = world.devices[READABLE].tables[DeviceStoreSecret::NAME].clone();
    world
        .device(HASHED)
        .tables
        .insert(DeviceStoreSecret::NAME.to_string(), stolen);
    world.fresh(HASHED);
    let (new, three) = world.open(HASHED).unwrap();
    assert!(new);
    assert_ne!(three, one);
}

/// MORE ROWS THAN ONE PAGE of the host's (100): all of them are read
/// whole, and all of them are erased when the store starts over.
#[test]
fn more_rows_than_a_page_are_all_read_and_all_erased() {
    let user = HASHED;
    let mut world = world(user);
    let mut expected = Vec::new();
    for i in 0..250u32 {
        let plain = format!("row {i:03}").into_bytes();
        world.put(user, &i.to_le_bytes(), &plain);
        expected.push(plain);
    }
    assert_eq!(world.rows(user, Thing::NAME), 250);
    assert_eq!(world.scan(user), expected);

    *world.generation.get_mut(user).unwrap() += 1;
    world.fresh(user);
    assert!(world.open(user).unwrap().0);
    assert_eq!(world.rows(user, Thing::NAME), 0);
}
