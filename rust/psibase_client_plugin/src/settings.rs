//! A person's settings of an app, as ONE typed packed record.
//!
//! An app declares what it keeps as a record (psio's derives) and says
//! which version of it this build knows ([`Record`]). The two functions
//! here are the only way between the kept bytes and the record: [`get`]
//! and [`set`]. WHERE the bytes are kept, and that they are sealed there,
//! is not here: these are the plain bytes.
//!
//! THE RULES FOR EVERY RECORD:
//! - ITS FIRST MEMBER IS `v: u8`, the version of what the members MEAN
//!   ([`Record::V`]). Every member after it is optional.
//! - IT DECLARES PSIO'S CAP on itself, `#[pssz(max_dynamic_data = N)]`,
//!   from its first day: the cap fixes its packed layout for good and is
//!   the ONE number for its size ([`Record::MOST`]).
//! - IT GROWS AT ITS END, by members that are optional (pssz: a reader
//!   that does not know a member skips it, and a record without it reads
//!   as none). So a build may be handed what a LATER build wrote: [`get`]
//!   reads what this build knows and says that there is more
//!   ([`Got::later`]). Such a record is shown and NOT WRITTEN BACK, since
//!   what this build writes has lost the later build's members
//!   ([`Got::known`]). `v` stays as it is.
//! - A NEW CASE OF AN ENUM OR A VARIANT NEEDS A NEW `v`. A case is no
//!   member: a build that does not know it cannot skip it, and the bytes
//!   are no record to that build. With a new `v` the older build answers
//!   [`Refused::Version`], which a caller can word for a person ("these
//!   settings were written by a newer version"); with the same `v` it
//!   could only answer psio's refusal, as for bytes that are damaged.
//!   The same holds for anything else that changes what a member means.

use psio::pssz::{Decoded, Pssz, PsszError, PsszPack, PsszUnpack};

/// What an app keeps as its settings: a record psio packs, under the
/// rules of this module.
pub trait Record: PsszPack<Pssz> + PsszUnpack<Pssz> {
    /// The most plain bytes a record takes: THE CAP IT DECLARES, as psio
    /// has it. It is written in ONE place, the record's
    /// `#[pssz(max_dynamic_data = N)]`: an impl leaves this alone. More
    /// bytes are not read ([`get`]), and psio writes no more ([`set`]).
    ///
    /// (Not the largest packed form of today's members, which may be far
    /// less: a later build's record, with members this build does not
    /// know, is read up to the cap and shown.)
    ///
    /// A record that declares no cap does not compile where it is read or
    /// written (the first example writes one), and neither does one whose
    /// impl writes another number here (the second reads one). The record
    /// of [`Got`]'s example is the same with its cap, and compiles.
    ///
    /// ```compile_fail
    /// use psibase_client_plugin::settings::{set, Record};
    /// #[derive(psio::PsszPack, psio::PsszUnpack)]
    /// struct NoCap {
    ///     v: u8,
    /// }
    /// impl Record for NoCap {
    ///     const V: u8 = 1;
    ///     fn v(&self) -> u8 {
    ///         self.v
    ///     }
    /// }
    /// let _ = set(NoCap { v: 1 });
    /// ```
    ///
    /// ```compile_fail
    /// use psibase_client_plugin::settings::{get, Record};
    /// #[derive(psio::PsszPack, psio::PsszUnpack)]
    /// #[pssz(max_dynamic_data = 64)]
    /// struct Another {
    ///     v: u8,
    /// }
    /// impl Record for Another {
    ///     const MOST: usize = 65;
    ///     const V: u8 = 1;
    ///     fn v(&self) -> u8 {
    ///         self.v
    ///     }
    /// }
    /// let _ = get::<Another>(&[]);
    /// ```
    const MOST: usize = declared::<Self>();
    /// The version of what the members mean that THIS BUILD knows. NEVER
    /// 0: that is the `v` of a record a derived `Default` makes, which is
    /// no version's and is never written. A record whose impl says 0 does
    /// not compile where it is read or written:
    ///
    /// ```compile_fail
    /// use psibase_client_plugin::settings::{set, Record};
    /// #[derive(Default, psio::PsszPack, psio::PsszUnpack)]
    /// #[pssz(max_dynamic_data = 64)]
    /// struct Zero {
    ///     v: u8,
    /// }
    /// impl Record for Zero {
    ///     const V: u8 = 0;
    ///     fn v(&self) -> u8 {
    ///         self.v
    ///     }
    /// }
    /// let _ = set(Zero::default());
    /// ```
    const V: u8;
    /// The record's `v`: its first member.
    fn v(&self) -> u8;
}

