use crate::bindings;
use crate::errors::ErrorType;
use crate::logic;

use bindings::exports::escrow::plugin as exports;
use bindings::host::accounts::api as accounts;
use bindings::tokens::plugin as wallet;
use exports::agents::Guest as Agents;
use exports::authorized::Guest as Authorized;
use exports::deals::Guest as Deals;

use escrow::Wrapper as Escrow;
use escrow_core::{KIND_FUNDING, KIND_RELEASED};
use psibase::services::token_types::Quantity;
use psibase_plugin::host::server;
use psibase_plugin::{trust::*, *};

struct EscrowPlugin;

impl TrustConfig for EscrowPlugin {
    fn capabilities() -> Capabilities {
        Capabilities {
            low: &["Tidying away a deal that is over"],
            medium: &[
                "Offering you as an escrow agent, and taking that offer back",
                "Filing a dispute on a deal of yours, and proposing or withdrawing a settlement",
                "Closing a deal of yours whose token was cancelled",
            ],
            high: &[
                "Seeing your deals: their parties, amounts, memos and history",
                "Opening a deal as the buyer: letting the escrow take the amount from you for a deal with a seller, under an agent",
                "Releasing what the escrow holds for a deal to the seller, or refunding it to the buyer",
                "Accepting a settlement, and dividing a disputed deal you are the agent of",
                "Claiming a deal's funds after its expiry, taking back a release the seller did not collect, and collecting what was released to you",
                "Seeing what you set aside for the escrow and opened no deal with, and taking it back",
            ],
        }
    }
}

fn me() -> Result<String, Error> {
    accounts::get_current_user().ok_or_else(|| ErrorType::NotSignedIn.into())
}

fn units(amount: u64) -> Quantity {
    Quantity::new(amount)
}

/// A ticket as the signed-in user reads it.
fn read(ticket: &str) -> Result<logic::Ticket, Error> {
    let json = server::post_graphql_get_json(&logic::ticket_query(ticket))?;
    Ok(logic::ticket_from_json(&json)?)
}

fn precision_of(token_id: u32) -> Result<u8, Error> {
    let json = server::post_graphql_get_json(&logic::token_query(token_id))?;
    Ok(logic::precision_from_json(token_id, &json)?)
}

/// THE BUYER'S OWN TRANSFER OF AN OPENING: `amount` from the user's
/// balance into `{user, escrow, 16, seed}`, which the escrow then pulls
/// from. It is an action of the token service, so the token service's
/// plugin adds it (a plugin adds actions of its own service only). No
/// terms are stated: the row then lets either of its two accounts take
/// from it, which is what lets the user take it back and the escrow pull.
fn set_aside(token_id: u32, seed_tag: &str, amount: &str, memo: &str) -> Result<(), Error> {
    wallet::transfer::set_aside(
        token_id,
        &Escrow::SERVICE.to_string(),
        KIND_FUNDING,
        seed_tag,
        amount,
        memo,
        None,
    )
}

impl Agents for EscrowPlugin {
    #[psibase_plugin::authorized(Medium)]
    fn register(description: String) -> Result<(), Error> {
        let description = logic::description(&description)?;
        Escrow::add_to_tx().register(description);
        Ok(())
    }

    #[psibase_plugin::authorized(Medium)]
    fn unregister() -> Result<(), Error> {
        Escrow::add_to_tx().unregister();
        Ok(())
    }
}

