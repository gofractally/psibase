//! A live query asked from OUTSIDE any module: a page of an app, through a
//! host that is not Rust (`supervisor.wasm`, see `wasm`). The query goes in
//! as the bytes the page prepared and every answer comes out as the bytes
//! the plugin evaluated: nothing here reads either, and neither is ever
//! text on the way.
//!
//! The asker is the app's own view, as for a call (`Broker::request_as`
//! with the view's address): it reaches its own app's plugin and no other.
//! The plugin must be of [`CONTRACT_STREAMS`]; one that is not is refused
//! here, in words, and is not asked.
//!
//! This is plain Rust so that it is tested natively; the wasm exports wrap it.

use crate::broker::{valid_app, Broker, Outside};
use psibase_client_plugin::envelope::{view_address, ERROR, NEXT};
use psibase_client_plugin::live::{Live, LivePsszAccessors, METHOD};
use psibase_client_plugin::CONTRACT_STREAMS;
use psio::PsszView;
use std::collections::HashMap;

/// The most a live query's prepared bytes may be, from a page.
pub const MAX_QUERY_BYTES: usize = 64 * 1024;

/// What an outside message for a live query is, to the page that opened it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LiveOut {
    /// One answer: the query stays open.
    Item(Live),
    /// The query is over: why, in words; none: its plugin ended it.
    End(Option<String>),
}

/// The browser can retain the packed message until it hands the answer to its page.
pub(crate) enum LiveViewOut<'a> {
    Item(PsszView<'a, Live>),
    End(Option<String>),
}

/// The live queries pages have open: whose view asked, by the number
/// `open` gave.
#[derive(Default)]
pub struct LiveCalls(HashMap<u64, String>);

impl LiveCalls {
    /// The view of `app` opens the live query `query` on its own app's
    /// plugin. The number its answers carry (`Outside::in_reply_to`), or
    /// why it is not opened.
    pub fn open(&mut self, broker: &mut Broker, app: &str, query: &[u8]) -> Result<u64, String> {
        if !valid_app(app) {
            return Err(format!("{app:?} is not an account's name"));
        }
        if query.len() > MAX_QUERY_BYTES {
            return Err(format!(
                "a live query of {} bytes is more than is taken ({MAX_QUERY_BYTES} bytes)",
                query.len()
            ));
        }
        let Some(contract) = broker.contract_of(app) else {
            return Err(format!("{app} has no client plugin here"));
        };
        if contract < CONTRACT_STREAMS {
            return Err(format!(
                "{app}'s client plugin answers no live query: it is of contract {contract}, and only a module of contract {CONTRACT_STREAMS} answers more than once"
            ));
        }
        let request = broker.request_as(&view_address(app), app, METHOD, psio::to_pssz(&(query,)));
        self.0.insert(request, app.to_string());
        Ok(request)
    }

    /// Whether `request` is a live query that is open.
    pub fn has(&self, request: u64) -> bool {
        self.0.contains_key(&request)
    }

    /// The view of `app` lets go of `request`: nothing more comes for it,
    /// and the plugin that serves it is told. Whether it was open here
    /// and that view's: another's is not let go of by it.
    pub fn stop(&mut self, broker: &mut Broker, app: &str, request: u64) -> bool {
        if self.0.get(&request).map(String::as_str) != Some(app) {
            return false;
        }
        self.0.remove(&request);
        broker.cancel_as(&view_address(app), request);
        true
    }

    /// What `message` is, if it answers a live query that is open here. An
    /// item that is not a [`Live`] ends the query in words, and the plugin
    /// that serves it is told that nobody waits (the caller carries on:
    /// `Broker::pump`).
    pub fn out(&mut self, broker: &mut Broker, message: &Outside) -> Option<LiveOut> {
        Some(match self.out_view(broker, message)? {
            LiveViewOut::Item(item) => LiveOut::Item(Live {
                block: item.block().get(),
                pending: item.pending().get(),
                followed: item.followed().get(),
                answer: item.answer().bytes().to_vec(),
            }),
            LiveViewOut::End(why) => LiveOut::End(why),
        })
    }

    pub(crate) fn out_view<'a>(
        &mut self,
        broker: &mut Broker,
        message: &'a Outside,
    ) -> Option<LiveViewOut<'a>> {
        let request = message.in_reply_to.filter(|id| self.0.contains_key(id))?;
        if message.method == NEXT {
            return Some(match PsszView::<Live>::new(&message.body) {
                Ok(live) => LiveViewOut::Item(live),
                Err(_) => {
                    self.0.remove(&request);
                    broker.cancel_as(&message.to, request);
                    LiveViewOut::End(Some(format!(
                        "{} answered a live query with what is not an answer of one",
                        message.from
                    )))
                }
            });
        }
        self.0.remove(&request);
        Some(LiveViewOut::End((message.method == ERROR).then(|| {
            psio::from_pssz::<String>(&message.body).unwrap_or_else(|_| "failed".to_string())
        })))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_browser_can_borrow_an_answer_directly_from_the_validated_message() {
        let mut broker = Broker::new("alice", "test");
        let mut calls = LiveCalls::default();
        calls.0.insert(42, "mail".into());
        let answer = Live {
            block: 19,
            pending: true,
            followed: false,
            answer: vec![0xab; 512 * 1024],
        };
        let message = Outside {
            from: "mail".into(),
            to: view_address("mail"),
            in_reply_to: Some(42),
            method: NEXT.into(),
            body: psio::to_pssz(&answer),
        };
        let Some(LiveViewOut::Item(view)) = calls.out_view(&mut broker, &message) else {
            panic!("expected an answer");
        };
        let bytes = view.answer().bytes();
        assert!(message.body.as_ptr_range().contains(&bytes.as_ptr()));
        assert_eq!(bytes, answer.answer);
        assert_eq!(
            calls.out(&mut broker, &message),
            Some(LiveOut::Item(answer))
        );
        assert!(calls.has(42));
    }
}
