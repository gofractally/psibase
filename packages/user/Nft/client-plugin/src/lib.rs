//! The nft service's client plugin: `nft`'s `/client/client-plugin.wasm`.
//!
//! It adds the nft service's user actions to a transaction it is
//! handed, and lists what is on offer. An approval from its own view
//! covers one exact action by the app which asked.

pub use nft_client_api as api;

use api::{ApiHandler, Offer, Request};
use psibase::services::nft::Wrapper as Service;
use psibase::{AccountNumber, Action, Memo, ServiceWrapper};
use psibase_client_plugin::{
    self as pcp, envelope, host, kind, table, Connection, Edge, Error, Page, PageInfo, Result,
    Table,
};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use serde::Deserialize;

struct Nft;

fn from_a_plugin() -> Result<String> {
    let sender = host::sender();
    if !envelope::valid_app(&sender) || sender == envelope::HOST || sender != host::origin() {
        return Err(Error::of(
            kind::REFUSED,
            "Only an app's own plugin on its own page may request an NFT action.",
        ));
    }
    Ok(sender)
}

fn signed_in() -> Result<String> {
    let user = host::user();
    if user.is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
    }
    Ok(user)
}

fn memo(text: String) -> Result<Memo> {
    Memo::new(text).map_err(|_| Error::new("the memo is too long"))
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

/// Who issued an NFT and who owns it now.
async fn details(id: u32) -> Result<(String, String)> {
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
    Ok((found.issuer.account, found.owner.account))
}

const LIFETIME_MS: u64 = 5 * 60 * 1000;

/// The latest request for this account. Replacing it invalidates the old
/// dialog and any unused approval, and bounds storage on a busy device.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Asked {
    request: Request,
    asked_at: u64,
    allow: Option<bool>,
}
table!(Asked, persistent, String, |row| row.request.account.clone());

impl Asked {
    fn current(&self, now: u64) -> bool {
        now >= self.asked_at && now - self.asked_at < LIFETIME_MS
    }
}

fn changed() -> Error {
    Error::of(kind::REFUSED, "This NFT request has changed or expired.")
}

fn own_view() -> bool {
    host::service() == api::SERVICE
        && host::origin() == api::SERVICE
        && host::sender() == "nft/view"
}

async fn waiting(id: &str) -> Result<Asked> {
    if !own_view() {
        return Err(Error::of(
            kind::REFUSED,
            "Only the NFT app can show or answer a request.",
        ));
    }
    Table::<Asked>::new()
        .get(&signed_in()?)
        .await?
        .filter(|row| row.request.id == id && row.allow.is_none() && row.current(pcp::now_ms()))
        .ok_or_else(changed)
}

fn action_request(operation: &str, nft: u32, to: String, memo: String) -> Result<Request> {
    Ok(Request {
        id: String::new(),
        app: from_a_plugin()?,
        account: signed_in()?,
        operation: operation.to_string(),
        nft,
        to,
        memo,
    })
}

