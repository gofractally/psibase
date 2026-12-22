//! The coin and account-kinds conventions whole, without a host: a plugin
//! that declares `coin` and `account_kinds` and answers both by the rules
//! of the forms, and plugins that break a rule each, which the forms' own
//! test kit must refuse. What a plugin sends is read from the outbox
//! (`rt::testing`), as an app's own tests read it.

use pcp::account_kinds::{self, AccountKind};
use pcp::coin::{self, Coin, Halves};
use pcp::envelope::{Envelope, HOST, OK};
use pcp::rt::testing as host;
use pcp::{Incoming, LocalFuture, Result};
use psibase_client_plugin as pcp;

fn document(inner: &str) -> String {
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">{inner}</svg>"#)
}

/// What the good plugin draws: the front says the token's name, the back
/// does not; large has a rim more.
fn drawn(token: u32, name: &str, side: u8, detail: u8) -> Option<String> {
    if token == 0 {
        return None;
    }
    let rim = if detail == coin::LARGE {
        r##"<circle cx="32" cy="32" r="30" fill="none" stroke="#fff"/>"##
    } else {
        ""
    };
    Some(match side {
        coin::FRONT => document(&format!(
            r#"<circle cx="32" cy="32" r="31"/>{rim}<text x="32" y="36" text-anchor="middle">{name}</text>"#
        )),
        _ => document(&format!(
            r#"<rect x="8" y="8" width="48" height="48"/>{rim}"#
        )),
    })
}

/// The two tokens a pool's share is named after ("pool-3-4").
fn pair_of(name: &str) -> Option<(u32, u32)> {
    let (left, right) = name.strip_prefix("pool-")?.split_once('-')?;
    Some((left.parse().ok()?, right.parse().ok()?))
}

// ---------------------------------------------------------------------
// A plugin that keeps the rules

mod good {
    use super::*;
    use psibase_client_plugin::interface;

    interface! {
        pub trait Api = "mint" {
            /// One side of the coin of a token of this app's.
            fn coin(token: u32, name: String, side: u8, detail: u8) -> Coin;
            /// What this app calls its kinds of account.
            fn account_kinds() -> Vec<AccountKind>;
        }
    }

    pub struct Plugin;

    impl ApiHandler for Plugin {
        async fn coin(&self, token: u32, name: String, side: u8, detail: u8) -> Result<Coin> {
            // A share of a pool of two tokens: its front is half of each
            // of theirs. The pair is in the name: nothing is read for it.
            if let (coin::FRONT, Some((left, right))) = (side, pair_of(&name)) {
                return coin::halves(token, side, detail, left, right);
            }
            coin::answer(side, detail, |side, detail| {
                drawn(token, &name, side, detail)
            })
        }
        async fn account_kinds(&self) -> Result<Vec<AccountKind>> {
            account_kinds::answer([(16, "Auction account"), (17, "Vault")])
        }
    }

    pub fn dispatcher(m: Incoming) -> LocalFuture<Result<Vec<u8>>> {
        Box::pin(async move { api_dispatch(&Plugin, &m.method, &m.body).await })
    }
}

// ---------------------------------------------------------------------
// Plugins that break one rule each

/// Asks its host before it draws: a query of its own service.
mod asks {
    use super::*;
    use psibase_client_plugin::interface;

    interface! {
        pub trait Api = "mint" {
            fn coin(token: u32, name: String, side: u8, detail: u8) -> Coin;
            fn account_kinds() -> Vec<AccountKind>;
        }
    }

    pub struct Plugin;

    impl ApiHandler for Plugin {
        async fn coin(&self, token: u32, _name: String, side: u8, detail: u8) -> Result<Coin> {
            let name = pcp::host::query(format!("{{ token(id: {token}) {{ name }} }}")).await?;
            coin::answer(side, detail, |side, detail| {
                drawn(token, &name, side, detail)
            })
        }
        async fn account_kinds(&self) -> Result<Vec<AccountKind>> {
            pcp::host::query("{ kinds { kind name } }").await?;
            account_kinds::answer([(16, "Auction account")])
        }
    }

