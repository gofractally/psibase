use crate::bindings;
use crate::errors::ErrorType;
use crate::logic;

use bindings::exports::tokens2::plugin as exports;
use bindings::host::accounts::api as accounts;
use bindings::nft::plugin::user as nft;
use bindings::sites::plugin::api as sites;
use bindings::sites::plugin::types::File;
use exports::authorized::Guest as Authorized;
use exports::issuer::Guest as Issuer;
use exports::live::Guest as Live;
use exports::queries::Guest as Queries;
use exports::settings::Guest as Settings;
use exports::transfer::Guest as Transfer;
use exports::types;

use psibase::AccountNumber;
use psibase_plugin::host::server;
use psibase_plugin::{trust::*, *};
use std::collections::BTreeMap;
use tokens2::Wrapper as Tokens2;
use tokens2_core::view::{TokenInfo, View};
use tokens2_core::{token_flag, user_flag};

struct Tokens2Plugin;

impl TrustConfig for Tokens2Plugin {
    fn capabilities() -> Capabilities {
        Capabilities {
            low: &[],
            medium: &[
                "Creating a new token that you own",
                "Accepting ownership of a token offered to you",
                "Setting and removing the icons of tokens you own",
                "Creating and deleting your sub-accounts",
            ],
            high: &[
                "Seeing your token balances, pending transfers, settings and history",
                "Sending, accepting, declining, cancelling and burning your tokens",
                "Moving your tokens to and from your sub-accounts",
                "Choosing whether tokens sent to you arrive without your acceptance",
                "Minting and recalling tokens you own, and changing their settings and policy",
            ],
        }
    }
}

// ---------------------------------------------------------------------
// Asking the host

fn current_user() -> Result<String, Error> {
    accounts::get_current_user().ok_or_else(|| ErrorType::NotSignedIn.into())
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
    Ok(logic::parse_nonzero(text, fetch_token(token_id)?.precision)?)
}

fn account(name: &str) -> Result<AccountNumber, Error> {
    Ok(logic::account(name)?)
}

fn memo(text: String) -> Result<String, Error> {
    logic::check_memo(&text)?;
    Ok(text)
}

fn sub(name: String) -> Result<String, Error> {
    logic::check_sub(&name)?;
    Ok(name)
}

/// Reads the tokens the view has come to mention and does not hold.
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
        untransferable: details.untransferable,
        unrecallable: details.unrecallable,
        policy_locked: details.policy_locked,
        issued: details.issued,
        burned: details.burned,
        max_issued: details.max_issued,
        policy: details.policy,
        policy_overrides: details.policy_overrides,
        icon_hash: details.icon_hash,
    }
}

fn wallet(view: &View) -> types::Wallet {
    let data = logic::wallet(view);
    types::Wallet {
        user: data.user,
        block: data.block,
        sys_token: data.sys_token,
        tokens: data.tokens.into_iter().map(token_info).collect(),
        balances: data
            .balances
            .into_iter()
            .map(|line| types::Balance { token_id: line.token_id, amount: line.amount })
            .collect(),
        pending: data
            .pending
            .into_iter()
            .map(|line| types::PendingTransfer {
                token_id: line.token_id,
                creditor: line.creditor,
                debitor: line.debitor,
                amount: line.amount,
            })
            .collect(),
        auto_accept: data.auto_accept,
        keep_zero: data.keep_zero,
        token_settings: data
            .token_settings
            .into_iter()
            .map(|line| types::TokenSetting {
                token_id: line.token_id,
                auto_accept: line.auto_accept,
                keep_zero: line.keep_zero,
            })
            .collect(),
        subs: data.subs,
        sub_balances: data
            .sub_balances
            .into_iter()
            .map(|line| types::SubBalance {
                sub: line.sub,
                token_id: line.token_id,
                amount: line.amount,
            })
            .collect(),
    }
}

fn live_view(view: &View, restart: bool) -> types::LiveView {
    types::LiveView { state: view.to_bytes(), wallet: wallet(view), restart }
}

// ---------------------------------------------------------------------

