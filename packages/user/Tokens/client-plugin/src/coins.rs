//! A TOKEN'S COIN (gofractally/psibase#2848): the picture its issuer
//! REGISTERED for it, as the wallet has it to show.
//!
//! A token's picture is DATA. Its issuer stores a file in the content
//! store and gives the token that file's content id (the token service's
//! `setIcon`; the token's `icon`). NO ISSUER'S CODE IS RUN OR ASKED TO
//! SHOW A TOKEN: the wallet reads the file, and draws.
//!
//! A file that is a png, a jpeg or a webp is drawn by a view as an image
//! from the content store, by its content id. A file that is an SVG
//! DRAWING cannot be drawn from there (the store says no type of a file
//! asked for by its id, and a browser draws no SVG without one), and is
//! not to be shown unchecked. So this module READS the file's bytes,
//! holds them to the allow list (`api::drawing`), and hands a view the
//! checked document, which the view shows only as an image.
//!
//! WHOSE PICTURE IS READ: that of a token the person ACCEPTED, or ISSUES
//! (the caller's to have decided: `live`'s `coins`). Nothing of a token
//! somebody merely sent, or that a link names, is fetched.
//!
//! HOW IT IS READ ([`picture_bytes`], the one place): through the Files
//! app's client plugin, the network's own. Today that plugin hands
//! another app's plugin a file only by its PATH in that app's own folder
//! of an account's files, so the wallet reads `apps/tokens/icons/<token>`
//! of the ISSUER'S files, which is where `set_icon` puts a picture, and
//! takes the bytes only if THEIR CONTENT ID IS THE ONE THE TOKEN HAS:
//! whatever else is at that path is not the token's picture. (A picture
//! an issuer registered by an action of its own, of a file that is not
//! there, is not read: a view draws it from the store if it is an image
//! of another kind. A read by content id is the Files plugin's to add.)
//!
//! WHAT IS READ IS UNTRUSTED, whoever stored it: an issuer can register
//! any file and never pass `set_icon`'s check. The check that counts is
//! here, when a picture is to be SHOWN: a file that begins as a drawing
//! and is not an allowed one is not shown at all, and the person who
//! looks is told nothing (the token has the wallet's own plain disc).
//! What the device keeps is held to the list again each time it is read
//! from there: a row there is the host's to keep, not this plugin's to
//! trust.
//!
//! ONCE, AND NEVER OUT OF DATE: what was read is kept on this device BY
//! THE FILE'S CONTENT ID ([`KeptPicture`]), which names those bytes and
//! no others. A token given another picture has another id (the
//! service's `IconSet` says so, and the token's `icon` with it), so
//! nothing here is ever asked again or forgotten because time passed. No
//! clock anywhere.
//!
//! NOTHING WAITS FOR IT: a list is answered at once from what is had;
//! the reading is a task of its own, and the open queries are answered
//! again when a picture is read (`live::announce_coins`).
//!
//! WHAT IS KEPT: one row a picture ([`KeptPicture`]), and one row that
//! says which are kept, the one kept longest first ([`PictureShelf`]), by
//! which at most `api::coins::MOST_KEPT` are kept: past it the oldest is
//! dropped from the device (it stays shown while this plugin runs). The
//! pictures are public files, the same for everybody, so they are kept
//! for the device and not by account.

use crate::api;
use crate::api::coins::MOST_KEPT;
use crate::api::drawing;
use crate::logic;
use crate::plugin::{files, icon_path};
use psibase_client_plugin::{self as pcp, table, Batch, Error, Result, Table};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use std::cell::RefCell;
use std::collections::BTreeMap;

/// A file's content id as the token service holds it: the 36 bytes.
pub type Id = Vec<u8>;

/// What a kept picture is.
pub mod kind {
    /// An allowed drawing: `svg` is the document.
    pub const DRAWING: u8 = 1;
    /// Not a drawing (it does not begin as one): an image of another
    /// kind, or nothing a view can draw. A view asks the store for it.
    pub const IMAGE: u8 = 2;
}

/// What the wallet knows of one file of the content store, kept on this
/// device by the file's content id.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct KeptPicture {
    /// The file's content id: the row's key.
    pub id: Id,
    /// [`kind::DRAWING`] or [`kind::IMAGE`].
    pub kind: u8,
    /// The drawing, as `drawing::allowed` passed it; empty for an image.
    pub svg: String,
}
table!(KeptPicture, persistent, Vec<u8>, |row| row.id.clone());

