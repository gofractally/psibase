//! AN APP'S MESSAGE SCHEMA: what it sends to itself on another device or
//! another account, outside the chain's actions and events (which the
//! service's own schema covers): through the peer introducer (`dock.peer`),
//! a mailbox on the chain, a WebRTC data channel.
//!
//! An app declares its message types ONCE ([`messages!`](crate::messages)):
//! each a name, a pssz type, and whether it is SEALED (its body is the
//! app's sealed container: nothing outside the two ends reads its content)
//! or CLEAR (anybody who carries it can read it). From that one declaration
//! come:
//!
//! - the PUBLISHED SCHEMA ([`MessageSchema`]): `{ app, version, messages:
//!   [{ name, sealed, inside, schema }], calls: [{ name, request, reply }] }`, packed (pssz) and served by the
//!   app's site at [`SCHEMA_PATH`]. Each type's `schema` is psio's own
//!   schema of the Rust type, so a reader that has never seen the app's code
//!   decodes a body ([`describe`]);
//! - the ONE ENVELOPE every carrier carries ([`MessageEnvelope`]):
//!   `{ app, type, version, sealed, body, id? }`;
//! - packing and opening it, typed ([`Messages::pack`], [`Messages::open`]),
//!   with the rule checked both ways: a type declared sealed whose envelope
//!   does not say sealed is refused, and so is a clear one that says sealed.
//!
//! The dock makes the same check on the envelope's header, and never reads a
//! body (Home `ui/src/peer-schema.ts`).
//!
//! VERSIONS. An app's schema has one number. A new version ADDS: a new type
//! is one more name; a type that exists changes only as pssz lets an older
//! reader keep reading it (a trailing optional member, an alternative at the
//! end of a variant). So a receiver handed a higher version than its own
//! reads a type it knows by its own definition, and refuses a name it does
//! not know ([`MessageError::UnknownType`]).
//!
//! TYPES ARE THE BASE; A CALL IS AN OPTIONAL PAIRING of two of them (a
//! request and its one reply, matched by the envelope's `id`), declared in
//! the same schema and kept in a module of its own
//! ([`crate::message_calls`]): nothing here needs it, and a schema with no
//! `calls` is only types.

use psio::pssz::schema_ir::{Schema, SchemaBuilder};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

/// Where an app's site serves its packed [`MessageSchema`].
pub const SCHEMA_PATH: &str = "/message-schema";
/// The most bytes of a type's name, and of an app's.
pub const MAX_NAME: usize = 32;
/// The most types of one schema.
pub const MAX_TYPES: usize = 256;

/// What every carrier carries.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    psio::PsszView,
    ToPsszSchema,
    JsonText,
)]
pub struct MessageEnvelope {
    /// The app whose schema names `type`: its account's name.
    #[psio(max = 32)]
    pub app: String,
    /// The name of the body's type in that schema.
    #[psio(max = 32)]
    pub r#type: String,
    /// The version of the schema the sender packed it by.
    pub version: u32,
    /// Whether the body is the app's sealed container.
    pub sealed: bool,
    /// The pssz of the type. Read by the two ends only.
    pub body: Vec<u8>,
    /// None: a message, one way, good on any carrier. Some: one half of a
    /// CALL ([`crate::message_calls`]): the number its request chose, which
    /// its reply repeats. Live carriers only.
    pub id: Option<u64>,
}

/// One type of a published schema.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct MessageType {
    #[psio(max = 32)]
    pub name: String,
    /// The body is the app's sealed container.
    pub sealed: bool,
    /// Empty: a type an envelope names. Otherwise this is what the sealed
    /// type of that name holds once opened: never named by an envelope.
    #[psio(max = 32)]
    pub inside: String,
    /// The pssz of psio's schema (`psio::pssz::schema_ir::Schema`) of the
    /// type, which is its entry `message.<name>`.
    pub schema: Vec<u8>,
}

/// What an app publishes at [`SCHEMA_PATH`].
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct MessageSchema {
    #[psio(max = 32)]
    pub app: String,
    pub version: u32,
    #[psio(max = 256)]
    pub messages: Vec<MessageType>,
    /// The declared pairings of two of `messages`: a request and its reply
    /// ([`crate::message_calls`]). A schema with none is only types.
    #[psio(max = 64)]
    pub calls: Vec<MessageCall>,
}

