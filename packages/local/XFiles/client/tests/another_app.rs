//! ANOTHER APP OPENS A HOST SESSION AS ITSELF with the shared crates: a
//! whole plugin for an app called `chat`, made here from the two macros
//! (these are the lines an app adds), run in the test broker. Its session
//! names `chat` and holds under the account's key in `chat`; under the
//! key of any other app (Files') the host's own check refuses it.

use hosts_client_api::Host as Row;
use key_roots_client_api::keys::{self, KIND_ENC, KIND_SIG};
use key_roots_client_api::{number_of, state as roots_state, Entry};
use psibase_client_plugin::envelope::{Envelope, HOST, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::rt::{self, testing as broker};
use xfiles_client_api::{state, Hello, Opening};
use xfiles_wire as wire;

// ---- THE WHOLE OF AN APP'S PART (api crate: the first line; plugin: the rest)
mod chat_hosts {
    xfiles_client_api::hosts_interface!("chat.hosts");
}
xfiles_client::hosts_handler!(Hosts, chat_hosts::ApiHandler);
psibase_client_plugin::export! {
    interfaces: [chat_hosts::api::Tag],
    tables: [xfiles_client::RootSeen],
    dispatch: |m: psibase_client_plugin::Incoming| async move { chat_hosts::api_dispatch(&Hosts, &m.method, &m.body).await },
}
use __dispatcher as plugin;
// ----

const CHAIN_HEX: &str = "0707070707070707070707070707070707070707070707070707070707070707";
const CHAIN: [u8; 32] = [7; 32];
const DOMAIN: &str = "psinet.example";
const NOW: u64 = 1_800_000_000_000;
const HOST_SECRET: [u8; 32] = [0xA1; 32];

fn secrets(account: &str) -> (keys::Xprv, keys::Xprv) {
    let number = number_of(account).unwrap();
    (
        keys::root_private(&[1; 32], &CHAIN, number, KIND_ENC).unwrap(),
        keys::root_private(&[1; 32], &CHAIN, number, KIND_SIG).unwrap(),
    )
}
fn scope(app: &str) -> keys::Scope {
    keys::Scope {
        chain_id: CHAIN,
        account: number_of("alice").unwrap(),
        app: number_of(app).unwrap(),
    }
}
fn sig_key(app: &str) -> [u8; 33] {
    keys::app_public(
        &secrets("alice").1.public().unwrap(),
        number_of(app).unwrap(),
    )
    .unwrap()
}

/// Serves what the plugin asks of the registry, the key roots and the
/// vault. THE VAULT signs with alice's key in the app that ASKS: `chat`.
fn serve(request: Option<u64>) -> Option<Envelope> {
    let mut reply = None;
    for _ in 0..2000 {
        let out = broker::sent();
        if out.is_empty() {
            return reply;
        }
        for envelope in out {
            if request.is_some() && envelope.in_reply_to == request {
                reply = Some(envelope);
                continue;
            }
            if envelope.in_reply_to.is_some() || envelope.request == 0 {
                continue;
            }
            let body = match (envelope.to.as_str(), envelope.method.as_str()) {
                ("hosts", "host") => psio::to_pssz(&Some(Row {
                    account: "hosta".into(),
                    domains: vec![DOMAIN.into()],
                    key: wire::host_public(&HOST_SECRET).unwrap().to_vec(),
                    ..Row::default()
                })),
                ("key-roots", "roots_of") => {
                    let (enc, sig) = secrets("alice");
                    psio::to_pssz(&vec![Entry {
                        account: "alice".into(),
                        state: roots_state::ROOTS,
                        version: 1,
                        suite: keys::SUITE,
                        enc_root: enc.public().unwrap().encode().to_vec(),
                        sig_root: sig.public().unwrap().encode().to_vec(),
                    }])
                }
                (HOST, "app_sign") => {
                    let a: args::app_sign = psio::from_pssz(&envelope.body).unwrap();
                    let secret =
                        keys::app_private(&secrets("alice").1, number_of("chat").unwrap()).unwrap();
                    psio::to_pssz(
                        &a.items
                            .iter()
                            .map(|item| {
                                keys::sign_for(
                                    &secret,
                                    &scope("chat"),
                                    &item.context,
                                    item.digest.as_slice().try_into().unwrap(),
                                )
                                .unwrap()
                                .to_vec()
                            })
                            .collect::<Vec<Vec<u8>>>(),
                    )
                }
                (HOST, "subscribe") => continue,
                (to, method) => panic!("the plugin asked {to} for {method}"),
            };
            broker::reply(plugin, envelope.request, OK, body);
        }
    }
    panic!("the plugin never came to rest");
}

fn call(
    from: &str,
    origin: &str,
    request: u64,
    method: &str,
    body: Vec<u8>,
) -> Result<Vec<u8>, String> {
    rt::deliver(
        Envelope {
            instance: rt::instance(),
            request,
            from: from.to_string(),
            origin: Some(origin.to_string()),
            method: method.to_string(),
            body,
            ..Envelope::default()
        },
        plugin,
    );
    let reply = serve(Some(request)).expect("an answer");
    if reply.method == OK {
        Ok(reply.body)
    } else {
        Err(String::from_utf8_lossy(&reply.body).to_string())
    }
}

#[test]
fn another_app_opens_a_session_as_itself_and_as_nobody_else() {
    broker::reset();
    broker::set_now(NOW);
    broker::login(plugin, "alice", "chat", CHAIN_HEX);
    serve(None);

    // Files' page (or any other app's) asking chat's plugin: refused by the gate, before anything is made.
    for (from, origin) in [("ipfs/view", "ipfs"), ("ipfs", "ipfs"), ("ipfs", "chat")] {
        let refused = call(
            from,
            origin,
            11,
            "host_hello",
            psio::to_pssz(&(DOMAIN.to_string(),)),
        );
        assert!(
            refused.unwrap_err().contains("own page only"),
            "{from} from {origin}"
        );
    }

    // Chat's own page: the same three steps as Files.
    let hello: Hello = psio::from_pssz(
        &call(
            "chat/view",
            "chat",
            12,
            "host_hello",
            psio::to_pssz(&(DOMAIN.to_string(),)),
        )
        .unwrap(),
    )
    .unwrap();
    let asked: wire::Challenge = psio::from_pssz(&hello.body).unwrap();
    let signed = wire::ChallengeSigned {
        account: "hosta".into(),
        domain: asked.domain,
        time_ms: NOW,
        nonce: asked.nonce,
        host_nonce: vec![9; 16],
    };
    let signature = wire::host_sign(&HOST_SECRET, &wire::challenge_digest(&signed)).unwrap();
    let answer = psio::to_pssz(&wire::ChallengeAnswer { signed, signature });
    let opening: Opening = psio::from_pssz(
        &call(
            "chat/view",
            "chat",
            13,
            "host_open",
            psio::to_pssz(&(DOMAIN.to_string(), answer)),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(opening.state, state::OK, "{}", opening.why);

    // THE SESSION NAMES chat (no argument said so) and holds under alice's key in chat: the host's own check.
    let request: wire::SessionRequest = psio::from_pssz(&opening.body).unwrap();
    assert_eq!(
        (
            request.session.app.as_str(),
            request.session.account.as_str()
        ),
        ("chat", "alice")
    );
    assert_eq!(
        wire::check_session(&request, "hosta", DOMAIN, &CHAIN, &sig_key("chat"), NOW),
        Ok(())
    );

    // AS ANOTHER APP: the host derives the key of the app the session NAMES. The same signature with the name
    // changed to Files, and the untouched session held against Files' key: both refused.
    let mut forged = request.clone();
    forged.session.app = "ipfs".into();
    assert!(wire::check_session(&forged, "hosta", DOMAIN, &CHAIN, &sig_key("ipfs"), NOW).is_err());
    assert!(wire::check_session(&forged, "hosta", DOMAIN, &CHAIN, &sig_key("chat"), NOW).is_err());
    assert!(wire::check_session(&request, "hosta", DOMAIN, &CHAIN, &sig_key("ipfs"), NOW).is_err());
}
