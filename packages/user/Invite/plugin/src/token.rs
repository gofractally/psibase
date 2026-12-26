//! THE TOKEN OF AN INVITE LINK, AND WHAT THIS DEVICE KEEPS ABOUT INVITES.
//!
//! An invite link is text anybody can write, and the invite it names holds
//! what whoever made it wrote. NEITHER CAN STOP THE PLUGIN. Each is read here,
//! and what does not read is the export's error, in words a person can act
//! on:
//!
//! - THE TOKEN, the link's text, is the invite's id and the key that opens
//!   the invite's secret: twenty bytes as base64url. With its final `=` or
//!   with it cut off it is the same token; any other text is `TokenNotRead`.
//! - THE INVITE'S SECRET is opened with the token's key. A key that does not
//!   open it, and a secret that does not open to a private key, are
//!   `TokenDoesNotOpen`: no other plugin is handed text that is no key.
//! - WHAT THIS DEVICE KEEPS is its own convenience: the token an application
//!   has in hand, what this device did with an invite, and two caches. The
//!   chain decides what an invite is still good for. So a kept record that
//!   cannot be read is NO RECORD, and the call that found it deletes it, with
//!   that call's other writes; a cache that cannot be read is read again from
//!   the node and written over.
//! - A CALL THAT IS REFUSED HAS WRITTEN NOTHING: an application's token is
//!   written last, and an opened secret is kept only once all of it read.
//! - AN OPENED SECRET IS KEPT UNDER THE WHOLE TOKEN, the id and the key, so
//!   that a key is vouched for only by what it opened: a link with a known
//!   invite's id and another key is tried against the secret like any other.
//!
//! (Each of these stopped the plugin on an `unwrap`, and an opened secret was
//! kept under the id alone, so that the next link with that id was taken
//! with any key.)
//!
//! This file names nothing else of the plugin: what it asks of the host, the
//! node and the device's store is the trait `Device`. So it is under a test on
//! the build machine's own target (tests/read.rs), where a played device
//! answers; the rest of the plugin is built for wasm only.

use chrono::{DateTime, Utc};

/// Why an export did not do what it was asked, where no request failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// The link's text is no token.
    TokenNotRead,
    /// The token's key does not open its invite's secret, or the secret does
    /// not open to a private key.
    TokenDoesNotOpen,
    /// What the node answered about the invite cannot be read: the words.
    InviteNotRead(String),
    /// There is no invite for the active application on this device.
    NoActiveInvite,
}

/// The records this device keeps, by the bucket they are in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kept {
    /// The token an application has in hand, under the application's name.
    /// For the session; written with the call's transaction.
    Tokens,
    /// What this device did with an invite, under the invite's id. For good;
    /// written with the call's transaction.
    Noted,
    /// An invite's opened secret, under the token. A cache, for the session.
    Opened,
    /// How many accounts an invite can still create, under the invite's id.
    /// A cache, for this call only.
    Left,
}

impl Kept {
    /// The bucket's name on the device.
    pub fn bucket(self) -> &'static str {
        match self {
            Kept::Tokens => "invites",
            Kept::Noted => "device-memory",
            Kept::Opened => "fixed",
            Kept::Left => "current",
        }
    }
}

/// What this device did with an invite, as kept (`device-memory`).
#[derive(
    Default, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText,
)]
pub struct DeviceDetails {
    // Whether this device created an account with this invite
    pub account_created: bool,

    // Whether the invite was accepted on this device
    pub accepted: bool,

    // Whether this invite was rejected on this device
    pub rejected: bool,
}

/// An invite's opened secret, as kept (`fixed`).
#[derive(psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText)]
pub struct FixedDetails {
    pub expiry_date: String,
    pub private_key: String,
}

/// How many accounts an invite can still create, as kept (`current`).
#[derive(psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText)]
pub struct CurrentDetails {
    pub num_accounts: u16,
}

/// What the node holds of an invite, as its query answers it.
pub struct Sealed {
    /// The private key of the invite's credential, sealed with the token's
    /// key: base64.
    pub secret: String,
    /// When the invite ends.
    pub expiry_date: String,
}

/// A token that was read.
pub struct Token {
    pub invite_id: u32,
    /// The key that opens the invite's secret.
    pub key: Vec<u8>,
    /// The token's text in the one form it is kept in: with its final `=`.
    pub text: String,
}

/// An invite's secret, opened.
pub struct Opened {
    /// When the invite ends.
    pub expiry: DateTime<Utc>,
    /// The private key of the invite's credential.
    pub private_key: String,
}

/// What this file asks of the host, the node and the device's store.
pub trait Device {
    /// A failure: a request that failed, in its words, or a `Refused`.
    type Failed: From<Refused>;