impl Live for Tokens2Plugin {
    #[psibase_plugin::authorized(None)]
    fn subscription() -> String {
        format!(r#"{{"subscribe":[{{"service":"{}"}}]}}"#, logic::SERVICE)
    }

    #[psibase_plugin::authorized(High)]
    fn start(watch: Vec<u32>) -> Result<types::LiveView, Error> {
        let watch = logic::watch_list(&watch)?;
        let user = accounts::get_current_user();
        let me = match &user {
            Some(name) => logic::account(name)?.value,
            None => 0,
        };
        let query = logic::snapshot_query(user.as_deref(), &watch)?;
        let json = server::post_graphql_get_json(&query)?;
        let view = logic::view_from_snapshot(&json, me, &watch)?;
        Ok(live_view(&view, false))
    }

    #[psibase_plugin::authorized(High)]
    fn apply(state: Vec<u8>, block: u32, events: Vec<Vec<u8>>) -> Result<types::LiveView, Error> {
        let mut view = View::from_bytes(&state).ok_or(ErrorType::BadState)?;
        // A view is one account's. If somebody else is signed in now,
        // it is not theirs to continue.
        let me = match accounts::get_current_user() {
            Some(name) => logic::account(&name)?.value,
            None => 0,
        };
        if me != view.me {
            return Ok(live_view(&view, true));
        }
        let consistent = logic::apply_bodies(&mut view, block, &events);
        supply_missing(&mut view)?;
        Ok(live_view(&view, !consistent))
    }
}

impl Transfer for Tokens2Plugin {
    #[psibase_plugin::authorized(High)]
    fn send(token_id: u32, to: String, amount: String, memo_text: String) -> Result<(), Error> {
        let (to, memo_text) = (account(&to)?, memo(memo_text)?);
        let amount = amount_of(token_id, &amount)?;
        Tokens2::add_to_tx().credit(token_id, to, amount, memo_text);
        Ok(())
    }

    #[psibase_plugin::authorized(High)]
    fn accept(
        token_id: u32,
        creditor: String,
        amount: String,
        memo_text: String,
    ) -> Result<(), Error> {
        let (creditor, memo_text) = (account(&creditor)?, memo(memo_text)?);
        let amount = amount_of(token_id, &amount)?;
        Tokens2::add_to_tx().debit(token_id, creditor, amount, memo_text);
        Ok(())
    }

    #[psibase_plugin::authorized(High)]
    fn decline(token_id: u32, creditor: String, memo_text: String) -> Result<(), Error> {
        let (creditor, memo_text) = (account(&creditor)?, memo(memo_text)?);
        Tokens2::add_to_tx().reject(token_id, creditor, memo_text);
        Ok(())
    }

    #[psibase_plugin::authorized(High)]
    fn cancel(
        token_id: u32,
        debitor: String,
        amount: String,
        memo_text: String,
    ) -> Result<(), Error> {
        let (debitor, memo_text) = (account(&debitor)?, memo(memo_text)?);
        let amount = amount_of(token_id, &amount)?;
        Tokens2::add_to_tx().uncredit(token_id, debitor, amount, memo_text);
        Ok(())
    }

    #[psibase_plugin::authorized(High)]
    fn burn(token_id: u32, amount: String, memo_text: String) -> Result<(), Error> {
        let memo_text = memo(memo_text)?;
        let amount = amount_of(token_id, &amount)?;
        Tokens2::add_to_tx().burn(token_id, amount, memo_text);
        Ok(())
    }

    #[psibase_plugin::authorized(High)]
    fn to_sub(token_id: u32, sub_name: String, amount: String) -> Result<(), Error> {
        let sub_name = sub(sub_name)?;
        let amount = amount_of(token_id, &amount)?;
        Tokens2::add_to_tx().toSub(token_id, sub_name, amount);
        Ok(())
    }

    #[psibase_plugin::authorized(High)]
    fn from_sub(token_id: u32, sub_name: String, amount: String) -> Result<(), Error> {
        let sub_name = sub(sub_name)?;
        let amount = amount_of(token_id, &amount)?;
        Tokens2::add_to_tx().fromSub(token_id, sub_name, amount);
        Ok(())
    }

    #[psibase_plugin::authorized(Medium)]
    fn create_sub(sub_name: String) -> Result<(), Error> {
        Tokens2::add_to_tx().createSub(sub(sub_name)?);
        Ok(())
    }

    #[psibase_plugin::authorized(Medium)]
    fn delete_sub(sub_name: String) -> Result<(), Error> {
        Tokens2::add_to_tx().deleteSub(sub(sub_name)?);
        Ok(())
    }
}

impl Settings for Tokens2Plugin {
    #[psibase_plugin::authorized(High)]
    fn set_auto_accept(enabled: bool) -> Result<(), Error> {
        Tokens2::add_to_tx().setUserConf(user_flag::AUTO_DEBIT.trailing_zeros() as u8, enabled);
        Ok(())
    }

    #[psibase_plugin::authorized(High)]
    fn set_keep_zero(enabled: bool) -> Result<(), Error> {
        Tokens2::add_to_tx().setUserConf(user_flag::KEEP_ZERO.trailing_zeros() as u8, enabled);
        Ok(())
    }

    #[psibase_plugin::authorized(High)]
    fn set_token_auto_accept(token_id: u32, enabled: bool) -> Result<(), Error> {
        Tokens2::add_to_tx().setBalConf(
            token_id,
            user_flag::AUTO_DEBIT.trailing_zeros() as u8,
            enabled,
        );
        Ok(())
    }

    #[psibase_plugin::authorized(High)]
    fn clear_token_settings(token_id: u32) -> Result<(), Error> {
        Tokens2::add_to_tx().delBalConf(token_id);
        Ok(())
    }
}

impl Issuer for Tokens2Plugin {
    #[psibase_plugin::authorized(Medium)]
    fn create(precision: u8, max_issued: String) -> Result<(), Error> {
        logic::check_precision(precision)?;
        let max_issued = logic::parse_amount(&max_issued, precision)?;
        Tokens2::add_to_tx().create(precision, max_issued);
        Ok(())
    }

