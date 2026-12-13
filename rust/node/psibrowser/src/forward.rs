//! Transactions out of a node that does not produce.
//!
//! A psibase node forwards a transaction it was given to the producers
//! only if it is a producer itself; any other node keeps it until it
//! expires. The node of a browser is never a producer, so nothing its user
//! signs would reach the chain. Here the node's forwarded transactions
//! (`run::Embedding::forward_to_producers`) are given to its peers instead, the
//! way anybody gives a node a transaction: `POST /push_transaction` at the
//! peer's `transact`. The transaction carries its own proofs; the peer
//! trusts this node with nothing. The local node still follows it and
//! answers its own callers when the block that has it arrives.
//!
//! Peers over plain HTTP only: there is no TLS in this program yet.

use psibase::{Action, MethodNumber, SignedTransaction};
use psinode::run::Forwarder;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

/// Where a peer takes transactions: `transact.<host>:<port>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub host: String,
    pub port: u16,
}

impl Target {
    /// Of a peer as it is named to the node (`http://psibase.localhost:8080`,
    /// `psibase.localhost:8080`). `None`: not one this can post to.
    pub fn of_peer(peer: &str) -> Option<Target> {
        let rest = match peer.split_once("://") {
            Some(("http", rest)) | Some(("ws", rest)) => rest,
            Some(_) => return None,
            None => peer,
        };
        let authority = rest.split(['/', '?', '#']).next()?;
        if authority.is_empty() || authority.contains('@') || authority.starts_with('[') {
            return None;
        }
        let (host, port) = match authority.rsplit_once(':') {
            Some((host, port)) => (host, port.parse().ok()?),
            None => (authority, 80),
        };
        Some(Target {
            host: format!("transact.{host}"),
            port,
        })
    }
}

/// The transaction of a message a node's services sent to the producers,
/// packed as `push_transaction` takes it; `None` for any other message.
pub fn transaction_of(message: &[u8]) -> Option<Vec<u8>> {
    let action: Action = psio::from_pssz(message).ok()?;
    // The service that forwards transactions is named by the chain (it
    // has been `r-transact` and `transact+1`); what is recognised is the
    // message: `recv` of one signed transaction.
    if action.method != MethodNumber::from("recv") {
        return None;
    }
    let (transaction,): (SignedTransaction,) = psio::from_pssz(&action.rawData).ok()?;
    Some(psio::to_pssz(&transaction))
}

fn post(target: &Target, body: &[u8]) -> Result<String, String> {
    let address = (target.host.as_str(), target.port);
    let mut stream = TcpStream::connect(address).map_err(|e| e.to_string())?;
    let limit = Some(Duration::from_secs(15));
    stream.set_read_timeout(limit).map_err(|e| e.to_string())?;
    stream.set_write_timeout(limit).map_err(|e| e.to_string())?;
    let head = format!(
        "POST /push_transaction HTTP/1.1\r\nHost: {}:{}\r\nContent-Type: application/octet-stream\r\nAccept: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        target.host,
        target.port,
        body.len()
    );
    stream
        .write_all(head.as_bytes())
        .map_err(|e| e.to_string())?;
    stream.write_all(body).map_err(|e| e.to_string())?;
    let mut answer = Vec::new();
    let _ = stream.take(4096).read_to_end(&mut answer);
    let text = String::from_utf8_lossy(&answer);
    let status = text.lines().next().unwrap_or("").to_string();
    if status
        .split(' ')
        .nth(1)
        .is_some_and(|code| code.starts_with('2'))
    {
        Ok(status)
    } else {
        Err(if status.is_empty() {
            "no answer".to_string()
        } else {
            status
        })
    }
}

