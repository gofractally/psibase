//! The methods of the interface: reads answered from the tables (or, for
//! what is not kept, from the node), and commands, each one transaction.

use crate::api::{self, ApiHandler, Receipt};
use crate::logic;
use crate::state::{self, Balance, HeldRow, RequestRow, Token, Waiting};
use psibase::services::tokens::Quantity;
use psibase::{AccountNumber, Memo, ServiceWrapper};
use psibase_client_plugin::page::page_of;
use psibase_client_plugin::{host, Connection, Error, Page, Result, Table};
use std::collections::BTreeMap;
use tokens2::{Address, Wrapper as Service};
use tokens2_core::kind;

pub struct Tokens2;

/// A token's details: from the tables if the wallet mentions it, otherwise
/// asked of the node (and not kept).
async fn token(id: u32) -> Result<Option<api::TokenInfo>> {
    if let Some(row) = Table::<Token>::new().get(&id).await? {
        return Ok(Some(row.info));
    }
    let answer = host::query(logic::token_query(id)).await?;
    Ok(logic::token_from_json(&answer)?.map(|(id, info)| state::token_info(&logic::token_details(id, &info))))
}

async fn known_token(id: u32) -> Result<api::TokenInfo> {
    token(id).await?.ok_or_else(|| Error::from(crate::errors::ErrorType::TokenNotFound(id)))
}

fn label(tokens: &BTreeMap<u32, api::TokenInfo>, id: u32) -> String {
    tokens.get(&id).map(|t| t.label()).unwrap_or_else(|| format!("#{id}"))
}

/// The details of the tokens a page mentions.
async fn tokens_of(ids: impl Iterator<Item = u32>) -> Result<BTreeMap<u32, api::TokenInfo>> {
    let mut tokens = BTreeMap::new();
    for id in ids {
        if !tokens.contains_key(&id) {
            if let Some(info) = token(id).await? {
                tokens.insert(id, info);
            }
        }
    }
    Ok(tokens)
}

fn signed_in() -> Result<AccountNumber> {
    let user = host::user();
    if user.is_empty() {
        return Err(crate::errors::ErrorType::NotSignedIn.into());
    }
    Ok(logic::account(&user)?)
}

/// A command is its own views' to give: the app whose view started the
/// request must be this one. (Another app's plugin asks through the methods
/// meant for it, which ask the user; none is built yet.)
fn own_view_only() -> Result<()> {
    let (origin, service) = (host::origin(), host::service());
    if origin != service {
        return Err(Error::new(format!("{origin} may not give the wallet's commands")));
    }
    Ok(())
}

fn memo(text: &str) -> Result<Memo> {
    logic::check_memo(text)?;
    Memo::new(text.to_string()).map_err(|_| crate::errors::ErrorType::MemoTooLong.into())
}

/// One command: recorded as a request, submitted as one transaction of one
/// action, and answered when that was applied or has failed.
async fn command(what: String, action: psibase::Action) -> Result<Receipt> {
    let request = state::request_asked(what).await?;
    let mut transaction = host::transaction();
    transaction.add(action.method.to_string(), action.rawData.to_vec());
    let outcome = transaction.submit().await;
    state::request_done(request.clone(), &outcome).await?;
    let applied = outcome?;
    Ok(Receipt { request: request.id, transaction: applied.id })
}

/// The transfer `tag` that `creditor` sent to `debitor` and that waits.
async fn waiting_transfer(token: u32, creditor: &str, debitor: &str, tag: &str) -> Result<(Address, Waiting)> {
    let tag = logic::pending_tag(tag)?;
    let (creditor, debitor) = (logic::account(creditor)?, logic::account(debitor)?);
    let key = (token, creditor.to_string(), debitor.to_string(), tag.clone());
    let row = Table::<Waiting>::new()
        .get(&key)
        .await?
        .ok_or_else(|| Error::new("no such transfer is waiting (it may have been accepted or taken back)"))?;
    Ok((Address { trustee: creditor, beneficiary: debitor, kind: kind::PENDING, tag }, row))
}

