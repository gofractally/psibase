use crate::bindings;
use crate::errors::ErrorType;
use crate::logic;
use psibase::services::token_types::{Precision, Quantity};
use psibase::Memo;

use bindings::exports::host::home::view as home;
use bindings::exports::tokens::plugin as exports;
use bindings::host::accounts::api as accounts;
use bindings::sites::plugin::api as sites;
use bindings::sites::plugin::types::File;
use exports::authorized::Guest as Authorized;
use exports::helpers::Guest as Helpers;
use exports::issuer::Guest as Issuer;
use exports::live::Guest as Live;
use exports::queries::Guest as Queries;
use exports::settings::Guest as Settings;
use exports::standing::Guest as Standing;
use exports::transfer::Guest as Transfer;
use exports::types;

use crate::standing::{self as rules, Listed, Permission, Refusal};
use psibase::AccountNumber;
use psibase_plugin::host::store::{Bucket, Database, DbMode, StorageDuration};
use psibase_plugin::host::{client, server};
use psibase_plugin::{trust::*, *};
use std::collections::BTreeMap;
use tokens::{Address, Wrapper as Tokens};
use tokens_core::ledger::Addr;
use tokens_core::view::{TokenInfo, View};
use tokens_core::{flag, kind, proxy, token_flag, State};

use logic::{HOME_PAGE_APP, RESOURCE_APP};

struct TokensPlugin;

impl TrustConfig for TokensPlugin {
    fn capabilities() -> Capabilities {
        Capabilities {
            low: &[],
            medium: &[
                "Creating a new token that you are the issuer of",
                "Setting and removing the icons of tokens you issue",
            ],
            high: &[
                "Seeing your token balances, pending transfers, tokens held for you, settings and history",
                "Sending, accepting, declining, cancelling, withdrawing and burning your tokens",
                "Accepting a token for you, which agrees to its issuer's terms",
                "Choosing which tokens arrive without your acceptance, and which are refused",
                "Minting tokens you issue, taking them from and freezing any address, and changing their settings",
                "Approving and rejecting the accounts that may hold tokens you issue",
                "Seeing the holders and the whole history of tokens you created to let you see them",
            ],
        }
    }
}

// ---------------------------------------------------------------------
// Asking the host

fn current_user() -> Result<String, Error> {
    accounts::get_current_user().ok_or_else(|| ErrorType::NotSignedIn.into())
}

/// The number of the signed-in account; 0 when nobody is signed in.
fn current_account() -> Result<u64, Error> {
    Ok(match accounts::get_current_user() {
        Some(name) => logic::account(&name)?.value,
        None => 0,
    })
}

fn fetch_tokens(ids: &[u32]) -> Result<Vec<(u32, TokenInfo)>, Error> {
    let mut tokens = Vec::with_capacity(ids.len());
    for ids in ids.chunks(logic::MAX_IDS) {
        let json = server::post_graphql_get_json(&logic::tokens_query(ids))?;
        tokens.extend(logic::tokens_from_json(&json)?);
    }
    Ok(tokens)
}

fn fetch_token(id: u32) -> Result<TokenInfo, Error> {
    let json = server::post_graphql_get_json(&logic::token_query(id))?;
    match logic::token_from_json(&json)? {
        Some((_, info)) => Ok(info),
        None => Err(ErrorType::TokenNotFound(id).into()),
    }
}

/// An amount the user typed, in the token's smallest unit.
fn amount_of(token_id: u32, text: &str) -> Result<u64, Error> {
    Ok(logic::parse_nonzero(
        text,
        fetch_token(token_id)?.precision,
    )?)
}

fn account(name: &str) -> Result<AccountNumber, Error> {
    Ok(logic::account(name)?)
}

fn memo(text: String) -> Result<Memo, Error> {
    logic::check_memo(&text)?;
    // The same bound as the check above, as the action's own type.
    Memo::new(text).map_err(|_| ErrorType::MemoTooLong.into())
}

/// An amount in units, as the actions take it.
fn units(amount: u64) -> Quantity {
    Quantity::new(amount)
}

/// No memo.
fn no_memo() -> Memo {
    Memo::empty()
}

