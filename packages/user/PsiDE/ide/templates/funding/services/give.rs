//! Direct, voluntary gifts. Closing a campaign stops future gifts and has no effect
//! on earlier transfers. The service never holds or redirects a donor's money.
include!("give_tables.rs");

#[psibase::service(name = "give", tables = "tables", ui_events = "give_core::GiveUi")]
pub mod service {
    use crate::tables::*;
    use give_core::{Campaign, GiveUi, Receipt, GIVE, ISSUER, PSI};
    use psibase::services::tokens::{Address, Proxies, Terms, TransferFlags};
    use psibase::services::{token_types::TokenName, tokens, transact};
    use psibase::*;

    fn require(ok: bool, why: &'static str) {
        if !ok {
            abort_message(why);
        }
    }

    fn require_current_layout() {
        // V1 IDs started at 1 and were never deleted. Never mix layouts.
        require(
            LegacyCampaignTable::read().get_index_pk().get(&1).is_none(),
            "Migrate existing campaigns and receipt indexes before upgrading",
        );
    }

    fn campaign_row(id: u32) -> Campaign {
        require_current_layout();
        CampaignTable::read()
            .get_index_pk()
            .get(&id)
            .unwrap_or_else(|| abort_message("Unknown campaign"))
            .data
    }

    fn next(last: Option<u32>) -> u32 {
        last.unwrap_or(0)
            .checked_add(1)
            .unwrap_or_else(|| abort_message("No more IDs"))
    }

    // Only native PSI that lands directly in the owner's spendable balance
    // qualifies. A waiting transfer would be a promise, not a completed gift.
    fn psi(from: AccountNumber, owner: AccountNumber) -> u64 {
        let info = tokens::Wrapper::call()
            .getToken(PSI)
            .unwrap_or_else(|| abort_message("PSI unavailable"));
        require(
            info.issuer == ISSUER
                && info.cancelled == 0
                && info.proxies.0 & (Proxies::READ.0 | Proxies::TRANSFER.0) == 0
                && tokens::Wrapper::call().getNamed(ISSUER, TokenName::from_exact("psi").unwrap())
                    == Some(PSI)
                && (2..=8).contains(&info.precision),
            "Expected native PSI",
        );
        require(
            tokens::Wrapper::call().canReceive(PSI, Address::own(from), Address::own(owner))
                == tokens::RECEIVE_LANDS,
            "The creator must enable automatic acceptance of PSI",
        );
        10u64.pow(info.precision as u32)
    }

    /// @action create
    /// @brief Open a campaign that pays its creator directly in PSI.
    /// @param title Public title, 1 to 80 UTF-8 bytes.
    /// @param story Public appeal, at most 2000 UTF-8 bytes.
    /// @param goal Target in base units of PSI, between 0.01 and 1,000,000 PSI.
    /// @auth The sender becomes the permanent beneficiary.
    #[action]
    fn create(title: String, story: String, goal: u64) -> u32 {
        require_current_layout();
        let owner = get_sender();
        require(owner != GIVE, "The service cannot collect funds");
        require(
            !title.trim().is_empty() && title.len() <= 80,
            "Check title length",
        );
        require(story.len() <= 2000, "Story is too long");
        let unit = psi(GIVE, owner);
        require(
            (unit / 100..=1_000_000 * unit).contains(&goal),
            "Goal outside allowed range",
        );
        let table = CampaignTable::read_write();
        let id = next(
            table
                .get_index_pk()
                .iter()
                .next_back()
                .map(|row| row.data.id),
        );
        let campaign = Campaign {
            id,
            owner,
            title,
            goal,
            raised: 0,
            closed: false,
        };
        table
            .put(&CampaignRow {
                id,
                owner,
                data: campaign.clone(),
            })
            .unwrap();
        StoryTable::read_write()
            .put(&StoryRow { id, text: story })
            .unwrap();
        GiveUi::Created { campaign }.emit_public();
        id
    }

    // Require the exact Wallet transfer immediately before the matching order.
    // Checking the receipt index also excludes repeated or nested invocations:
    // a transaction can produce at most one receipt, even with identical actions.
    fn payment(donor: AccountNumber, row: &Campaign, amount: u64) -> Checksum256 {
        let tx = transact::Wrapper::call().getTransaction();
        let order = get_current_action();
        require(
            tx.actions.windows(2).any(|pair| {
                let [pay, gift] = pair else {
                    return false;
                };
                if gift != &order
                    || pay.service != tokens::SERVICE
                    || pay.sender != donor
                    || pay.method != MethodNumber::from("transfer")
                {
                    return false;
                }
                let Ok(args) = psio::from_pssz::<tokens::action_structs::transfer>(&pay.rawData)
                else {
                    return false;
                };
                args.token_id == PSI
                    && args.amount.value == amount
                    && args.from == Address::own(donor)
                    && args.to == Address::own(row.owner)
                    && args.flags == TransferFlags::NONE
                    && args.terms == Terms::NONE
                    && args.data.is_empty()
                    && args.memo.to_string() == format!("Campaign {}", row.id)
            }),
            "Missing matching PSI payment",
        );
        let id = sha256(&psio::to_pssz(&tx));
        require(
            ReceiptTable::read()
                .get_index_by_transaction()
                .get(&id)
                .is_none(),
            "Only one donation per transaction",
        );
        id
    }

    /// @action donate
    /// @brief Record a direct PSI gift. Reaching the goal closes the campaign.
    /// @param campaign Public campaign ID.
    /// @param amount Exact positive payment in base units of PSI.
    /// @auth The donor must pay the creator immediately before this action in the same transaction.
    #[action]
    fn donate(campaign: u32, amount: u64) -> u32 {
        let donor = get_sender();
        let mut row = campaign_row(campaign);
        require(!row.closed, "Campaign closed");
        require(
            row.owner != donor,
            "Creators cannot contribute to their own campaigns",
        );
        require(
            amount > 0 && amount <= row.goal - row.raised,
            "Check the remaining amount",
        );
        psi(donor, row.owner);
        let transaction = payment(donor, &row, amount);
        let table = ReceiptTable::read_write();
        let id = next(table.get_index_pk().iter().next_back().map(|r| r.data.id));
        let receipt = Receipt {
            id,
            campaign,
            donor,
            amount,
        };
        table
            .put(&ReceiptRow {
                id,
                donor,
                data: receipt.clone(),
                transaction,
            })
            .unwrap();
        row.raised += amount;
        row.closed = row.raised == row.goal;
        let event = GiveUi::Donated {
            receipt,
            raised: row.raised,
            closed: row.closed,
        };
        CampaignTable::read_write()
            .put(&CampaignRow {
                id: campaign,
                owner: row.owner,
                data: row,
            })
            .unwrap();
        event.emit_public();
        id
    }

    /// @action close
    /// @brief Permanently stop new gifts. Earlier payments remain with the creator.
    /// @param campaign Public campaign ID.
    /// @auth Only the campaign creator may close it.
    #[action]
    fn close(campaign: u32) {
        let mut row = campaign_row(campaign);
        require(
            get_sender() == row.owner,
            "Only the creator can close this campaign",
        );
        require(!row.closed, "Campaign closed");
        row.closed = true;
        CampaignTable::read_write()
            .put(&CampaignRow {
                id: campaign,
                owner: row.owner,
                data: row,
            })
            .unwrap();
        GiveUi::Closed { campaign }.emit_public();
    }
}