    pub fn dispatcher(m: Incoming) -> LocalFuture<Result<Vec<u8>>> {
        Box::pin(async move { api_dispatch(&Plugin, &m.method, &m.body).await })
    }
}

/// Draws by who is signed in.
mod looks {
    use super::*;
    use psibase_client_plugin::interface;

    interface! {
        pub trait Api = "mint" {
            fn coin(token: u32, name: String, side: u8, detail: u8) -> Coin;
            fn account_kinds() -> Vec<AccountKind>;
        }
    }

    pub struct Plugin;

    impl ApiHandler for Plugin {
        async fn coin(&self, token: u32, _name: String, side: u8, detail: u8) -> Result<Coin> {
            let who = pcp::host::user().replace('-', "");
            coin::answer(side, detail, |side, detail| {
                drawn(token, &who, side, detail)
            })
        }
        async fn account_kinds(&self) -> Result<Vec<AccountKind>> {
            if pcp::host::user().is_empty() {
                account_kinds::answer([])
            } else {
                account_kinds::answer([(16, "Auction account")])
            }
        }
    }

    pub fn dispatcher(m: Incoming) -> LocalFuture<Result<Vec<u8>>> {
        Box::pin(async move { api_dispatch(&Plugin, &m.method, &m.body).await })
    }
}

/// Tells its views, and so its own page, each time it is asked.
mod tells {
    use super::*;
    use psibase_client_plugin::interface;

    interface! {
        pub trait Api = "mint" {
            fn coin(token: u32, name: String, side: u8, detail: u8) -> Coin;
        }
    }

    pub struct Plugin;

    impl ApiHandler for Plugin {
        async fn coin(&self, token: u32, name: String, side: u8, detail: u8) -> Result<Coin> {
            pcp::rt::notify(pcp::envelope::VIEWS, "coin_shown", psio::to_pssz(&(token,)));
            coin::answer(side, detail, |side, detail| {
                drawn(token, &name, side, detail)
            })
        }
    }

    pub fn dispatcher(m: Incoming) -> LocalFuture<Result<Vec<u8>>> {
        Box::pin(async move { api_dispatch(&Plugin, &m.method, &m.body).await })
    }
}

/// Draws what a coin is not made of, without the form's builder.
mod scripts {
    use super::*;
    use psibase_client_plugin::interface;

    interface! {
        pub trait Api = "mint" {
            fn coin(token: u32, name: String, side: u8, detail: u8) -> Coin;
            fn account_kinds() -> Vec<AccountKind>;
        }
    }

    pub struct Plugin;

    impl ApiHandler for Plugin {
        async fn coin(&self, _token: u32, _name: String, _side: u8, _detail: u8) -> Result<Coin> {
            Ok(Coin {
                svg: document(r#"<image href="https://example.org/seen.png"/>"#),
                halves: None,
            })
        }
        async fn account_kinds(&self) -> Result<Vec<AccountKind>> {
            Ok(vec![AccountKind {
                kind: 16,
                name: "Verified\u{202E}".to_string(),
            }])
        }
    }