/// Moves all of a waiting transfer to `to`'s balance.
async fn settle(what: &str, token: u32, creditor: &str, debitor: &str, tag: &str, to: AccountNumber) -> Result<Receipt> {
    own_view_only()?;
    signed_in()?;
    state::ready().await;
    let info = known_token(token).await?;
    let (from, row) = waiting_transfer(token, creditor, debitor, tag).await?;
    let amount = logic::parse_nonzero(&row.amount, info.precision)?;
    let action = Service::pack().transfer(token, from, Address::own(to), Quantity::new(amount), Memo::empty(), vec![], false);
    command(format!("{what} {} {}", row.amount, info.label()), action).await
}

impl ApiHandler for Tokens2 {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        // Who, as what and where are the runtime's to remember
        // (`host::user()` ...). What this plugin does on it: start keeping
        // its tables current.
        if host::sender() != psibase_client_plugin::envelope::HOST {
            return Err(Error::new("only the broker signs a plugin in"));
        }
        state::start();
        Ok(())
    }

    // ---- reads ----

    async fn summary(&self) -> Result<api::Summary> {
        state::ready().await;
        Ok(state::summary())
    }

    async fn balances(&self, page: Page) -> Result<Connection<api::BalanceLine>> {
        state::ready().await;
        let block = state::block();
        let rows = Table::<Balance>::new().range(page).await?;
        let tokens = tokens_of(rows.nodes().map(|b| b.token_id)).await?;
        Ok(rows
            .map(|balance| {
                let info = tokens
                    .get(&balance.token_id)
                    .cloned()
                    .unwrap_or_else(|| api::TokenInfo { id: balance.token_id, ..api::TokenInfo::default() });
                state::balance_line(&balance, info)
            })
            .at_block(block))
    }

    async fn waiting(&self, page: Page) -> Result<Connection<api::PendingTransfer>> {
        state::ready().await;
        let (block, user) = (state::block(), host::user());
        let rows = Table::<Waiting>::new().range(page).await?;
        let tokens = tokens_of(rows.nodes().map(|w| w.token_id)).await?;
        Ok(rows
            .map(|w| api::PendingTransfer {
                token: label(&tokens, w.token_id),
                token_id: w.token_id,
                incoming: w.debitor == user,
                creditor: w.creditor,
                debitor: w.debitor,
                amount: w.amount,
                memo: w.memo,
                tag: w.tag,
            })
            .at_block(block))
    }

    async fn held_for_me(&self, page: Page) -> Result<Connection<api::Held>> {
        state::ready().await;
        let block = state::block();
        let rows = Table::<HeldRow>::new().range(page).await?;
        let tokens = tokens_of(rows.nodes().map(|h| h.token_id)).await?;
        Ok(rows
            .map(|h| api::Held {
                token: label(&tokens, h.token_id),
                token_id: h.token_id,
                custodian: h.custodian,
                amount: h.amount,
                kind: h.kind,
                tag: h.tag,
                withdrawable: h.withdrawable,
                whole_only: h.whole_only,
            })
            .at_block(block))
    }

    async fn token(&self, id: u32) -> Result<Option<api::TokenInfo>> {
        token(id).await
    }

    async fn find_token(&self, name: String) -> Result<Option<api::TokenInfo>> {
        match logic::token_name(&name)? {
            logic::TokenName::Number(id) => token(id).await,
            logic::TokenName::Symbol(symbol) => {
                let answer = host::query(logic::token_by_symbol_query(&symbol)).await?;
                Ok(logic::token_by_symbol_from_json(&answer)?
                    .map(|(id, info)| state::token_info(&logic::token_details(id, &info))))
            }
        }
    }

    async fn owned_tokens(&self, page: Page) -> Result<Connection<api::OwnedToken>> {
        page.size()?;
        let user = host::user();
        if user.is_empty() {
            return Ok(Connection::default());
        }
        // The service's query gives all of them: the page is cut here.
        let answer = host::query(logic::owned_tokens_query(&user)?).await?;
        let owned: BTreeMap<Vec<u8>, api::OwnedToken> = logic::owned_from_json(&answer)?
            .into_iter()
            .map(|owned| {
                let token = state::token_info(&logic::token_details(owned.id, &owned.info));
                (psio::to_key(&owned.id), api::OwnedToken { token, ownership_pending: owned.ownership_pending })
            })
            .collect();
        page_of(&owned, &page, |_, token| token.clone())
    }

    async fn history(&self, token: u32, page: Page) -> Result<Connection<api::Activity>> {
        let (size, forward) = page.size()?;
        if !forward {
            return Err(Error::new("history is read from the newest back: `first` and `after`"));
        }
        let user = host::user();
        if user.is_empty() {
            return Ok(Connection::default());
        }
        state::ready().await;
        let after = page.after.clone().unwrap_or_default();
        let query = logic::history_query(&user, token, size as u32, &after)?;
        // The history is the node's index, read by a query of its own
        // (HTTP), and that may be answered from a head a moment behind the
        // one the event socket has already brought the tables to. A page
        // older than the tables would show a wallet whose balance has moved
        // beside a history that has not: it is asked again until it is as
        // new. Each answer names the block it was read at; between two
        // tries there is a short pause, so that a node that is behind is
        // not asked in a spin.
        let wanted = state::block();
        let mut tries = 0;
        let (data, tokens) = loop {
            let answer = host::query(query.clone()).await?;
            let raw = logic::history_from_json(&answer)?;
            let tokens = tokens_of(raw.token_ids().into_iter()).await?;
            let precisions: BTreeMap<u32, u8> = tokens.iter().map(|(id, t)| (*id, t.precision)).collect();
            let data = raw.page(&user, &precisions)?;
            tries += 1;
            if data.block >= wanted || tries >= 20 {
                break (data, tokens);
            }
            host::sleep(100).await?;
        };
        let edges: Vec<psibase_client_plugin::Edge<api::Activity>> = data
            .items
            .into_iter()
            .map(|line| psibase_client_plugin::Edge {
                cursor: line.cursor,
                node: api::Activity {
                    kind: line.kind,
                    token: label(&tokens, line.token_id),
                    token_id: line.token_id,
                    from_holder: line.from_holder,
                    from_owner: line.from_owner,
                    to_holder: line.to_holder,
                    to_owner: line.to_owner,
                    effect: line.effect.to_string(),
                    amount: line.amount,
                    memo: line.memo,
                    time: line.time,
                },
            })
            .collect();
        Ok(Connection {
            page_info: psibase_client_plugin::PageInfo {
                has_next_page: !data.next.is_empty(),
                has_previous_page: !after.is_empty(),
                start_cursor: edges.first().map(|e| e.cursor.clone()).unwrap_or_default(),
                end_cursor: edges.last().map(|e| e.cursor.clone()).unwrap_or_default(),
            },
            edges,
            block: data.block,
        })
    }

    async fn permissions(&self, page: Page) -> Result<Connection<api::StandingPermission>> {
        // Not built here yet: the legacy plugin's standing permissions
        // (standing.rs) are still the ones in force in a browser.
        page.size()?;
        Ok(Connection::default())
    }

    async fn requests(&self, page: Page) -> Result<Connection<api::Request>> {
        Ok(Table::<RequestRow>::new().range(page).await?.map(|row| row.request))
    }

    // ---- commands ----

    async fn send(&self, token: u32, to: String, amount: String, memo_text: String, require_ack: bool) -> Result<Receipt> {
        own_view_only()?;
        let me = signed_in()?;
        let (to, memo) = (logic::account(&to)?, memo(&memo_text)?);
        let info = known_token(token).await?;
        let units = logic::parse_nonzero(&amount, info.precision)?;
        let action = Service::pack().transfer(
            token,
            Address::own(me),
            Address::own(to),
            Quantity::new(units),
            memo,
            vec![],
            require_ack,
        );
        command(format!("send {} {} to {to}", amount.trim(), info.label()), action).await
    }

    // Accepting is the receiver moving the waiting transfer into its own
    // balance; declining is the receiver sending it back; cancelling is
    // the sender taking it back. Each moves all of it.
    async fn accept(&self, token: u32, creditor: String, tag: String) -> Result<Receipt> {
        let me = signed_in()?;
        settle("accept", token, &creditor, &me.to_string(), &tag, me).await
    }

    async fn decline(&self, token: u32, creditor: String, tag: String) -> Result<Receipt> {
        let me = signed_in()?;
        let back = logic::account(&creditor)?;
        settle("decline", token, &creditor, &me.to_string(), &tag, back).await
    }

    async fn cancel(&self, token: u32, debitor: String, tag: String) -> Result<Receipt> {
        let me = signed_in()?;
        settle("take back", token, &me.to_string(), &debitor, &tag, me).await
    }

    async fn withdraw(&self, token: u32, custodian: String, kind: u8, tag: String, amount: String) -> Result<Receipt> {
        own_view_only()?;
        let me = signed_in()?;
        // The escrow as the wallet listed it: its tag is part of which
        // escrow it is, and empty names the one without.
        let tag = logic::tag_value(&tag).map(logic::tag_text).ok_or_else(|| Error::new("not an escrow's tag"))?;
        let info = known_token(token).await?;
        let units = logic::parse_nonzero(&amount, info.precision)?;
        let from = Address { trustee: logic::account(&custodian)?, beneficiary: me, kind, tag };
        let action =
            Service::pack().transfer(token, from, Address::own(me), Quantity::new(units), Memo::empty(), vec![], false);
        command(format!("withdraw {} {} from {custodian}", amount.trim(), info.label()), action).await
    }

    async fn deposit(&self, token: u32, custodian: String, kind: u8, amount: String, memo_text: String) -> Result<Receipt> {
        own_view_only()?;
        let me = signed_in()?;
        let memo = memo(&memo_text)?;
        let info = known_token(token).await?;
        let units = logic::parse_nonzero(&amount, info.precision)?;
        let to = Address { trustee: logic::account(&custodian)?, beneficiary: me, kind, tag: String::new() };
        let action = Service::pack().transfer(token, Address::own(me), to, Quantity::new(units), memo, vec![], false);
        command(format!("deposit {} {} with {custodian}", amount.trim(), info.label()), action).await
    }

    async fn burn(&self, token: u32, amount: String, memo_text: String) -> Result<Receipt> {
        own_view_only()?;
        signed_in()?;
        let memo = memo(&memo_text)?;
        let info = known_token(token).await?;
        let units = logic::parse_nonzero(&amount, info.precision)?;
        let action = Service::pack().burn(token, Quantity::new(units), memo);
        command(format!("burn {} {}", amount.trim(), info.label()), action).await
    }

    async fn set_token_state(&self, token: u32, state: String) -> Result<Receipt> {
        own_view_only()?;
        signed_in()?;
        let value = match state.as_str() {
            api::state::ASK => tokens2_core::State::Ask,
            api::state::ACCEPT => tokens2_core::State::Accept,
            api::state::REJECT => tokens2_core::State::Reject,
            _ => return Err(Error::new("a token's state is ask, accept or reject")),
        };
        let info = known_token(token).await?;
        let action = Service::pack().setState(token, value as u8);
        command(format!("{state} deposits of {}", info.label()), action).await
    }

    async fn watch(&self, token: u32, on: bool) -> Result<()> {
        own_view_only()?;
        if on {
            known_token(token).await?;
        }
        state::watch(token, on).await
    }
}
