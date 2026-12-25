//! The nft service's client plugin: `nft`'s `/client/client-plugin.wasm`.
//!
//! FOR ITS OWN APP'S VIEW it is the store: it holds the signed-in
//! account's picture of the service (`picture`: what the account owns,
//! the offers to it and by it, the issuers whose NFTs it accepts at once),
//! started from one subscription's answer and kept current by the
//! service's events (`nft_core::ui::NftUi`), and answers live queries from
//! it (`live`, the schema of `query`). What the user does there is an
//! intent: one transaction of one action of the service, opened and
//! submitted here, shown at once as not yet confirmed.
//!
//! FOR ANOTHER APP'S PLUGIN it adds the nft service's two user actions to
//! a transaction it is handed (`accept`, `offer`).
//!
//! AN ACCOUNT IS ITS NUMBER (`names`): held and compared as that, worded
//! as a name only for a person to read, and a name a person typed is the
//! account the host has under exactly that spelling.
//!
//! WHO MAY CALL EACH METHOD
//!
//! | method                                   | this app's own view | another app's plugin | anybody else |
//! |------------------------------------------|---------------------|----------------------|--------------|
//! | `live`                                   | yes                 | no                   | no           |
//! | `mint`, `give`, `take`, `take_back`,     | yes                 | no                   | no           |
//! | `burn`, `set_auto_accept`                |                     |                      |              |
//! | `offers`                                 | yes                 | no                   | no           |
//! | `accept`, `offer`                        | no                  | yes                  | no           |
//!
//! "This app's own view": the request began in a view of this app and is
//! sent by a view.

pub use nft_client_api as api;

pub mod events;
pub mod names;
pub mod node;
pub mod picture;
pub mod query;

use api::{ApiHandler, Offer};
use picture::Change;
use psibase::services::nft::Wrapper as Service;
use psibase::{AccountNumber, Memo, ServiceWrapper};
use psibase_client_plugin::{
    self as pcp, envelope, host, live::Live, Connection, Edge, Error, Page, PageInfo, Result,
};
use serde::Deserialize;

struct Nft;

/// Whether the request began in a view of this app and is sent by a view.
fn own_view() -> bool {
    host::origin() == host::service() && envelope::is_view(&host::sender())
}

fn own_view_only() -> Result<()> {
    if !own_view() {
        return Err(Error::new(api::live::NOT_YOURS));
    }
    Ok(())
}

/// AN INTENT OF THIS APP'S OWN VIEW: `action`, one action of the service,
/// in ONE transaction that this plugin opens and submits. The
/// transaction's id. `change`, what the action does, shows in every open
/// live query at once, marked as not yet confirmed; it is taken off again
/// when the chain has said what became of it (the service's event of it,
/// folded into the picture), or when the chain refused it.
///
/// `method` is the action's name as the service declares it; its
/// arguments are packed by the service's own mirror (`Service::pack()`).
async fn act(change: Change, method: &str, action: psibase::Action) -> Result<String> {
    debug_assert_eq!(psibase::MethodNumber::from(method), action.method);
    let mut transaction = host::transaction();
    transaction.add(method, action.rawData.to_vec());
    let change = picture::begin(change);
    match transaction.submit().await {
        Ok(applied) => {
            picture::confirm(change, applied.block.clone());
            Ok(applied.id)
        }
        Err(error) => {
            picture::drop_change(change);
            Err(error)
        }
    }
}

fn from_a_plugin() -> Result<String> {
    let sender = host::sender();
    if envelope::is_view(&sender) || sender == envelope::HOST {
        return Err(Error::new(
            "this adds to a transaction another plugin opened: it is called by a plugin",
        ));
    }
    Ok(sender)
}

fn signed_in() -> Result<String> {
    let user = host::user();
    if user.is_empty() {
        return Err(Error::new("not-signed-in: sign in first"));
    }
    Ok(user)
}

fn memo(text: String) -> Result<Memo> {
    Memo::new(text).map_err(|_| Error::new("the memo is too long"))
}

/// The issuer that is listed as `text` among those the user is shown as
/// accepted at once (`mine.autoAccept`: what is held, with the user's own
/// unconfirmed changes laid over it). None: no row is listed so, or
/// nothing is held yet.
fn listed_issuer(text: &str) -> Option<AccountNumber> {
    let shown = picture::shown(names::me())?;
    names::listed(text, shown.held.auto_accept.iter().copied())
}