/// The cap `R` declares to psio.
const fn declared<R: PsszPack<Pssz> + ?Sized>() -> usize {
    match R::MAX_DYNAMIC_DATA {
        Some(cap) => cap,
        None => panic!("a settings record declares its cap: #[pssz(max_dynamic_data = N)]"),
    }
}

/// What holds for every record where it is read or written, or that does
/// not compile: its most is the cap it declares, and the version its build
/// knows is not 0.
const fn sound<R: Record>() {
    assert!(
        R::MOST == declared::<R>(),
        "Record::MOST is the declared cap"
    );
    assert!(R::V != 0, "Record::V is never 0");
}

/// A record out of the kept bytes: what this build knows of it, and
/// whether a later build wrote more.
///
/// TO SHOW it: [`Got::shown`]. TO CHANGE IT AND WRITE IT BACK:
/// [`Got::known`], which gives the record only when nothing of a later
/// build's is in the bytes. There is no other way to the record: what
/// [`set`] takes is a record of the caller's own, and `shown` lends one.
///
/// ```
/// use psibase_client_plugin::settings::{get, set, Record};
/// #[derive(psio::PsszPack, psio::PsszUnpack)]
/// #[pssz(max_dynamic_data = 64)]
/// struct Kept {
///     v: u8,
/// }
/// impl Record for Kept {
///     const V: u8 = 1;
///     fn v(&self) -> u8 {
///         self.v
///     }
/// }
/// let got = get::<Kept>(&[1, 1]).unwrap();
/// assert_eq!((got.shown().v, got.later()), (1, false));
/// let record = got.known().unwrap();
/// assert_eq!(set(record).unwrap(), [1, 1]);
/// ```
///
/// And what does not compile, with the same record: the one that was
/// lent, written back.
///
/// ```compile_fail
/// use psibase_client_plugin::settings::{get, set, Record};
/// #[derive(psio::PsszPack, psio::PsszUnpack)]
/// #[pssz(max_dynamic_data = 64)]
/// struct Kept {
///     v: u8,
/// }
/// impl Record for Kept {
///     const V: u8 = 1;
///     fn v(&self) -> u8 {
///         self.v
///     }
/// }
/// let got = get::<Kept>(&[1, 1]).unwrap();
/// let _ = set(got.shown());
/// ```
#[derive(Debug, Clone)]
pub struct Got<R> {
    read: Decoded<R>,
}

/// The bytes hold members this build does not know: a later build wrote
/// them, and the record written back by this build would have lost them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Later;

impl<R> Got<R> {
    /// What this build knows of the record, to show.
    pub fn shown(&self) -> &R {
        &self.read.value
    }

    /// The bytes hold members this build does not know, of the record or
    /// of a record inside it.
    pub fn later(&self) -> bool {
        self.read.has_unknown
    }

    /// The record, to change and to write back with [`set`]: only where
    /// the bytes hold nothing but what this build knows (psio's
    /// `Decoded::into_known`).
    pub fn known(self) -> Result<R, Later> {
        self.read.into_known().map_err(|_| Later)
    }
}

/// Why bytes are no record of this build's, or a record has no bytes. A
/// caller words it for a person by the value, never by a text; there may
/// be more reasons one day.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum Refused {
    /// `bytes` are more than the `most` of the record ([`Record::MOST`]):
    /// too large to read.
    TooLarge { bytes: usize, most: usize },
    /// The record's `v` is `found`, and this build knows `known`
    /// ([`Record::V`]): another build's record, which this one neither
    /// reads nor writes.
    Version { found: u8, known: u8 },
    /// psio's word: the bytes are not the record's packed form, or the
    /// record holds what its declaration does not allow.
    Pssz(PsszError),
}

/// A settings record of which only its first member is known, for each
/// width psio gives a record's header (by the class of its cap): how the
/// `v` of bytes is read where the rest may be another build's.
#[derive(PsszPack, PsszUnpack)]
#[pssz(max_dynamic_data = 255)]
struct Head1 {
    v: u8,
}
#[derive(PsszPack, PsszUnpack)]
#[pssz(max_dynamic_data = 65535)]
struct Head2 {
    v: u8,
}
#[derive(PsszPack, PsszUnpack)]
#[pssz(max_dynamic_data = 4294967295)]
struct Head4 {
    v: u8,
}

/// The `v` of the record in `plain`, by psio's reader of a record's first
/// member: nothing after it is read.
fn v_of<R: Record>(plain: &[u8]) -> Result<u8, PsszError> {
    match psio::pssz::auto_pssz_width::<R>() {
        1 => psio::from_pssz::<Head1>(plain).map(|head| head.v),
        2 => psio::from_pssz::<Head2>(plain).map(|head| head.v),
        _ => psio::from_pssz::<Head4>(plain).map(|head| head.v),
    }
}

