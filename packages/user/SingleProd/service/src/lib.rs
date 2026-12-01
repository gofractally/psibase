#[psibase::service(name = "singleprod")]
mod service {
    use psibase::services::{
        nft::Wrapper as Nft,
        producers::Wrapper as Producers,
        symbol::Wrapper as Symbol,
        tokens::{Precision, Quantity, TokenFlags, TokenRecord, Wrapper as Tokens},
        tokens2::{Address, Wrapper as Tokens2, STATE_ACCEPT},
        virtual_server::{fuel_address, Wrapper as VirtualServer},
    };
    use psibase::FlagsType;
    use psibase::*;

    const MAX_SUPPLY: u64 = 21_000_000_000_0000;
    const PRECISION: u8 = 4;
    const SYSTEM_SYMBOL: AccountNumber = account!("psi");
    const MAX_PRODUCERS: u8 = 3;

    fn producer() -> AccountNumber {
        *Producers::call()
            .getProducers()
            .first()
            .expect("no producer")
    }

    fn sys_token() -> TokenRecord {
        Tokens::call().getSysToken().expect("system token not set")
    }

    /// Create the untransferable system token and take its issuer NFT.
    #[action]
    fn create_token() {
        let id = Tokens::call().create(Precision::new(PRECISION).unwrap(), MAX_SUPPLY.into());
        let nft_id = Tokens::call().getToken(id).nft_id;
        Nft::call().debit(nft_id, "".into());
        Tokens::call().setTokenConf(id, TokenFlags::UNTRANSFERABLE.index(), true);
        Tokens::call_as(Tokens::SERVICE).setSysToken(id);
    }

    /// Map the system token to the `psi` symbol.
    #[action]
    fn set_symbol() {
        let tid = sys_token().id;
        Symbol::call_as(Symbol::SERVICE).admin_create(SYSTEM_SYMBOL, Wrapper::SERVICE);

        let symbol = Symbol::call().getSymbol(SYSTEM_SYMBOL);
        Nft::call().debit(symbol.ownerNft, "".into());
        Nft::call().credit(symbol.ownerNft, Symbol::SERVICE, "".into());
        Symbol::call().mapSymbol(tid, SYSTEM_SYMBOL);
    }

    /// Point resource fees at the producer. Billing stays disabled.
    ///
    /// Resources are billed in a tokens2 token, and the system token this
    /// service makes is still the old token service's (NOT PORTED: it is
    /// untransferable, which tokens2 has no way to say yet). So this makes a
    /// second token, in tokens2, with the same precision and supply, for
    /// resources alone; this service owns it.
    #[action]
    fn init_billing() {
        let token = Tokens2::call().create(Precision::new(PRECISION).unwrap(), MAX_SUPPLY.into());
        // Ownership is offered to the creator; take it if it did not land.
        let nft = Tokens2::call().getToken(token).unwrap().nft;
        if Nft::call().getNft(nft).map(|n| n.owner) != Some(Wrapper::SERVICE) {
            Nft::call().debit(nft, "".into());
        }
        let producer = producer();
        // Fees are paid into the producer's balance: it accepts the token.
        Tokens2::call_from(producer).setState(token, STATE_ACCEPT);
        VirtualServer::call_as(VirtualServer::SERVICE).init_billing(producer, token);
    }

    /// Mint the full supply, fill the producer's resource buffer, and give
    /// the producer the remaining tokens plus the issuer NFT.
    #[action]
    fn fund_producer() {
        assert_eq!(get_sender(), Wrapper::SERVICE, "Unauthorized");
        let token = sys_token();
        let tid = token.id;
        let producer = producer();
        let supply = token.max_issued_supply;
        Tokens::call().mint(tid, supply, "initial mint".into());

        let resources = Quantity::new(
            VirtualServer::call()
                .std_buffer_cost()
                .value
                .checked_mul(100)
                .unwrap(),
        );
        // The producer's fuel: minted in the billing token and transferred into
        // its fuel escrow. The same amount of the system token is left out of
        // what the producer is given below, as it was when fuel was bought with it.
        let fuel_token = VirtualServer::call()
            .get_billing_token()
            .expect("billing not initialized");
        Tokens2::call().mint(fuel_token, resources, "initial fuel".into());
        Tokens2::call().transfer(
            fuel_token,
            Address::own(Wrapper::SERVICE),
            fuel_address(producer, None),
            resources,
            "".into(),
            Vec::new(),
            false,
        );

        let remaining = supply - resources;
        Tokens::call().credit(tid, producer, remaining, "system token".into());
        Tokens::call_from(producer).debit(tid, Wrapper::SERVICE, remaining, "".into());

        Nft::call().credit(token.nft_id, producer, "issuer".into());
        Nft::call_from(producer).debit(token.nft_id, "".into());
    }

    /// Cap the producer set at 3.
    #[action]
    fn set_max_prods() {
        Producers::call_as(Producers::SERVICE).setMaxProds(MAX_PRODUCERS);
    }
}

#[cfg(test)]
mod tests;
