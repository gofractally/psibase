//! An opt-in public receipt for a single deployment. No service call,
//! session token, private node flag or admin socket is needed or produced.
//! Read the block, signature, consensus and path from one immutable revision.

use crate::deployment_wire::{Envelope, Update, MIME};
use crate::handle_request::HttpReplyBuilder;
use crate::message::{Request, Response};
use crate::node::Node;
use crate::websocket::{HealthSink, WsLink};
use psibase::{deployments::MAX_TRANSITION_BYTES, AccountNumber, Checksum256, DbId, StatusRow};
use psinode_native::{
    db::{ConstRevisionPtr, Database, SharedDatabase},
    deployments::Proved,
    health::Sink,
    usage::UsageField,
    usage_meter::UsageHandle,
    Result,
};
use psio::{to_hex_lower, to_pssz};
use serde_json::json;
use std::{collections::BTreeMap, sync::Arc};
use tokio_tungstenite::tungstenite::Bytes;

const PATH: &[u8] = b"/native/deployments";

pub(crate) fn enabled(target: &[u8]) -> bool {
    target.strip_prefix(PATH).is_some_and(|tail| {
        (tail.is_empty() || matches!(tail.first(), Some(b'/' | b'?')))
            && std::env::var_os("PSIBASE_DEPLOYMENT_PROOFS").as_deref()
                == Some(std::ffi::OsStr::new("1"))
    })
}

fn account(target: &[u8]) -> Option<AccountNumber> {
    let name = target.strip_prefix(PATH)?.strip_prefix(b"/")?;
    if name.is_empty() || name.len() > 28 || !name[0].is_ascii_lowercase() {
        return None;
    }
    // Only a canonical account spelling. No percent decoding, query string,
    // diagnostic number, fragments, empty path or arbitrary subpath.
    AccountNumber::from_exact(std::str::from_utf8(name).ok()?).ok()
}

fn unavailable() -> psinode_native::Error {
    psinode_native::Error::msg("No signed deployment head")
}

fn signed_head(db: &Database) -> Result<(Envelope, Checksum256, StatusRow)> {
    let mut status = db
        .kv_get::<StatusRow, _>(StatusRow::DB, &psibase::status_key())?
        .ok_or_else(unavailable)?;
    let head = status.head.as_mut().ok_or_else(unavailable)?;
    head.header.authCode = None;
    let root = head.header.deploymentRoot.ok_or_else(unavailable)?;
    if psibase::block_id(&head.header) != head.blockId || status.chainId == [0; 32] {
        return Err(unavailable());
    }
    let signature = db
        .kv_get::<Vec<u8>, _>(DbId::BlockProof, &head.header.blockNum)?
        .filter(|s| !s.is_empty())
        .ok_or_else(unavailable)?;
    let header = to_pssz(&head.header);
    Ok((
        Envelope {
            chain: status.chainId.into(),
            header,
            signature,
            proof: None,
        },
        root,
        status,
    ))
}

/// What a request of the deployments address is answered with.
enum Answer {
    Body(Vec<u8>),
    /// The account has no leaf.
    NoSuch,
    /// The account's leaf has an entry of a further kind, which a proof
    /// in this form does not carry: it is refused in words, and no proof
    /// that would not verify is sent.
    FurtherKinds,
}

const FURTHER_KINDS: &[u8] = br#"{"error":"This account has code entries of further kinds. A proof in this form carries none, so none is given for it."}"#;