/// Reads the tokens the view has come to mention and does not hold.
///
/// For now these are the plugin's own HTTP queries, made after the events
/// that mention the tokens were applied: a token's details read here may be
/// of a later block than the view's. They belong on the socket, as queries
/// of their own, once the view is kept under the supervisor.
fn supply_missing(view: &mut View) -> Result<(), Error> {
    let missing = view.missing_tokens();
    if !missing.is_empty() {
        for (id, info) in fetch_tokens(&missing)? {
            view.supply_token(id, info);
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------
// The records of the interface

fn token_info(details: logic::TokenDetails) -> types::TokenInfo {
    types::TokenInfo {
        id: details.id,
        precision: details.precision,
        label: if details.symbol.is_empty() {
            details.issuer_name.clone()
        } else {
            details.symbol.to_ascii_uppercase()
        },
        symbol: details.symbol,
        name: details.name,
        group: details.group,
        issuer_name: details.issuer_name,
        issuer: details.issuer,
        unrecallable: details.unrecallable,
        unfreezable: details.unfreezable,
        uncancellable: details.uncancellable,
        approves_holders: details.approves_holders,
        open_to_all: details.open_to_all,
        proxies: details.proxies,
        may_proxy: details.may_proxy,
        cancelled: details.cancelled,
        issuer_sees_all: details.issuer_sees_all,
        issued: details.issued,
        retired: details.retired,
        max_issued: details.max_issued,
        icon_hash: details.icon_hash,
    }
}

fn token_state(state: State) -> types::TokenState {
    match state {
        State::Ask => types::TokenState::Ask,
        State::Accept => types::TokenState::Accept,
        State::Reject => types::TokenState::Reject,
    }
}

fn wallet(live: &logic::Live) -> types::Wallet {
    let data = logic::wallet(&live.view, &live.memos);
    types::Wallet {
        user: data.user,
        block: data.block,
        since: data.since,
        moves: data.moves,
        tokens: data.tokens.into_iter().map(token_info).collect(),
        balances: data
            .balances
            .into_iter()
            .map(|line| types::Balance {
                token_id: line.token_id,
                amount: line.amount,
                held_for_me: line.held_for_me,
                held_for_others: line.held_for_others,
                state: token_state(line.state),
                frozen: line.frozen,
                accepted: line.accepted,
            })
            .collect(),
        pending: data
            .pending
            .into_iter()
            .map(|line| types::PendingTransfer {
                token_id: line.token_id,
                creditor: line.creditor,
                debitor: line.debitor,
                amount: line.amount,
                memo: line.memo,
                tag: line.tag,
                frozen: line.frozen,
            })
            .collect(),
        held_for_me: data
            .held_for_me
            .into_iter()
            .map(|line| types::Held {
                custodian: line.custodian,
                account: line.account,
                token_id: line.token_id,
                amount: line.amount,
                kind: line.kind,
                tag: line.tag,
                withdrawable: line.withdrawable,
                whole_only: line.whole_only,
                frozen: line.frozen,
            })
            .collect(),
        more_balances: data.more_balances,
        more_pending: data.more_pending,
        more_held: data.more_held,
    }
}

fn live_view(live: &logic::Live, restart: bool) -> types::LiveView {
    types::LiveView {
        state: live.to_bytes(),
        wallet: wallet(live),
        restart,
    }
}

/// What the senders of these waiting transfers said: ONE query of the
/// history, whatever their number. A history that cannot be read (its
/// index of addresses is still being built) leaves them without a memo
/// and does not fail the wallet.
fn sent_memos(user: &str, waiting: &[logic::Waiting]) -> logic::Memos {
    let Ok(Some(query)) = logic::sent_memos_query(user, waiting) else {
        return logic::Memos::new();
    };
    server::post_graphql_get_json(&query)
        .ok()
        .and_then(|json| logic::sent_memos_from_json(&json, waiting).ok())
        .unwrap_or_default()
}

// ---------------------------------------------------------------------

// Reading the wallet is open, without a question to the user, to the
// network's home page (`HOME_PAGE_APP`): every function that only reads
// lists it. Nothing that acts does.

impl Live for TokensPlugin {
    // Neither of these asks the node anything: the query is run over the
    // node's event socket, by the supervisor, so that its answer and the
    // events after it are one stream.
    #[psibase_plugin::authorized(High, whitelist = [HOME_PAGE_APP])]
    fn query(watch: Vec<u32>) -> Result<String, Error> {
        let watch = logic::watch_list(&watch)?;
        Ok(logic::snapshot_query(
            accounts::get_current_user().as_deref(),
            &watch,
        )?)
    }

    // The query was run over the socket; the memos of the transfers that
    // already wait are in no row, and are read here from the history, once.
    // Those of transfers sent from now on come with their events.
    #[psibase_plugin::authorized(High, whitelist = [HOME_PAGE_APP])]
    fn open(answer: String, block: u32, watch: Vec<u32>) -> Result<types::LiveView, Error> {
        let watch = logic::watch_list(&watch)?;
        let view = logic::view_from_snapshot(&answer, current_account()?, block, &watch)?;
        let memos = match accounts::get_current_user() {
            Some(user) => sent_memos(&user, &logic::waiting_in(&view)),
            None => logic::Memos::new(),
        };
        Ok(live_view(&logic::Live { view, memos }, false))
    }

    #[psibase_plugin::authorized(High, whitelist = [HOME_PAGE_APP])]
    fn apply(state: Vec<u8>, block: u32, events: Vec<Vec<u8>>) -> Result<types::LiveView, Error> {
        let mut live = logic::Live::from_bytes(&state).ok_or(ErrorType::BadState)?;
        // A view is one account's. If somebody else is signed in now,
        // it is not theirs to continue.
        if current_account()? != live.view.me {
            return Ok(live_view(&live, true));
        }
        let consistent = match logic::block_events(&live.view, block, &events) {
            Some(events) => {
                let consistent = live.view.apply_block(block, &events);
                logic::keep_memos(&mut live.memos, &live.view, &events);
                consistent
            }
            None => true,
        };
        supply_missing(&mut live.view)?;
        Ok(live_view(&live, !consistent))
    }
}

/// The wallet for a home page (`host:home/view`): the same view as `live`,
/// given out as a card and as notices instead of as the wallet itself.
/// The supervisor calls these as the home page, so the authorization on
/// each is what decides whether a home page may have them.
impl home::Guest for TokensPlugin {
    #[psibase_plugin::authorized(High, whitelist = [HOME_PAGE_APP])]
    fn query() -> Result<home::Request, Error> {
        Ok(home::Request {
            target: "/graphql".to_string(),
            body: logic::snapshot_query(Some(&current_user()?), &[])?,
            mask: None,
            kinds: None,
        })
    }

    #[psibase_plugin::authorized(High, whitelist = [HOME_PAGE_APP])]
    fn open(answer: Vec<u8>, block: u32) -> Result<Vec<u8>, Error> {
        let answer = String::from_utf8(answer).map_err(|_| ErrorType::Query("not text".into()))?;
        let me = logic::account(&current_user()?)?.value;
        Ok(logic::view_from_snapshot(&answer, me, block, &[])?.to_bytes())
    }

    #[psibase_plugin::authorized(High, whitelist = [HOME_PAGE_APP])]
    fn apply(state: Vec<u8>, block: u32, events: Vec<Vec<u8>>) -> Result<home::Applied, Error> {
        let mut view = View::from_bytes(&state).ok_or(ErrorType::BadState)?;
        // A view is one account's. If somebody else is signed in now,
        // it is not theirs to continue, and they are told nothing of it.
        if current_account()? != view.me {
            return Ok(home::Applied {
                state,
                notices: Vec::new(),
                restart: true,
            });
        }
        let Some(events) = logic::block_events(&view, block, &events) else {
            return Ok(home::Applied {
                state,
                notices: Vec::new(),
                restart: false,
            });
        };
        let mut places = logic::precisions(&view);
        let consistent = view.apply_block(block, &events);
        supply_missing(&mut view)?;
        places.extend(logic::precisions(&view));
        let notices = logic::notices(view.me, &places, &events)
            .into_iter()
            .map(|notice| home::Notice {
                title: notice.title,
                text: notice.text,
                link: notice.link,
            })
            .collect();
        Ok(home::Applied {
            state: view.to_bytes(),
            notices,
            restart: !consistent,
        })
    }

    #[psibase_plugin::authorized(High, whitelist = [HOME_PAGE_APP])]
    fn summary(state: Vec<u8>) -> Result<home::Card, Error> {
        let card = logic::card(&View::from_bytes(&state).ok_or(ErrorType::BadState)?);
        Ok(home::Card {
            title: card.title,
            lines: card
                .lines
                .into_iter()
                .map(|(label, value)| home::CardLine { label, value })
                .collect(),
            link: card.link,
        })
    }
}

/// A page of history, as `me` reads it: the answer to `query`, with the
/// sending memo of every waiting transfer that ended on the page.
fn activity_page(me: &str, query: String) -> Result<types::ActivityPage, Error> {
    let raw = logic::history_from_json(&server::post_graphql_get_json(&query)?)?;
    let precisions: BTreeMap<u32, u8> = fetch_tokens(&raw.token_ids())?
        .into_iter()
        .map(|(id, info)| (id, info.precision))
        .collect();
    let mut page = raw.page(me, &precisions)?;
    // A waiting transfer that ended on this page and was sent before
    // it: what its sender said is in the sending event, one query for
    // all of them.
    let unpaired = page.unpaired();
    if !unpaired.is_empty() {
        page.supply_sent_memos(&sent_memos(me, &unpaired));
    }
    Ok(types::ActivityPage {
        items: page
            .items
            .into_iter()
            .map(|line| types::Activity {
                cursor: line.cursor,
                kind: line.kind,
                token_id: line.token_id,
                from_holder: line.from_holder,
                from_owner: line.from_owner,
                from_kind: line.from_kind,
                to_holder: line.to_holder,
                to_owner: line.to_owner,
                to_kind: line.to_kind,
                waiting_tag: line.waiting_tag,
                sent_memo: line.sent_memo,
                by: line.by,
                effect: match line.effect {
                    "incoming" => types::BalanceEffect::Incoming,
                    "outgoing" => types::BalanceEffect::Outgoing,
                    _ => types::BalanceEffect::Neither,
                },
                amount: line.amount,
                memo: line.memo,
                time: line.time,
            })
            .collect(),
        next: page.next,
        block: page.block,
    })
}

/// The transfer `tag` that `creditor` sent and `debitor` has not accepted.
fn waiting(creditor: AccountNumber, debitor: AccountNumber, tag: &str) -> Result<Address, Error> {
    Ok(Address {
        trustee: creditor,
        beneficiary: debitor,
        kind: kind::PENDING,
        tag: logic::pending_tag(tag)?,
    })
}

/// An address a page named, as the actions take it.
fn address(named: &types::Address) -> Result<Address, Error> {
    Ok(Address::of(&logic::address(
        &named.trustee,
        &named.beneficiary,
        named.kind,
        &named.tag,
    )?))
}

fn me() -> Result<AccountNumber, Error> {
    account(&current_user()?)
}

fn standing(standing: logic::Standing) -> types::HolderStanding {
    match standing {
        logic::Standing::None => types::HolderStanding::None,
        logic::Standing::Approved => types::HolderStanding::Approved,
        logic::Standing::Rejected => types::HolderStanding::Rejected,
    }
}

/// A setting's bit in the token row (`tokens_core::token_flag`). The
/// two about who may hold the token are not settings of the row: they
/// are the `accept` group of what the token proxies (0 here).
fn setting_bit(flag: types::TokenFlag) -> u8 {
    match flag {
        types::TokenFlag::Unrecallable => token_flag::UNRECALLABLE,
        types::TokenFlag::Unfreezable => token_flag::UNFREEZABLE,
        types::TokenFlag::Uncancellable => token_flag::UNCANCELLABLE,
        types::TokenFlag::ApprovesHolders | types::TokenFlag::OpenToAll => 0,
        types::TokenFlag::IssuerSeesAll => token_flag::ISSUER_SEES_ALL,
    }
}

/// Where the signed-in user stands with a token, as the node says now.
fn acceptance_of(token_id: u32) -> Result<logic::Acceptance, Error> {
    let query = logic::acceptance_query(&current_user()?, token_id)?;
    Ok(logic::acceptance_from_json(
        &server::post_graphql_get_json(&query)?,
    )?)
}

/// From the user's balance into what `custodian` holds for
/// `beneficiary`, in its escrow of type `kind` with no tag.
fn deposit_into(
    token_id: u32,
    custodian: &str,
    beneficiary: AccountNumber,
    kind: u8,
    amount: String,
    memo_text: String,
) -> Result<(), Error> {
    let to = Address {
        trustee: account(custodian)?,
        beneficiary,
        kind,
        tag: String::new(),
    };
    let amount = amount_of(token_id, &amount)?;
    let memo_text = memo(memo_text)?;
    let user = me()?;
    // THE USER'S OWN DEPOSIT STATES THE TERMS IT EXPECTS: the escrow's
    // terms as this plugin reads them now (the row's, else the
    // custodian's offer), which are what the wallet's pages show. The
    // service refuses the deposit if the row's terms are not those when
    // it arrives: a custodian cannot have changed them in between. (For
    // somebody else's escrow the row is not this user's to read: that
    // deposit states nothing, and gets whatever the row has.)
    if beneficiary == user && user.to_string() != custodian {
        let query = logic::custody_query(&user.to_string(), token_id, custodian, kind)?;
        if let Some(terms) =
            logic::custody_from_json(&server::post_graphql_get_json(&query)?)?.terms
        {
            Tokens::add_to_tx().transfer(
                token_id,
                Address::own(user),
                to,
                units(amount),
                memo_text,
                vec![],
                0,
                terms,
            );
            return Ok(());
        }
    }
    // (Nothing stated: 0.)
    Tokens::add_to_tx().transfer(
        token_id,
        Address::own(user),
        to,
        units(amount),
        memo_text,
        vec![],
        0,
        0,
    );
    Ok(())
}

impl Transfer for TokensPlugin {
    #[psibase_plugin::authorized(High)]
    fn send(
        token_id: u32,
        to: String,
        amount: String,
        memo_text: String,
        require_ack: bool,
    ) -> Result<(), Error> {
        let (to, memo_text) = (account(&to)?, memo(memo_text)?);
        let amount = amount_of(token_id, &amount)?;
        let from = Address::own(me()?);
        let flags = if require_ack { flag::WAIT } else { 0 };
        Tokens::add_to_tx().transfer(
            token_id,
            from,
            Address::own(to),
            units(amount),
            memo_text,
            vec![],
            flags,
            0,
        );
        Ok(())
    }

    // Accepting is the receiver moving the waiting transfer into its own
    // balance; declining is the receiver sending it back; cancelling is
    // the sender taking it back. Each moves all of it, and each is a
    // transfer of its own with the memo of whoever makes it.
    #[psibase_plugin::authorized(High)]
    fn accept(
        token_id: u32,
        creditor: String,
        tag: String,
        amount: String,
        memo_text: String,
    ) -> Result<(), Error> {
        let (me, memo_text) = (me()?, memo(memo_text)?);
        let from = waiting(account(&creditor)?, me, &tag)?;
        let amount = amount_of(token_id, &amount)?;
        Tokens::add_to_tx().transfer(
            token_id,
            from,
            Address::own(me),
            units(amount),
            memo_text,
            vec![],
            0,
            0,
        );
        Ok(())
    }

    // THE FIRST PAYMENT OF A TOKEN: a claim does not accept the token by
    // itself, and an account that has not accepted it claims nothing. So
    // the two go in ONE transaction, `accept` first: both are applied or
    // neither. Where the issuer refuses the acceptance the whole
    // transaction fails with the service's reason, and the payment stays
    // where it waits.
    #[psibase_plugin::authorized(High)]
    fn accept_first(
        token_id: u32,
        creditor: String,
        tag: String,
        amount: String,
        memo_text: String,
    ) -> Result<(), Error> {
        let (me, memo_text) = (me()?, memo(memo_text)?);
        let from = waiting(account(&creditor)?, me, &tag)?;
        // One query for the token (its decimal places) and whether the
        // user has accepted it already.
        let standing = acceptance_of(token_id)?;
        let amount = logic::parse_nonzero(&amount, standing.info.precision)?;
        if !standing.accepted {
            Tokens::add_to_tx().accept(token_id);
        }
        Tokens::add_to_tx().transfer(
            token_id,
            from,
            Address::own(me),
            units(amount),
            memo_text,
            vec![],
            0,
            0,
        );
        Ok(())
    }

    #[psibase_plugin::authorized(High)]
    fn decline(
        token_id: u32,
        creditor: String,
        tag: String,
        amount: String,
        memo_text: String,
    ) -> Result<(), Error> {
        let (creditor, memo_text) = (account(&creditor)?, memo(memo_text)?);
        let from = waiting(creditor, me()?, &tag)?;
        let amount = amount_of(token_id, &amount)?;
        Tokens::add_to_tx().transfer(
            token_id,
            from,
            Address::own(creditor),
            units(amount),
            memo_text,
            vec![],
            0,
            0,
        );
        Ok(())
    }

    #[psibase_plugin::authorized(High)]
    fn cancel(
        token_id: u32,
        debitor: String,
        tag: String,
        amount: String,
        memo_text: String,
    ) -> Result<(), Error> {
        let (me, memo_text) = (me()?, memo(memo_text)?);
        let from = waiting(me, account(&debitor)?, &tag)?;
        let amount = amount_of(token_id, &amount)?;
        Tokens::add_to_tx().transfer(
            token_id,
            from,
            Address::own(me),
            units(amount),
            memo_text,
            vec![],
            0,
            0,
        );
        Ok(())
    }

    // The network's own apps deposit without the user being asked each
    // time, as they could with the service this one replaces: the
    // resource service's plugin refills the user's fuel as it runs low.
    // (An app is added here when it is moved over to this service.)
    #[psibase_plugin::authorized(High, whitelist = [RESOURCE_APP])]
    fn deposit(
        token_id: u32,
        custodian: String,
        kind: u8,
        amount: String,
        memo_text: String,
    ) -> Result<(), Error> {
        let me = me()?;
        deposit_into(token_id, &custodian, me, kind, amount, memo_text)
    }

    #[psibase_plugin::authorized(High, whitelist = [RESOURCE_APP])]
    fn deposit_for(
        token_id: u32,
        custodian: String,
        beneficiary: String,
        kind: u8,
        amount: String,
        memo_text: String,
    ) -> Result<(), Error> {
        let beneficiary = account(&beneficiary)?;
        deposit_into(token_id, &custodian, beneficiary, kind, amount, memo_text)
    }

    #[psibase_plugin::authorized(High)]
    fn withdraw(
        token_id: u32,
        custodian: String,
        kind: u8,
        tag: String,
        amount: String,
    ) -> Result<(), Error> {
        let me = me()?;
        // The escrow as the wallet listed it: its tag is part of which
        // escrow it is, and empty names the one without.
        let tag = match logic::tag_value(&tag) {
            Some(tag) => logic::tag_text(tag),
            None => return Err(ErrorType::Query("not an escrow's tag".into()).into()),
        };
        let from = Address {
            trustee: account(&custodian)?,
            beneficiary: me,
            kind,
            tag,
        };
        let amount = amount_of(token_id, &amount)?;
        Tokens::add_to_tx().transfer(
            token_id,
            from,
            Address::own(me),
            units(amount),
            no_memo(),
            vec![],
            0,
            0,
        );
        Ok(())
    }

    #[psibase_plugin::authorized(High)]
    fn burn(token_id: u32, amount: String, memo_text: String) -> Result<(), Error> {
        let memo_text = memo(memo_text)?;
        let amount = amount_of(token_id, &amount)?;
        Tokens::add_to_tx().burn(token_id, units(amount), memo_text);
        Ok(())
    }

    #[psibase_plugin::authorized(High)]
    fn set_order(token_id: u32, at: types::Address, on: bool) -> Result<(), Error> {
        Tokens::add_to_tx().setOrder(token_id, address(&at)?, on, None);
        Ok(())
    }

    #[psibase_plugin::authorized(High)]
    fn set_up_escrow(
        token_id: u32,
        beneficiary: String,
        kind: u8,
        tag: String,
        terms: types::EscrowTerms,
        order: bool,
    ) -> Result<(), Error> {
        let me = me()?.to_string();
        let terms = logic::TermsData {
            trustee_withdraws: terms.trustee_withdraws,
            beneficiary_withdraws: terms.beneficiary_withdraws,
            strangers_deposit: terms.strangers_deposit,
            kept_at_zero: terms.kept_at_zero,
            all_or_nothing: terms.all_or_nothing,
        };
        let (addr, bits) = logic::escrow_to_set_up(&me, &beneficiary, kind, &tag, &terms, order)?;
        let at = Address::of(&addr);
        // The trustee's own act opens the row, with its standing order.
        Tokens::add_to_tx().setOrder(token_id, at.clone(), true, Some(bits));
        if !order {
            Tokens::add_to_tx().setOrder(token_id, at, false, None);
        }
        Ok(())
    }

    // SETTING FUNDS ASIDE moves the user's funds out of the balance, as
    // `send` and `deposit` do: asked of the user for any app but the
    // wallet, and no app is exempt. (A plugin adds only its own service's
    // actions to a transaction, so another app's plugin that needs the
    // user to fund an escrow in the same transaction as its own action
    // calls this, then adds its own.)
    #[psibase_plugin::authorized(High)]
    fn set_aside(
        token_id: u32,
        beneficiary: String,
        kind: u8,
        tag: String,
        amount: String,
        memo_text: String,
        terms: Option<types::EscrowTerms>,
    ) -> Result<(), Error> {
        let me = me()?;
        let terms = terms.map(|terms| logic::TermsData {
            trustee_withdraws: terms.trustee_withdraws,
            beneficiary_withdraws: terms.beneficiary_withdraws,
            strangers_deposit: terms.strangers_deposit,
            kept_at_zero: terms.kept_at_zero,
            all_or_nothing: terms.all_or_nothing,
        });
        let (addr, bits) =
            logic::escrow_to_set_aside(&me.to_string(), &beneficiary, kind, &tag, terms.as_ref())?;
        let memo_text = memo(memo_text)?;
        let amount = amount_of(token_id, &amount)?;
        // The user is the escrow's trustee: where this transfer opens the
        // row it opens on the terms stated.
        Tokens::add_to_tx().transfer(
            token_id,
            Address::own(me),
            Address::of(&addr),
            units(amount),
            memo_text,
            vec![],
            0,
            bits,
        );
        Ok(())
    }

    // The other way: out of an escrow the user is the trustee of, into
    // the user's balance. The user's own funds coming back; asked like
    // the plugin's other transfers.
    #[psibase_plugin::authorized(High)]
    fn take_back(
        token_id: u32,
        beneficiary: String,
        kind: u8,
        tag: String,
        amount: String,
        memo_text: String,
    ) -> Result<(), Error> {
        let me = me()?;
        let (addr, _) =
            logic::escrow_to_set_aside(&me.to_string(), &beneficiary, kind, &tag, None)?;
        let memo_text = memo(memo_text)?;
        let amount = amount_of(token_id, &amount)?;
        Tokens::add_to_tx().transfer(
            token_id,
            Address::of(&addr),
            Address::own(me),
            units(amount),
            memo_text,
            vec![],
            0,
            0,
        );
        Ok(())
    }
}

impl Settings for TokensPlugin {
    // Agreeing to an issuer's terms is the user's own act: asked of the
    // user for any app but the wallet.
    #[psibase_plugin::authorized(High)]
    fn accept_token(token_id: u32) -> Result<(), Error> {
        Tokens::add_to_tx().accept(token_id);
        Ok(())
    }

    #[psibase_plugin::authorized(High)]
    fn set_token_state(token_id: u32, state: types::TokenState) -> Result<(), Error> {
        let state = match state {
            types::TokenState::Ask => State::Ask,
            types::TokenState::Accept => State::Accept,
            types::TokenState::Reject => State::Reject,
        };
        Tokens::add_to_tx().setState(token_id, state as u8);
        Ok(())
    }
}

impl Issuer for TokensPlugin {
    #[psibase_plugin::authorized(Medium)]
    fn create(precision: u8, max_issued: String) -> Result<(), Error> {
        logic::check_precision(precision)?;
        let max_issued = logic::parse_amount(&max_issued, precision)?;
        let places = Precision::new(precision).map_err(|_| Error::from(ErrorType::BadPrecision))?;
        Tokens::add_to_tx().create(places, units(max_issued));
        Ok(())
    }

    // What a token starts with. Whether its issuer may read every balance
    // and transfer of it, and which groups of its actions the issuer may
    // come to route to its own service, are given here or never.
    // `approves-holders` among the settings asks for the `accept` group
    // (the issuer turns it on with `set-proxies` once the token exists).
    #[psibase_plugin::authorized(Medium)]
    fn create_with(
        precision: u8,
        max_issued: String,
        settings: Vec<types::TokenFlag>,
        may_proxy: u8,
    ) -> Result<(), Error> {
        logic::check_precision(precision)?;
        let max_issued = logic::parse_amount(&max_issued, precision)?;
        let places = Precision::new(precision).map_err(|_| Error::from(ErrorType::BadPrecision))?;
        let approves = settings
            .iter()
            .any(|flag| matches!(flag, types::TokenFlag::ApprovesHolders));
        let may_proxy = may_proxy | if approves { proxy::ACCEPT } else { 0 };
        let bits = settings
            .into_iter()
            .fold(0u8, |bits, flag| bits | setting_bit(flag));
        Tokens::add_to_tx().createWith(places, units(max_issued), bits, may_proxy);
        Ok(())
    }

    #[psibase_plugin::authorized(High)]
    fn set_proxies(token_id: u32, proxies: u8) -> Result<(), Error> {
        Tokens::add_to_tx().setProxies(token_id, proxies);
        Ok(())
    }

    #[psibase_plugin::authorized(High)]
    fn give_up_proxy(token_id: u32, groups: u8) -> Result<(), Error> {
        Tokens::add_to_tx().giveUpProxy(token_id, groups);
        Ok(())
    }

    #[psibase_plugin::authorized(High)]
    fn cancel(token_id: u32, days: u8) -> Result<(), Error> {
        Tokens::add_to_tx().cancel(token_id, days);
        Ok(())
    }

    // Not the issuer's alone: after the deadline anyone removes what is
    // left of a cancelled token (the service decides).
    #[psibase_plugin::authorized(High)]
    fn sweep(
        token_id: u32,
        rows: Vec<types::Address>,
        offers: Vec<(String, u8)>,
        holders: Vec<String>,
        record: bool,
    ) -> Result<(), Error> {
        let rows = rows
            .iter()
            .map(address)
            .collect::<Result<Vec<_>, Error>>()?;
        let offers = offers
            .iter()
            .map(|(trustee, kind)| {
                Ok(tokens::OfferKey {
                    trustee: account(trustee)?,
                    kind: *kind,
                })
            })
            .collect::<Result<Vec<_>, Error>>()?;
        let holders = holders
            .iter()
            .map(|h| account(h))
            .collect::<Result<Vec<_>, Error>>()?;
        Tokens::add_to_tx().sweep(token_id, rows, offers, holders, record);
        Ok(())
    }

    #[psibase_plugin::authorized(High)]
    fn set_holder(
        token_id: u32,
        holder: String,
        recorded: types::HolderStanding,
    ) -> Result<(), Error> {
        let recorded = match recorded {
            types::HolderStanding::None => logic::Standing::None,
            types::HolderStanding::Approved => logic::Standing::Approved,
            types::HolderStanding::Rejected => logic::Standing::Rejected,
        };
        Tokens::add_to_tx().setHolder(token_id, account(&holder)?, recorded.number());
        Ok(())
    }

    #[psibase_plugin::authorized(High)]
    fn mint(token_id: u32, amount: String, memo_text: String) -> Result<(), Error> {
        let memo_text = memo(memo_text)?;
        let amount = amount_of(token_id, &amount)?;
        Tokens::add_to_tx().mint(token_id, units(amount), memo_text);
        Ok(())
    }

    // What was "recall": an ordinary transfer out of the address, which
    // the service lets the token's issuer make by its right. To the retired
    // address (which is the issuer's) it is destroyed, as recall did.
    #[psibase_plugin::authorized(High)]
    fn take(
        token_id: u32,
        from: types::Address,
        amount: String,
        memo_text: String,
        destroy: bool,
    ) -> Result<(), Error> {
        let (me, memo_text) = (me()?, memo(memo_text)?);
        let from = address(&from)?;
        let amount = amount_of(token_id, &amount)?;
        let to = if destroy {
            Addr::retired(me.value)
        } else {
            Addr::own(me.value)
        };
        Tokens::add_to_tx().transfer(
            token_id,
            from,
            Address::of(&to),
            units(amount),
            memo_text,
            vec![],
            0,
            0,
        );
        Ok(())
    }

    #[psibase_plugin::authorized(High)]
    fn freeze(token_id: u32, at: types::Address, frozen: bool) -> Result<(), Error> {
        Tokens::add_to_tx().freeze(token_id, address(&at)?, frozen);
        Ok(())
    }

    #[psibase_plugin::authorized(High)]
    fn set_flag(token_id: u32, flag: types::TokenFlag, enabled: bool) -> Result<(), Error> {
        // Who may hold the token is the `accept` group of what the token
        // proxies: choosing holders turns it on or off (the other groups
        // left as they are), "open to all" gives it up for good.
        match flag {
            types::TokenFlag::ApprovesHolders => {
                let now = acceptance_of(token_id)?.info.proxies;
                let proxies = if enabled {
                    now | proxy::ACCEPT
                } else {
                    now & !proxy::ACCEPT
                };
                Tokens::add_to_tx().setProxies(token_id, proxies);
                return Ok(());
            }
            types::TokenFlag::OpenToAll => {
                if !enabled {
                    return Err(logic::query_error(tokens_core::Error::OneWayFlag.message()).into());
                }
                Tokens::add_to_tx().giveUpProxy(token_id, proxy::ACCEPT);
                return Ok(());
            }
            _ => {}
        }
        // The service's number for the setting (`setTokenConf`); the one
        // that is fixed when a token is created has none.
        let index = logic::setting_index(setting_bit(flag))?;
        Tokens::add_to_tx().setTokenConf(token_id, index, enabled);
        Ok(())
    }

    #[psibase_plugin::authorized(Medium)]
    fn set_icon(token_id: u32, image: Vec<u8>, mime: String) -> Result<(), Error> {
        let kind = logic::check_icon(&image, &mime)?;
        let hash = psibase::sha256(&image);
        let path = logic::temp_icon_path(&hash);
        // One transaction: the image is stored on the user's own site,
        // the token service takes the stored file as the icon by its
        // hash (and from then on keeps it stored itself), and the
        // user's copy is removed.
        let file = File {
            path: path.clone(),
            content_type: tokens_core::ledger::IconType::from_u8(kind)
                .unwrap()
                .mime()
                .to_string(),
            content: image,
        };
        sites::upload(&file, 0)?;
        Tokens::add_to_tx().setIcon(token_id, hash, kind);
        sites::remove(&path)
    }

    #[psibase_plugin::authorized(Medium)]
    fn remove_icon(token_id: u32) -> Result<(), Error> {
        Tokens::add_to_tx().removeIcon(token_id);
        Ok(())
    }
}

impl Queries for TokensPlugin {
    #[psibase_plugin::authorized(None, whitelist = [HOME_PAGE_APP])]
    fn token(token_id: u32) -> Result<Option<types::TokenInfo>, Error> {
        let json = server::post_graphql_get_json(&logic::token_query(token_id))?;
        Ok(logic::token_from_json(&json)?
            .map(|(id, info)| token_info(logic::token_details(id, &info))))
    }

    #[psibase_plugin::authorized(None, whitelist = [HOME_PAGE_APP])]
    fn find_token(name: String) -> Result<Option<types::TokenInfo>, Error> {
        let found = match logic::token_name(&name)? {
            logic::TokenName::Number(id) => {
                let json = server::post_graphql_get_json(&logic::token_query(id))?;
                logic::token_from_json(&json)?
            }
            logic::TokenName::Symbol(symbol) => {
                let json = server::post_graphql_get_json(&logic::token_by_symbol_query(&symbol))?;
                logic::token_by_symbol_from_json(&json)?
            }
            named => {
                let mut found = None;
                for reading in [Some(named.clone()), logic::other_reading(&named)]
                    .into_iter()
                    .flatten()
                {
                    let logic::TokenName::Issued {
                        issuer,
                        group,
                        name,
                    } = reading
                    else {
                        continue;
                    };
                    let json = server::post_graphql_get_json(&logic::token_by_name_query(
                        &issuer, &group, &name,
                    ))?;
                    found = logic::token_by_name_from_json(&json)?;
                    if found.is_some() {
                        break;
                    }
                }
                found
            }
        };
        Ok(found.map(|(id, info)| token_info(logic::token_details(id, &info))))
    }

    // What an account issues is listed for that account: another app is
    // given the list only once the user has agreed, as with history.
    #[psibase_plugin::authorized(High, whitelist = [HOME_PAGE_APP])]
    fn issued_tokens() -> Result<types::IssuedTokenList, Error> {
        let query = logic::issued_tokens_query(&current_user()?)?;
        let json = server::post_graphql_get_json(&query)?;
        let page = logic::issued_page_from_json(&json)?;
        Ok(types::IssuedTokenList {
            tokens: page
                .tokens
                .iter()
                .map(|(id, info)| token_info(logic::token_details(*id, info)))
                .collect(),
            more: page.more,
        })
    }

    // Whether the user holds a token, and what its issuer recorded for
    // them, is the user's own to know: the wallet's own pages only.
    #[psibase_plugin::authorized(High)]
    fn acceptance(token_id: u32) -> Result<types::AcceptanceState, Error> {
        let found = acceptance_of(token_id)?;
        Ok(types::AcceptanceState {
            token: token_info(logic::token_details(found.token_id, &found.info)),
            accepted: found.accepted,
            standing: standing(found.standing),
            refused: found.refused(),
        })
    }

    // The node refuses these three to anybody but the token's issuer (the
    // first also answers the account it is about).
    #[psibase_plugin::authorized(High)]
    fn holder(token_id: u32, holder: String) -> Result<types::HolderStanding, Error> {
        let json = server::post_graphql_get_json(&logic::holder_query(token_id, &holder)?)?;
        Ok(standing(logic::holder_from_json(&json)?))
    }

    #[psibase_plugin::authorized(High)]
    fn holders(token_id: u32, first: u32, after: String) -> Result<types::HolderPage, Error> {
        let query = logic::holders_query(&current_user()?, token_id, first, &after)?;
        let page = logic::holders_from_json(&server::post_graphql_get_json(&query)?)?;
        Ok(types::HolderPage {
            holders: page
                .holders
                .into_iter()
                .map(|line| types::HolderRow {
                    account: line.account,
                    amount: line.amount,
                    frozen: line.frozen,
                })
                .collect(),
            next: page.next,
        })
    }

    #[psibase_plugin::authorized(High)]
    fn token_history(
        token_id: u32,
        first: u32,
        after: String,
    ) -> Result<types::ActivityPage, Error> {
        let me = current_user()?;
        activity_page(
            &me,
            logic::token_history_query(&me, token_id, first, &after)?,
        )
    }

    #[psibase_plugin::authorized(High, whitelist = [HOME_PAGE_APP])]
    fn history(token_id: u32, first: u32, after: String) -> Result<types::ActivityPage, Error> {
        let me = current_user()?;
        activity_page(
            &me,
            logic::history_query(&me, token_id, first, &after, false)?,
        )
    }

    // One address's history is its two accounts' to read: the wallet's own
    // pages only.
    #[psibase_plugin::authorized(High)]
    fn address_history(
        token_id: u32,
        at: types::Address,
        first: u32,
        after: String,
    ) -> Result<types::ActivityPage, Error> {
        let me = current_user()?;
        let addr = logic::address(&at.trustee, &at.beneficiary, at.kind, &at.tag)?;
        activity_page(
            &me,
            logic::address_history_query(&me, token_id, &addr, first, &after)?,
        )
    }

    #[psibase_plugin::authorized(High)]
    fn addresses(
        token_id: u32,
        first: u32,
        after_mine: Option<String>,
        after_held: Option<String>,
    ) -> Result<types::AddressPage, Error> {
        let user = current_user()?;
        let query = logic::addresses_query(
            &user,
            token_id,
            first,
            after_mine.as_deref(),
            after_held.as_deref(),
        )?;
        let (view, block) = logic::address_view_from_json(
            &server::post_graphql_get_json(&query)?,
            current_account()?,
        )?;
        let precision = fetch_token(token_id)?.precision;
        let memos = sent_memos(&user, &logic::waiting_in(&view));
        let page = logic::address_page(&view, block, precision, &memos);
        Ok(types::AddressPage {
            rows: page
                .rows
                .into_iter()
                .map(|row| types::AddressRow {
                    token_id: row.token_id,
                    trustee: row.trustee,
                    beneficiary: row.beneficiary,
                    kind: row.kind,
                    tag: row.tag,
                    amount: row.amount,
                    terms: types::EscrowTerms {
                        trustee_withdraws: row.terms.trustee_withdraws,
                        beneficiary_withdraws: row.terms.beneficiary_withdraws,
                        strangers_deposit: row.terms.strangers_deposit,
                        kept_at_zero: row.terms.kept_at_zero,
                        all_or_nothing: row.terms.all_or_nothing,
                    },
                    frozen: row.frozen,
                    trustee_proves: row.trustee_proves,
                    beneficiary_proves: row.beneficiary_proves,
                    memo: row.memo,
                })
                .collect(),
            next_mine: page.next_mine,
            next_held: page.next_held,
            block: page.block,
        })
    }

    // What a custodian holds for the user is the user's own to know: the
    // wallet's own pages only.
    #[psibase_plugin::authorized(High)]
    fn custody(token_id: u32, custodian: String, kind: u8) -> Result<types::CustodyTerms, Error> {
        let query = logic::custody_query(&current_user()?, token_id, &custodian, kind)?;
        let found = logic::custody_from_json(&server::post_graphql_get_json(&query)?)?;
        Ok(types::CustodyTerms {
            takes_deposits: found.takes_deposits,
            withdrawable: found.withdrawable,
            whole_only: found.whole_only,
            opened: found.opened,
            frozen: found.frozen,
            held: found.held,
        })
    }

    // The node refuses this to anybody but the address's two accounts and
    // the issuer of a token created to let its issuer see all; the
    // wallet's own pages only.
    #[psibase_plugin::authorized(High)]
    fn address_at(token_id: u32, at: types::Address) -> Result<types::AddressState, Error> {
        let addr = logic::address(&at.trustee, &at.beneficiary, at.kind, &at.tag)?;
        let found = logic::address_from_json(&server::post_graphql_get_json(
            &logic::address_query(token_id, &addr),
        )?)?;
        Ok(types::AddressState {
            amount: found.amount,
            exists: found.exists,
            frozen: found.frozen,
        })
    }
}

impl Helpers for TokensPlugin {
    // One fact, about one token the app names, for the signed-in user:
    // an app may hold its own pages back until the user has accepted a
    // token, and asks here. Token numbers can be tried one after another,
    // so this is the user's to allow, once per app, as every read of
    // what is the user's own.
    #[psibase_plugin::authorized(High)]
    fn acceptance(token_id: u32) -> Result<types::TokenAcceptance, Error> {
        Ok(match acceptance_of(token_id)?.answer() {
            logic::Accepted::None => types::TokenAcceptance::None,
            logic::Accepted::Accepted => types::TokenAcceptance::Accepted,
            logic::Accepted::Rejected => types::TokenAcceptance::Rejected,
        })
    }

    // The resource service's plugin reads the user's balance of the token
    // fuel is bought in before every transaction, to refill their fuel
    // from it: it is not a question to put to the user each time.
    #[psibase_plugin::authorized(High, whitelist = [HOME_PAGE_APP, RESOURCE_APP])]
    fn get_user_balances() -> Result<Vec<types::UserBalance>, Error> {
        let user = current_user()?;
        let json = server::post_graphql_get_json(&logic::snapshot_query(Some(&user), &[])?)?;
        let view = logic::view_from_snapshot(&json, current_account()?, 0, &[])?;
        let wallet = logic::wallet(&view, &logic::Memos::new());
        Ok(logic::user_balances(&wallet)
            .into_iter()
            .map(|line| types::UserBalance {
                token_id: line.token_id,
                balance: line.balance,
                symbol: line.symbol,
                precision: line.precision,
                icon_hash: line.icon_hash,
            })
            .collect())
    }

    // One token's, by its key: what the resource service's plugin needs
    // before a transaction, however many tokens the user holds.
    #[psibase_plugin::authorized(High, whitelist = [HOME_PAGE_APP, RESOURCE_APP])]
    fn get_user_balance(token_id: u32) -> Result<Option<types::UserBalance>, Error> {
        let user = current_user()?;
        let json = server::post_graphql_get_json(&logic::balance_query(&user, token_id)?)?;
        Ok(
            logic::user_balance_from_json(&json)?.map(|line| types::UserBalance {
                token_id: line.token_id,
                balance: line.balance,
                symbol: line.symbol,
                precision: line.precision,
                icon_hash: line.icon_hash,
            }),
        )
    }

    // A token's decimal places are public.
    #[psibase_plugin::authorized(None)]
    fn decimal_to_u64(token_id: u32, amount: String) -> Result<u64, Error> {
        Ok(logic::parse_amount(
            &amount,
            fetch_token(token_id)?.precision,
        )?)
    }

    #[psibase_plugin::authorized(None)]
    fn u64_to_decimal(token_id: u32, amount: u64) -> Result<String, Error> {
        Ok(tokens_core::decimal::format(
            amount,
            fetch_token(token_id)?.precision,
        ))
    }
}

// ---------------------------------------------------------------------
// Standing permissions (standing.rs has the rules)

// Not transactional: a permission is saved by a call that sends nothing,
// and a payment is counted whatever becomes of its transaction.
fn standing_store(name: &str) -> Bucket {
    Bucket::new(
        Database {
            mode: DbMode::NonTransactional,
            duration: StorageDuration::Persistent,
        },
        name,
    )
}

/// The permissions, by user, app and token.
fn permissions() -> Bucket {
    standing_store("standing-v1")
}

/// Which permissions each user gave: the store cannot be listed.
fn permission_lists() -> Bucket {
    standing_store("standing-list-v1")
}

/// Seconds since 1970. A clock that cannot be read says 0, on which
/// everything that was taken counts.
fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_secs())
        .unwrap_or(0)
}

/// None also for one that cannot be read: then nothing is allowed.
fn permission_of(user: &str, app: &str, token_id: u32) -> Option<Permission> {
    permissions()
        .get(&rules::key(user, app, token_id))
        .and_then(|bytes| psio::from_pssz::<Permission>(&bytes).ok())
}

fn save_permission(user: &str, permission: &Permission) {
    permissions().set(
        &rules::key(user, &permission.app, permission.token_id),
        &psio::to_pssz(permission),
    );
}

fn listed(user: &str) -> Vec<Listed> {
    permission_lists()
        .get(user)
        .and_then(|bytes| psio::from_pssz::<Vec<Listed>>(&bytes).ok())
        .unwrap_or_default()
}

fn drop_permission(user: &str, app: &str, token_id: u32) {
    permissions().delete(&rules::key(user, app, token_id));
    let mut list = listed(user);
    rules::list_remove(&mut list, app, token_id);
    permission_lists().set(user, &psio::to_pssz(&list));
}

fn refusal(why: Refusal, precision: u8) -> Error {
    let text = |amount| tokens_core::decimal::format(amount, precision);
    match why {
        Refusal::Limits | Refusal::Days => ErrorType::BadLimits,
        Refusal::Zero => ErrorType::AmountIsZero,
        Refusal::OverEach(each) => ErrorType::OverEach(text(each)),
        Refusal::OverTotal(left) => ErrorType::OverTotal(text(left)),
    }
    .into()
}

fn standing_permission(
    permission: &Permission,
    info: &TokenInfo,
    now: u64,
) -> types::StandingPermission {
    let text = |amount| tokens_core::decimal::format(amount, info.precision);
    types::StandingPermission {
        app: permission.app.clone(),
        token_id: permission.token_id,
        symbol: logic::account_name(info.symbol),
        precision: info.precision,
        each: text(permission.each),
        total: text(permission.total),
        days: permission.days,
        taken: text(permission.taken(now)),
        left: text(permission.left(now)),
        since: permission.since,
        payments: permission
            .recent
            .iter()
            .rev()
            .map(|paid| types::StandingPayment {
                at: paid.at,
                amount: text(paid.amount),
                memo: paid.memo.clone(),
            })
            .collect(),
    }
}

impl Standing for TokensPlugin {
    // Nobody is asked: what the user allowed this app is the check.
    #[psibase_plugin::authorized(None)]
    fn pay(
        token_id: u32,
        amount: String,
        memo_text: String,
        expected_user: String,
    ) -> Result<(), Error> {
        let app = client::get_sender();
        let user = current_user()?;
        if !rules::may_ask(&client::get_active_app(), &app, &user, &expected_user) {
            return Err(ErrorType::NotAsShown.into());
        }
        let Some(mut permission) = permission_of(&user, &app, token_id) else {
            return Err(ErrorType::NoStanding(app).into());
        };
        let said = memo_text.clone();
        let memo_text = memo(memo_text)?;
        let info = fetch_token(token_id)?;
        let amount = logic::parse_nonzero(&amount, info.precision)?;
        let now = now();
        permission
            .check(amount, now)
            .map_err(|why| refusal(why, info.precision))?;
        let from = Address::own(account(&user)?);
        let to = Address::own(account(&app)?);
        // Counted before it is sent, and for good.
        permission.record(amount, &said, now);
        save_permission(&user, &permission);
        Tokens::add_to_tx().transfer(token_id, from, to, units(amount), memo_text, vec![], 0, 0);
        Ok(())
    }

    // What the calling app is told is its own permission, nobody else's.
    #[psibase_plugin::authorized(None)]
    fn mine(token_id: u32) -> Result<Option<types::StandingPermission>, Error> {
        let Some(user) = accounts::get_current_user() else {
            return Ok(None);
        };
        let Some(permission) = permission_of(&user, &client::get_sender(), token_id) else {
            return Ok(None);
        };
        Ok(Some(standing_permission(
            &permission,
            &fetch_token(token_id)?,
            now(),
        )))
    }

    #[psibase_plugin::authorized(None)]
    fn give_up(token_id: u32) -> Result<(), Error> {
        drop_permission(&current_user()?, &client::get_sender(), token_id);
        Ok(())
    }

    // The wallet's own page saves what the user allowed on it.
    #[psibase_plugin::authorized(Max)]
    fn allow(
        app: String,
        token_id: u32,
        each: String,
        total: String,
        days: u32,
    ) -> Result<(), Error> {
        let user = current_user()?;
        // The name as the chain writes it, which is how the app is known
        // when it calls.
        let app = account(&app)?.to_string();
        if app == logic::SERVICE {
            return Err(ErrorType::StandingForSelf.into());
        }
        let info = fetch_token(token_id)?;
        let each = logic::parse_amount(&each, info.precision)?;
        let total = logic::parse_amount(&total, info.precision)?;
        let now = now();
        let permission = match permission_of(&user, &app, token_id) {
            Some(had) => had.with_limits(each, total, days, now),
            None => Permission::new(&app, token_id, each, total, days, now),
        }
        .map_err(|why| refusal(why, info.precision))?;
        let mut list = listed(&user);
        if !rules::list_add(&mut list, &app, token_id) {
            return Err(ErrorType::TooManyStanding.into());
        }
        permission_lists().set(&user, &psio::to_pssz(&list));
        save_permission(&user, &permission);
        Ok(())
    }

    #[psibase_plugin::authorized(Max)]
    fn revoke(app: String, token_id: u32) -> Result<(), Error> {
        drop_permission(&current_user()?, &app, token_id);
        Ok(())
    }

    #[psibase_plugin::authorized(Max)]
    fn all() -> Result<Vec<types::StandingPermission>, Error> {
        let user = current_user()?;
        let given: Vec<Permission> = listed(&user)
            .iter()
            .filter_map(|listed| permission_of(&user, &listed.app, listed.token_id))
            .collect();
        let mut ids: Vec<u32> = given.iter().map(|permission| permission.token_id).collect();
        ids.sort_unstable();
        ids.dedup();
        let tokens: BTreeMap<u32, TokenInfo> = fetch_tokens(&ids)?.into_iter().collect();
        let now = now();
        Ok(given
            .iter()
            .filter_map(|permission| {
                tokens
                    .get(&permission.token_id)
                    .map(|info| standing_permission(permission, info, now))
            })
            .collect())
    }
}

impl Authorized for TokensPlugin {
    // The query service refuses the private queries (`wallet`,
    // `history`) to anyone but the user, and this call carries the
    // user's session: it is as sensitive as what those queries return.
    #[psibase_plugin::authorized(High)]
    fn graphql(query: String) -> Result<String, Error> {
        server::post_graphql_get_json(&query)
    }
}

bindings::export!(TokensPlugin with_types_in bindings);