/// The pictures kept on this device, the one kept longest first: what
/// bounds them ([`MOST_KEPT`]). One row.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct PictureShelf {
    /// Always 0: the row's key.
    pub key: u8,
    pub ids: Vec<Id>,
}
table!(PictureShelf, persistent, u8, |row| row.key);

/// A token a view shows a coin of, and what of its picture may be read.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Wanted {
    pub token: u32,
    /// The content id of the token's picture (36 bytes); EMPTY where the
    /// token has none, or its picture is not to be fetched for this
    /// person (the module's head).
    pub icon: Id,
    /// The token's issuer as an account's files are addressed: its
    /// spelling. Empty: the host has none, and nothing is read by path.
    pub issuer: String,
}

/// Whether an account's text is one its files are addressed by: its
/// spelling. (A hashed account whose spelling the host has not is the `#`
/// text of its number.)
pub fn addressed(account: &str) -> bool {
    !account.is_empty() && !account.starts_with('#')
}

/// What this plugin knows of a file since it started.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Had {
    /// It is being read, once.
    Reading,
    /// An allowed drawing.
    Drawing(String),
    /// Not a drawing.
    Image,
    /// It begins as a drawing and is not an allowed one: never shown.
    /// (Not kept on the device: a later version of the list is asked
    /// once more.)
    Refused,
    /// It could not be read (nothing at the path, another file there, a
    /// failure): not asked again while this plugin runs.
    Unread,
}

thread_local! {
    /// By content id. A file that is not here was not looked for yet.
    static SEEN: RefCell<BTreeMap<Id, Had>> = const { RefCell::new(BTreeMap::new()) };
}

/// Nothing was looked for yet: a module as new.
pub fn as_new() {
    SEEN.with(|seen| seen.borrow_mut().clear());
}

fn seen(id: &Id) -> Option<Had> {
    SEEN.with(|seen| seen.borrow().get(id).cloned())
}

fn see(id: &Id, had: Had) {
    SEEN.with(|seen| seen.borrow_mut().insert(id.clone(), had));
}

/// THE COINS OF THESE TOKENS, as far as they are had: at once, from what
/// this plugin holds and what is kept on the device, one for each of
/// `wanted` in that order. A picture that is had nowhere is read, ONCE,
/// by a task of its own: nothing here waits for it, and the open queries
/// are answered again when it is read (`live::announce_coins`).
pub async fn shown(wanted: &[Wanted]) -> Result<Vec<api::ShownCoin>> {
    let mut out = Vec::with_capacity(wanted.len());
    for want in wanted {
        let mut coin = api::ShownCoin {
            token: want.token,
            ..api::ShownCoin::default()
        };
        if !want.icon.is_empty() {
            match had(want).await? {
                Had::Drawing(svg) => coin.svg = svg,
                // (While it is read, and where it cannot be: a view asks
                // the store, as it did before there were drawings; what
                // is no image there draws nothing.)
                Had::Image | Had::Reading | Had::Unread => coin.image = true,
                Had::Refused => {}
            }
        }
        out.push(coin);
    }
    Ok(out)
}

/// One picture as far as it is had: what this plugin holds of it, else
/// what the device keeps; and where neither has it, it is read, once, by
/// a task of its own.
async fn had(want: &Wanted) -> Result<Had> {
    if let Some(known) = seen(&want.icon) {
        return Ok(known);
    }
    let kept = Table::<KeptPicture>::new().get(&want.icon).await?;
    // (Another query may have looked while the device answered.)
    if let Some(known) = seen(&want.icon) {
        return Ok(known);
    }
    let known = match kept {
        // (Held to the list again: the module's head.)
        Some(row) if row.kind == kind::DRAWING => match drawing::allowed(&row.svg) {
            Ok(()) => Had::Drawing(row.svg),
            Err(_) => Had::Refused,
        },
        Some(row) if row.kind == kind::IMAGE => Had::Image,
        _ => Had::Reading,
    };
    see(&want.icon, known.clone());
    if known == Had::Reading {
        pcp::spawn(read_in(want.clone()));
    }
    Ok(known)
}