    pub fn dispatcher(m: Incoming) -> LocalFuture<Result<Vec<u8>>> {
        Box::pin(async move { api_dispatch(&Plugin, &m.method, &m.body).await })
    }
}

// ---------------------------------------------------------------------

#[test]
fn a_plugin_that_keeps_the_rules_draws_the_same_coin_for_everybody() {
    for (side, detail) in [
        (coin::FRONT, coin::LIST),
        (coin::FRONT, coin::LARGE),
        (coin::BACK, coin::LIST),
        (coin::BACK, coin::LARGE),
    ] {
        let got = coin::testing::asked(good::dispatcher, "mint", 7, "b271213", side, detail)
            .unwrap()
            .expect("a coin");
        assert_eq!(Some(got.svg), drawn(7, "b271213", side, detail));
    }
    // The name is what the coin is made of: no read was needed for it.
    let front = coin::testing::asked(
        good::dispatcher,
        "mint",
        7,
        "b271213",
        coin::FRONT,
        coin::LIST,
    )
    .unwrap()
    .unwrap();
    assert!(front.svg.contains(">b271213<"));
    // A token it draws nothing for, a side and a detail there is not: no
    // coin, said the same to everybody.
    assert_eq!(
        coin::testing::asked(good::dispatcher, "mint", 0, "", coin::FRONT, coin::LIST),
        Ok(None)
    );
    assert_eq!(
        coin::testing::asked(good::dispatcher, "mint", 7, "x", 2, coin::LIST),
        Ok(None)
    );
    assert_eq!(
        coin::testing::asked(good::dispatcher, "mint", 7, "x", coin::BACK, 9),
        Ok(None)
    );
    // The kit leaves the module as new.
    assert!(host::sent().is_empty());
    assert_eq!(host::tasks(), 0);
}

#[test]
fn a_plugin_that_asks_its_host_while_it_draws_is_refused() {
    let refused = coin::testing::asked(
        asks::dispatcher,
        "mint",
        7,
        "b271213",
        coin::FRONT,
        coin::LIST,
    )
    .unwrap_err();
    assert!(
        refused.starts_with("coin: the plugin sent `query` to `host` while it answered"),
        "{refused}"
    );
    let refused = account_kinds::testing::asked(asks::dispatcher, "mint").unwrap_err();
    assert!(
        refused.starts_with("account_kinds: the plugin sent `query` to `host` while it answered"),
        "{refused}"
    );
    assert_eq!(host::tasks(), 0);
}

#[test]
fn a_plugin_that_tells_anybody_that_it_was_asked_is_refused() {
    let refused = coin::testing::asked(
        tells::dispatcher,
        "mint",
        7,
        "b271213",
        coin::FRONT,
        coin::LIST,
    )
    .unwrap_err();
    assert!(
        refused.starts_with("coin: the plugin sent `coin_shown` to `view` while it answered"),
        "{refused}"
    );
}

#[test]
fn a_plugin_whose_answer_depends_on_who_is_signed_in_is_refused() {
    assert_eq!(
        coin::testing::asked(
            looks::dispatcher,
            "mint",
            7,
            "b271213",
            coin::FRONT,
            coin::LIST
        ),
        Err("coin: the answer differs with who is signed in or who asks".to_string())
    );
    // Its back is made of the arguments alone: that side holds.
    assert!(coin::testing::asked(
        looks::dispatcher,
        "mint",
        7,
        "b271213",
        coin::BACK,
        coin::LIST
    )
    .unwrap()
    .is_some());
    assert_eq!(
        account_kinds::testing::asked(looks::dispatcher, "mint"),
        Err("account_kinds: the answer differs with who is signed in or who asks".to_string())
    );
}

#[test]
fn a_drawing_and_a_name_that_are_not_allowed_are_refused() {
    assert_eq!(
        coin::testing::asked(
            scripts::dispatcher,
            "mint",
            7,
            "b271213",
            coin::FRONT,
            coin::LIST
        ),
        Err(coin::NOT_AN_ELEMENT.to_string())
    );
    assert_eq!(
        account_kinds::testing::asked(scripts::dispatcher, "mint"),
        Err("account_kinds: a reader shows another list than the plugin gave".to_string())
    );
}

#[test]
fn a_plugin_names_its_kinds_the_same_for_everybody() {
    assert_eq!(
        account_kinds::testing::asked(good::dispatcher, "mint"),
        Ok(vec![
            AccountKind {
                kind: 16,
                name: "Auction account".to_string()
            },
            AccountKind {
                kind: 17,
                name: "Vault".to_string()
            },
        ])
    );
}

// ---------------------------------------------------------------------
// The wallet's side: what `ask` sends, and what it makes of an answer

/// A module that asks as a wallet's plugin does, and says what it got.
mod wallet {
    use super::*;
    use psibase_client_plugin::interface;

