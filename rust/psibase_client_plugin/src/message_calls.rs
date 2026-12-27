//! CALLS: the optional pairing over an app's message types
//! ([`crate::message`]).
//!
//! A call is declared in the app's schema as `{ name, request, reply }`, two
//! of its message types. It only DOCUMENTS the type a peer answers a request
//! with. On the wire it is ordinary envelopes that carry the same `id`: the
//! request (the asker chooses the number) and its replies. A request may
//! reach SEVERAL destinations (every instance of an account: each of its
//! docks, its terminal), so the asker gets 0..N replies, each labelled with
//! who sent it; NOBODY PICKS AMONG THEM here or in the dock: the app does.
//! It is LIVE ONLY: a call's half never goes to a mailbox
//! ([`crate::message::Messages::open_stored`] refuses one that came from
//! there, and [`mailable`] says so before sending).
//!
//! THE RULES, which the dock keeps for `dock.peer` on the envelope's header
//! (Home `ui/src/peer-calls.ts`) and [`Pairing`] keeps here for any other
//! carrier (a data channel):
//!   - a reply is taken only for a request that is waiting for it: the same
//!     id, from where the request was sent (the one instance it named, or
//!     any instance of the account it was broadcast to), of the type that
//!     call's `reply` names, and ONE from each replier. Any other is
//!     UNSOLICITED and refused;
//!   - a request waits [`CALL_MS`] (or until the app closes it); after that
//!     a reply to it is unsolicited.
//!
//! Everything here is separable: an app that declares no `calls` links none
//! of it, and the envelope's `id` is a trailing optional.

use crate::message::{MessageError, MessageSchema, Messages};
use std::collections::HashMap;
use std::hash::Hash;

/// How long a request waits for its reply.
pub const CALL_MS: u64 = 15_000;
/// The most requests waiting at once, each way.
pub const MAX_PENDING: usize = 64;

/// Whether a schema's calls are well formed: each names two different types
/// an envelope may name, and no type is the request of one call and the
/// reply of another (which half an envelope is, is read from its type).
pub fn well_formed(schema: &MessageSchema) -> Result<(), String> {
    let named = |name: &str| {
        schema
            .messages
            .iter()
            .any(|of| of.inside.is_empty() && of.name == name)
    };
    for (index, call) in schema.calls.iter().enumerate() {
        if !named(&call.request) || !named(&call.reply) {
            return Err(format!(
                "the call \"{}\" names a type the schema does not have",
                call.name
            ));
        }
        if call.request == call.reply {
            return Err(format!(
                "the call \"{}\" has one type for its request and its reply",
                call.name
            ));
        }
        if schema
            .calls
            .iter()
            .any(|other| other.reply == call.request || other.request == call.reply)
        {
            return Err(format!(
                "a type of the call \"{}\" is a request in one call and a reply in another",
                call.name
            ));
        }
        if schema.calls[..index]
            .iter()
            .any(|other| other.name == call.name || other.request == call.request)
        {
            return Err(format!(
                "the call \"{}\" is declared twice, or its request is another call's",
                call.name
            ));
        }
    }
    Ok(())
}

/// Which half of which call a type is, by the declarations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Half {
    Request(&'static str),
    Reply,
}

/// What `name` is in `M`'s calls.
pub fn half<M: Messages>(name: &str) -> Option<Half> {
    M::calls().iter().find_map(|(call, request, reply)| {
        if *request == name {
            Some(Half::Request(call))
        } else if *reply == name {
            Some(Half::Reply)
        } else {
            None
        }
    })
}

/// The reply type of the call whose request is `request`.
pub fn reply_of<M: Messages>(request: &str) -> Option<&'static str> {
    M::calls()
        .iter()
        .find(|(_, of, _)| *of == request)
        .map(|(_, _, reply)| *reply)
}