/// What a file of these bytes is: an allowed drawing, a drawing that is
/// not allowed, or no drawing.
fn told(bytes: &[u8]) -> Had {
    if !drawing::begins(bytes) {
        return Had::Image;
    }
    match drawing::read(bytes) {
        Ok(svg) => Had::Drawing(svg.to_string()),
        Err(_) => Had::Refused,
    }
}

/// Reads one picture and keeps what it is. A failure of any kind is "not
/// read": it stays so while this plugin runs.
async fn read_in(want: Wanted) -> Result<()> {
    let had = match picture_bytes(&want).await {
        Ok(Some(bytes)) => told(&bytes),
        _ => Had::Unread,
    };
    let kept = match &had {
        Had::Drawing(svg) => Some((kind::DRAWING, svg.clone())),
        Had::Image => Some((kind::IMAGE, String::new())),
        _ => None,
    };
    if let Some((kind, svg)) = kept {
        // (A device that cannot keep it still shows it while this
        // plugin runs.)
        let _ = keep(&KeptPicture {
            id: want.icon.clone(),
            kind,
            svg,
        })
        .await;
    }
    // (Where it is an image, or was not read, what a view was told while
    // it was read stands: nobody is answered again for it.)
    let changed = matches!(had, Had::Drawing(_) | Had::Refused);
    see(&want.icon, had);
    if changed {
        crate::live::announce_coins();
    }
    Ok(())
}

/// THE BYTES OF A TOKEN'S REGISTERED PICTURE, or none: the one place
/// that says how they are read (the module's head). The file at the
/// token's path in the wallet's folder of its issuer's files, where it
/// is at most the token service's size of an icon AND ITS CONTENT ID IS
/// THE TOKEN'S `icon`; anything else there is not the token's picture.
async fn picture_bytes(want: &Wanted) -> Result<Option<Vec<u8>>> {
    if !addressed(&want.issuer) {
        return Ok(None);
    }
    let Some(bytes) = files()
        .app_read_of(want.issuer.clone(), icon_path(want.token))
        .await?
    else {
        return Ok(None);
    };
    // (Its size before anything is made of it.)
    if bytes.is_empty() || bytes.len() > logic::MAX_ICON_SIZE {
        return Ok(None);
    }
    Ok((logic::icon_handle(&bytes).as_slice() == want.icon.as_slice()).then_some(bytes))
}

/// The shelf with `id` put last, and what is past [`MOST_KEPT`] taken
/// from its front: the shelf, and the ids given up.
pub fn shelved(mut ids: Vec<Id>, id: &Id) -> (Vec<Id>, Vec<Id>) {
    ids.retain(|kept| kept != id);
    ids.push(id.clone());
    let over = ids.len().saturating_sub(MOST_KEPT);
    let dropped = ids.drain(..over).collect();
    (ids, dropped)
}

/// Keeps one picture on the device, and gives up the oldest past the
/// bound: all in one write, made only if nobody else wrote the shelf
/// since it was read (another page of the same wallet).
async fn keep(picture: &KeptPicture) -> Result<()> {
    let shelves = Table::<PictureShelf>::new();
    for _ in 0..4 {
        let was = shelves.get(&0).await?;
        let (ids, dropped) = shelved(
            was.as_ref()
                .map(|shelf| shelf.ids.clone())
                .unwrap_or_default(),
            &picture.id,
        );
        let mut batch = Batch::new()
            .put_if(&PictureShelf { key: 0, ids }, was.as_ref())
            .put(picture);
        for old in &dropped {
            batch = batch.erase::<KeptPicture>(old);
        }
        if batch.commit().await? {
            return Ok(());
        }
    }
    Err(Error::new(
        "the pictures kept on this device were changed elsewhere at the same moment",
    ))
}

/// WHAT A PERSON MAY UPLOAD AS AN ICON THAT IS A DRAWING (`set_icon`
/// with the type `image/svg+xml`): not empty, text, and an allowed
/// drawing. The rule it breaks is said to the issuer, and nothing is
/// stored.
pub fn check_drawing(image: &[u8]) -> Result<()> {
    if image.is_empty() {
        return Err(crate::errors::ErrorType::IconEmpty.into());
    }
    drawing::read(image).map(|_| ()).map_err(Error::new)
}

/// What an upload of a type the wallet does not take is told.
pub fn not_an_icon_type(mime: &str) -> String {
    format!("An icon is a PNG, JPEG or WebP image or an SVG drawing, not {mime}")
}
