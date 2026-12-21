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
use device_store::seal::{kept_under, seal_row, MAX_OWN, MAX_PLAIN};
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
            // Every row with its own key, as they were read (a test sorts them).
            "all" => Ok(psio::to_pssz(&rows::all::<Thing>(&store().await?).await?)),
            // `plain` is added after what the row holds, written only over what was seen there:
            // looked at again where the device held something else by then. How often it looked.
            "append" => {
                let (own, plain) = two()?;
                let store = store().await?;
                for looks in 1..=4u32 {
                    let (held, seen) = rows::seen::<Thing>(&store, &own).await?;
                    let mut now = held.unwrap_or_default();
                    now.extend_from_slice(&plain);
                    if rows::put_if::<Thing>(&store, &own, &now, &seen).await? {
                        return Ok(psio::to_pssz(&looks));
                    }
                }
                Err(Error::new("the row keeps changing"))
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
    /// How often the plugin asked the host each thing, by the method's name.
    asks: BTreeMap<String, usize>,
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
        *self.asks.entry(envelope.method.clone()).or_default() += 1;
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
    fn try_put(&mut self, user: &str, own: &[u8], plain: &[u8]) -> std::result::Result<(), String> {
        self.ask(
            user,
            VIEW,
            "put",
            psio::to_pssz(&(own.to_vec(), plain.to_vec())),
        )
        .map(|_| ())
    }
    /// Every row with its own key, sorted (they are read in no order that means anything).
    fn all(&mut self, user: &str) -> Vec<(Vec<u8>, Vec<u8>)> {
        let mut all: Vec<(Vec<u8>, Vec<u8>)> =
            psio::from_pssz(&self.ask(user, VIEW, "all", Vec::new()).unwrap()).unwrap();
        all.sort();
        all
    }
    /// `plain` added after what the row holds, only over what was seen: how often it looked.
    fn append(&mut self, user: &str, own: &[u8], plain: &[u8]) -> std::result::Result<u32, String> {
        self.ask(
            user,
            VIEW,
            "append",
            psio::to_pssz(&(own.to_vec(), plain.to_vec())),
        )
        .map(|bytes| psio::from_pssz(&bytes).unwrap())
    }
    /// How often the plugin asked the host `method` since this was last asked.
    fn asked(&mut self, method: &str) -> usize {
        self.asks.remove(method).unwrap_or(0)
    }
    /// What the device holds under the place of the row with the key `own` is put in the row's
    /// place: `sealed` is sealed for that place as it stands (whatever it is).
    fn forge(&mut self, user: &str, secret: &[u8], own: &[u8], sealed: &[u8]) {
        let secret: [u8; 32] = secret.try_into().unwrap();
        let place = kept_under(&secret, Thing::NAME, own).to_vec();
        let value = seal_row(&secret, Thing::NAME, &place, sealed, &[9u8; 12]).unwrap();
        let table = self.device(user).tables.get_mut(Thing::NAME).unwrap();
        let row = table
            .values_mut()
            .find(|row| psio::from_pssz::<Thing>(row).unwrap().parts().0 == place)
            .expect("the row is on the device");
        *row = psio::to_pssz(&Thing::make(place, value));
    }

    /// The whole row the device holds at the place of the row with the key `from` is put, as it
    /// is, in the slot of the row with the key `own`: whoever has the device can copy a row.
    fn copy_row(&mut self, user: &str, secret: &[u8], from: &[u8], own: &[u8]) {
        let secret: [u8; 32] = secret.try_into().unwrap();
        let from = kept_under(&secret, Thing::NAME, from).to_vec();
        let to = kept_under(&secret, Thing::NAME, own).to_vec();
        let table = self.device(user).tables.get_mut(Thing::NAME).unwrap();
        let at =
            |row: &Vec<u8>, place: &[u8]| psio::from_pssz::<Thing>(row).unwrap().parts().0 == place;
        let copied = table
            .values()
            .find(|row| at(row, &from))
            .expect("the row is on the device")
            .clone();
        let slot = table
            .values_mut()
            .find(|row| at(row, &to))
            .expect("the slot is on the device");
        *slot = copied;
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
        // (The nonce; the own key's length and the own key, sealed with what the row holds; the tag.)
        assert_eq!(value.len(), 12 + 2 + own.len() + plain.len() + 16);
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

/// A TABLE IS READ WHOLE, EACH ROW WITH ITS OWN KEY, A PAGE OF THE HOST'S AT A TIME: every row
/// that was put and no other, each once, whatever the number of rows is beside a page's hundred;
/// and one ask of the host for every hundred rows, where reading each row by its key is one ask a
/// row.
#[test]
fn a_table_is_read_whole_with_each_rows_own_key_in_one_ask_for_a_hundred_rows() {
    for user in [READABLE, HASHED] {
        for (rows, pages) in [
            (0usize, 1usize),
            (1, 1),
            (99, 1),
            (100, 1),
            (101, 2),
            (200, 2),
            (201, 3),
            (250, 3),
        ] {
            let mut world = world(user);
            // (The store is opened first: a first use asks the host for more than the rows.)
            world.open(user).unwrap();
            // (Keys and rows of every length from none on: the first row's own key is empty, and
            // the second row holds nothing.)
            let mut put: Vec<(Vec<u8>, Vec<u8>)> = (0..rows)
                .map(|i| {
                    let own = match i {
                        0 => Vec::new(),
                        _ => format!("key {i} of {rows}").into_bytes(),
                    };
                    let plain = match i {
                        1 => Vec::new(),
                        _ => format!("what row {i} holds").into_bytes(),
                    };
                    (own, plain)
                })
                .collect();
            for (own, plain) in &put {
                world.put(user, own, plain);
            }
            put.sort();
            assert_eq!(world.rows(user, Thing::NAME), rows);
            world.asks.clear();
            assert_eq!(world.all(user), put, "{rows} rows");
            assert_eq!(
                (world.asked("table_range"), world.asked("table_get")),
                (pages, 0),
                "{rows} rows"
            );
            // (Without the keys: the same rows, read the same way.)
            let mut held: Vec<Vec<u8>> = put.iter().map(|(_, plain)| plain.clone()).collect();
            held.sort();
            assert_eq!(
                (world.scan(user), world.asked("table_range")),
                (held, pages),
                "{rows} rows"
            );
            // Each by its key: one ask of the host a row.
            for (own, plain) in &put {
                assert_eq!(world.get(user, own).unwrap().as_ref(), Some(plain));
            }
            assert_eq!(
                (world.asked("table_get"), world.asked("table_range")),
                (rows, 0),
                "{rows} rows"
            );
        }
    }
}

/// A ROW THAT DOES NOT OPEN ENDS NOTHING BUT ITSELF: with one row of a hundred and fifty changed on
/// the device, the read of the whole table answers the hundred and forty-nine others, each with
/// its key. (Asked for by its key, the changed row is a failure, as it was.)
#[test]
fn a_row_that_does_not_open_ends_nothing_but_itself_in_a_read_of_the_whole_table() {
    let user = HASHED;
    let mut world = world(user);
    let (_, secret) = world.open(user).unwrap();
    let secret: [u8; 32] = secret[..].try_into().unwrap();
    let mut put: Vec<(Vec<u8>, Vec<u8>)> = (0..150u32)
        .map(|i| {
            (
                format!("key {i}").into_bytes(),
                format!("row {i}").into_bytes(),
            )
        })
        .collect();
    for (own, plain) in &put {
        world.put(user, own, plain);
    }
    put.sort();
    // (The row with the key "key 77", found by the place the secret makes of it.)
    let place = kept_under(&secret, Thing::NAME, b"key 77").to_vec();
    let table = world.device(user).tables.get_mut(Thing::NAME).unwrap();
    let row = table
        .values_mut()
        .find(|row| psio::from_pssz::<Thing>(row).unwrap().parts().0 == place)
        .expect("the row is on the device");
    let last = row.len() - 1;
    row[last] ^= 1;
    put.retain(|(own, _)| own != b"key 77");
    assert_eq!(put.len(), 149);
    assert_eq!(world.all(user), put);
    let mut held: Vec<Vec<u8>> = put.iter().map(|(_, plain)| plain.clone()).collect();
    held.sort();
    assert_eq!(world.scan(user), held);
    assert_eq!(
        world.get(user, b"key 77"),
        Err("the store on this device: a row of Thing does not open".to_string())
    );
}

/// A ROW IS TAKEN ONLY AS THE ROW OF THE PLACE IT WAS ANSWERED UNDER. Three things that are sealed
/// rightly for a place, under the store's own secret, and are not that place's row: one that says
/// ANOTHER ROW'S KEY, one that says no key at all before what it holds (bytes alone), and one
/// that is cut short inside its key. None of them is read as a row, by a read of the whole table or by its
/// key, and the row whose key was said is not there.
#[test]
fn a_row_that_says_another_rows_key_is_not_read_as_that_row() {
    let user = READABLE;
    let mut world = world(user);
    let (_, secret) = world.open(user).unwrap();
    for own in [&b"a"[..], b"c", b"d", b"e"] {
        world.put(user, own, b"as it was put");
    }
    // In the place of the row "a": a row that says it is "b".
    let mut another = 1u16.to_le_bytes().to_vec();
    another.extend_from_slice(b"b");
    another.extend_from_slice(b"what b would hold");
    world.forge(user, &secret, b"a", &another);
    // In the place of the row "c": bytes with no key before them.
    world.forge(
        user,
        &secret,
        b"c",
        b"\x05\x00bytes with no key before them",
    );
    // In the place of the row "d": a key of nine bytes is said, and three are there.
    world.forge(user, &secret, b"d", b"\x09\x00key");
    assert_eq!(
        world.all(user),
        [(b"e".to_vec(), b"as it was put".to_vec())]
    );
    assert_eq!(world.scan(user), [b"as it was put".to_vec()]);
    let fails = Err("the store on this device: a row of Thing does not open".to_string());
    assert_eq!(
        (
            world.get(user, b"a"),
            world.get(user, b"c"),
            world.get(user, b"d"),
            world.get(user, b"b"),
            world.get(user, b"e")
        ),
        (
            fails.clone(),
            fails.clone(),
            fails,
            Ok(None),
            Ok(Some(b"as it was put".to_vec()))
        )
    );
    // (All four are still on the device: nothing was erased for it.)
    assert_eq!(world.rows(user, Thing::NAME), 4);
}

/// THE LONGEST KEY AND THE LARGEST ROW ARE KEPT TOGETHER, and read back by the key and with the
/// whole table; one byte more of either is refused, and nothing is written for it.
#[test]
fn the_longest_key_with_the_largest_row_is_kept_and_one_byte_more_of_either_is_not() {
    let user = HASHED;
    let mut world = world(user);
    let own = vec![3u8; MAX_OWN];
    let plain = vec![5u8; MAX_PLAIN];
    world.put(user, &own, &plain);
    assert_eq!(world.get(user, &own).unwrap().as_ref(), Some(&plain));
    assert_eq!(world.all(user), [(own.clone(), plain.clone())]);
    let refused = Err("the store on this device: a row of Thing cannot be written".to_string());
    assert_eq!(
        (
            world.try_put(user, &vec![3u8; MAX_OWN + 1], b"small"),
            world.try_put(user, b"small", &vec![5u8; MAX_PLAIN + 1]),
            world.rows(user, Thing::NAME)
        ),
        (refused.clone(), refused, 1)
    );
}

// ------------------------------------------- a row that two may write

#[test]
fn a_row_is_written_only_over_what_was_seen_and_what_another_wrote_meanwhile_is_not_lost() {
    for user in [READABLE, HASHED] {
        let mut world = world(user);
        world.open(user).unwrap();
        let body = |plain: &[u8]| psio::to_pssz(&(b"shared".to_vec(), plain.to_vec()));
        // (Nobody else writes: one look.)
        assert_eq!(world.append(user, b"alone", b"x"), Ok(1));

        // THERE IS NO ROW YET, and another task writes it between this one's look and its write: the
        // device does not answer the write until that one is done.
        world.hold = Some("table_apply");
        let first = world.start(user, VIEW, "append", body(b"one,"));
        assert!(world.answer(first).is_none());
        world.hold = None;
        world.put(user, b"shared", b"another's,");
        world.release(user);
        // IT LOOKED AGAIN, and what the other wrote is not lost.
        assert_eq!(
            world
                .answer(first)
                .map(|a| a.map(|b| psio::from_pssz::<u32>(&b).unwrap())),
            Some(Ok(2))
        );
        assert_eq!(
            world.get(user, b"shared"),
            Ok(Some(b"another's,one,".to_vec()))
        );

        // THERE IS A ROW, and another task writes it meanwhile: the same.
        world.hold = Some("table_apply");
        let second = world.start(user, VIEW, "append", body(b"two,"));
        world.hold = None;
        assert_eq!(world.append(user, b"shared", b"between,"), Ok(1));
        world.release(user);
        assert_eq!(
            world
                .answer(second)
                .map(|a| a.map(|b| psio::from_pssz::<u32>(&b).unwrap())),
            Some(Ok(2))
        );
        assert_eq!(
            world.get(user, b"shared"),
            Ok(Some(b"another's,one,between,two,".to_vec()))
        );
        // (Each write is sealed afresh: one row all along.)
        assert_eq!(world.rows(user, Thing::NAME), 2);
    }
}

#[test]
fn what_is_no_row_of_the_store_is_seen_as_nothing_and_is_written_over() {
    for user in [READABLE, HASHED] {
        let mut world = world(user);
        let (_, secret) = world.open(user).unwrap();
        // What is sealed for the place of the row "mine" and is no row of it: the row of another
        // key, something with no key in it, and a key cut short.
        let mut anothers = (b"theirs".len() as u16).to_le_bytes().to_vec();
        anothers.extend_from_slice(b"theirs");
        anothers.extend_from_slice(b"what theirs holds");
        for forged in [anothers, b"x".to_vec(), vec![200, 0, b'm']] {
            world.put(user, b"mine", b"what mine holds");
            world.forge(user, &secret, b"mine", &forged);
            // (By its key it is a failure, not an absence: nothing is written there.)
            assert!(world.get(user, b"mine").is_err());
            // FOR A WRITE it holds nothing, and the write goes over it: one look.
            assert_eq!(world.append(user, b"mine", b"new"), Ok(1));
            assert_eq!(world.get(user, b"mine"), Ok(Some(b"new".to_vec())));
        }

        // A WHOLE ROW OF THE STORE'S OWN, COPIED TO ANOTHER ROW'S SLOT (whoever has the device can do
        // that): it opens, at the place it says it is of. In this slot it is no row either: by its
        // key a failure, for a write nothing, and what it holds is not taken for this row's.
        world.put(user, b"theirs", b"what theirs holds");
        world.put(user, b"mine", b"what mine holds");
        world.copy_row(user, &secret, b"theirs", b"mine");
        assert!(world.get(user, b"mine").is_err());
        assert_eq!(world.append(user, b"mine", b"new"), Ok(1));
        assert_eq!(world.get(user, b"mine"), Ok(Some(b"new".to_vec())));
        // (The row it was copied from is as it was.)
        assert_eq!(
            world.get(user, b"theirs"),
            Ok(Some(b"what theirs holds".to_vec()))
        );
    }
}

#[test]
fn a_write_over_what_was_seen_holds_to_the_bounds_of_a_row() {
    for user in [READABLE, HASHED] {
        let mut world = world(user);
        world.open(user).unwrap();
        let (longest, largest) = (vec![b'k'; MAX_OWN], vec![7u8; MAX_PLAIN]);
        assert_eq!(world.append(user, &longest, &largest), Ok(1));
        assert_eq!(world.get(user, &longest), Ok(Some(largest.clone())));
        // ONE BYTE MORE of either fails, and nothing is written.
        assert!(world.append(user, &vec![b'k'; MAX_OWN + 1], b"x").is_err());
        assert!(world
            .append(user, b"large", &vec![7u8; MAX_PLAIN + 1])
            .is_err());
        assert_eq!(world.get(user, b"large"), Ok(None));
        assert_eq!(world.rows(user, Thing::NAME), 1);
    }
}
