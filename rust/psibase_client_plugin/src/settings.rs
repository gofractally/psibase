//! A person's settings of an app, as ONE typed packed record.
//!
//! An app declares what it keeps as a record (psio's derives) and says
//! under which name it is kept and how many bytes it takes at most
//! ([`Record`]). The two functions here are the only way between the kept
//! bytes and the record: [`get`] and [`set`]. WHERE the bytes are kept, and
//! that they are sealed there, is not here: these are the plain bytes.
//!
//! A RECORD GROWS at its end, by members that are optional (pssz: a reader
//! that does not know a member skips it, and a record without it reads as
//! none). So a build may be handed what a LATER build wrote: [`get`] reads
//! what this build knows and says that there is more ([`Got::later`]).
//! Such a record is shown and NOT WRITTEN BACK, since what this build
//! writes has lost the later build's members. Holding that write is the
//! caller's.

use psio::pssz::{Pssz, PsszError, PsszPack, PsszUnpack};

/// What an app keeps as its settings: a record psio packs.
///
/// THE RULE FOR EVERY RECORD: it declares psio's cap on itself,
/// `#[pssz(max_dynamic_data = N)]`, and [`Record::MOST`] is that `N`. A
/// record that will gain members keeps its packed layout only with a cap
/// declared from its first day, and the cap is the ONE number for its
/// size: psio holds every packed form of the record to it, and [`get`] and
/// [`set`] refuse past it with a value of their own. The record's own
/// test holds the two equal
/// (`psio::pssz::max_encoded_size::<R>() == Some(R::MOST)`).
pub trait Record: PsszPack<Pssz> + PsszUnpack<Pssz> {
    /// The name the record is kept under.
    const NAME: &'static str;
    /// The most plain bytes a record takes, which is its cap: more are
    /// not read ([`get`]) and not written ([`set`]).
    const MOST: usize;
}

/// A record out of the kept bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Got<R> {
    /// What this build knows of it.
    pub record: R,
    /// The bytes hold members this build does not know, of the record or
    /// of a record inside it: a later build wrote them, and `record`
    /// written back would have lost them.
    pub later: bool,
}

/// Why bytes are no record, or a record has no bytes. A caller words it for
/// a person by the value, never by a text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// `bytes` are more than the `most` of the record ([`Record::MOST`]).
    /// From [`get`]: too large to read. (From [`set`] only for a record
    /// whose cap is wider than its most; past its cap psio refuses.)
    TooLarge { bytes: usize, most: usize },
    /// psio's word: the bytes are not the record's packed form, or the
    /// record holds what its declaration does not allow.
    Pssz(PsszError),
}

/// The record in `plain`. More than [`Record::MOST`] bytes are refused
/// BEFORE anything of them is read.
pub fn get<R: Record>(plain: &[u8]) -> Result<Got<R>, Refused> {
    if plain.len() > R::MOST {
        return Err(Refused::TooLarge {
            bytes: plain.len(),
            most: R::MOST,
        });
    }
    let read = psio::pssz::decode_checked::<Pssz, R>(plain).map_err(Refused::Pssz)?;
    Ok(Got {
        record: read.value,
        later: read.has_unknown,
    })
}

/// The plain bytes of `record`: its one packed form, or nothing at all.
///
/// What psio refuses is refused in psio's word ([`Refused::Pssz`]): a
/// record past its cap, and one that holds what its declaration does not
/// allow. THE REASON IS PSIO'S until psio can say why
/// (gofractally/psibase#3111): a caller has its general "could not be
/// saved" for it, and matches no text.
pub fn set<R: Record>(record: &R) -> Result<Vec<u8>, Refused> {
    // (The record is never measured first: psio's size of a record past
    // its cap panics.)
    let plain = psio::try_to_pssz(record).map_err(Refused::Pssz)?;
    if plain.len() > R::MOST {
        return Err(Refused::TooLarge {
            bytes: plain.len(),
            most: R::MOST,
        });
    }
    Ok(plain)
}