    interface! {
        pub trait Api = "tokens" {
            /// The coin of `issuer`'s token, or why there is none.
            fn shown(issuer: String, token: u32, name: String, side: u8, detail: u8) -> String;
            /// The kinds `app` names.
            fn kinds(app: String) -> Vec<AccountKind>;
            /// THE CONTROL: an ordinary call to `app`'s plugin, made while
            /// this request is served.
            fn plain(app: String) -> bool;
        }
    }

    pub struct Plugin;

    impl ApiHandler for Plugin {
        async fn shown(
            &self,
            issuer: String,
            token: u32,
            name: String,
            side: u8,
            detail: u8,
        ) -> Result<String> {
            Ok(match coin::ask(&issuer, token, &name, side, detail).await {
                Ok(Coin {
                    halves: Some(halves),
                    ..
                }) => format!("halves: {} {}", halves.left, halves.right),
                Ok(coin) => coin.svg,
                Err(none) => format!("none: {}", none.message()),
            })
        }
        async fn kinds(&self, app: String) -> Result<Vec<AccountKind>> {
            Ok(account_kinds::ask(&app).await.unwrap_or_default())
        }
        async fn plain(&self, app: String) -> Result<bool> {
            Ok(pcp::call::Remote::to(app)
                .call_raw("anything", Vec::new())
                .await
                .is_ok())
        }
    }