    /// The application that called.
    fn sender(&self) -> String;
    /// The application that is active.
    fn active_app(&self) -> String;
    fn now(&self) -> DateTime<Utc>;
    /// The bytes of base64url text. `None`: it is no such text.
    fn decode_url(&self, text: &str) -> Option<Vec<u8>>;
    /// The bytes of base64 text. `None`: it is no such text.
    fn decode_standard(&self, text: &str) -> Option<Vec<u8>>;
    /// What `sealed` holds, opened with `key`. `None`: the key does not open
    /// it.
    fn open(&self, key: &[u8], sealed: &[u8]) -> Option<Vec<u8>>;
    /// Whether `text` is a private key a credential can be used with.
    fn is_key(&self, text: &str) -> bool;
    /// What the node holds of invite `invite_id`. `None`: the node says that
    /// there is no such invite.
    fn read_sealed(&mut self, invite_id: u32) -> Result<Option<Sealed>, Self::Failed>;
    /// How many accounts invite `invite_id` can still create. `None`: the
    /// node says that there is no such invite.
    fn read_left(&mut self, invite_id: u32) -> Result<Option<u16>, Self::Failed>;
    fn get(&self, kept: Kept, name: &str) -> Option<Vec<u8>>;
    fn set(&mut self, kept: Kept, name: &str, value: &[u8]);
    fn delete(&mut self, kept: Kept, name: &str);
}

/// A token: the invite's id, four bytes with the low byte first, and the
/// sixteen of the key.
const TOKEN_BYTES: usize = 20;

/// THE TOKEN THAT A LINK'S TEXT IS. The decoder wants the final `=`, and a
/// link loses it on its way: one that was cut off is put back. No other text
/// is mended.
pub fn token_of<D: Device>(device: &D, text: &str) -> Result<Token, Refused> {
    let text = format!("{}=", text.strip_suffix('=').unwrap_or(text));
    let bytes = device.decode_url(&text).ok_or(Refused::TokenNotRead)?;
    if bytes.len() != TOKEN_BYTES {
        return Err(Refused::TokenNotRead);
    }
    let (id, key) = bytes.split_at(4);
    Ok(Token {
        invite_id: u32::from_le_bytes([id[0], id[1], id[2], id[3]]),
        key: key.to_vec(),
        text,
    })
}

fn date_of(text: &str) -> Option<DateTime<Utc>> {
    let date = DateTime::parse_from_rfc3339(text).ok()?;
    Some(date.with_timezone(&Utc))
}

/// The opened secret that `kept` holds. `None`: it cannot be read.
fn kept_opened(kept: &[u8]) -> Option<Opened> {
    let kept = psio::from_pssz::<FixedDetails>(kept).ok()?;
    Some(Opened {
        expiry: date_of(&kept.expiry_date)?,
        private_key: kept.private_key,
    })
}

/// THE INVITE'S SECRET, OPENED WITH THE TOKEN'S KEY. `None`: the node says
/// that there is no such invite. Kept only once all of it read.
fn opened<D: Device>(device: &mut D, token: &Token) -> Result<Option<Opened>, D::Failed> {
    let kept = device.get(Kept::Opened, &token.text);
    if let Some(kept) = kept.and_then(|kept| kept_opened(&kept)) {
        return Ok(Some(kept));
    }

    let Some(sealed) = device.read_sealed(token.invite_id)? else {
        return Ok(None);
    };
    let Some(expiry) = date_of(&sealed.expiry_date) else {
        let why = "the answer to the invite's query cannot be read: its `expiryDate` is no date";
        return Err(Refused::InviteNotRead(why.to_string()).into());
    };
    let secret = device.decode_standard(&sealed.secret);
    let opened = secret.and_then(|secret| device.open(&token.key, &secret));
    let text = opened.and_then(|opened| String::from_utf8(opened).ok());
    let Some(private_key) = text.filter(|text| device.is_key(text)) else {
        return Err(Refused::TokenDoesNotOpen.into());
    };

    let kept = FixedDetails {
        expiry_date: sealed.expiry_date,
        private_key: private_key.clone(),
    };
    device.set(Kept::Opened, &token.text, &psio::to_pssz(&kept));
    Ok(Some(Opened {
        expiry,
        private_key,
    }))
}

/// WHAT THIS DEVICE NOTED OF AN INVITE. A record that cannot be read is no
/// record, and is deleted here.
fn noted<D: Device>(device: &mut D, invite_id: u32) -> DeviceDetails {
    let name = invite_id.to_string();
    let Some(kept) = device.get(Kept::Noted, &name) else {
        return DeviceDetails::default();
    };
    match psio::from_pssz::<DeviceDetails>(&kept) {
        Ok(noted) => noted,
        Err(_) => {
            device.delete(Kept::Noted, &name);
            DeviceDetails::default()
        }
    }
}

