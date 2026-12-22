use psibase::services::{accounts, virtual_server};
use psibase::*;

#[cfg(test)]
mod tests;

#[psibase::service_tables]
pub mod tables {
    use async_graphql::SimpleObject;
    use psibase::AccountNumber;

    #[table(name = "MarketTable", index = 0)]
    #[derive(
        Debug,
        SimpleObject,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Market {
        #[primary_key]
        pub length: u8,
        pub pricing_nft_id: u32,
        pub enabled: bool,
    }

    #[table(name = "VoucherTable", index = 1)]
    #[derive(
        Debug,
        SimpleObject,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Voucher {
        #[primary_key]
        pub account: AccountNumber,
        pub name: String,
        pub nft_id: u32,
    }

    impl Voucher {
        #[secondary_key(1)]
        fn by_nft(&self) -> u32 {
            self.nft_id
        }
    }
}

pub fn available_market(name: &str) -> Option<(AccountNumber, tables::Market)> {
    if !is_account_name(name) || name.starts_with("x-") {
        return None;
    }
    let account = AccountNumber::from_exact(name).ok()?;
    let market = tables::MarketTable::read()
        .get_index_pk()
        .get(&(name.len() as u8))?;
    if !market.enabled
        || (market.length < accounts::MIN_ALLOWED_ACCOUNT_LENGTH && account.is_hashed())
        || accounts::Wrapper::call().exists(account)
    {
        return None;
    }
    Some((account, market))
}

pub fn payment_token(price: u64) -> Option<u32> {
    if price == 0 {
        None
    } else {
        virtual_server::Wrapper::call().get_billing_token()
    }
}

#[psibase::service(name = "namemarket", tables = "tables", recursive = true)]
#[allow(non_snake_case)]
pub mod service {
    use crate::tables::{Market, MarketTable, Voucher, VoucherTable};
    use psibase::services::{
        accounts, auth_delegate, auth_none,
        diff_adjust::Wrapper as DiffAdjust,
        nft::{self, Wrapper as Nft},
        token_types::Quantity,
        tokens::{Address, Kind, Seq, Terms, TransferFlags, Wrapper as Tokens},
    };
    use psibase::*;

    fn require_admin() {
        assert!(
            get_sender() == get_service(),
            "only namemarket can administer markets"
        );
    }

    #[action]
    fn init() {
        require_admin();
        Nft::call().setAutoDebit(Some(false));
        Nft::call().setNotify(nft::notify::BURNED);
        let markets = MarketTable::read_write();
        for length in MIN_ACCOUNT_NAME_LENGTH..=MAX_ACCOUNT_NAME_LENGTH {
            if markets.get_index_pk().get(&length).is_some() {
                continue;
            }
            let (price, floor, target, ppm) = if length < accounts::MIN_ALLOWED_ACCOUNT_LENGTH {
                (1000, 100, 10, 50_000)
            } else {
                (0, 0, u32::MAX, 0)
            };
            let pricing_nft_id =
                DiffAdjust::call().create(price, 2_592_000, target, target, floor, ppm, ppm);
            Nft::call().debit(pricing_nft_id, "".into());
            markets
                .put(&Market {
                    length,
                    pricing_nft_id,
                    enabled: true,
                })
                .unwrap();
        }
    }

    fn admin_market(length: u8) -> Market {
        require_admin();
        MarketTable::read()
            .get_index_pk()
            .get(&length)
            .expect("unknown market")
    }

    #[action]
    fn configure(
        length: u8,
        window_seconds: u32,
        target: u32,
        floor: Quantity,
        increase_ppm: u32,
        decrease_ppm: u32,
    ) {
        let id = admin_market(length).pricing_nft_id;
        let diff = DiffAdjust::call();
        diff.set_window(id, window_seconds);
        diff.set_targets(id, target, target);
        diff.set_floor(id, floor.value);
        diff.set_ppm(id, increase_ppm, decrease_ppm);
    }

    fn set_enabled(length: u8, enabled: bool) {
        let mut market = admin_market(length);
        market.enabled = enabled;
        MarketTable::read_write().put(&market).unwrap();
    }

    #[action]
    fn enable(length: u8) {
        set_enabled(length, true);
    }

    #[action]
    fn disable(length: u8) {
        set_enabled(length, false);
    }

    #[action]
    fn buy(name: String, nft_id: u32, token_id: Option<u32>, price: Quantity) {
        let (account, market) = crate::available_market(&name).expect("name unavailable");
        let ask = DiffAdjust::call().increment(market.pricing_nft_id, 1);
        assert!(price.value == ask, "name price changed");
        assert!(
            token_id == crate::payment_token(ask),
            "payment token changed"
        );
        let buyer = get_sender();
        if ask != 0 {
            let token = token_id.expect("no billing token configured");
            let tokens = Tokens::call();
            tokens.accept(token);
            let seq = tokens.transfer(
                token,
                Address::tagged(buyer, get_service(), Kind::FIRST_FREE, u64::from(nft_id)),
                Address::own(get_service()),
                price,
                "Name purchase".into(),
                vec![],
                TransferFlags::NONE,
                Terms::NONE,
            );
            assert!(seq != Seq::NONE, "expected a native token transfer");
        }
        if market.length < accounts::MIN_ALLOWED_ACCOUNT_LENGTH {
            accounts::Wrapper::call().preapproveAcc(account);
        }
        auth_delegate::Wrapper::call().newNamed(
            name.clone(),
            get_service(),
            accounts::NewAccountMode::RequireNew,
        );
        Nft::call().mint(Some(nft_id));
        VoucherTable::read_write()
            .put(&Voucher {
                account,
                name,
                nft_id,
            })
            .unwrap();
        Nft::call().credit(nft_id, buyer, "Name voucher".into());
    }

    #[action]
    fn claim(nft_id: u32) {
        let vouchers = VoucherTable::read_write();
        let voucher = vouchers
            .get_index_by_nft()
            .get(&nft_id)
            .expect("unknown voucher");
        let offer = Nft::call()
            .getCredRecord(nft_id)
            .expect("offer the voucher first");
        assert!(
            offer.creditor == get_sender() && offer.debitor == get_service(),
            "expected a voucher from the claimant"
        );
        Nft::call().debit(nft_id, "".into());
        // The synchronous burn callback retires only outstanding vouchers.
        vouchers.remove(&voucher);
        Nft::call().burn(nft_id);
        auth_delegate::Wrapper::call_as(voucher.account).setOwner(get_sender());
    }

    #[action]
    fn nftMoved(nft_id: u32, what: u8, from: AccountNumber, to: AccountNumber) {
        assert!(
            get_sender() == nft::SERVICE
                && what == nft::notify::BURNED
                && to == AccountNumber::new(0),
            "expected NFT burn"
        );
        let vouchers = VoucherTable::read_write();
        if let Some(voucher) = vouchers.get_index_by_nft().get(&nft_id) {
            accounts::Wrapper::call_as(voucher.account).setAuthServ(auth_none::SERVICE);
            vouchers.remove(&voucher);
        } else {
            assert!(from == get_service(), "unknown voucher");
        }
    }
}