    #[psibase_plugin::authorized(Medium)]
    fn accept_ownership(token_id: u32) -> Result<(), Error> {
        // Whoever holds the token's NFT owns the token; accepting it is
        // an action of the `nft` service, added by its plugin.
        let token = fetch_token(token_id)?;
        nft::debit(token.nft, "token ownership")
    }

    #[psibase_plugin::authorized(High)]
    fn mint(token_id: u32, amount: String, memo_text: String) -> Result<(), Error> {
        let memo_text = memo(memo_text)?;
        let amount = amount_of(token_id, &amount)?;
        Tokens2::add_to_tx().mint(token_id, amount, memo_text);
        Ok(())
    }

    #[psibase_plugin::authorized(High)]
    fn recall(token_id: u32, from: String, amount: String, memo_text: String) -> Result<(), Error> {
        let (from, memo_text) = (account(&from)?, memo(memo_text)?);
        let amount = amount_of(token_id, &amount)?;
        Tokens2::add_to_tx().recall(token_id, from, amount, memo_text);
        Ok(())
    }

    #[psibase_plugin::authorized(High)]
    fn set_flag(token_id: u32, flag: types::TokenFlag, enabled: bool) -> Result<(), Error> {
        let bit = match flag {
            types::TokenFlag::Untransferable => token_flag::UNTRANSFERABLE,
            types::TokenFlag::Unrecallable => token_flag::UNRECALLABLE,
            types::TokenFlag::PolicyLocked => token_flag::POLICY_LOCKED,
        };
        Tokens2::add_to_tx().setTokenConf(token_id, bit.trailing_zeros() as u8, enabled);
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
            content_type: tokens2_core::ledger::IconType::from_u8(kind).unwrap().mime().to_string(),
            content: image,
        };
        sites::upload(&file, 0)?;
        Tokens2::add_to_tx().setIcon(token_id, hash, kind);
        sites::remove(&path)
    }

    #[psibase_plugin::authorized(Medium)]
    fn remove_icon(token_id: u32) -> Result<(), Error> {
        Tokens2::add_to_tx().removeIcon(token_id);
        Ok(())
    }

    #[psibase_plugin::authorized(High)]
    fn set_policy(token_id: u32, policy: String) -> Result<(), Error> {
        let policy = match policy.trim() {
            "" => AccountNumber::new(0),
            name => account(name)?,
        };
        Tokens2::add_to_tx().setPolicy(token_id, policy);
        Ok(())
    }
}

impl Queries for Tokens2Plugin {
    #[psibase_plugin::authorized(None)]
    fn token(token_id: u32) -> Result<Option<types::TokenInfo>, Error> {
        let json = server::post_graphql_get_json(&logic::token_query(token_id))?;
        Ok(logic::token_from_json(&json)?
            .map(|(id, info)| token_info(logic::token_details(id, &info))))
    }

    #[psibase_plugin::authorized(None)]
    fn owned_tokens() -> Result<Vec<types::OwnedToken>, Error> {
        let query = logic::owned_tokens_query(&current_user()?)?;
        let json = server::post_graphql_get_json(&query)?;
        Ok(logic::owned_from_json(&json)?
            .into_iter()
            .map(|owned| types::OwnedToken {
                token: token_info(logic::token_details(owned.id, &owned.info)),
                ownership_pending: owned.ownership_pending,
            })
            .collect())
    }

    #[psibase_plugin::authorized(High)]
    fn history(token_id: u32, first: u32, after: String) -> Result<types::ActivityPage, Error> {
        let query = logic::history_query(&current_user()?, token_id, first, &after)?;
        let raw = logic::history_from_json(&server::post_graphql_get_json(&query)?)?;
        let precisions: BTreeMap<u32, u8> = fetch_tokens(&raw.token_ids())?
            .into_iter()
            .map(|(id, info)| (id, info.precision))
            .collect();
        let page = raw.page(&precisions)?;
        Ok(types::ActivityPage {
            items: page
                .items
                .into_iter()
                .map(|line| types::Activity {
                    cursor: line.cursor,
                    kind: line.kind,
                    token_id: line.token_id,
                    account: line.account,
                    counterparty: line.counterparty,
                    amount: line.amount,
                    memo: line.memo,
                    sub: line.sub,
                    time: line.time,
                })
                .collect(),
            next: page.next,
        })
    }
}

impl Authorized for Tokens2Plugin {
    // The query service refuses the private queries (`wallet`,
    // `history`) to anyone but the user, and this call carries the
    // user's session: it is as sensitive as what those queries return.
    #[psibase_plugin::authorized(High)]
    fn graphql(query: String) -> Result<String, Error> {
        server::post_graphql_get_json(&query)
    }
}

bindings::export!(Tokens2Plugin with_types_in bindings);