/// A call: a request that is answered by ONE reply, both of them types of
/// `messages`, on a live carrier only (never a mailbox).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct MessageCall {
    #[psio(max = 32)]
    pub name: String,
    #[psio(max = 32)]
    pub request: String,
    #[psio(max = 32)]
    pub reply: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MessageError {
    /// Not an envelope, or one with no app, no type or version 0.
    BadEnvelope,
    /// An envelope of another app.
    WrongApp,
    /// The schema has no type of this name that an envelope may name.
    UnknownType(String),
    /// A type declared sealed, in an envelope that does not say sealed.
    SealedSentClear(String),
    /// A type declared clear, in an envelope that says sealed.
    ClearClaimsSealed(String),
    /// A body over its type's maximum.
    TooLarge(String),
    /// A body that is not its type.
    Malformed(String),
    /// A correlation id on a type that is no call's request or reply, or
    /// a call's half where no call may go (a mailbox).
    NotACall(String),
}

impl std::fmt::Display for MessageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MessageError::BadEnvelope => write!(f, "not a message envelope"),
            MessageError::WrongApp => write!(f, "an envelope of another app"),
            MessageError::UnknownType(name) => {
                write!(f, "no message type \"{name}\" in the schema")
            }
            MessageError::SealedSentClear(name) => {
                write!(f, "\"{name}\" is a sealed type and was sent clear")
            }
            MessageError::ClearClaimsSealed(name) => {
                write!(f, "\"{name}\" is a clear type and claims to be sealed")
            }
            MessageError::TooLarge(name) => write!(f, "a \"{name}\" over its maximum"),
            MessageError::Malformed(name) => write!(f, "not a \"{name}\""),
            MessageError::NotACall(name) => {
                write!(f, "\"{name}\" with a call's id where no call goes")
            }
        }
    }
}

/// One declared type, as [`messages!`](crate::messages) writes it down.
pub struct Declared {
    pub name: &'static str,
    pub sealed: bool,
    pub inside: &'static str,
    /// The most bytes of its body.
    pub max: usize,
    #[doc(hidden)]
    pub insert: fn(&mut SchemaBuilder, &str) -> Result<(), String>,
    #[doc(hidden)]
    pub valid: fn(&[u8]) -> bool,
}

#[doc(hidden)]
pub fn insert<T: psio::pssz::schema_ir::ToPsszSchema>(
    builder: &mut SchemaBuilder,
    name: &str,
) -> Result<(), String> {
    builder
        .insert_named::<T>(name)
        .map(|_| ())
        .map_err(|error| error.to_string())
}

#[doc(hidden)]
pub fn valid<
    T: psio::pssz::PsszPack<psio::pssz::Pssz> + psio::pssz::PsszUnpack<psio::pssz::Pssz>,
>(
    bytes: &[u8],
) -> bool {
    psio::from_pssz::<T>(bytes).is_ok()
}

#[doc(hidden)]
pub fn to_body<T: psio::pssz::PsszPack<psio::pssz::Pssz>>(
    name: &str,
    value: &T,
) -> Result<Vec<u8>, MessageError> {
    psio::try_to_pssz(value).map_err(|_| MessageError::Malformed(name.to_string()))
}

#[doc(hidden)]
pub fn from_body<
    T: psio::pssz::PsszPack<psio::pssz::Pssz> + psio::pssz::PsszUnpack<psio::pssz::Pssz>,
>(
    name: &str,
    body: &[u8],
) -> Result<T, MessageError> {
    psio::from_pssz::<T>(body).map_err(|_| MessageError::Malformed(name.to_string()))
}

/// The name of a type's entry in its own schema.
pub fn entry(name: &str) -> String {
    format!("message.{name}")
}

/// A carrier can route a message without copying the packed body. The
/// envelope is validated here, and the receiving app checks the body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MessageView<'a> {
    pub app: &'a str,
    pub r#type: &'a str,
    pub version: u32,
    pub sealed: bool,
    pub body: &'a [u8],
    pub id: Option<u64>,
}

/// Borrow a checked envelope and its still-packed body.
pub fn view_envelope(bytes: &[u8]) -> Result<MessageView<'_>, MessageError> {
    let view =
        psio::PsszView::<MessageEnvelope>::new(bytes).map_err(|_| MessageError::BadEnvelope)?;
    let envelope = MessageView {
        app: view.app().view().map_err(|_| MessageError::BadEnvelope)?,
        r#type: view
            .r#type()
            .view()
            .map_err(|_| MessageError::BadEnvelope)?,
        version: view.version().get(),
        sealed: view.sealed().get(),
        body: view.body().bytes(),
        id: view.id().get().map(|id| id.get()),
    };
    if envelope.app.is_empty() || envelope.r#type.is_empty() || envelope.version == 0 {
        return Err(MessageError::BadEnvelope);
    }
    Ok(envelope)
}

