//! THE ASK: how one account learns, from the other account's own vault, the key that vault makes for an app
//! (packages/user/KeyRoots/APP-KEYS-DESIGN.md, section 6C). Two values travel, one each way, and an app carries
//! them as bytes it does not read: the ASK beside a message, the ANSWER beside the person's own reply.
//!
//! - Only the holder of the asked account's first-contact private key can answer: the answer is a box under a
//!   secret agreed with THE ASK KEY, a child of the published first-contact key at a path of its own.
//! - Nothing is signed and nothing here proves anything to a third party: the asker could have made the answer.
//! - What is answered is a PUBLIC key. Nothing secret is ever in an ask or an answer.
//! - The asker keeps nothing between the two: its one-time secret is derived again from its own extension in
//!   `key-roots` and the ask's 16 random bytes, which come back with the answer.
use crate::*;

/// "ask", then three zeros: four steps under the first-contact key, where an app's child is at three.
pub const ASK_PATH: [u32; 4] = [0x0061_736b, 0, 0, 0];
/// What an ask's one-time secret, its agreed secret and its box are bound to.
pub const ASK_DOMAIN: &[u8] = b"psibase/key-ask/v1";
/// The account number of `key-roots`: the app in the scope of every ask (the row's own service).
pub const KEY_ROOTS: u64 = 7_336_265_293_934_755_840;
/// The random bytes of one ask.
pub const ASK_NONCE: usize = 16;
/// An ask as it travels: `nonce[16] || eph[33]`.
pub const ASK_LEN: usize = ASK_NONCE + 33;
/// The kinds of key an answer holds: what a row would hold.
pub const KIND_PLAIN_KEY: u8 = 1;
pub const KIND_EXTENDED_KEY: u8 = 2;

/// THE ASK KEY of an account, by anybody, from its `Account` row.
pub fn ask_key(first_contact: &Xpub) -> Result<[u8; 33]> {
    let mut node = *first_contact;
    for index in ASK_PATH {
        node = ckd_pub(&node, index)?;
    }
    Ok(node.key)
}

/// Its private half: FOR THE ACCOUNT'S VAULT ALONE, to use and wipe. With the row it gives the first-contact
/// root, so it is never answered to anybody.
fn ask_private(first_contact: &Xprv) -> Result<[u8; 32]> {
    let mut node = ckd_priv(first_contact, ASK_PATH[0])?;
    for index in &ASK_PATH[1..] {
        let next = ckd_priv(&node, *index);
        node.key.fill(0);
        node = next?;
    }
    Ok(node.key)
}

/// What an answer's secret and box are bound to: the app, the ask's own bytes, AND THE KIND OF KEY ANSWERED.
/// The kind is in it because a box's nonce comes from its secret: two devices of the asked account that
/// answer one ask with keys of different kinds must not seal two different texts under one secret.
fn context(app: u64, nonce: &[u8; ASK_NONCE], kind: u8) -> Vec<u8> {
    let mut context = ASK_DOMAIN.to_vec();
    context.extend_from_slice(&app.to_le_bytes());
    context.extend_from_slice(nonce);
    context.push(kind);
    context
}

/// The asker's one-time secret of ONE ask: from its own extension in `key-roots`, whom it asks, about which
/// app, and the ask's random bytes. Never stored: made again when the answer comes.
fn one_time(asker: &Extension, asked: u64, app: u64, nonce: &[u8; ASK_NONCE]) -> Result<[u8; 32]> {
    if asker.app != KEY_ROOTS || asked == 0 || app == 0 {
        return Err(Error::InvalidInput);
    }
    let mut about = ASK_DOMAIN.to_vec();
    about.extend_from_slice(&asked.to_le_bytes());
    about.extend_from_slice(&app.to_le_bytes());
    about.extend_from_slice(nonce);
    asker.secret(&about)
}

fn scope(chain_id: [u8; 32], asked: u64) -> Scope {
    Scope {
        chain_id,
        account: asked,
        app: KEY_ROOTS,
    }
}