fn read(node: &Node, app: Option<AccountNumber>, binary: bool) -> Result<Answer> {
    let shared = &node.system.shared_database;
    let db = Database::new(shared.clone(), shared.get_head());
    let _session = db.start_read()?;
    let (mut head, root, status) = signed_head(&db)?;
    let proof = if let Some(account) = app {
        let proof = match psinode_native::deployments::proof(&db, account)? {
            Proved::Proof(proof) => proof,
            Proved::Absent => return Ok(Answer::NoSuch),
            Proved::FurtherKinds => return Ok(Answer::FurtherKinds),
        };
        if !proof.verify(account.value, &root) {
            return Err(unavailable());
        }
        Some(proof)
    } else {
        None
    };
    if binary {
        head.proof = proof.map(Into::into);
        return Ok(Answer::Body(to_pssz(&head)));
    }
    let mut response = json!({
        "chain": to_hex_lower(head.chain),
        "header": to_hex_lower(&head.header),
        "signature": to_hex_lower(head.signature)
    });
    if let Some(proof) = proof {
        response["proof"] = json!(proof);
    } else {
        let consensus = to_pssz(&status.consensus);
        if psibase::sha256(&consensus) != status.head.ok_or_else(unavailable)?.header.consensusState
        {
            return Err(unavailable());
        }
        response["consensus"] = json!(to_hex_lower(consensus));
    }
    Ok(Answer::Body(response.to_string().into_bytes()))
}

pub(crate) const STREAM: &[u8] = b"/native/deployments/stream";

pub(crate) fn valid_upgrade(req: &Request) -> bool {
    let nonce = req
        .headers
        .get("sec-websocket-key")
        .unwrap_or_default()
        .trim_ascii();
    req.is_upgrade()
        && req.body.is_empty()
        && req.headers.text("sec-websocket-version") == "13"
        && nonce.len() == 24
        && nonce.ends_with(b"==")
        && nonce[..22]
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/'))
}

/// Only the HTTP node thread creates or advances the feed. No work is
/// scheduled in the absence of subscribers. A slow subscriber holds bounded
/// references to encoded bytes, never an old database revision.
#[derive(Default)]
pub(crate) struct Feed {
    previous: Option<Published>,
    viewers: BTreeMap<u64, Viewer>,
}

struct Published {
    version: u64,
    revision: ConstRevisionPtr,
    root: Checksum256,
    head: Envelope,
}

struct Viewer {
    socket: Arc<HealthSink>,
    usage: Option<UsageHandle>,
}

impl Viewer {
    fn send(&self, bytes: &Bytes) -> bool {
        if !self.socket.broadcast(bytes.clone()) {
            self.socket.close("deployment subscriber fell behind");
            return false;
        }
        if let Some(usage) = &self.usage {
            usage.add(UsageField::MessagesOut, 1);
            usage.add(UsageField::BytesOut, bytes.len() as u64);
        }
        true
    }
}

fn frame(head: &Envelope, transition: Option<(Checksum256, Vec<u8>)>) -> Bytes {
    let (before, proof) = match transition {
        Some((before, data)) if data.len() <= MAX_TRANSITION_BYTES => (Some(before), data),
        _ => (None, Vec::new()),
    };
    to_pssz(&Update {
        head: head.clone(),
        before: before.map(Into::into),
        transition: proof,
    })
    .into()
}

impl Feed {
    pub fn len(&self) -> usize {
        self.viewers.len()
    }

    pub fn close(&mut self) {
        self.previous = None;
        for (_, viewer) in std::mem::take(&mut self.viewers) {
            viewer.socket.close("deployment stream unavailable");
        }
    }

    pub fn disconnected(&mut self, key: u64) {
        self.viewers.remove(&key);
        if self.viewers.is_empty() {
            self.previous = None;
        }
    }

    /// A new observer always begins with an independent signed summary.
    /// Publish pending updates to existing observers first, so that the
    /// next delta necessarily starts at the root the newcomer just saw.
    pub fn subscribe(&mut self, node: &Node, usage: Option<UsageHandle>) -> Result<WsLink> {
        if node.closing.get() || node.system.vault_gate.closed() {
            return Err(unavailable());
        }
        self.advance(&node.system.shared_database)?;
        let first = frame(&self.previous.as_ref().ok_or_else(unavailable)?.head, None);
        let (socket, link) =
            crate::websocket::stream_link(node, 2 * MAX_TRANSITION_BYTES + 65536, 5000);
        let viewer = Viewer { socket, usage };
        if !viewer.send(&first) {
            self.disconnected(link.key);
            return Err(unavailable());
        }
        self.viewers.insert(link.key, viewer);
        Ok(link)
    }