/// What a browser's node does with the transactions it would have dropped:
/// each goes to every peer, on a thread of this module's. `None`: no peer
/// this can post to.
pub fn to_peers(peers: &[String]) -> Option<Forwarder> {
    let targets: Vec<Target> = peers
        .iter()
        .filter_map(|peer| Target::of_peer(peer))
        .collect();
    for peer in peers {
        if Target::of_peer(peer).is_none() {
            eprintln!("psibrowser: transactions are not forwarded to {peer}: only peers over plain http are");
        }
    }
    if targets.is_empty() {
        return None;
    }
    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    std::thread::Builder::new()
        .name("psibrowser-forward".to_string())
        .spawn(move || {
            for transaction in rx {
                for target in &targets {
                    match post(target, &transaction) {
                        Ok(status) => {
                            if std::env::var_os("PSIBROWSER_TRACE").is_some() {
                                eprintln!(
                                    "psibrowser: transaction forwarded to {}:{}: {status}",
                                    target.host, target.port
                                );
                            }
                        }
                        Err(e) => eprintln!(
                            "psibrowser: transaction not forwarded to {}:{}: {e}",
                            target.host, target.port
                        ),
                    }
                }
            }
        })
        .ok()?;
    let tx = Mutex::new(tx);
    Some(Forwarder(Arc::new(move |message: Vec<u8>| {
        if std::env::var_os("PSIBROWSER_TRACE").is_some() {
            eprintln!(
                "psibrowser: a message for the producers, {} bytes, a transaction: {}",
                message.len(),
                transaction_of(&message).is_some()
            );
        }
        if let Some(transaction) = transaction_of(&message) {
            if let Ok(tx) = tx.lock() {
                let _ = tx.send(transaction);
            }
        }
    })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use psibase::AccountNumber;

    #[test]
    fn where_a_peer_takes_transactions() {
        let at = |host: &str, port| {
            Some(Target {
                host: host.to_string(),
                port,
            })
        };
        assert_eq!(
            Target::of_peer("http://psibase.localhost:8080"),
            at("transact.psibase.localhost", 8080)
        );
        assert_eq!(
            Target::of_peer("http://psibase.localhost:8080/"),
            at("transact.psibase.localhost", 8080)
        );
        assert_eq!(
            Target::of_peer("psibase.localhost:8080"),
            at("transact.psibase.localhost", 8080)
        );
        assert_eq!(
            Target::of_peer("http://example.com"),
            at("transact.example.com", 80)
        );
        for other in [
            "https://example.com",
            "/tmp/socket",
            "http://",
            "http://a@b:1",
            "http://x:notaport",
        ] {
            assert_eq!(Target::of_peer(other), None, "{other}");
        }
    }

    #[test]
    fn the_transaction_of_a_forwarded_message() {
        let transaction = SignedTransaction {
            proofs: vec![vec![1, 2, 3]],
            ..Default::default()
        };
        let message = |service: &str, method: &str| {
            psio::to_pssz(&Action {
                sender: AccountNumber::default(),
                service: service.parse().unwrap(),
                method: MethodNumber::from(method),
                rawData: psio::to_pssz(&(transaction.clone(),)).into(),
            })
        };
        assert_eq!(
            transaction_of(&message("r-transact", "recv")),
            Some(psio::to_pssz(&transaction))
        );
        assert_eq!(transaction_of(&message("r-transact", "other")), None);
        assert_eq!(transaction_of(b"not an action"), None);
    }
}

#[cfg(test)]
mod captured {
    use super::*;
    /// What a node's `r-transact` sent to the producers for `psibase create
    /// -i viabrowser` (captured from a running node, 2026-12-04).
    pub const MESSAGE: &str = "1c00000000549c8fba633108018c95ac26bcac0d51f7fb20000000001c000000040000000400000008000000080000008600000017000000da89126b00000000202f2dc500000c170000007a00000008000000310000001c000000006c9b91d490c204006c9b91d490c204a2ad49b6d30480401c0000000800f8164c6b4d7b0e1c0000000078a7603c2fb90c006c9b91d490c2044aad3a8e26c000001c0000001100f8164c6b4d7b0e005c7da67944fd0400";

    pub fn bytes() -> Vec<u8> {
        (0..MESSAGE.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&MESSAGE[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn a_captured_message_gives_its_transaction() {
        let transaction = transaction_of(&bytes()).expect("a transaction");
        let signed: SignedTransaction =
            psio::from_pssz(&transaction).expect("packed as push_transaction takes it");
        assert!(signed.proofs.is_empty());
    }
}