/// THE ASKER'S VAULT, first: the ask to put beside a message to `asked` in `app`. `asker`: its extension in
/// `key-roots`. `first_contact`: the asked account's, as the asker's host read it from the chain. `nonce`: 16
/// fresh random bytes. Answers `nonce || eph`, 49 bytes, all of it public.
pub fn ask(
    asker: &Extension,
    asked: u64,
    first_contact: &Xpub,
    app: u64,
    nonce: &[u8; ASK_NONCE],
) -> Result<[u8; ASK_LEN]> {
    let mut e = one_time(asker, asked, app, nonce)?;
    // (The one-time PUBLIC key is the secret's point and nothing else: no context is in it.)
    let eph = public_key(&e);
    e.fill(0);
    let eph = eph?;
    // (The row is checked to be one here, so that no ask is made to a key nobody can answer under.)
    ask_key(first_contact)?;
    let mut out = [0u8; ASK_LEN];
    out[..ASK_NONCE].copy_from_slice(nonce);
    out[ASK_NONCE..].copy_from_slice(&eph);
    Ok(out)
}

/// THE ASKED ACCOUNT'S VAULT: the answer to put beside the person's own reply. `master`: the account's.
/// `kind` and the key are THE VAULT'S OWN derived values, the app's key under the label `enc` (1: the plain
/// key, 33 bytes; 2: the extended key, 65): no caller's bytes are sealed. Answers `nonce || box`, 66 or 98
/// bytes. An ask whose one-time key is no point of the curve is refused.
pub fn answer(master: &Master, app: u64, kind: u8, asked: &[u8]) -> Result<Vec<u8>> {
    if asked.len() != ASK_LEN || app == 0 {
        return Err(Error::InvalidInput);
    }
    let nonce: [u8; ASK_NONCE] = asked[..ASK_NONCE].try_into().expect("16 bytes");
    let eph: [u8; 33] = asked[ASK_NONCE..].try_into().expect("33 bytes");
    let extension = master.extension(app)?;
    let mut said = vec![kind];
    match kind {
        KIND_PLAIN_KEY => {
            let mut d = extension.plain("enc")?;
            let key = public_key(&d);
            d.fill(0);
            said.extend_from_slice(&key?);
        }
        KIND_EXTENDED_KEY => said.extend_from_slice(&extension.extended("enc")?.public()?.encode()),
        _ => return Err(Error::InvalidInput),
    }
    let about = context(app, &nonce, kind);
    let first = master.first_contact()?;
    let mut d = ask_private(&first)?;
    let agreed = decapsulate(&d, &scope(master.chain_id, master.account), &about, &eph);
    d.fill(0);
    let mut secret = agreed?;
    let sealed = box_seal(&secret, &about, &said);
    secret.fill(0);
    let mut out = nonce.to_vec();
    out.extend_from_slice(&sealed?);
    Ok(out)
}

/// THE ASKER'S VAULT, second: what an answer says, or `NotOpened` where it is not the answer of `asked`'s
/// vault to an ask of THIS account about THIS app (another ask's nonce, another app, another account's row,
/// changed bytes). Answers the kind and the key, checked to be a key of that kind. Both are public.
pub fn open_answer(
    asker: &Extension,
    asked: u64,
    first_contact: &Xpub,
    app: u64,
    answered: &[u8],
) -> Result<(u8, Vec<u8>)> {
    if answered.len() < ASK_NONCE + 16 {
        return Err(Error::InvalidInput);
    }
    let nonce: [u8; ASK_NONCE] = answered[..ASK_NONCE].try_into().expect("16 bytes");
    let to = ask_key(first_contact)?;
    let mut e = one_time(asker, asked, app, &nonce)?;
    // (The kind is in the secret, and the answer does not say it in the clear: its length does.)
    let kind = match answered.len() - ASK_NONCE {
        50 => KIND_PLAIN_KEY,
        82 => KIND_EXTENDED_KEY,
        _ => {
            e.fill(0);
            return Err(Error::NotOpened);
        }
    };
    let about = context(app, &nonce, kind);
    let made = encapsulate(&to, &scope(asker.chain_id, asked), &about, &e);
    e.fill(0);
    let (_, mut secret) = made?;
    let opened = box_open(&secret, &about, &answered[ASK_NONCE..]);
    secret.fill(0);
    let said = opened?;
    match said.split_first() {
        Some((&KIND_PLAIN_KEY, key)) if kind == KIND_PLAIN_KEY && is_public_key(key) => {
            Ok((kind, key.to_vec()))
        }
        Some((&KIND_EXTENDED_KEY, key))
            if kind == KIND_EXTENDED_KEY && Xpub::decode(key).is_ok() =>
        {
            Ok((kind, key.to_vec()))
        }
        _ => Err(Error::NotOpened),
    }
}