impl Deals for EscrowPlugin {
    #[psibase_plugin::authorized(High)]
    fn open_deal(
        seller: String,
        agent: String,
        token_id: u32,
        amount: String,
        term_seconds: u32,
        memo: String,
        seed: u32,
    ) -> Result<String, Error> {
        let buyer = logic::account(&me()?)?;
        let (seller, agent) = (logic::account(&seller)?, logic::account(&agent)?);
        logic::parties(buyer, seller, agent)?;
        let term = logic::term(term_seconds)?;
        let units_asked = logic::nonzero(&amount, precision_of(token_id)?)?;
        let memo_checked = logic::memo(&memo)?;
        // (Nothing here may differ between two runs of this call: the
        // host runs it again after asking the key vault, and signs what
        // one run built. So the seed is the caller's.)
        let seed = logic::seed_from(seed).ok_or(ErrorType::ZeroSeed)?;
        // ONE TRANSACTION: the buyer's transfer into its funding row
        // under the seed, then the escrow's pull out of it.
        set_aside(token_id, &logic::seed_tag(seed), &amount, &memo)?;
        Escrow::add_to_tx().open(
            seed,
            agent,
            seller,
            token_id,
            units(units_asked),
            term,
            memo_checked,
            vec![],
        );
        Ok(logic::seed_text(seed))
    }

    #[psibase_plugin::authorized(High)]
    fn release(ticket: String, amount: String, memo: String) -> Result<(), Error> {
        let ticket = logic::ticket(&ticket)?;
        let amount = logic::part_or_all(&amount, read(&ticket)?.precision()?)?;
        Escrow::add_to_tx().release(ticket, units(amount), logic::memo(&memo)?, vec![]);
        Ok(())
    }

    #[psibase_plugin::authorized(High)]
    fn refund(ticket: String, amount: String, memo: String) -> Result<(), Error> {
        let ticket = logic::ticket(&ticket)?;
        let amount = logic::part_or_all(&amount, read(&ticket)?.precision()?)?;
        Escrow::add_to_tx().refund(ticket, units(amount), logic::memo(&memo)?, vec![]);
        Ok(())
    }

    #[psibase_plugin::authorized(Medium)]
    fn dispute(ticket: String, memo: String) -> Result<(), Error> {
        Escrow::add_to_tx().dispute(logic::ticket(&ticket)?, logic::memo(&memo)?, vec![]);
        Ok(())
    }

    #[psibase_plugin::authorized(High)]
    fn resolve(
        ticket: String,
        to_seller: String,
        to_buyer: String,
        memo: String,
    ) -> Result<(), Error> {
        let ticket = logic::ticket(&ticket)?;
        let precision = read(&ticket)?.precision()?;
        let (to_seller, to_buyer) = (
            logic::amount(&to_seller, precision)?,
            logic::amount(&to_buyer, precision)?,
        );
        Escrow::add_to_tx().resolve(
            ticket,
            units(to_seller),
            units(to_buyer),
            logic::memo(&memo)?,
            vec![],
        );
        Ok(())
    }

    #[psibase_plugin::authorized(Medium)]
    fn propose(
        ticket: String,
        to_seller: String,
        to_buyer: String,
        memo: String,
    ) -> Result<(), Error> {
        let ticket = logic::ticket(&ticket)?;
        let precision = read(&ticket)?.precision()?;
        let (to_seller, to_buyer) = (
            logic::amount(&to_seller, precision)?,
            logic::amount(&to_buyer, precision)?,
        );
        Escrow::add_to_tx().propose(
            ticket,
            units(to_seller),
            units(to_buyer),
            logic::memo(&memo)?,
            vec![],
        );
        Ok(())
    }

    #[psibase_plugin::authorized(Medium)]
    fn withdraw_proposal(ticket: String, memo: String) -> Result<(), Error> {
        Escrow::add_to_tx().withdraw(logic::ticket(&ticket)?, logic::memo(&memo)?, vec![]);
        Ok(())
    }

    #[psibase_plugin::authorized(High)]
    fn accept(
        ticket: String,
        to_seller: String,
        to_buyer: String,
        memo: String,
    ) -> Result<(), Error> {
        let ticket = logic::ticket(&ticket)?;
        let precision = read(&ticket)?.precision()?;
        let (to_seller, to_buyer) = (
            logic::amount(&to_seller, precision)?,
            logic::amount(&to_buyer, precision)?,
        );
        Escrow::add_to_tx().accept(
            ticket,
            units(to_seller),
            units(to_buyer),
            logic::memo(&memo)?,
            vec![],
        );
        Ok(())
    }

