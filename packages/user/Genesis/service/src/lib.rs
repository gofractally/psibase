//! What every network has from its first block (gofractally/psibase#2331):
//! one default token, transferable, set as the network's token, and the
//! chain's resource billing configured in it, with the first producer's
//! allowance filled.
//!
//! The actions run once, from this package's postinstall script, each as the
//! service whose authority it needs.
//!
//! Billing is switched on by whoever boots the network, as the last step of
//! the boot (`vserver::enable_billing`), not here: the packages installed
//! after this one run their own setup as accounts that hold no allowance.

#[psibase::service(name = "genesis")]
mod service {
    use psibase::services::{
        nft::Wrapper as Nft,
        producers::Wrapper as Producers,
        symbol::Wrapper as Symbol,
        tokens::{Precision, Quantity, TokenRecord, Wrapper as Tokens},
        virtual_server::Wrapper as VirtualServer,
    };
    use psibase::*;

    const MAX_SUPPLY: u64 = 21_000_000_000_0000;
    const PRECISION: u8 = 4;
    const SYSTEM_SYMBOL: AccountNumber = account!("psi");
    /// How many standard resource buffers the first producer starts with.
    const PRODUCER_BUFFERS: u64 = 100;

    fn producer() -> AccountNumber {
        *Producers::call()
            .getProducers()
            .first()
            .expect("no producer")
    }

    fn sys_token() -> TokenRecord {
        Tokens::call().getSysToken().expect("system token not set")
    }

    /// Create the default token and make it the network's token. It is an
    /// ordinary transferable token: the same token buys the chain's resource
    /// allowance and pays a provider.
    #[action]
    fn create_token() {
        let id = Tokens::call().create(Precision::new(PRECISION).unwrap(), MAX_SUPPLY.into());
        let nft_id = Tokens::call().getToken(id).nft_id;
        Nft::call().debit(nft_id, "".into());
        Tokens::call_as(Tokens::SERVICE).setSysToken(id);
    }

    /// Map the default token to the `psi` symbol.
    #[action]
    fn set_symbol() {
        let tid = sys_token().id;
        Symbol::call_as(Symbol::SERVICE).admin_create(SYSTEM_SYMBOL, Wrapper::SERVICE);

        let symbol = Symbol::call().getSymbol(SYSTEM_SYMBOL);
        Nft::call().debit(symbol.ownerNft, "".into());
        Nft::call().credit(symbol.ownerNft, Symbol::SERVICE, "".into());
        Symbol::call().mapSymbol(tid, SYSTEM_SYMBOL);
    }

    /// Point resource fees at the first producer.
    #[action]
    fn init_billing() {
        VirtualServer::call_as(VirtualServer::SERVICE).init_billing(producer());
    }

    /// Mint the full supply, fill the first producer's resource allowance,
    /// and give the producer the rest of the supply and the right to issue.
    /// The producer is the network's first treasury: it funds the sign-up
    /// service, which funds each new account.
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
                .checked_mul(PRODUCER_BUFFERS)
                .unwrap(),
        );
        Tokens::call().credit(tid, VirtualServer::SERVICE, resources, "".into());
        VirtualServer::call().buy_res_for(resources, producer, None);

        let remaining = supply - resources;
        Tokens::call().credit(tid, producer, remaining, "default token".into());
        Tokens::call_from(producer).debit(tid, Wrapper::SERVICE, remaining, "".into());

        Nft::call().credit(token.nft_id, producer, "issuer".into());
        Nft::call_from(producer).debit(token.nft_id, "".into());
    }

}
