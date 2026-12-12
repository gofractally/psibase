//! Chat's bounds and its live events, with no dependency on the chain.
//!
//! The service (`chat`) emits these events and holds its inputs to these
//! bounds; a client reads the events and packs its actions inside the
//! bounds. Nothing here links the node's interface, so a client plugin can
//! depend on this crate alone.
//!
//! Every record is pssz (psio derives). An account is its number (`u64`),
//! which packs exactly as the chain's `AccountNumber` does.

/// An account, as its number.
pub type Account = u64;

/// The bounds of the service's inputs and what it keeps.
pub mod limits {
    /// A public key: a compressed SEC1 point of P-256 (`02` or `03`, then x).
    pub const KEY_LEN: usize = 33;
    /// The most bytes of one sealed mail.
    pub const MAX_BODY: usize = 16 * 1024;
    /// The most accounts one mail is addressed to.
    pub const MAX_RECIPIENTS: usize = 32;
    /// The most bytes of one signal. With its sender it fits an event.
    pub const MAX_SIGNAL: usize = 1900;
    /// The most accounts one signal is sent to: an event's audience.
    pub const MAX_SIGNAL_READERS: usize = 64;
    /// How long a mail is kept when its sender gives no time (`ttl` 0), in seconds.
    pub const DEFAULT_TTL: u32 = 30 * 24 * 3600;
    pub const MIN_TTL: u32 = 60;
    pub const MAX_TTL: u32 = 30 * 24 * 3600;
    /// The most expired mails one `send` removes before it stores its own.
    pub const CLEAR_PER_SEND: u32 = 2;
    /// The most expired mails one `sweep` removes.
    pub const MAX_SWEEP: u8 = 32;
    /// The most mails one `ack` acknowledges.
    pub const MAX_ACK: usize = 64;
    /// A mail of at most this many bytes travels whole in its `Mail` event;
    /// a larger one is announced with an empty `body` and fetched by query.
    pub const EVENT_INLINE_BODY: usize = 1536;
}

/// The live events: streamed to the pages that are open, stored nowhere.
/// Each reports something that is already in a table (or, for a signal,
/// something that is kept nowhere at all).
pub mod events {
    use crate::Account;
    use event_wire::Audience;
    use psio::{PsszPack, PsszUnpack, ToPsszSchema};

    /// Which of the service's events a body is: the number a subscription
    /// selects it by.
    pub mod index {
        pub const KEYS_CHANGED: u8 = 0;
        pub const MAIL: u8 = 1;
        pub const ACKED: u8 = 2;
        pub const SIGNAL: u8 = 3;
    }

    /// An account set its chat keys: the whole new row of the key
    /// directory, except the time. To everybody: the directory is public.
    #[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
    pub struct KeysChanged {
        pub account: Account,
        pub version: u32,
        pub enc_key: Vec<u8>,
        pub sign_key: Vec<u8>,
    }

    /// A mail was stored: the row a recipient's inbox gains. To its
    /// recipients. `body` is the whole body when `size` is at most
    /// `EVENT_INLINE_BODY`; otherwise it is empty and the reader fetches
    /// the mail by its id (`mail(user, id)`).
    #[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
    pub struct Mail {
        pub id: u64,
        pub from: Account,
        pub sent: u32,
        pub expires: u32,
        pub size: u32,
        pub body: Vec<u8>,
    }

    /// `account` acknowledged these mails: its inbox no longer has them.
    /// To that account only.
    #[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
    pub struct Acked {
        pub account: Account,
        pub ids: Vec<u64>,
    }

    /// A sealed signal from `from`. Kept nowhere: it reaches the readers
    /// that are connected when it is sent, and nobody else, ever.
    #[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
    pub struct Signal {
        pub from: Account,
        pub data: Vec<u8>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum Event {
        KeysChanged(KeysChanged),
        Mail(Mail),
        Acked(Acked),
        Signal(Signal),
    }

    impl Event {
        pub fn index(&self) -> u8 {
            match self {
                Event::KeysChanged(_) => index::KEYS_CHANGED,
                Event::Mail(_) => index::MAIL,
                Event::Acked(_) => index::ACKED,
                Event::Signal(_) => index::SIGNAL,
            }
        }