/// Materialize a checked envelope. Use [`view_envelope`] for routing.
pub fn open_envelope(bytes: &[u8]) -> Result<MessageEnvelope, MessageError> {
    let envelope = view_envelope(bytes)?;
    Ok(MessageEnvelope {
        app: envelope.app.to_owned(),
        r#type: envelope.r#type.to_owned(),
        version: envelope.version,
        sealed: envelope.sealed,
        body: envelope.body.to_vec(),
        id: envelope.id,
    })
}

/// The bytes an envelope adds to a body of its type.
pub fn overhead(app: &str, name: &str) -> usize {
    psio::to_pssz(&MessageEnvelope {
        app: app.into(),
        r#type: name.into(),
        version: 1,
        sealed: false,
        body: Vec::new(),
        id: None,
    })
    .len()
}

/// An app's message types: made by [`messages!`](crate::messages).
pub trait Messages: Sized {
    const APP: &'static str;
    const VERSION: u32;
    /// Every type, those an envelope names first, in the order declared.
    fn declared() -> &'static [Declared];
    /// The declared calls: `(name, request, reply)`.
    fn calls() -> &'static [(&'static str, &'static str, &'static str)];
    /// The name of this message's type.
    fn name(&self) -> &'static str;
    #[doc(hidden)]
    fn body(&self) -> Result<Vec<u8>, MessageError>;
    #[doc(hidden)]
    fn decode(name: &str, body: &[u8]) -> Result<Self, MessageError>;

    /// The type of this name that an envelope may name.
    fn find(name: &str) -> Option<&'static Declared> {
        Self::declared()
            .iter()
            .find(|declared| declared.inside.is_empty() && declared.name == name)
    }

    /// The published schema, from the Rust types.
    fn schema() -> MessageSchema {
        let types = Self::declared()
            .iter()
            .map(|declared| {
                let mut builder = SchemaBuilder::new();
                if let Err(error) = (declared.insert)(&mut builder, &entry(declared.name)) {
                    panic!("message schema: {}: {error}", declared.name);
                }
                MessageType {
                    name: declared.name.into(),
                    sealed: declared.sealed,
                    inside: declared.inside.into(),
                    schema: psio::to_pssz(&builder.finish()),
                }
            })
            .collect();
        let calls = Self::calls()
            .iter()
            .map(|(name, request, reply)| MessageCall {
                name: (*name).into(),
                request: (*request).into(),
                reply: (*reply).into(),
            })
            .collect();
        let schema = MessageSchema {
            app: Self::APP.into(),
            version: Self::VERSION,
            messages: types,
            calls,
        };
        if let Err(error) = crate::message_calls::well_formed(&schema) {
            panic!("message schema: {error}");
        }
        schema
    }

    /// The packed schema: the bytes the app's site serves at [`SCHEMA_PATH`].
    fn published() -> Vec<u8> {
        psio::to_pssz(&Self::schema())
    }

    /// The envelope of this message.
    fn pack(&self) -> Result<Vec<u8>, MessageError> {
        Self::wrap(self.name(), self.body()?, None)
    }

    /// The envelope of this message as one half of a call (`id`: the
    /// request's number). Refused for a type that is no call's half.
    fn pack_call(&self, id: u64) -> Result<Vec<u8>, MessageError> {
        Self::wrap(self.name(), self.body()?, Some(id))
    }

    /// The envelope of a body that is already packed (`name`'s type, which
    /// is checked): the sealed flag is the declaration's.
    fn wrap(name: &str, body: Vec<u8>, id: Option<u64>) -> Result<Vec<u8>, MessageError> {
        let declared =
            Self::find(name).ok_or_else(|| MessageError::UnknownType(name.to_string()))?;
        if body.len() > declared.max {
            return Err(MessageError::TooLarge(name.to_string()));
        }
        if !(declared.valid)(&body) {
            return Err(MessageError::Malformed(name.to_string()));
        }
        if id.is_some()
            && !Self::calls()
                .iter()
                .any(|(_, request, reply)| *request == name || *reply == name)
        {
            return Err(MessageError::NotACall(name.to_string()));
        }
        psio::try_to_pssz(&MessageEnvelope {
            app: Self::APP.into(),
            r#type: name.into(),
            version: Self::VERSION,
            sealed: declared.sealed,
            body,
            id,
        })
        .map_err(|_| MessageError::BadEnvelope)
    }

    /// Checks an envelope's header against the declarations: this app's, a
    /// type of the schema, sealed exactly where declared, within its
    /// maximum.
    fn check(envelope: &MessageEnvelope) -> Result<&'static Declared, MessageError> {
        Self::check_view(MessageView {
            app: &envelope.app,
            r#type: &envelope.r#type,
            version: envelope.version,
            sealed: envelope.sealed,
            body: &envelope.body,
            id: envelope.id,
        })
    }

    /// The same checks on a borrowed envelope, before decoding its body.
    fn check_view(envelope: MessageView<'_>) -> Result<&'static Declared, MessageError> {
        if envelope.app != Self::APP {
            return Err(MessageError::WrongApp);
        }
        let name = envelope.r#type;
        let declared =
            Self::find(name).ok_or_else(|| MessageError::UnknownType(name.to_string()))?;
        if declared.sealed && !envelope.sealed {
            return Err(MessageError::SealedSentClear(name.to_string()));
        }
        if !declared.sealed && envelope.sealed {
            return Err(MessageError::ClearClaimsSealed(name.to_string()));
        }
        if envelope.body.len() > declared.max {
            return Err(MessageError::TooLarge(name.to_string()));
        }
        if envelope.id.is_some()
            && !Self::calls()
                .iter()
                .any(|(_, request, reply)| *request == name || *reply == name)
        {
            return Err(MessageError::NotACall(name.to_string()));
        }
        Ok(declared)
    }

    /// Opens an envelope: its header checked ([`Messages::check`]), its
    /// body decoded as the type it names.
    fn open(bytes: &[u8]) -> Result<Self, MessageError> {
        Self::open_with_id(bytes).map(|(message, _)| message)
    }

    /// [`Messages::open`], and the call's id if it is one half of a call.
    fn open_with_id(bytes: &[u8]) -> Result<(Self, Option<u64>), MessageError> {
        let envelope = open_envelope(bytes)?;
        let declared = Self::check(&envelope)?;
        Ok((Self::decode(declared.name, &envelope.body)?, envelope.id))
    }

    /// Opens an envelope that came by a carrier that keeps things for
    /// later (a mailbox): a call's half is refused there.
    fn open_stored(bytes: &[u8]) -> Result<Self, MessageError> {
        match Self::open_with_id(bytes)? {
            (message, None) => Ok(message),
            (message, Some(_)) => Err(MessageError::NotACall(message.name().to_string())),
        }
    }
}

