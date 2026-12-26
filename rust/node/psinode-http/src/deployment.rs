//! An opt-in public receipt for a single deployment. No service call,
//! session token, private node flag or admin socket is needed or produced.
//! Read the block, signature, consensus and path from one immutable revision.

use crate::deployment_wire::{Envelope, MIME};
use crate::handle_request::HttpReplyBuilder;
use crate::message::{Request, Response};
use crate::node::Node;
use psibase::{AccountNumber, DbId, StatusRow};
use psinode_native::{db::Database, Result};
use psio::{to_hex_lower, to_pssz};
use serde_json::json;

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

fn read(node: &Node, app: Option<AccountNumber>, binary: bool) -> Result<Option<Vec<u8>>> {
    let shared = &node.system.shared_database;
    let db = Database::new(shared.clone(), shared.get_head());
    let _session = db.start_read()?;
    let unavailable = || psinode_native::Error::msg("No signed deployment head");
    let status = db
        .kv_get::<StatusRow, _>(StatusRow::DB, &psibase::status_key())?
        .ok_or_else(unavailable)?;
    let mut head = status.head.ok_or_else(unavailable)?;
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
    let proof = if let Some(account) = app {
        let Some(proof) = psinode_native::deployments::proof(&db, account)? else {
            return Ok(None);
        };
        if !proof.verify(account.value, &root) {
            return Err(unavailable());
        }
        Some(proof)
    } else {
        None
    };
    if binary {
        return Ok(Some(to_pssz(&Envelope {
            chain: status.chainId,
            header,
            signature,
            proof: proof.map(Into::into),
        })));
    }
    let mut response = json!({
        "chain": to_hex_lower(status.chainId),
        "header": to_hex_lower(header),
        "signature": to_hex_lower(signature)
    });
    if let Some(proof) = proof {
        response["proof"] = json!(proof);
    } else {
        let consensus = to_pssz(&status.consensus);
        if psibase::sha256(&consensus) != head.header.consensusState {
            return Err(unavailable());
        }
        response["consensus"] = json!(to_hex_lower(consensus));
    }
    Ok(Some(response.to_string().into_bytes()))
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
            Ok(None)
        };
        match data {
            Ok(Some(answer)) => builder.ok(answer, if binary { MIME } else { "application/json" }),
            Ok(None) => refuse(404, br#"{"error":"No such deployment"}"#),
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
