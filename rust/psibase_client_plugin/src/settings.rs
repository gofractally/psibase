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
//!   ([`Record::V`]). Every member after it is optional. It is a record
//!   that may grow: never one declared `definition_will_not_change`,
//!   which has no header to read a `v` behind. (A record that breaks one
//!   of these does not build where it is read or written: [`Record`].)
//! - IT DECLARES PSIO'S CAP on itself, `#[pssz(max_dynamic_data = N)]`,
//!   from its first day. The cap is the ONE number for its size
//!   ([`Record::MOST`]) and the real limit of the whole record. The class
//!   of the cap (up to 255, up to 65,535, more) is the width of the
//!   record's header and of each offset: a cap of another class is
//!   another packed layout.
//!   A CAP IS RAISED ONLY TOGETHER WITH A NEW `v`, AND IS NEVER LOWERED.
//!   Raised WITHIN ITS CLASS, an older build is handed another version's
//!   record and says so of one that fits its own cap
//!   ([`Refused::Version`]); of a longer one it says that it is too
//!   large, since the size is judged before anything is read ([`get`]).
//!   Raised INTO THE NEXT CLASS, an older build does not find the `v`
//!   where it looks (it reads the upper half of the wider header, which
//!   is 0), and it cannot say that the bytes are a newer version's. FROM
//!   TWO BYTES TO FOUR they are never a record to it: psio refuses the
//!   frame, whose first slot it finds even where an odd number is due.
//!   FROM ONE BYTE TO TWO psio refuses nearly all. The record of `v` 3
//!   with the slot of its first optional member alone does make a frame
//!   to the older build, which answers as for version 0's
//!   ([`Refused::Version`]). Lowered, a build would refuse what was
//!   written under the higher cap.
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

use psio::pssz::{Decoded, Pssz, PsszError, PsszPack, PsszUnpack, Shape};

/// What an app keeps as its settings: a record psio packs, under the
/// rules of this module.
///
/// WHAT IS HELD WHERE A RECORD IS READ OR WRITTEN ([`get`], [`set`]), by
/// psio's description of the record's layout: it is a record that may
/// grow, its first member is a `u8`, and every member after it is
/// optional. With [`Record::MOST`] and [`Record::V`] below, a record
/// that breaks one of these DOES NOT BUILD there. These are judged when
/// the function that reads or writes the record is built for it: ONLY A
/// FULL BUILD SHOWS AN UNSOUND RECORD (`cargo build`, `cargo test`), a
/// check without code generation (`cargo check`) does not.
///
/// WHAT IS NOT HELD THERE: that the first member is NAMED `v`, and that
/// [`Record::v`] gives it. The version is read from the first member all
/// the same; where that is this build's and `v()` gives another number,
/// [`get`] answers [`Refused::Version`] with what `v()` gave.
///
/// A first member that is no `u8`, a record that is never to change, and
/// a member after `v` that is not optional: none of the three builds.
///
/// ```compile_fail
/// use psibase_client_plugin::settings::{get, Record};
/// #[derive(psio::PsszPack, psio::PsszUnpack)]
/// #[pssz(max_dynamic_data = 64)]
/// struct Wide {
///     v: u16,
/// }
/// impl Record for Wide {
///     const V: u8 = 1;
///     fn v(&self) -> u8 {
///         self.v as u8
///     }
/// }
/// let _ = get::<Wide>(&[]);
/// ```
///
/// ```compile_fail
/// use psibase_client_plugin::settings::{get, Record};
/// #[derive(psio::PsszPack, psio::PsszUnpack)]
/// #[pssz(max_dynamic_data = 64)]
/// #[psio(definition_will_not_change)]
/// struct Fixed {
///     v: u8,
/// }
/// impl Record for Fixed {
///     const V: u8 = 1;
///     fn v(&self) -> u8 {
///         self.v
///     }
/// }
/// let _ = get::<Fixed>(&[]);
/// ```
///
/// ```compile_fail
/// use psibase_client_plugin::settings::{get, Record};
/// #[derive(psio::PsszPack, psio::PsszUnpack)]
/// #[pssz(max_dynamic_data = 64)]
/// struct Needed {
///     v: u8,
///     always: u8,
/// }
/// impl Record for Needed {
///     const V: u8 = 1;
///     fn v(&self) -> u8 {
///         self.v
///     }
/// }
/// let _ = get::<Needed>(&[]);
/// ```
///
/// The same with the faults taken out builds, and is read:
///
/// ```
/// use psibase_client_plugin::settings::{get, Record};
/// #[derive(psio::PsszPack, psio::PsszUnpack)]
/// #[pssz(max_dynamic_data = 64)]
/// struct Sound {
///     v: u8,
///     later: Option<u8>,
/// }
/// impl Record for Sound {
///     const V: u8 = 1;
///     fn v(&self) -> u8 {
///         self.v
///     }
/// }
/// assert_eq!(get::<Sound>(&[1, 1]).unwrap().shown().later, None);
/// ```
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
/// not compile: its most is the cap it declares, the version its build
/// knows is not 0, and its layout is a settings record's (psio's
/// description of it, `PsszPack::SHAPE`: a record that may grow, a `u8`
/// first, every member after it optional; a record with no member has
/// no first one, and does not build either).
///
/// (A const of the function that is built for the record: an unsound
/// record is an error of the full build, and no error of `cargo check`.)
const fn sound<R: Record>() {
    assert!(
        R::MOST == declared::<R>(),
        "Record::MOST is the declared cap"
    );
    assert!(R::V != 0, "Record::V is never 0");
    let shape = <R as PsszPack<Pssz>>::SHAPE;
    assert!(
        !shape.dwnc,
        "a settings record may grow: it is not definition_will_not_change"
    );
    assert!(
        is_u8(&shape.children[0]),
        "the first member of a settings record is `v: u8`"
    );
    let mut member = 1;
    while member < shape.children.len() {
        assert!(
            shape.children[member].optional,
            "every member of a settings record after `v` is optional"
        );
        member += 1;
    }
}