/// An envelope, read with nothing but the app's PUBLISHED schema.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Described {
    pub app: String,
    pub r#type: String,
    pub version: u32,
    pub sealed: bool,
    /// One half of a call: its number.
    pub id: Option<u64>,
    /// The body as JSON text, by the type's schema.
    pub json: String,
}

fn body_json(
    schema: &MessageSchema,
    of: &MessageType,
    body: &[u8],
) -> Result<String, MessageError> {
    let bad = || MessageError::Malformed(of.name.clone());
    let types = psio::from_pssz::<Schema>(&of.schema).map_err(|_| bad())?;
    let _ = schema;
    let root = types.get(&entry(&of.name)).ok_or_else(bad)?;
    let (json, _) = psio::pssz_dynamic::json::pssz_to_json::<psio::Json>(&types, root, body)
        .map_err(|_| bad())?;
    Ok(json)
}

/// Reads an envelope by a published schema (a terminal, a developer's
/// tool): the same checks as [`Messages::check`], then the body as JSON.
/// A sealed body reads as its container: what is inside is read with
/// [`describe_inside`], by whoever can open it.
pub fn describe(schema: &MessageSchema, bytes: &[u8]) -> Result<Described, MessageError> {
    let envelope = view_envelope(bytes)?;
    if envelope.app != schema.app {
        return Err(MessageError::WrongApp);
    }
    let name = envelope.r#type;
    let of = schema
        .messages
        .iter()
        .find(|of| of.inside.is_empty() && of.name == name)
        .ok_or_else(|| MessageError::UnknownType(name.to_owned()))?;
    if of.sealed && !envelope.sealed {
        return Err(MessageError::SealedSentClear(name.to_owned()));
    }
    if !of.sealed && envelope.sealed {
        return Err(MessageError::ClearClaimsSealed(name.to_owned()));
    }
    let json = body_json(schema, of, envelope.body)?;
    Ok(Described {
        app: envelope.app.to_owned(),
        r#type: name.to_owned(),
        version: envelope.version,
        sealed: envelope.sealed,
        id: envelope.id,
        json,
    })
}

