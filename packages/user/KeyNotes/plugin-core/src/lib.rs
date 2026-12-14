//! KEY NOTES: the one client plugin both demonstration apps are built from
//! (`plugin!("notes-x", true)`, `plugin!("notes-y", false)`; the flag: the
//! app keeps notes on the chain).
//!
//! It shows the whole of what an app does with key roots
//! (`packages/user/KeyRoots/client-plugin/api/src/lib.rs`):
//!
//! - `mine()`: has the user's key in this app published
//!   (`host::app_publish`: it rides the user's next transaction from this
//!   app's page; nothing is sent for it) and says what the host answered.
//! - `seal_for(to, text)`: asks the directory's plugin what to seal to for
//!   `to` IN THIS APP (`key_of`): the app's published key where `to` has
//!   one, else the app's child of `to`'s first-contact key, so `to` need
//!   never have opened the app. An account with no published key, or one
//!   whose key CHANGED, is ANSWERED AS THAT (`state`), and nothing is
//!   sealed to anything else.
//! - `inbox()` / `open_given(sealed)`: asks the host for each box's secret
//!   under BOTH of the user's keys a box may have been sealed to (the
//!   app's own, and the first-contact child: `host::app_decap`; the plugin
//!   never has a key) and opens the box with the one that opens it.
//! - `sign(text)` / `verify(account, text, signature)`: the user's
//!   signature in this app, and anybody's check of one.
//!
//! The plugin's app is the host's word (`host::service()`); nothing here
//! names it.

pub use key_roots_client_api as roots;
pub use psibase_app_keys as keys;
pub use psibase_client_plugin as rt;
pub use psio;

/// What a note is, and its schema's version: bound into every box.
pub const NOTE: &[u8] = b"note/1";
/// What a signed text is.
pub const SIGNED: &[u8] = b"signed-text/1";
/// The most a note's text is, in bytes.
pub const MAX_TEXT: usize = 1024;

/// 32 random bytes, from the host (`random_get`, which every host of client plugins gives).
#[cfg(target_os = "wasi")]
pub fn random() -> Option<[u8; 32]> {
    #[link(wasm_import_module = "wasi_snapshot_preview1")]
    extern "C" {
        fn random_get(buffer: *mut u8, length: usize) -> i32;
    }
    let mut out = [0u8; 32];
    (unsafe { random_get(out.as_mut_ptr(), out.len()) } == 0).then_some(out)
}
#[cfg(not(target_os = "wasi"))]
pub fn random() -> Option<[u8; 32]> {
    use std::io::Read;
    let mut out = [0u8; 32];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(&mut out))
        .ok()
        .map(|_| out)
}

/// WHAT IS SEALED: the note's text, and THE TWO VALUES OF THE ASK that
/// this app carries and does not read (the key directory's `key_of` and
/// `key_reply`; `packages/user/KeyRoots/APP-KEYS-DESIGN.md`, 6C part 7).
/// `ask`: the sender's ask for the recipient's privately derived key in
/// this app, there while the sender still seals to the first-contact
/// child. `answer`: the sender's own vault's answer to an ask the
/// recipient sent before.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
)]
pub struct Body {
    pub text: String,
    pub ask: Option<Vec<u8>>,
    pub answer: Option<Vec<u8>>,
}

/// AN ASK THAT CAME IN A NOTE FROM `peer`, kept with the conversation
/// until the user next writes to `peer` here: only then is it answered
/// (the answer rides that note). Forgotten once a note from `peer` opens
/// under this app's own key: they have the key.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
)]
pub struct Asked {
    pub peer: String,
    pub ask: Vec<u8>,
}
psibase_client_plugin::table!(Asked as "Asked", persistent, String, |row| row.peer.clone());

/// What [`Sealed::carried`] says rode in the note.
pub const CARRIED_ASK: u8 = 1;
pub const CARRIED_ANSWER: u8 = 2;