/// psio's description of a `u8`: the one it names so.
const fn is_u8(shape: &Shape) -> bool {
    let name = shape.name.as_bytes();
    name.len() == 2 && name[0] == b'u' && name[1] == b'8'
}

/// A record out of the kept bytes: what this build knows of it, and
/// whether a later build wrote more.
///
/// TO SHOW it: [`Got::shown`]. TO CHANGE IT AND WRITE IT BACK:
/// [`Got::known`], which gives the record only when nothing of a later
/// build's is in the bytes. What [`set`] takes is a record of the
/// caller's own, and `shown` only lends one: so writing back what was
/// read is A STEP THE CALLER WRITES OUT, `known` or a copy of what was
/// lent. THAT IS NO GUARANTEE: `set(got.shown().clone())` builds for a
/// record that is `Clone`, and writes a record that has lost the later
/// build's members.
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
/// lent, written back as it is.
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
/// caller words it for a person by the value, never by matching a text;
/// there may be more reasons one day.
///
/// As a text (`Display`) it is a few plain words that end a sentence
/// about the settings ("these settings are ...", "they could not be
/// saved: ..."), with its numbers in decimal:
///
/// ```
/// use psibase_client_plugin::settings::Refused;
/// let too_large = Refused::TooLarge { bytes: 70, most: 64 };
/// assert_eq!(too_large.to_string(), "too large (70 bytes; at most 64)");
/// ```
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

impl std::fmt::Display for Refused {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refused::TooLarge { bytes, most } => {
                write!(out, "too large ({bytes} bytes; at most {most})")
            }
            Refused::Version { found, known } if found > known => write!(
                out,
                "written by a newer version ({found}; this one knows {known})"
            ),
            Refused::Version { found, known } => write!(
                out,
                "written by another version ({found}; this one knows {known})"
            ),
            Refused::Pssz(why) => write!(out, "not valid ({why})"),
        }
    }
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

/// The `v` of the record in `plain`, by psio's reader of a record of
/// which only `v` is known. No member after `v` is read; psio's reader
/// does look at every slot after it as an offset, and refuses bytes whose
/// slots are none.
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
/// is read. Then the `v` alone is read, by psio's reader of a record's
/// frame: bytes of another `v` are another build's record
/// ([`Refused::Version`]) WHILE THAT BUILD KEEPS THE RULES OF THIS MODULE,
/// `v` first, the members after it optional, a cap of the same class.
/// Then whatever its members hold does not matter. Bytes that break the
/// frame are psio's to refuse ([`Refused::Pssz`]) whatever stands where
/// the `v` would: `[2, 2, 7]`, to a record whose cap is at most 255, is
/// no record at all, not version 2's. Only bytes of this build's `v` are
/// read as the record, and the record read says the same `v` or is
/// refused as the version it says ([`Record::v`]).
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
    // (The record's own word for its `v`: the same, where `Record::v` gives the first member.)
    if read.value.v() != found {
        return Err(Refused::Version {
            found: read.value.v(),
            known: R::V,
        });
    }
    Ok(Got { read })
}

/// The plain bytes of `record`: its one packed form, or nothing at all.
///
/// THE RECORD IS THE CALLER'S OWN: one it made, or one [`Got::known`]
/// gave it. A record that was read with a later build's members in it is
/// not written back unawares: `known` refuses it, and what
/// [`Got::shown`] lends is not taken here as it is (a caller that copies
/// it has written that step out).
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
/// in its own language) is held to. It is in no wasm module. IT IS PUBLIC
/// IN EVERY NATIVE BUILD of this crate, a test's or not, and [`kept`]
/// WRITES FILES where the environment has `UPDATE_VECTORS`.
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