/// Whether an envelope may go to a mailbox: a call's half may not.
pub fn mailable(bytes: &[u8]) -> Result<(), MessageError> {
    let envelope = crate::message::view_envelope(bytes)?;
    match envelope.id {
        None => Ok(()),
        Some(_) => Err(MessageError::NotACall(envelope.r#type.to_owned())),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallError {
    /// The envelope itself was refused.
    Message(MessageError),
    /// A reply nothing is waiting for: no such request, from somebody it
    /// was not sent to, the wrong type, too late, or a second one of the
    /// same replier.
    Unsolicited,
    /// A request with a number that is already waiting, or too many.
    Busy,
}

impl From<MessageError> for CallError {
    fn from(error: MessageError) -> Self {
        CallError::Message(error)
    }
}

/// What an incoming envelope was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Heard<M> {
    /// One way.
    Message(M),
    /// A request to answer with [`Pairing::answer`] and this number.
    Request {
        id: u64,
        call: &'static str,
        request: M,
    },
    /// One reply to a request of ours, from the peer it was heard from:
    /// also kept for [`Pairing::replies`].
    Reply { id: u64, reply: M },
}

struct Asked<M, A, P> {
    reply: &'static str,
    until: u64,
    /// The account (or whatever groups instances) it was sent to.
    to: A,
    /// The one instance it was sent to; None: all of `to`'s.
    only: Option<P>,
    replies: Vec<(P, M)>,
}

/// The calls of one carrier, both ways, with no clock and no carrier of
/// its own: the caller sends the bytes and says what time it is. `A` names
/// who is asked (an account) and `P` one end of it (an instance of that
/// account: a full address).
pub struct Pairing<M, A, P> {
    next: u64,
    asked: HashMap<u64, Asked<M, A, P>>,
    /// Requests of theirs not answered yet: the reply type each takes.
    owed: HashMap<(P, u64), (&'static str, u64)>,
}

impl<M: Messages + Clone, A: Clone + Eq, P: Clone + Eq + Hash> Pairing<M, A, P> {
    /// `first`: where the numbers start (something the other end cannot
    /// guess is not needed: a reply is matched with who sent it too).
    pub fn new(first: u64) -> Self {
        Pairing {
            next: first.max(1),
            asked: HashMap::new(),
            owed: HashMap::new(),
        }
    }

    /// A request to `to` (`only`: one instance of it; None: all of them):
    /// its number and the envelope to send now. The replies come to
    /// [`Pairing::heard`] and are listed by [`Pairing::replies`]. Refused
    /// for a type that is no call's request.
    pub fn ask(
        &mut self,
        to: A,
        only: Option<P>,
        request: &M,
        now: u64,
    ) -> Result<(u64, Vec<u8>), CallError> {
        let reply = reply_of::<M>(request.name())
            .ok_or_else(|| MessageError::NotACall(request.name().to_string()))?;
        self.expire(now);
        if self.asked.len() >= MAX_PENDING {
            return Err(CallError::Busy);
        }
        let id = self.next;
        self.next = self.next.wrapping_add(1).max(1);
        let bytes = request.pack_call(id)?;
        self.asked.insert(
            id,
            Asked {
                reply,
                until: now + CALL_MS,
                to,
                only,
                replies: Vec::new(),
            },
        );
        Ok((id, bytes))
    }

    /// An envelope from the instance `from` of `account`.
    pub fn heard(
        &mut self,
        account: A,
        from: P,
        bytes: &[u8],
        now: u64,
    ) -> Result<Heard<M>, CallError> {
        self.expire(now);
        let (message, id) = M::open_with_id(bytes)?;
        let Some(id) = id else {
            return Ok(Heard::Message(message));
        };
        match half::<M>(message.name()) {
            Some(Half::Request(call)) => {
                let key = (from, id);
                if self.owed.contains_key(&key) || self.owed.len() >= MAX_PENDING {
                    return Err(CallError::Busy);
                }
                let reply = reply_of::<M>(message.name()).expect("a request has a reply");
                self.owed.insert(key, (reply, now + CALL_MS));
                Ok(Heard::Request {
                    id,
                    call,
                    request: message,
                })
            }
            Some(Half::Reply) => match self.asked.get_mut(&id) {
                Some(asked)
                    if asked.reply == message.name()
                        && asked.to == account
                        && asked.only.as_ref().is_none_or(|only| *only == from)
                        && !asked.replies.iter().any(|(by, _)| *by == from) =>
                {
                    asked.replies.push((from, message.clone()));
                    Ok(Heard::Reply { id, reply: message })
                }
                _ => Err(CallError::Unsolicited),
            },
            None => Err(CallError::Message(MessageError::NotACall(
                message.name().to_string(),
            ))),
        }
    }

    /// The reply to the request `id` of the instance `to`: the envelope to
    /// send TO THAT INSTANCE. Refused when no such request waits, or for
    /// another type than its call's.
    pub fn answer(&mut self, to: P, id: u64, reply: &M, now: u64) -> Result<Vec<u8>, CallError> {
        self.expire(now);
        let key = (to, id);
        match self.owed.get(&key) {
            Some((of, _)) if *of == reply.name() => {
                self.owed.remove(&key);
                Ok(reply.pack_call(id)?)
            }
            _ => Err(CallError::Unsolicited),
        }
    }

    /// The replies the request `id` has so far, each with who sent it.
    pub fn replies(&self, id: u64) -> &[(P, M)] {
        self.asked.get(&id).map_or(&[], |asked| &asked.replies)
    }

    /// The app is done with the request `id`: its replies, each with who
    /// sent it. A reply that comes after is unsolicited.
    pub fn close(&mut self, id: u64) -> Vec<(P, M)> {
        self.asked
            .remove(&id)
            .map_or_else(Vec::new, |asked| asked.replies)
    }

    /// What has waited [`CALL_MS`] is over: `(id, replies)` of each request
    /// of ours that ended.
    pub fn expire(&mut self, now: u64) -> Vec<(u64, Vec<(P, M)>)> {
        let over: Vec<u64> = self
            .asked
            .iter()
            .filter(|(_, asked)| asked.until <= now)
            .map(|(id, _)| *id)
            .collect();
        self.owed.retain(|_, (_, until)| *until > now);
        over.into_iter().map(|id| (id, self.close(id))).collect()
    }

    /// Requests of ours still waiting.
    pub fn waiting(&self) -> usize {
        self.asked.len()
    }
}