/// The plugin's interface and its records, declared once: for the plugin
/// ([`plugin!`]) and for a view that asks it (`../cli-view`). The name is
/// the app's; a view of either app says `"notes"` (a request names a
/// method, not an interface).
#[macro_export]
macro_rules! api {
    ($name:literal) => {
        use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
        use $crate::psio;
        use $crate::rt::interface;

        /// What became of sealing: `state` is the directory's `key_state` (1: sealed; 2: the account has published no key; 3: no such account; 4: its key changed, and nothing is sealed until the user has reviewed it in their account's panel).
        #[derive(
            Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText,
        )]
        pub struct Sealed {
            pub state: u8,
            pub sealed: Vec<u8>,
            /// Which key it was sealed to (`key_kind`): 0 the first-contact child, 1 the app's own key (its published row, or the account's own answer to an ask).
            pub kind: u8,
            /// What rode in the note beside the text (bits): 1 an ask for the recipient's own key in this app; 2 the user's answer to the recipient's ask.
            pub carried: u8,
        }

        /// One note of the inbox: opened (`text`), or why not (`problem`).
        #[derive(
            Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText,
        )]
        pub struct Read {
            pub n: u32,
            pub from: String,
            pub sealed: Vec<u8>,
            pub opened: bool,
            pub text: String,
            pub problem: String,
        }

        /// The user's own keys in this app (`state`: 1 the vault said the key, 2 it did not; `enc` and `sig`: from the account's roots, where it has them).
        #[derive(
            Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText,
        )]
        pub struct Mine {
            pub app: String,
            pub state: u8,
            pub enc: Vec<u8>,
            pub sig: Vec<u8>,
            /// Whether this app keeps notes on the chain (`send`, `inbox`), or only seals and opens what it is given.
            pub keeps: bool,
            /// The user's key in this app as their vault says it (33 bytes; empty: the vault did not say).
            pub key: Vec<u8>,
            /// What the host answered to `app_publish` (`host::published`: 0 published, 1 pending, 2 another passkey's, 3 the other kind, 4 no vault, 5 removed by the user); 255: the host has no such call.
            pub published: u8,
        }

        interface! {
            pub trait Api = $name {
                fn login(user: String, service: String, chain: String);
                fn mine() -> Mine;
                fn seal_for(to: String, text: String) -> Sealed;
                fn send(to: String, text: String) -> Sealed;
                fn inbox() -> Vec<Read>;
                fn open_given(sealed: Vec<u8>) -> String;
                /// The same, for a note that came from `from`: what rode in it for the key directory is handed over (an answer now; an ask when the user next writes to `from`).
                fn open_from(from: String, sealed: Vec<u8>) -> String;
                /// Declares which kind of key this app publishes on this device (`host::publish_kind`), and says what the host answered. NOT ON THE PAGE: the walk calls it, to make an answer that differs.
                fn declare(kind: u8) -> u8;
                fn sign(text: String) -> Vec<u8>;
                fn verify(account: String, text: String, signature: Vec<u8>) -> bool;
                /// The user's own text in this app, sealed by their vault under a name (`host::app_seal`: this app's own data of the user, as a settings file is). NOT ON THE PAGE, and answered by a terminal's host only: a page asks its supervisor's frame (`clientPlugin().seal`). The walk calls it to show that what a browser's vault sealed opens in a terminal and the reverse.
                fn keep_sealed(name: String, text: String) -> Vec<u8>;
                /// What `keep_sealed`, or a page's `seal` under the same name, made: opened (`host::app_open`).
                fn open_kept(name: String, sealed: Vec<u8>) -> String;
            }
        }
    };
}