async fn issued_by_caller(request: &Request) -> Result<bool> {
    let (issuer, owner) = details(request.nft).await?;
    let owner = AccountNumber::from_exact(&owner).map_err(|_| Error::new("Invalid NFT owner"))?;
    if owner.value != pcp::rt::user_number().value {
        return Err(Error::of(kind::REFUSED, "You do not own this NFT."));
    }
    let issuer =
        AccountNumber::from_exact(&issuer).map_err(|_| Error::new("Invalid NFT issuer"))?;
    Ok(AccountNumber::from_exact(&request.app).ok() == Some(issuer))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// 16 bytes of the host's randomness (WASI `random_get`, which every host
/// of client plugins gives).
#[cfg(target_arch = "wasm32")]
fn random_bytes() -> Result<[u8; 16]> {
    #[link(wasm_import_module = "wasi_snapshot_preview1")]
    extern "C" {
        fn random_get(buffer: *mut u8, length: usize) -> i32;
    }
    let mut bytes = [0u8; 16];
    if unsafe { random_get(bytes.as_mut_ptr(), bytes.len()) } != 0 {
        return Err(Error::new("the host gave no randomness"));
    }
    Ok(bytes)
}

#[cfg(not(target_arch = "wasm32"))]
fn random_bytes() -> Result<[u8; 16]> {
    use std::io::Read;
    let mut bytes = [0u8; 16];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .map_err(|_| Error::new("no randomness"))?;
    Ok(bytes)
}

/// An app may first check for approval without using it up, so that
/// asking for payment can suspend the purchase and retry from the start.
async fn authorize(mut request: Request, consume: bool) -> Result<()> {
    let table = Table::<Asked>::new();
    let previous = table.get(&request.account).await?;
    let now = pcp::now_ms();
    if let Some(row) = previous.as_ref() {
        request.id = row.request.id.clone();
        if row.current(now) && row.request == request {
            if let Some(allowed) = row.allow {
                if allowed && !consume {
                    return Ok(());
                }
                if !table.erase_if(&request.account, row).await? {
                    return Err(changed());
                }
                if !allowed {
                    return Err(Error::of(kind::DECLINED, "You declined this NFT request."));
                }
                return Ok(());
            }
            return present(&request).await;
        }
    }
    request.id = hex(&random_bytes()?);
    let next = Asked {
        request,
        asked_at: now,
        allow: None,
    };
    if !table.put_if(&next, previous.as_ref()).await? {
        return Err(changed());
    }
    present(&next.request).await
}

async fn present(request: &Request) -> Result<()> {
    let _ = host::present("request", request.id.clone()).await;
    Err(Error::needs_user(
        &host::service(),
        &request.id,
        format!(
            "Open NFT to review {}'s request to {} NFT {}.",
            request.app, request.operation, request.nft
        ),
    ))
}

async fn add_approved(tx: u64, request: Request, action: Action) -> Result<()> {
    authorize(request, true).await?;
    // The NFT view approved this exact request. Its record was removed
    // atomically before adding the action, even if the transaction fails.
    host::join_transaction(tx)
        .add_allowed(
            action.method.to_string(),
            action.rawData,
            host::Allowed::Once,
        )
        .await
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
        if !own_view() {
            let sender = host::sender();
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
        let edges: Vec<Edge<Offer>> = pending
            .edges
            .into_iter()
            .map(|e| Edge {
                cursor: e.cursor,
                node: Offer {
                    id: e.node.nft_id,
                    incoming: e.node.credit.debitor == user,
                    creditor: e.node.credit.creditor,
                    debitor: e.node.credit.debitor,
                },
            })
            .collect();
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

    async fn request(&self, id: String) -> Result<Request> {
        Ok(waiting(&id).await?.request)
    }

    async fn answer_request(&self, id: String, allow: bool) -> Result<()> {
        let row = waiting(&id).await?;
        let next = Asked {
            allow: Some(allow),
            ..row.clone()
        };
        if !Table::<Asked>::new().put_if(&next, Some(&row)).await? {
            return Err(changed());
        }
        host::dismiss(id).await
    }

    async fn prepare_accept(&self, id: u32, memo_text: String) -> Result<()> {
        let request = action_request("accept", id, String::new(), memo_text)?;
        memo(request.memo.clone())?;
        authorize(request, false).await
    }

    async fn accept(&self, tx: u64, id: u32, memo_text: String) -> Result<()> {
        // A purchase may mint the NFT earlier in this transaction. The
        // chain checks that the NFT is offered to this signer.
        let request = action_request("accept", id, String::new(), memo_text)?;
        let action = Service::pack().debit(id, memo(request.memo.clone())?);
        add_approved(tx, request, action).await
    }

    async fn offer(&self, tx: u64, id: u32, to: String, memo_text: String) -> Result<()> {
        let request = action_request("offer", id, to, memo_text)?;
        let to_account = AccountNumber::from_exact(&request.to)
            .map_err(|_| Error::new(format!("{} is not an account", request.to)))?;
        if to_account.value == 0 || to_account.value == pcp::rt::user_number().value {
            return Err(Error::of(
                kind::REFUSED,
                "Choose another account to receive this NFT.",
            ));
        }
        let action = Service::pack().credit(id, to_account, memo(request.memo.clone())?);
        if !issued_by_caller(&request).await? {
            // Preserve the client's additional check for apps other than the
            // issuer. A client answer never authorizes add_allowed.
            let sender = &request.app;
            let to = &request.to;
            let question = host::Question {
                title: format!("Let {sender} offer your NFT {id} to {to}?"),
                text: format!(
                    "The app {sender} did not issue NFT {id}. Once {to} accepts it, it is theirs."
                ),
                choices: vec!["Offer it".to_string(), "No".to_string()],
            };
            if host::ask(question).await? != 0 {
                return Err(Error::of(
                    kind::DECLINED,
                    "You did not let the NFT be offered.",
                ));
            }
            return host::join_transaction(tx)
                .add(action.method.to_string(), action.rawData)
                .await;
        }
        add_approved(tx, request, action).await
    }

    async fn withdraw(&self, tx: u64, id: u32, memo_text: String) -> Result<()> {
        let request = action_request("withdraw", id, String::new(), memo_text)?;
        let action = Service::pack().uncredit(id, memo(request.memo.clone())?);
        if !issued_by_caller(&request).await? {
            return Err(Error::of(
                kind::REFUSED,
                "Only the issuing app can withdraw your offer here.",
            ));
        }
        add_approved(tx, request, action).await
    }
}

psibase_client_plugin::export! {
    interfaces: [api::api::Tag],
    tables: [Asked],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&Nft, &m.method, &m.body).await
    },
}