/// The record in `plain`.
///
/// More than [`Record::MOST`] bytes are refused BEFORE anything of them
/// is read. Then the `v` alone is read: bytes of another `v` are another
/// build's record ([`Refused::Version`]), whatever else they hold. Only
/// bytes of this build's `v` are read as the record.
pub fn get<R: Record>(plain: &[u8]) -> Result<Got<R>, Refused> {
    const { sound::<R>() };
    if plain.len() > R::MOST {
        return Err(Refused::TooLarge {
            bytes: plain.len(),
            most: R::MOST,
        });
    }
    let found = v_of::<R>(plain).map_err(Refused::Pssz)?;
    if found != R::V {
        return Err(Refused::Version { found, known: R::V });
    }
    let read = psio::pssz::decode_checked::<Pssz, R>(plain).map_err(Refused::Pssz)?;
    Ok(Got { read })
}

/// The plain bytes of `record`: its one packed form, or nothing at all.
///
/// THE RECORD IS THE CALLER'S OWN: one it made, or one [`Got::known`]
/// gave it. A record that was read with a later build's members in it is
/// never written back: `known` refuses it, and what [`Got::shown`] lends
/// is not taken here.
///
/// A record whose `v` is not [`Record::V`] is refused
/// ([`Refused::Version`]). What psio refuses is refused in psio's word
/// ([`Refused::Pssz`]): a record past its cap, and one that holds what its
/// declaration does not allow. THE REASON IS PSIO'S until psio can say why
/// (gofractally/psibase#3111): a caller has its general "could not be
/// saved" for it, and matches no text.
pub fn set<R: Record>(record: R) -> Result<Vec<u8>, Refused> {
    const { sound::<R>() };
    if record.v() != R::V {
        return Err(Refused::Version {
            found: record.v(),
            known: R::V,
        });
    }
    // (The record is never measured first: psio's size of a record past
    // its cap panics.)
    psio::try_to_pssz(&record).map_err(Refused::Pssz)
}

/// FOR A RECORD'S OWN TESTS: the files beside an app's crate that hold its
/// record's written forms, which the app's page (the record declared again
/// in its own language) is held to. A native build only: nothing of this
/// is in a module that is shipped.
#[cfg(not(target_arch = "wasm32"))]
pub mod testing {
    use super::{set, Record};
    use psio::json::JsonText;
    use psio::pssz::schema_ir::ToPsszSchema;
    use psio::pssz::{Pssz, PsszPack};

    /// One line of a vectors file for a record this build writes: its
    /// `name`, the record as psio's I-JSON, and its plain bytes ([`set`])
    /// in hex, with one space between.
    #[track_caller]
    pub fn line<R: Record + JsonText>(name: &str, record: R) -> String {
        let text = psio::to_ijson(&record);
        match set(record) {
            Ok(plain) => format!("{name} {text} {}\n", psio::hex::to_hex(plain)),
            Err(refused) => panic!("{name} is no record: {refused:?}"),
        }
    }

    /// One line for what ANOTHER DECLARATION wrote (a later build's record,
    /// as a test declares it): psio's text and bytes of it, as they are.
    pub fn line_of<T: PsszPack<Pssz> + JsonText>(name: &str, value: &T) -> String {
        let plain = psio::to_pssz(value);
        format!(
            "{name} {} {}\n",
            psio::to_ijson(value),
            psio::hex::to_hex(plain)
        )
    }

    /// psio's schema of a record, as its JSON on one line.
    #[track_caller]
    pub fn schema<R: Record + ToPsszSchema>() -> String {
        match psio::pssz::schema_ir::schema_for::<R>() {
            Ok((schema, _)) => format!("{}\n", psio::to_json(&schema)),
            Err(error) => panic!("the record has no schema: {error:?}"),
        }
    }

    /// Holds the file at `path` to `now`: written again where the
    /// environment has `UPDATE_VECTORS` (a change of the record that is
    /// meant), and compared always.
    #[track_caller]
    pub fn kept(path: &str, now: &str) {
        held(path, now, std::env::var_os("UPDATE_VECTORS").is_some())
    }

    /// [`kept`], with the word of the environment given.
    #[track_caller]
    pub fn held(path: &str, now: &str, written_again: bool) {
        if written_again {
            if let Err(error) = std::fs::write(path, now) {
                panic!("{path} is not written: {error}");
            }
        }
        assert_eq!(
            std::fs::read_to_string(path).unwrap_or_default(),
            now,
            "{path}: run once with UPDATE_VECTORS=1 if the change is meant"
        );
    }
}