#[macro_export]
macro_rules! plugin {
    ($name:literal, $keeps:expr) => {
        $crate::api!($name);
        use $crate::roots::{self, state, NoKeys};
        use $crate::rt::host::{self, DecapItem, SignItem};
        use $crate::rt::table::Table;
        use $crate::rt::{kind, Error, Remote, Result};
        use $crate::{keys, Asked, Body, NOTE, SIGNED};

        struct Notes;

        fn chain() -> Result<[u8; 32]> {
            roots::chain_id(&host::chain()).ok_or_else(|| Error::new("the network's id is not one"))
        }

        /// The directory's entry of one account.
        async fn entry(account: &str) -> Result<roots::Entry> {
            let mut entries = roots::api::Proxy(Remote::new(roots::SERVICE))
                .roots_of(vec![account.to_string()])
                .await?;
            entries
                .pop()
                .ok_or_else(|| Error::new("the key roots directory answered nothing"))
        }

        /// The signed-in user's own keys in this app, or the typed reason there are none.
        async fn own() -> Result<core::result::Result<roots::AppKeys, NoKeys>> {
            let user = host::user();
            if user.is_empty() {
                return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
            }
            Ok(entry(&user).await?.keys(&host::service(), &chain()?))
        }

        fn state_of(no: &NoKeys) -> Result<u8> {
            match no {
                NoKeys::NoRoots => Ok(state::NO_ROOTS),
                NoKeys::NoAccount => Ok(state::NO_ACCOUNT),
                other => Err(Error::new(format!("{other}"))),
            }
        }

        async fn seal(to: &str, text: &str) -> Result<Sealed> {
            if host::user().is_empty() {
                return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
            }
            if text.len() > $crate::MAX_TEXT {
                return Err(Error::new("a note is at most 1024 bytes"));
            }
            let ephemeral =
                $crate::random().ok_or_else(|| Error::new("the host gave no randomness"))?;
            // A NOTE TO ONESELF is sealed to the user's own key in this app as their vault says it: no row is
            // read and none is needed (and nothing of it is under the first-contact key).
            if to == host::user() {
                let key: [u8; 33] = host::app_pub("enc").await?[..]
                    .try_into()
                    .map_err(|_| Error::new("the vault's answer is not a key"))?;
                let (Some(account), Some(app)) =
                    (roots::number_of(to), roots::number_of(&host::service()))
                else {
                    return Err(Error::new("not an account's name"));
                };
                let body = psio::to_pssz(&Body {
                    text: text.to_string(),
                    ..Body::default()
                });
                let sealed = keys::seal_to(
                    &key,
                    &keys::Scope {
                        chain_id: chain()?,
                        account,
                        app,
                    },
                    NOTE,
                    &body,
                    &ephemeral,
                )
                .map_err(|_| Error::new("the note could not be sealed"))?;
                return Ok(Sealed {
                    state: roots::key_state::KEY,
                    sealed,
                    kind: roots::key_kind::PLAIN,
                    carried: 0,
                });
            }
            // WHAT TO SEAL TO for the recipient in this app: the directory's one answer. No key, or a key that
            // changed: said, and NOTHING is sealed.
            let key = roots::api::Proxy(Remote::new(roots::SERVICE))
                .key_of(to.to_string(), host::service())
                .await?;
            if key.state != roots::key_state::KEY {
                return Ok(Sealed {
                    state: key.state,
                    ..Sealed::default()
                });
            }
            // THE ASK'S TWO VALUES RIDE IN THE NOTE, and this app reads neither. The directory gave an ask while it
            // answered the first-contact child. And where `to` sent an ask before, THE USER'S VAULT ANSWERS IT NOW,
            // as they write to `to`: the directory says what to put (nothing, where the user holds this app's key
            // removed or the vault did not answer; `to` then goes on sealing to the child, which always opens).
            let directory = roots::api::Proxy(Remote::new(roots::SERVICE));
            let answer = match Table::<Asked>::new().get(&to.to_string()).await? {
                Some(asked) => directory
                    .key_reply(to.to_string(), host::service(), Some(asked.ask), None)
                    .await
                    .ok()
                    .flatten(),
                None => None,
            };
            let carried = if key.ask.is_some() {
                $crate::CARRIED_ASK
            } else {
                0
            } | if answer.is_some() {
                $crate::CARRIED_ANSWER
            } else {
                0
            };
            let body = psio::to_pssz(&Body {
                text: text.to_string(),
                ask: key.ask.clone(),
                answer,
            });
            let sealed = key
                .seal(&chain()?, NOTE, &body, &ephemeral)
                .map_err(|no| Error::new(format!("{no}")))?;
            Ok(Sealed {
                state: roots::key_state::KEY,
                sealed,
                kind: key.kind,
                carried,
            })
        }

        /// What rode in a note that came from `from` and opened (`own`: under this app's own key, not the
        /// first-contact child), handed to the key directory. AN ANSWER: now (the directory opens it with the
        /// user's vault, and uses or shows the key). AN ASK: kept, and answered when the user next writes to
        /// `from` here. A note under the app's own key with no ask: `from` has the key, and the ask is forgotten.
        async fn carried(from: &str, body: &Body, own: bool) -> Result<()> {
            if roots::number_of(from).is_none() || from == host::user() {
                return Ok(());
            }
            if let Some(answer) = &body.answer {
                let _ = roots::api::Proxy(Remote::new(roots::SERVICE))
                    .key_reply(
                        from.to_string(),
                        host::service(),
                        None,
                        Some(answer.clone()),
                    )
                    .await;
            }
            let asked = Table::<Asked>::new();
            match &body.ask {
                Some(ask) if ask.len() == roots::ASK_LEN => {
                    asked
                        .put(&Asked {
                            peer: from.to_string(),
                            ask: ask.clone(),
                        })
                        .await
                }
                _ if own => asked.erase(&from.to_string()).await,
                _ => Ok(()),
            }
        }

        /// Opens what can be opened of `sealed`, in ONE call of the vault. Each: the text, or why not.
        async fn open(sealed: &[Vec<u8>]) -> Result<Vec<core::result::Result<String, String>>> {
            Ok(open_bodies(sealed)
                .await?
                .into_iter()
                .map(|opened| opened.map(|(body, _)| body.text))
                .collect())
        }

        /// The same, with all that was sealed and whether it opened under this app's own key.
        async fn open_bodies(
            sealed: &[Vec<u8>],
        ) -> Result<Vec<core::result::Result<(Body, bool), String>>> {
            if host::user().is_empty() {
                return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
            }
            // (What is not a box is left out of the call: a vault refuses a whole call for one bad one-time key.)
            let parts: Vec<_> = sealed.iter().map(|s| keys::split_sealed(s).ok()).collect();
            let items: Vec<DecapItem> = parts
                .iter()
                .flatten()
                .map(|(eph, _)| DecapItem {
                    eph: eph.to_vec(),
                    context: NOTE.to_vec(),
                })
                .collect();
            // A BOX WAS SEALED TO ONE OF TWO KEYS OF THE USER'S: the app's own (where it was published when the
            // sender looked) or the app's child of the first-contact key (where it was not yet). The vault gives
            // the secret of each box under both; the one that opens it is the one it was sealed to.
            let (mut own, mut first) = if items.is_empty() {
                (Vec::new().into_iter(), Vec::new().into_iter())
            } else {
                (
                    host::app_decap(host::AppKey::plain("enc"), Vec::new(), items.clone())
                        .await?
                        .into_iter(),
                    host::app_decap(host::AppKey::first_contact(), Vec::new(), items)
                        .await?
                        .into_iter(),
                )
            };
            Ok(parts
                .iter()
                .map(|part| {
                    let Some((_, boxed)) = part else {
                        return Err("not a sealed note".to_string());
                    };
                    let (a, b) = (
                        own.next().ok_or("the vault answered too few")?,
                        first.next().ok_or("the vault answered too few")?,
                    );
                    let (body, own) = match roots::open_box(&a, NOTE, boxed) {
                        Some(body) => (body, true),
                        None => (
                            roots::open_box(&b, NOTE, boxed)
                                .ok_or("not sealed to a key of yours in this app")?,
                            false,
                        ),
                    };
                    psio::from_pssz::<Body>(&body)
                        .map(|body| (body, own))
                        .map_err(|_| "not a note".to_string())
                })
                .collect())
        }

        impl ApiHandler for Notes {
            async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
                Ok(())
            }

            async fn mine(&self) -> Result<Mine> {
                let app = host::service();
                // THE USER'S KEY IN THIS APP IS TO BE PUBLISHED: asked each time the app starts. Nothing is sent
                // for it; it goes with the user's next transaction from this app's page.
                let published = host::app_publish(host::publish_kind::PLAIN)
                    .await
                    .unwrap_or(255);
                let key = host::app_pub("enc").await.unwrap_or_default();
                // (The roots, where the account still has them: only `sign` and `verify` use them.)
                let (enc, sig) = match own().await {
                    Ok(Ok(keys)) => (keys.enc.to_vec(), keys.sig.to_vec()),
                    _ => (Vec::new(), Vec::new()),
                };
                // `state`: 1 where the vault said the user's key in this app; 2 where it did not.
                Ok(Mine {
                    app,
                    state: if key.is_empty() {
                        state::NO_ROOTS
                    } else {
                        state::ROOTS
                    },
                    enc,
                    sig,
                    keeps: $keeps,
                    key,
                    published,
                })
            }

            async fn seal_for(&self, to: String, text: String) -> Result<Sealed> {
                seal(&to, &text).await
            }

            async fn send(&self, to: String, text: String) -> Result<Sealed> {
                if !$keeps {
                    return Err(Error::new(
                        "this app keeps no notes: seal_for and open_given only",
                    ));
                }
                let sealed = seal(&to, &text).await?;
                if sealed.state == roots::key_state::KEY {
                    let to =
                        roots::number_of(&to).ok_or_else(|| Error::new("not an account's name"))?;
                    let mut transaction = host::transaction();
                    transaction.add("post", psio::to_pssz(&(to, sealed.sealed.clone())));
                    transaction.submit().await?;
                }
                Ok(sealed)
            }

            async fn inbox(&self) -> Result<Vec<Read>> {
                if !$keeps {
                    return Ok(Vec::new());
                }
                let user = host::user();
                if user.is_empty() {
                    return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
                }
                let answer = host::query(format!(
                    "query {{ inbox(account: \"{user}\") {{ n from sealed }} }}"
                ))
                .await?;
                let value: serde_json::Value = serde_json::from_str(&answer)
                    .map_err(|_| Error::new("the inbox's answer is not one"))?;
                let rows = value["data"]["inbox"].as_array().ok_or_else(|| {
                    Error::new(format!(
                        "the inbox was not read: {}",
                        value["errors"][0]["message"]
                            .as_str()
                            .unwrap_or("no answer")
                    ))
                })?;
                let unhex = |text: &str| {
                    (text.len() % 2 == 0)
                        .then(|| {
                            (0..text.len() / 2)
                                .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).ok())
                                .collect::<Option<Vec<u8>>>()
                        })
                        .flatten()
                };
                let mut notes = Vec::new();
                for row in rows {
                    notes.push(Read {
                        n: row["n"].as_u64().unwrap_or(0) as u32,
                        from: row["from"].as_str().unwrap_or("").to_string(),
                        sealed: row["sealed"].as_str().and_then(unhex).unwrap_or_default(),
                        ..Read::default()
                    });
                }
                let sealed: Vec<Vec<u8>> = notes.iter().map(|note| note.sealed.clone()).collect();
                // (In the order they were sent, so that what the newest says of the ask is what is kept.)
                let mut order: Vec<usize> = (0..notes.len()).collect();
                order.sort_by_key(|at| notes[*at].n);
                let mut opened: Vec<_> =
                    open_bodies(&sealed).await?.into_iter().map(Some).collect();
                for at in order {
                    let note = &mut notes[at];
                    match opened.get_mut(at).and_then(Option::take) {
                        Some(Ok((body, own))) => {
                            carried(&note.from, &body, own).await?;
                            (note.opened, note.text) = (true, body.text);
                        }
                        Some(Err(problem)) => note.problem = problem,
                        None => note.problem = "the vault answered too few".to_string(),
                    }
                }
                Ok(notes)
            }

            async fn keep_sealed(&self, name: String, text: String) -> Result<Vec<u8>> {
                Ok(host::app_seal(&name, text.into_bytes()).await?)
            }

            async fn open_kept(&self, name: String, sealed: Vec<u8>) -> Result<String> {
                String::from_utf8(host::app_open(&name, sealed).await?)
                    .map_err(|_| Error::new("what was sealed is not text"))
            }

            async fn open_given(&self, sealed: Vec<u8>) -> Result<String> {
                open(&[sealed])
                    .await?
                    .pop()
                    .unwrap_or_else(|| Err("nothing".to_string()))
                    .map_err(Error::new)
            }

            async fn open_from(&self, from: String, sealed: Vec<u8>) -> Result<String> {
                let (body, own) = open_bodies(&[sealed])
                    .await?
                    .pop()
                    .unwrap_or_else(|| Err("nothing".to_string()))
                    .map_err(Error::new)?;
                carried(&from, &body, own).await?;
                Ok(body.text)
            }

            async fn declare(&self, kind: u8) -> Result<u8> {
                host::app_publish(kind).await
            }

            async fn sign(&self, text: String) -> Result<Vec<u8>> {
                let mine = match own().await? {
                    Ok(mine) => mine,
                    Err(no) => return Err(Error::new(format!("your account: {no}"))),
                };
                let digest = keys::sha256(text.as_bytes());
                let mut signatures = host::app_sign(
                    mine.sig.to_vec(),
                    vec![SignItem {
                        digest: digest.to_vec(),
                        context: SIGNED.to_vec(),
                    }],
                )
                .await?;
                signatures
                    .pop()
                    .ok_or_else(|| Error::new("the vault answered nothing"))
            }

            async fn verify(
                &self,
                account: String,
                text: String,
                signature: Vec<u8>,
            ) -> Result<bool> {
                Ok(
                    match entry(&account).await?.keys(&host::service(), &chain()?) {
                        Ok(keys) => keys.verify(SIGNED, &keys::sha256(text.as_bytes()), &signature),
                        Err(_) => false,
                    },
                )
            }
        }

        $crate::rt::export! {
            interfaces: [api::Tag],
            tables: [Asked],
            dispatch: |m: $crate::rt::Incoming| async move {
                api_dispatch(&Notes, &m.method, &m.body).await
            },
        }
    };
}