/// The invite's opened secret WHERE THE INVITE CAN STILL BE USED on this
/// device. `None`: it cannot, having been accepted or rejected here, or being
/// gone or over.
fn usable<D: Device>(device: &mut D, token: &Token) -> Result<Option<Opened>, D::Failed> {
    let noted = noted(device, token.invite_id);
    if noted.accepted || noted.rejected {
        return Ok(None);
    }
    let Some(opened) = opened(device, token)? else {
        return Ok(None);
    };
    if opened.expiry <= device.now() {
        return Ok(None);
    }
    Ok(Some(opened))
}

/// A LINK IS TAKEN IN for the application that called: the invite's id.
/// `None`: the invite cannot be used on this device any more. (What was kept
/// of its secret goes then, and the application keeps the token it had.)
pub fn import<D: Device>(device: &mut D, text: &str) -> Result<Option<u32>, D::Failed> {
    let token = token_of(device, text)?;
    if usable(device, &token)?.is_none() {
        device.delete(Kept::Opened, &token.text);
        return Ok(None);
    }
    let app = device.sender();
    device.set(Kept::Tokens, &app, token.text.as_bytes());
    Ok(Some(token.invite_id))
}

/// THE ACTIVE APPLICATION'S INVITE, where it can still be used: its token
/// and its opened secret. A kept token that cannot be read is no token, and
/// is deleted here.
fn active<D: Device>(device: &mut D) -> Result<Option<(Token, Opened)>, D::Failed> {
    let app = device.active_app();
    let Some(kept) = device.get(Kept::Tokens, &app) else {
        return Ok(None);
    };
    let text = String::from_utf8(kept).ok();
    let Some(token) = text.and_then(|text| token_of(device, &text).ok()) else {
        device.delete(Kept::Tokens, &app);
        return Ok(None);
    };
    Ok(usable(device, &token)?.map(|opened| (token, opened)))
}

/// The id of the active invite. `None`: there is none.
pub fn active_id<D: Device>(device: &mut D) -> Result<Option<u32>, D::Failed> {
    Ok(active(device)?.map(|(token, _)| token.invite_id))
}

/// How many accounts an invite can still create. `None`: the node says that
/// there is no such invite.
fn left<D: Device>(device: &mut D, invite_id: u32) -> Result<Option<u16>, D::Failed> {
    let name = invite_id.to_string();
    let kept = device.get(Kept::Left, &name);
    if let Some(kept) = kept.and_then(|kept| psio::from_pssz::<CurrentDetails>(&kept).ok()) {
        return Ok(Some(kept.num_accounts));
    }

    let Some(num_accounts) = device.read_left(invite_id)? else {
        return Ok(None);
    };
    let kept = CurrentDetails { num_accounts };
    device.set(Kept::Left, &name, &psio::to_pssz(&kept));
    Ok(Some(num_accounts))
}

/// Whether the active invite can still be used to create an account: none
/// was made with it on this device, and it has one left.
pub fn can_create<D: Device>(device: &mut D) -> Result<bool, D::Failed> {
    let Some((token, _)) = active(device)? else {
        return Ok(false);
    };
    if noted(device, token.invite_id).account_created {
        return Ok(false);
    }
    Ok(left(device, token.invite_id)?.is_some_and(|left| left > 0))
}

fn note<D: Device>(device: &mut D, invite_id: u32, what: fn(&mut DeviceDetails)) {
    let mut noted = noted(device, invite_id);
    what(&mut noted);
    device.set(Kept::Noted, &invite_id.to_string(), &psio::to_pssz(&noted));
}

/// This device notes that an account was made with the active invite.
pub fn note_created<D: Device>(device: &mut D) -> Result<(), D::Failed> {
    let (token, _) = active(device)?.ok_or(Refused::NoActiveInvite)?;
    note(device, token.invite_id, |noted| {
        noted.account_created = true
    });
    Ok(())
}

/// This device notes that the active invite was accepted.
pub fn note_accepted<D: Device>(device: &mut D) -> Result<(), D::Failed> {
    let (token, _) = active(device)?.ok_or(Refused::NoActiveInvite)?;
    note(device, token.invite_id, |noted| noted.accepted = true);
    Ok(())
}

/// The private key of the active invite's credential.
pub fn credential_key<D: Device>(device: &mut D) -> Result<String, D::Failed> {
    let (_, opened) = active(device)?.ok_or(Refused::NoActiveInvite)?;
    Ok(opened.private_key)
}

/// The active invite is rejected on this device: what was kept of its secret
/// goes, and the rejection is noted. With no active invite there is nothing
/// to do.
pub fn reject_active<D: Device>(device: &mut D) -> Result<(), D::Failed> {
    let Some((token, _)) = active(device)? else {
        return Ok(());
    };
    device.delete(Kept::Opened, &token.text);
    note(device, token.invite_id, |noted| noted.rejected = true);
    Ok(())
}