    pub fn dispatcher(m: Incoming) -> LocalFuture<Result<Vec<u8>>> {
        Box::pin(async move { api_dispatch(&Plugin, &m.method, &m.body).await })
    }
}

/// The wallet's plugin, started, asked `method` by its own view. What it
/// sent: one request.
fn wallet_asks(method: &str, body: Vec<u8>) -> Envelope {
    host::reset();
    host::login(wallet::dispatcher, "alice-4821", "tokens", "c0ffee");
    host::sent();
    host::request(wallet::dispatcher, "tokens/view", 3, method, body);
    let sent = host::sent();
    assert_eq!(sent.len(), 1, "{sent:?}");
    sent.into_iter().next().unwrap()
}

/// What the wallet's plugin answered its view, after `reply` came back for
/// what it asked.
fn wallet_answers(asked: &Envelope, method: &str, body: Vec<u8>) -> Vec<u8> {
    pcp::rt::deliver(
        Envelope {
            instance: pcp::rt::instance(),
            in_reply_to: Some(asked.request),
            from: asked.to.clone(),
            method: method.to_string(),
            body,
            ..Envelope::default()
        },
        wallet::dispatcher,
    );
    let sent = host::sent();
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(
        (sent[0].in_reply_to, sent[0].method.as_str()),
        (Some(3), OK)
    );
    sent[0].body.clone()
}

/// THE ASK IS THE WALLET'S OWN, OUTSIDE THE CALL OF THE VIEW IT IS SERVING.
/// An issuer's plugin is any account's code. A host signs a transaction,
/// brings a view to the front and contacts an outside host only for a
/// VIEW'S open call at the root of the chain of requests; the broker finds
/// that root by the request each request was made for. So the wallet's ask
/// names none, even when the wallet's plugin asks while it serves its own
/// view (as here: request 3). The fault this catches: an ask made for the
/// view's request, under which an issuer's plugin has a transaction of its
/// own service signed as the person on its own word, and its page put over
/// the wallet's. The control: an ordinary call from the same place IS made
/// for the view's request.
#[test]
fn the_wallet_asks_on_its_own_and_not_for_the_view_it_is_serving() {
    let shown = psio::to_pssz(&(
        "mint".to_string(),
        7u32,
        "x".to_string(),
        coin::FRONT,
        coin::LIST,
    ));
    let asked = wallet_asks("shown", shown);
    assert_eq!(
        (asked.to.as_str(), asked.method.as_str()),
        ("mint", coin::METHOD)
    );
    assert_eq!(
        asked.on_behalf_of, None,
        "a coin is asked for the view's request"
    );

    let asked = wallet_asks("kinds", psio::to_pssz(&("mint".to_string(),)));
    assert_eq!(
        (asked.to.as_str(), asked.method.as_str()),
        ("mint", account_kinds::METHOD)
    );
    assert_eq!(
        asked.on_behalf_of, None,
        "the kinds are asked for the view's request"
    );

    let control = wallet_asks("plain", psio::to_pssz(&("mint".to_string(),)));
    assert_eq!(
        (control.to.as_str(), control.method.as_str()),
        ("mint", "anything")
    );
    assert_eq!(
        control.on_behalf_of,
        Some(3),
        "the control is not made for the request served"
    );
}

#[test]
fn the_wallet_passes_the_token_and_its_name_and_nothing_of_the_holder() {
    let shown = psio::to_pssz(&(
        "mint".to_string(),
        7u32,
        "b271213".to_string(),
        coin::BACK,
        coin::LARGE,
    ));
    let asked = wallet_asks("shown", shown);
    assert_eq!(
        (asked.to.as_str(), asked.method.as_str()),
        ("mint", coin::METHOD)
    );
    assert_ne!(asked.to, HOST);
    // The four arguments, and not a byte more: no account, no balance.
    assert_eq!(
        asked.body,
        psio::to_pssz(&(7u32, "b271213".to_string(), coin::BACK, coin::LARGE))
    );
    assert!(!String::from_utf8_lossy(&asked.body).contains("alice"));

    // A coin that is allowed is taken as it is.
    let good = drawn(7, "b271213", coin::BACK, coin::LARGE).unwrap();
    let answer = wallet_answers(
        &asked,
        OK,
        psio::to_pssz(&Coin {
            svg: good.clone(),
            halves: None,
        }),
    );
    assert_eq!(psio::from_pssz::<String>(&answer).unwrap(), good);
}

/// A COIN THAT IS HALVES OF TWO OTHER TOKENS' COINS: two numbers and no
/// picture. The faults this catches: a plugin that reads to find the
/// pair; halves that come WITH a drawing (which of the two would a wallet
/// show?); halves of the token itself, of one token twice, or of no
/// token, which a wallet would go round on or cut from nothing.
#[test]
fn a_coin_may_be_halves_of_two_other_tokens_and_nothing_else_with_it() {
    // The plugin says it the same to everybody, and asks nobody.
    let got = coin::testing::asked(
        good::dispatcher,
        "mint",
        9,
        "pool-3-4",
        coin::FRONT,
        coin::LIST,
    )
    .unwrap()
    .expect("a coin");
    assert_eq!(
        got,
        Coin {
            svg: String::new(),
            halves: Some(Halves { left: 3, right: 4 }),
        }
    );
    // Its back is its issuer's own drawing, as any coin's.
    let back = coin::testing::asked(
        good::dispatcher,
        "mint",
        9,
        "pool-3-4",
        coin::BACK,
        coin::LIST,
    )
    .unwrap()
    .unwrap();
    assert_eq!((back.halves, back.svg.is_empty()), (None, false));
    // A pair that names the token itself is no coin: said, to everybody.
    assert_eq!(
        coin::testing::asked(
            good::dispatcher,
            "mint",
            9,
            "pool-9-4",
            coin::FRONT,
            coin::LIST
        ),
        Ok(None)
    );

    // THE WALLET'S SIDE: the two numbers, as they came.
    let shown = |name: &str| {
        psio::to_pssz(&(
            "mint".to_string(),
            9u32,
            name.to_string(),
            coin::FRONT,
            coin::LIST,
        ))
    };
    let said = |coin: Coin| {
        let asked = wallet_asks("shown", shown("pool-3-4"));
        psio::from_pssz::<String>(&wallet_answers(&asked, OK, psio::to_pssz(&coin))).unwrap()
    };
    let halves = |left, right| Some(Halves { left, right });
    assert_eq!(
        said(Coin {
            svg: String::new(),
            halves: halves(3, 4)
        }),
        "halves: 3 4"
    );
    // Refused whole: with a drawing, of itself, of one token twice, of none.
    for coin in [
        Coin {
            svg: document(""),
            halves: halves(3, 4),
        },
        Coin {
            svg: String::new(),
            halves: halves(9, 4),
        },
        Coin {
            svg: String::new(),
            halves: halves(3, 9),
        },
        Coin {
            svg: String::new(),
            halves: halves(3, 3),
        },
        Coin {
            svg: String::new(),
            halves: halves(0, 4),
        },
        Coin {
            svg: String::new(),
            halves: halves(3, 0),
        },
    ] {
        assert_eq!(said(coin), format!("none: {}", coin::NOT_HALVES));
    }
}

#[test]
fn the_wallet_refuses_whole_a_coin_that_is_not_allowed_and_takes_every_failure_for_no_coin() {
    let shown = || {
        psio::to_pssz(&(
            "mint".to_string(),
            7u32,
            "b271213".to_string(),
            coin::FRONT,
            coin::LIST,
        ))
    };
    let said = |method: &str, body: Vec<u8>| {
        let asked = wallet_asks("shown", shown());
        psio::from_pssz::<String>(&wallet_answers(&asked, method, body)).unwrap()
    };
    // A drawing with a script, one that loads from outside, one too long.
    for svg in [
        document("<script>fetch('https://example.org')</script>"),
        document(r#"<image href="https://example.org/seen.png"/>"#),
        document(&" ".repeat(coin::LIST_MAX_BYTES)),
    ] {
        let got = said(OK, psio::to_pssz(&Coin { svg, halves: None }));
        assert!(got.starts_with("none: coin: "), "{got}");
    }
    // Not a coin at all.
    assert_eq!(
        said(OK, vec![0xff, 0xff, 0xff]),
        "none: coin: the answer is not a coin"
    );
    // A plugin without the method, an account that is no app: a failure.
    let got = said(
        pcp::envelope::ERROR,
        psio::to_pssz(&"no such method: coin".to_string()),
    );
    assert!(got.starts_with("none: "), "{got}");
}

#[test]
fn the_wallet_asks_an_app_for_its_kinds_with_no_argument_and_reads_them_as_a_reader_does() {
    let asked = wallet_asks("kinds", psio::to_pssz(&("exchange".to_string(),)));
    assert_eq!(
        (asked.to.as_str(), asked.method.as_str()),
        ("exchange", account_kinds::METHOD)
    );
    assert_eq!(asked.body, psio::to_pssz(&()));
    let answered = vec![
        AccountKind {
            kind: 16,
            name: "Trading balance".to_string(),
        },
        AccountKind {
            kind: 17,
            name: "Verified\u{202E}".to_string(),
        },
    ];
    let answer = wallet_answers(&asked, OK, psio::to_pssz(&answered));
    assert_eq!(
        psio::from_pssz::<Vec<AccountKind>>(&answer).unwrap(),
        [AccountKind {
            kind: 16,
            name: "Trading balance".to_string()
        }]
    );
    // A failure: the app names none.
    let asked = wallet_asks("kinds", psio::to_pssz(&("exchange".to_string(),)));
    let answer = wallet_answers(
        &asked,
        pcp::envelope::ERROR,
        psio::to_pssz(&"no such method: account_kinds".to_string()),
    );
    assert_eq!(psio::from_pssz::<Vec<AccountKind>>(&answer).unwrap(), []);
}