    #[psibase_plugin::authorized(High)]
    fn claim(ticket: String, memo: String) -> Result<(), Error> {
        Escrow::add_to_tx().claim(logic::ticket(&ticket)?, logic::memo(&memo)?, vec![]);
        Ok(())
    }

    #[psibase_plugin::authorized(High)]
    fn reclaim(ticket: String, memo: String) -> Result<(), Error> {
        Escrow::add_to_tx().reclaim(logic::ticket(&ticket)?, logic::memo(&memo)?, vec![]);
        Ok(())
    }

    #[psibase_plugin::authorized(High)]
    fn collect(ticket: String) -> Result<(), Error> {
        let ticket = logic::ticket(&ticket)?;
        let me = me()?;
        let plan = logic::collecting(&me, &read(&ticket)?)?;
        // ONE TRANSACTION. The token service's two actions are its own
        // plugin's to add: accepting the token where the user has not,
        // and the user's withdrawal of all of its released row.
        if !wallet::queries::acceptance(plan.token)?.accepted {
            wallet::settings::accept_token(plan.token)?;
        }
        wallet::transfer::withdraw(
            plan.token,
            &Escrow::SERVICE.to_string(),
            KIND_RELEASED,
            &ticket,
            &plan.amount,
        )?;
        if plan.finish {
            Escrow::add_to_tx().finish(ticket);
        }
        Ok(())
    }

    #[psibase_plugin::authorized(High)]
    fn set_aside_rows(token_id: u32) -> Result<Vec<exports::deals::SetAsideRow>, Error> {
        let me = me()?;
        let escrow = Escrow::SERVICE.to_string();
        // The user's own rows are the token wallet's to read: its plugin
        // answers them for the user (the rows the user is the trustee of).
        let page = wallet::queries::addresses(token_id, 100, None, Some(""))?;
        Ok(page
            .rows
            .into_iter()
            .filter(|r| {
                logic::is_set_aside(&me, &escrow, &r.trustee, &r.beneficiary, r.kind, &r.tag)
            })
            .map(|r| exports::deals::SetAsideRow {
                seed: r.tag,
                amount: r.amount,
            })
            .collect())
    }

    #[psibase_plugin::authorized(High)]
    fn take_back(token_id: u32, seed: String) -> Result<(), Error> {
        let me = me()?;
        let escrow = Escrow::SERVICE.to_string();
        let tag = logic::funding_tag(&seed)?;
        let page = wallet::queries::addresses(token_id, 100, None, Some(""))?;
        let row = page
            .rows
            .into_iter()
            .find(|r| {
                r.tag == tag
                    && logic::is_set_aside(&me, &escrow, &r.trustee, &r.beneficiary, r.kind, &r.tag)
            })
            .ok_or(ErrorType::NothingSetAside)?;
        wallet::transfer::take_back(token_id, &escrow, KIND_FUNDING, &tag, &row.amount, "")
    }

    #[psibase_plugin::authorized(Low)]
    fn finish(ticket: String) -> Result<(), Error> {
        Escrow::add_to_tx().finish(logic::ticket(&ticket)?);
        Ok(())
    }

    #[psibase_plugin::authorized(Medium)]
    fn abandon(ticket: String, memo: String) -> Result<(), Error> {
        Escrow::add_to_tx().abandon(logic::ticket(&ticket)?, logic::memo(&memo)?, vec![]);
        Ok(())
    }
}

impl Authorized for EscrowPlugin {
    // The query service answers a ticket to its parties and this call
    // carries the user's session: it is as sensitive as what it returns.
    #[psibase_plugin::authorized(High)]
    fn graphql(query: String) -> Result<String, Error> {
        server::post_graphql_get_json(&query)
    }
}

bindings::export!(EscrowPlugin with_types_in bindings);