#[derive(Deserialize)]
struct Details {
    issuer: Named,
    owner: Named,
}
#[derive(Deserialize)]
struct Named {
    account: String,
}

/// Who issued an NFT and who owns it now: each as its number (the service
/// says an account as the text of its number).
async fn details(id: u32) -> Result<(AccountNumber, AccountNumber)> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Data {
        nft_details: Option<Details>,
    }
    #[derive(Deserialize)]
    struct Answer {
        data: Option<Data>,
    }
    let text = host::query(format!(
        "query {{ nftDetails(nftId: {id}) {{ issuer {{ account }} owner {{ account }} }} }}"
    ))
    .await?;
    let answer: Answer = serde_json::from_str(&text)
        .map_err(|e| Error::new(format!("the nft service's answer: {e}")))?;
    let found = answer
        .data
        .and_then(|d| d.nft_details)
        .ok_or_else(|| Error::new(format!("there is no NFT {id}")))?;
    let account = |said: &str| {
        names::number_of(said)
            .ok_or_else(|| Error::new(format!("the nft service's answer: {said} is no account")))
    };
    Ok((
        account(&found.issuer.account)?,
        account(&found.owner.account)?,
    ))
}

impl ApiHandler for Nft {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        Ok(())
    }

    async fn offers(&self, page: Page) -> Result<Connection<Offer>> {
        // What the user was offered, and what they offered, is the
        // user's alone: for this app's own view (the broker writes the
        // sender and the app whose view started the request). No other
        // app's plugin reads it; none needs it today.
        let (sender, origin) = (host::sender(), host::origin());
        if !(envelope::is_view(&sender) && origin == host::service()) {
            let who = if sender.is_empty() {
                "nobody".to_string()
            } else {
                sender
            };
            return Err(Error::new(format!("{who} may not read the NFTs offered to you or by you: they are shown in the nft app only")));
        }
        page.size()?;
        let user = host::user();
        if user.is_empty() {
            return Ok(Connection::default());
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Credit {
            creditor: String,
            debitor: String,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Row {
            nft_id: u32,
            credit: Credit,
        }
        #[derive(Deserialize)]
        struct RowEdge {
            node: Row,
            cursor: String,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Info {
            has_next_page: bool,
            has_previous_page: bool,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Pending {
            edges: Vec<RowEdge>,
            page_info: Info,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Data {
            user_pending: Pending,
        }
        #[derive(Deserialize)]
        struct Answer {
            data: Option<Data>,
            errors: Option<serde_json::Value>,
        }
        // The service pages: the page asked for is the page asked of it.
        // A cursor is only what an earlier answer handed out; anything
        // else cannot end the query's text.
        let cursor = |c: &Option<String>| -> Result<Option<String>> {
            match c {
                Some(c)
                    if c.chars().all(|ch| {
                        ch.is_ascii_alphanumeric() || ch == '+' || ch == '/' || ch == '='
                    }) =>
                {
                    Ok(Some(c.clone()))
                }
                Some(_) => Err(Error::new("not a cursor of this list")),
                None => Ok(None),
            }
        };
        let mut arguments = format!("user: \"{user}\"");
        if let Some(n) = page.first {
            arguments.push_str(&format!(
                ", first: {}",
                n.min(psibase_client_plugin::page::MAX_PAGE)
            ));
        }
        if let Some(n) = page.last {
            arguments.push_str(&format!(
                ", last: {}",
                n.min(psibase_client_plugin::page::MAX_PAGE)
            ));
        }
        if let Some(c) = cursor(&page.after)? {
            arguments.push_str(&format!(", after: \"{c}\""));
        }
        if let Some(c) = cursor(&page.before)? {
            arguments.push_str(&format!(", before: \"{c}\""));
        }
        let text = host::query(format!(
            "query {{ userPending({arguments}) {{ edges {{ node {{ nftId credit {{ creditor debitor }} }} cursor }} pageInfo {{ hasNextPage hasPreviousPage }} }} }}"
        ))
        .await?;
        let answer: Answer = serde_json::from_str(&text)
            .map_err(|e| Error::new(format!("the nft service's answer: {e}")))?;
        let pending = match (answer.data, answer.errors) {
            (Some(data), _) => data.user_pending,
            (None, errors) => {
                return Err(Error::new(format!(
                    "the nft service refused the query: {}",
                    errors.unwrap_or_default()
                )))
            }
        };
        // THE SERVICE SAYS AN ACCOUNT AS THE TEXT OF ITS NUMBER: each is
        // held as that number, an offer is the user's to accept where its
        // debitor has the user's NUMBER, and both accounts are worded by
        // name for the person who reads the list, asked of the host
        // together. (A text that is no account's is nobody.)
        let me = names::me();
        let said = |text: &str| names::number_of(text).unwrap_or_default();
        let rows: Vec<(String, u32, AccountNumber, AccountNumber)> = pending
            .edges
            .into_iter()
            .map(|e| {
                (
                    e.cursor,
                    e.node.nft_id,
                    said(&e.node.credit.creditor),
                    said(&e.node.credit.debitor),
                )
            })
            .collect();
        let edges: Vec<Edge<Offer>> = names::worded_now(|| {
            rows.iter()
                .map(|(cursor, id, creditor, debitor)| Edge {
                    cursor: cursor.clone(),
                    node: Offer {
                        id: *id,
                        incoming: *debitor == me,
                        creditor: names::written(*creditor),
                        debitor: names::written(*debitor),
                    },
                })
                .collect()
        })
        .await?;
        Ok(Connection {
            page_info: PageInfo {
                has_next_page: pending.page_info.has_next_page,
                has_previous_page: pending.page_info.has_previous_page,
                start_cursor: edges.first().map(|e| e.cursor.clone()).unwrap_or_default(),
                end_cursor: edges.last().map(|e| e.cursor.clone()).unwrap_or_default(),
            },
            edges,
            block: 0,
        })
    }

    async fn accept(&self, tx: u64, id: u32, memo_text: String) -> Result<()> {
        // Accepting what was offered takes nothing from the user: any
        // plugin may add it to a transaction the user then sees.
        from_a_plugin()?;
        signed_in()?;
        let action = Service::pack().debit(id, memo(memo_text)?);
        host::join_transaction(tx)
            .add(action.method.to_string(), action.rawData.to_vec())
            .await
    }

    async fn offer(&self, tx: u64, id: u32, to: String, memo_text: String) -> Result<()> {
        let sender = from_a_plugin()?;
        signed_in()?;
        let to_account = AccountNumber::from_exact(&to)
            .map_err(|_| Error::new(format!("{to} is not an account")))?;
        // Offering gives something away. The app that issued the NFT
        // asks unasked; from any other app the user is asked
        // here, by the client, besides what the transaction shows.
        // (WHICH APP CALLS IS TOLD BY ITS NUMBER: the broker stamps the
        // app's name, the service says the issuer as the text of its
        // number. The question says the issuer by its name.)
        let (issuer, _) = details(id).await?;
        if names::number_of(&sender) != Some(issuer) {
            let issuer = names::worded_now(|| names::written(issuer)).await?;
            let question = host::Question {
                title: format!("Let {sender} offer your NFT {id} to {to}?"),
                text: format!("NFT {id} was issued by {issuer}. The app {sender} asks to offer it to {to}.\nOnce {to} accepts it, it is theirs."),
                choices: vec!["Offer it".to_string(), "No".to_string()],
            };
            if host::ask(question).await? != 0 {
                return Err(Error::new("declined: you did not let the NFT be offered"));
            }
        }
        let action = Service::pack().credit(id, to_account, memo(memo_text)?);
        host::join_transaction(tx)
            .add(action.method.to_string(), action.rawData.to_vec())
            .await
    }

    async fn live(&self, query: Vec<u8>) -> Result<Live> {
        // What an account has is the account's alone: for this app's own
        // view (as `offers`), and nobody else is answered anything.
        if !own_view() {
            return Err(Error::new(
                "a live query is opened by the nft app's own view",
            ));
        }
        // (Withdrawn: this task is dropped where it waits, and the reader with it.)
        let reader = picture::Reader::open();
        let changed = picture::changed();
        pcp::live::serve(&changed, || evaluate(&query, &reader)).await
    }

    async fn mint(&self) -> Result<String> {
        own_view_only()?;
        signed_in()?;
        act(Change::Mint, "mint", Service::pack().mint(None)).await
    }

    async fn give(&self, id: u32, to: String, memo_text: String) -> Result<String> {
        own_view_only()?;
        let user = signed_in()?;
        // (The name a person typed: the account the host has under it.
        // What is no account is refused here, before anything is sent.)
        let to_account = names::typed(&to).await?;
        // (The service is the judge; this says the plain mistake before a
        // transaction is made. Told by the NUMBER.)
        if to_account == names::me() {
            return Err(Error::new(format!(
                "{user} is you: an NFT is offered to another account"
            )));
        }
        // THE SERVICE'S `transfer`: the NFT is offered to `to`, and where
        // `to` accepts this issuer's NFTs at once it is `to`'s in the same
        // action. Which of the two is `to`'s to know and the service's to
        // say: until its events come the NFT shows as on offer.
        act(
            Change::Give {
                nft: id,
                to: to_account,
            },
            "transfer",
            Service::pack().transfer(id, to_account, memo(memo_text)?),
        )
        .await
    }

    async fn take(&self, id: u32, memo_text: String) -> Result<String> {
        own_view_only()?;
        signed_in()?;
        act(
            Change::Take { nft: id },
            "debit",
            Service::pack().debit(id, memo(memo_text)?),
        )
        .await
    }

    async fn take_back(&self, id: u32, memo_text: String) -> Result<String> {
        own_view_only()?;
        signed_in()?;
        act(
            Change::TakeBack { nft: id },
            "uncredit",
            Service::pack().uncredit(id, memo(memo_text)?),
        )
        .await
    }

    async fn burn(&self, id: u32) -> Result<String> {
        own_view_only()?;
        signed_in()?;
        act(Change::Burn { nft: id }, "burn", Service::pack().burn(id)).await
    }

    async fn set_auto_accept(&self, issuer: String, on: bool) -> Result<String> {
        own_view_only()?;
        signed_in()?;
        // TO STOP is of a row this plugin listed (`mine.autoAccept`), said
        // by the text it was listed as: that row's issuer, and nobody is
        // asked. (The service does not ask whether an issuer exists: a row
        // may be of an issuer no account is registered under, or of one
        // the host has no spelling for, listed as the text of its number.)
        let listed = if on { None } else { listed_issuer(&issuer) };
        // Otherwise, and to turn ON: the name a person typed, which is the
        // account the host has under it. What is no account is refused
        // here, before anything is sent.
        let issuer = match listed {
            Some(issuer) => issuer,
            None => names::typed(&issuer).await?,
        };
        act(
            Change::AutoAccept { issuer, on },
            "setAutoDebit",
            Service::pack().setAutoDebit(issuer, on),
        )
        .await
    }
}

/// One answer of a live query: the query run over what is held, after the
/// account's NFTs were read if the query selects them and they are not
/// held yet. A query that was just opened while the service's events are
/// not followed has them read again first.
///
/// THE ACCOUNTS OF THE ANSWER ARE NAMED TOGETHER (`names::worded_now`): the
/// answer is made, and where it had to write an account whose number does
/// not give its name back and whose spelling is not known yet, the host is
/// asked for all of those in one call and the answer is made again.
/// Nothing of the nft service is read for it, and what is held is not
/// changed by it.
async fn evaluate(query: &[u8], reader: &picture::Reader) -> Result<Live> {
    let user = host::user();
    let mut navigated = reader.just_opened();
    // (The second round has what the first noted; the bound is for a
    // picture that is let go of while it is read.)
    for _ in 0..4 {
        let (answer, selected, pending) = names::worded_now(|| {
            let root = query::Root::new(user.clone());
            let answer =
                psio::graphql::service::answer(&root, query, &psio::graphql::Limits::default());
            (answer, root.selected.get(), root.pending.get())
        })
        .await?;
        if selected && picture::to_read(navigated) {
            picture::ready(navigated).await?;
            navigated = false;
            continue;
        }
        return Ok(Live {
            block: picture::as_of(),
            pending,
            followed: picture::followed(),
            answer,
        });
    }
    Err(Error::new("what the query selects could not be read"))
}

psibase_client_plugin::export! {
    contract: 2,
    interfaces: [api::api::Tag],
    tables: [],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&Nft, &m.method, &m.body).await
    },
}