/// The opened content of the sealed type `outer`, as JSON: the first of the
/// schema's types inside `outer` that `plain` is.
pub fn describe_inside(
    schema: &MessageSchema,
    outer: &str,
    plain: &[u8],
) -> Result<(String, String), MessageError> {
    schema
        .messages
        .iter()
        .filter(|of| of.inside == outer)
        .find_map(|of| {
            body_json(schema, of, plain)
                .ok()
                .map(|json| (of.name.clone(), json))
        })
        .ok_or_else(|| MessageError::UnknownType(outer.to_string()))
}

#[doc(hidden)]
#[macro_export]
macro_rules! __message_mark {
    (clear) => {
        false
    };
    (sealed) => {
        true
    };
}

/// Declares an app's message types.
///
/// ```ignore
/// psibase_client_plugin::messages! {
///     /// What Notes sends between devices.
///     pub enum NotesWire: app = "notes", version = 1 {
///         clear Ping("ping") => Ping, max = 64;
///         sealed Note("note") => SealedNote, max = 4096;
///     }
///     inside {
///         "text" in "note" => NoteText;
///     }
///     calls {
///         "ping": "ping" => "pong";
///     }
/// }
/// ```
///
/// makes `enum NotesWire { Ping(Ping), Note(SealedNote) }` with
/// [`Messages`](crate::message::Messages) for it. A type of `inside` is what
/// a sealed type holds once opened: published so that a reader with the key
/// can decode it, never named by an envelope.
#[macro_export]
macro_rules! messages {
    (
        $(#[$meta:meta])*
        $vis:vis enum $name:ident : app = $app:literal, version = $version:literal {
            $( $(#[$vmeta:meta])* $mark:ident $variant:ident ( $wire:literal ) => $ty:ty , max = $max:expr ; )+
        }
        $( inside { $( $inner:literal in $outer:literal => $ity:ty ; )* } )?
        $( calls { $( $call:literal : $request:literal => $reply:literal ; )* } )?
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Eq)]
        $vis enum $name {
            $( $(#[$vmeta])* $variant($ty), )+
        }

        impl $crate::message::Messages for $name {
            const APP: &'static str = $app;
            const VERSION: u32 = $version;

            fn declared() -> &'static [$crate::message::Declared] {
                const DECLARED: &[$crate::message::Declared] = &[
                    $( $crate::message::Declared {
                        name: $wire,
                        sealed: $crate::__message_mark!($mark),
                        inside: "",
                        max: $max,
                        insert: $crate::message::insert::<$ty>,
                        valid: $crate::message::valid::<$ty>,
                    }, )+
                    $($( $crate::message::Declared {
                        name: $inner,
                        sealed: false,
                        inside: $outer,
                        max: usize::MAX,
                        insert: $crate::message::insert::<$ity>,
                        valid: $crate::message::valid::<$ity>,
                    }, )*)?
                ];
                DECLARED
            }

            fn calls() -> &'static [(&'static str, &'static str, &'static str)] {
                &[ $($( ($call, $request, $reply), )*)? ]
            }

            fn name(&self) -> &'static str {
                match self {
                    $( Self::$variant(_) => $wire, )+
                }
            }

            fn body(&self) -> ::core::result::Result<::std::vec::Vec<u8>, $crate::message::MessageError> {
                match self {
                    $( Self::$variant(value) => $crate::message::to_body($wire, value), )+
                }
            }

            fn open_with_id(bytes: &[u8]) -> ::core::result::Result<(Self, ::core::option::Option<u64>), $crate::message::MessageError> {
                let envelope = $crate::message::view_envelope(bytes)?;
                let declared = Self::check_view(envelope)?;
                ::core::result::Result::Ok((Self::decode(declared.name, envelope.body)?, envelope.id))
            }

            fn decode(name: &str, body: &[u8]) -> ::core::result::Result<Self, $crate::message::MessageError> {
                match name {
                    $( $wire => $crate::message::from_body::<$ty>($wire, body).map(Self::$variant), )+
                    other => ::core::result::Result::Err($crate::message::MessageError::UnknownType(other.to_string())),
                }
            }
        }
    };
}