    pub fn published(&mut self, node: &Node) {
        if self.previous.is_none() {
            return;
        }
        if node.closing.get()
            || node.system.vault_gate.closed()
            || self.advance(&node.system.shared_database).is_err()
            || self.viewers.is_empty()
        {
            self.close();
        }
    }

    /// A publication may skip heads during catch-up. Diff the last *sent*
    /// revision against the published one. The verifier authenticates both
    /// roots without trusting an event filter, sequence counter or node log.
    fn advance(&mut self, shared: &SharedDatabase) -> Result<()> {
        let version = shared.head_version();
        if self.previous.as_ref().is_some_and(|p| p.version == version) {
            return Ok(());
        }
        self.viewers.retain(|_, v| v.socket.alive());
        let revision = shared.get_head();
        let db = Database::new(shared.clone(), revision.clone());
        let _session = db.start_read()?;
        let (head, root, _) = signed_head(&db)?;
        if let Some(old) = self
            .previous
            .as_ref()
            .filter(|p| !self.viewers.is_empty() && p.head.header != head.header)
        {
            let change = if old.head.chain != head.chain {
                None
            } else if root == old.root {
                Some((old.root, Vec::new()))
            } else {
                let prior = Database::new(shared.clone(), old.revision.clone());
                let _prior = prior.start_read()?;
                // Missing or oversized transitions must never masquerade as
                // an empty change. Send a signed reset instead.
                psinode_native::deployments::transition(&prior, &db)
                    .ok()
                    .map(|proof| (old.root, proof))
            };
            let bytes = frame(&head, change);
            self.viewers.retain(|_, v| v.send(&bytes));
        }
        self.previous = Some(Published {
            version,
            revision,
            head,
            root,
        });
        Ok(())
    }
}