        /// The event's data: its record, as pssz.
        pub fn data(&self) -> Vec<u8> {
            match self {
                Event::KeysChanged(e) => psio::to_pssz(e),
                Event::Mail(e) => psio::to_pssz(e),
                Event::Acked(e) => psio::to_pssz(e),
                Event::Signal(e) => psio::to_pssz(e),
            }
        }

        /// The event a body carries (`event_wire::unpack_body` gives the
        /// index and the data); none for an index or data that is not ours.
        pub fn unpack(index: u8, data: &[u8]) -> Option<Event> {
            Some(match index {
                index::KEYS_CHANGED => Event::KeysChanged(psio::from_pssz(data).ok()?),
                index::MAIL => Event::Mail(psio::from_pssz(data).ok()?),
                index::ACKED => Event::Acked(psio::from_pssz(data).ok()?),
                index::SIGNAL => Event::Signal(psio::from_pssz(data).ok()?),
                _ => return None,
            })
        }

        /// The record the node's `emitEvent` takes. Who may read is a part
        /// of each kind and cannot be forgotten: a key change is public,
        /// an acknowledgement goes to its account alone, and a mail or a
        /// signal goes to `to` (its recipients), which is not used for the
        /// other two. None for a mail or a signal to nobody: a live event
        /// that nobody is sent did nothing.
        pub fn pack(&self, to: &[Account]) -> Option<Vec<u8>> {
            let audience = match self {
                Event::KeysChanged(_) => Audience::Public,
                Event::Acked(e) => Audience::of(&[e.account]),
                Event::Mail(_) | Event::Signal(_) => Audience::of(to),
            };
            if matches!(&audience, Audience::Accounts(list) if list.is_empty()) {
                return None;
            }
            Some(event_wire::pack(&audience, self.index(), &self.data()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::events::*;
    use super::limits::*;
    use event_wire::{Audience, MAX_EVENT_DATA, MAX_READERS};

    fn round(event: Event, to: &[u64]) -> Audience {
        let packed = event.pack(to).unwrap();
        let (audience, body) = event_wire::unpack(&packed).unwrap();
        let (_, index, data) = event_wire::unpack_body(body).unwrap();
        assert_eq!(index, event.index());
        assert!(data.len() <= MAX_EVENT_DATA, "{} bytes", data.len());
        assert_eq!(Event::unpack(index, data), Some(event));
        audience
    }

    #[test]
    fn the_largest_of_each_event_fits_an_event_and_reads_back() {
        let key = vec![2u8; KEY_LEN];
        assert_eq!(round(Event::KeysChanged(KeysChanged { account: 5, version: u32::MAX, enc_key: key.clone(), sign_key: key }), &[]), Audience::Public);
        let to: Vec<u64> = (1..=MAX_RECIPIENTS as u64).collect();
        let mail = Mail { id: u64::MAX, from: 7, sent: 1, expires: 2, size: EVENT_INLINE_BODY as u32, body: vec![9; EVENT_INLINE_BODY] };
        assert_eq!(round(Event::Mail(mail), &to), Audience::Accounts(to));
        let acked = Acked { account: 7, ids: (0..MAX_ACK as u64).collect() };
        assert_eq!(round(Event::Acked(acked), &[1, 2, 3]), Audience::Accounts(vec![7]), "to its account alone, whatever was given");
        let readers: Vec<u64> = (1..=MAX_SIGNAL_READERS as u64).collect();
        assert!(readers.len() <= MAX_READERS);
        assert_eq!(round(Event::Signal(Signal { from: 7, data: vec![1; MAX_SIGNAL] }), &readers), Audience::Accounts(readers));
    }

    #[test]
    fn a_mail_or_a_signal_to_nobody_is_not_an_event() {
        assert_eq!(Event::Mail(Mail::default()).pack(&[]), None);
        assert_eq!(Event::Signal(Signal::default()).pack(&[]), None);
        assert_eq!(Event::unpack(9, &[]), None);
    }
}