pub(crate) fn response(node: &Node, req: &Request, builder: &HttpReplyBuilder) -> Response {
    let refuse = |code, body: &[u8]| builder.error_with(code, body, false, "application/json");
    let mut result = if req.method != "GET" {
        let mut r = refuse(405, br#"{"error":"GET required"}"#);
        r.headers.set("Allow", "GET");
        r
    } else if !req.body.is_empty() || req.headers.contains("upgrade") {
        refuse(400, br#"{"error":"Expected a plain GET"}"#)
    } else {
        let app = account(&req.target);
        let binary = req.headers.text("accept").trim().eq_ignore_ascii_case(MIME);
        let data = if req.target == PATH || app.is_some() {
            read(node, app, binary)
        } else {
            Ok(Answer::NoSuch)
        };
        match data {
            Ok(Answer::Body(answer)) => {
                builder.ok(answer, if binary { MIME } else { "application/json" })
            }
            Ok(Answer::NoSuch) => refuse(404, br#"{"error":"No such deployment"}"#),
            Ok(Answer::FurtherKinds) => refuse(501, FURTHER_KINDS),
            Err(_) => refuse(503, br#"{"error":"Signed deployment proof unavailable"}"#),
        }
    };
    result.headers.set("Cache-Control", "no-store");
    result.headers.set("Vary", "Accept");
    result.headers.set("X-Content-Type-Options", "nosniff");
    result
        .headers
        .set("Content-Security-Policy", "default-src 'none'; sandbox");
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Envelope {
        Envelope {
            chain: [3; 32],
            header: vec![7; 249],
            signature: vec![9; 64],
            proof: None,
        }
    }

    #[test]
    fn upgrade_handshake_and_receipt_paths_are_distinct() {
        use crate::message::Fields;
        let mut req = Request {
            method: "GET".into(),
            target: STREAM.to_vec(),
            version: 11,
            headers: Fields::default(),
            body: Vec::new(),
        };
        assert_eq!(
            account(&req.target).unwrap(),
            AccountNumber::from_exact("stream").unwrap()
        );
        assert!(!valid_upgrade(&req));
        for (name, value) in [
            ("Connection", "Upgrade"),
            ("Upgrade", "websocket"),
            ("Sec-WebSocket-Version", "13"),
            ("Sec-WebSocket-Key", "dGhlIHNhbXBsZSBub25jZQ=="),
        ] {
            req.headers.set(name, value);
        }
        assert!(valid_upgrade(&req));
        req.body.push(1);
        assert!(!valid_upgrade(&req));
        req.body.clear();
        req.headers.set("Sec-WebSocket-Key", "invalid");
        assert!(!valid_upgrade(&req));
    }

    #[test]
    fn reset_is_distinct_from_unchanged() {
        let head = sample();
        let first = frame(&head, None);
        let huge = frame(
            &head,
            Some(([2; 32].into(), vec![5; MAX_TRANSITION_BYTES + 1])),
        );
        assert_eq!(first, huge);
        assert_eq!(
            psibase::exact_pssz::<Update>(&first).unwrap(),
            Update {
                head: head.clone(),
                before: None,
                transition: vec![]
            }
        );
        let quiet = frame(&head, Some(([2; 32].into(), vec![])));
        assert_eq!(
            psibase::exact_pssz::<Update>(&quiet).unwrap(),
            Update {
                head,
                before: Some([2; 32]),
                transition: vec![]
            }
        );
    }

    fn next(link: &mut WsLink) -> Option<crate::websocket::WsCommand> {
        let waker = futures_util::task::noop_waker();
        let mut cx = std::task::Context::from_waker(&waker);
        match link.commands.poll_recv(&mut cx) {
            std::task::Poll::Ready(c) => c,
            std::task::Poll::Pending => None,
        }
    }

    #[test]
    fn streamed_bytes_are_shared_and_a_slow_connection_is_closed() {
        use crate::websocket::{native_link, WsCommand};
        let bytes = frame(&sample(), None);
        let (sock_a, mut a) = native_link(1, bytes.len(), 5000);
        let (sock_b, mut b) = native_link(2, bytes.len(), 5000);
        let fast = Viewer {
            socket: sock_a,
            usage: None,
        };
        let slow = Viewer {
            socket: sock_b,
            usage: None,
        };
        assert!(fast.send(&bytes));
        assert!(slow.send(&bytes));
        for link in [&mut a, &mut b] {
            assert!(
                matches!(next(link),Some(WsCommand::Event{data}) if data.as_ptr()==bytes.as_ptr())
            );
        }
        a.commands.ui_written(bytes.len());
        assert!(fast.send(&bytes));
        assert!(!slow.send(&bytes));
        assert!(matches!(
            next(&mut b),
            Some(WsCommand::CloseWith {
                code: 1008,
                drop_pending: true,
                ..
            })
        ));
        assert!(matches!(next(&mut a), Some(WsCommand::Event { .. })));
    }

    #[test]
    fn last_disconnect_releases_publication_even_when_chain_is_quiet() {
        let revision = Arc::new(psinode_native::db::Revision::default());
        let weak = Arc::downgrade(&revision);
        let mut feed = Feed {
            previous: Some(Published {
                version: 7,
                revision,
                root: [3; 32].into(),
                head: sample(),
            }),
            ..Default::default()
        };
        let connections: Vec<_> = (1..=2)
            .map(|key| {
                let (socket, link) = crate::websocket::native_link(key, 1024, 5000);
                feed.viewers.insert(
                    key,
                    Viewer {
                        socket,
                        usage: None,
                    },
                );
                link
            })
            .collect();
        feed.disconnected(connections[0].key);
        assert_eq!(feed.len(), 1);
        assert!(weak.upgrade().is_some());
        feed.disconnected(connections[1].key);
        assert_eq!(feed.len(), 0);
        assert!(weak.upgrade().is_none());
    }

    #[test]
    fn one_exact_account_only() {
        for name in ["home", "common-api", "test1", "tokens+1"] {
            assert!(
                account(format!("/native/deployments/{name}").as_bytes()).is_some(),
                "{name}"
            );
        }
        for name in [
            "", "../foo", "a/b", "a?b", "a#b", "a%2Fb", "HOME", "a+0", "a\0", "a/",
        ] {
            assert!(
                account(format!("/native/deployments/{name}").as_bytes()).is_none(),
                "{name}"
            );
        }
        assert_eq!(account(PATH), None);
        assert_eq!(account(b"/native/admin/keys"), None);
    }
}
