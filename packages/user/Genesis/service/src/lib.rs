//! What a booted network starts with (gofractally/psibase#2331):
//!
//! * one default token, `PSI`: an ordinary transferable token of the
//!   `tokens` service, with the symbol `psi`, 4 decimal places and at most
//!   1,000,000,000 ever issued, all of it issued at boot;
//! * the chain's resource billing set to take it, and switched on;
//! * the accounts that act from the first block (the producers, `root`, and
//!   `accounts`, as which the command line approves a new account's name)
//!   given fuel, and the first producer a treasury;
//! * the rest held here to fund new accounts: the node's sign-up service
//!   creates an account and, in the same transaction, calls `welcome`, which
//!   sends the account 100 PSI that wait for it (they are its own once it
//!   has accepted PSI's terms and claimed them) and a full buffer of fuel.
//!
//! The setup runs once, from this package's scripts, each step as the
//! service whose authority it needs. `start` is in the package's postboot
//! script: it runs at the very end of a boot, when every package is
//! installed and the accounts it funds exist. Billing is on from then on:
//! an account with no fuel cannot send a transaction.

pub mod tables;

/// One PSI, in the units amounts are counted in (4 decimal places).
pub const PSI: u64 = 1_0000;
pub const PRECISION: u8 = 4;
/// The most PSI that may ever be issued. All of it is issued at boot.
pub const MAX_ISSUED: u64 = 1_000_000_000 * PSI;
/// What this service, the token's issuer, calls it (`tokens.setName`).
pub const TOKEN_NAME: &str = "PSI";
/// The token's symbol.
pub const SYMBOL: psibase::AccountNumber = psibase::account!("psi");

/// The lengths of symbol that are put on sale at boot, and the price each
/// starts at and never falls below (it moves with demand from there, toward
/// `SYMBOL_SALE_TARGET` sales a day). These are the symbol service's own
/// decisions, made as that service; the boot makes them while nothing is
/// billed yet, so that the service never has to send a transaction, and so
/// never needs fuel, to open its shop.
pub const SYMBOL_SALE_LENGTHS: std::ops::RangeInclusive<u8> = 3..=7;
pub const SYMBOL_SALE_PRICE: u64 = 5 * PSI;
pub const SYMBOL_SALE_TARGET: u32 = 24;

/// What `welcome` sends a new account to spend: it waits, held by this
/// service for the account, until the account accepts PSI and claims it.
/// As fuel it gives one
/// standard resource buffer, whatever that costs at the time
/// (`vserver.std_buffer_cost`): the pages refill an account's fuel from its
/// balance when it is below a fifth of its buffer, so an account given less
/// than that would have its first action from a page move its balance into
/// fuel, and an amount fixed here would mean something else with every
/// change of the prices.
pub const WELCOME_BALANCE: u64 = 100 * PSI;

/// What the first producer is given to spend at boot: the network's first
/// treasury.
pub const TREASURY: u64 = 10_000_000 * PSI;
/// The fuel each producer starts with.
pub const PRODUCER_FUEL: u64 = 100_000 * PSI;
/// The fuel `root` starts with: it is the account the command line acts as
/// (creating accounts, installing packages), which stores a great deal.
pub const ROOT_FUEL: u64 = 1_000_000 * PSI;
/// The fuel the `accounts` service starts with: when `root` creates an account,
/// the transaction's first action (approving the name) is sent as `accounts`,
/// which is therefore the account billed.
pub const ACCOUNTS_FUEL: u64 = 100_000 * PSI;
/// The fuel a sign-up sponsor is kept at: it is topped up to this with every
/// account it creates, since creating accounts is what it spends fuel on.
pub const SPONSOR_FUEL: u64 = 1_000 * PSI;

#[psibase::service(name = "genesis", tables = "tables::tables")]
pub mod service {
    use crate::tables::tables::{ConfigRow, ConfigTable, SponsorRow, SponsorTable};
    use crate::{
        ACCOUNTS_FUEL, MAX_ISSUED, PRECISION, PRODUCER_FUEL, PSI, ROOT_FUEL, SPONSOR_FUEL, SYMBOL,
        SYMBOL_SALE_LENGTHS, SYMBOL_SALE_PRICE, SYMBOL_SALE_TARGET, TREASURY, WELCOME_BALANCE,
    };
    use psibase::services::{
        accounts::Wrapper as Accounts,
        nft::Wrapper as Nft,
        producers::{self, Wrapper as Producers},
        symbol::Wrapper as Symbol,
        token_types::{Precision, Quantity},
        tokens::{Address, Wrapper as Tokens, FLAG_WAIT, STATE_ACCEPT},
        virtual_server::{fuel_address, Wrapper as VirtualServer},
    };
    use psibase::*;

    fn config() -> ConfigRow {
        ConfigTable::read()
            .get_index_pk()
            .get(&())
            .unwrap_or_else(|| abort_message("the default token has not been created"))
    }

    fn own() -> Address {
        Address::own(Wrapper::SERVICE)
    }

    fn held() -> u64 {
        Tokens::call()
            .getBalance(config().token, Wrapper::SERVICE)
            .value
    }

    /// Moves `amount` from what this service holds to `to`.
    fn pay(token: u32, to: Address, amount: u64, memo: &str) {
        if amount > 0 {
            Tokens::call().transfer(
                token,
                own(),
                to,
                Quantity::new(amount),
                memo.into(),
                Vec::new(),
                0,
                0,
            );
        }
    }

    /// Gives `account` fuel.
    fn fuel(token: u32, account: AccountNumber, amount: u64) {
        pay(token, fuel_address(account, None), amount, "");
    }

    /// Creates the default token and issues all of it to this service, which
    /// stays its owner.
    #[action]
    fn create_token() {
        assert_eq!(get_sender(), get_service(), "Unauthorized");
        let table = ConfigTable::read_write();
        assert!(
            table.get_index_pk().get(&()).is_none(),
            "the default token already exists"
        );

        // (With its issuer's name of it, "PSI": the network's token is
        // `genesis.PSI` beside its symbol, and by itself on a chain that
        // took the symbol off.)
        let token = Tokens::call().createNamed(
            Precision::new(PRECISION).unwrap(),
            MAX_ISSUED.into(),
            0,
            0,
            String::new(),
            crate::TOKEN_NAME.to_string(),
        );
        // (This service is the token's issuer from here on, for good:
        // the issuer of a token is the account that created it.)
        Tokens::call().mint(token, MAX_ISSUED.into(), "initial issue".into());
        // THE NETWORK'S TOKEN IS BILLED IN, so its issuer (this service)
        // gives up, for good, every power an issuer has over other
        // accounts' addresses: to transfer from them (0, unrecallable),
        // to freeze them (1, unfreezable) and to cancel the issuance (2,
        // uncancellable). `create` gives a token that can never be
        // proxied. An issuer that kept any of these could halt the
        // chain; `init_billing` takes no token whose issuer kept one.
        for setting in 0..=2u8 {
            Tokens::call().setTokenConf(token, setting, true);
        }
        table
            .put(&ConfigRow {
                token,
                started: false,
            })
            .unwrap();
    }

    /// Puts the symbol `psi` on the default token, makes it the token
    /// symbols are sold for, and puts symbols of 3 to 7 letters on sale. Runs as the `symbol` service, which alone may
    /// create a symbol without a sale.
    #[action]
    fn set_symbol() {
        assert_eq!(get_sender(), Symbol::SERVICE, "Unauthorized");
        let token = config().token;
        Symbol::call_as(Symbol::SERVICE).admin_create(SYMBOL, Wrapper::SERVICE);

        let symbol = Symbol::call().getSymbol(SYMBOL);
        if Nft::call().getNft(symbol.ownerNft).map(|n| n.owner) != Some(Wrapper::SERVICE) {
            Nft::call().debit(symbol.ownerNft, "".into());
        }
        // The symbol service holds a symbol's NFT while the symbol is in use.
        Nft::call().credit(
            symbol.ownerNft,
            Symbol::SERVICE,
            "symbol for a token".into(),
        );
        Symbol::call().assign(token, SYMBOL);
        Symbol::call_as(Symbol::SERVICE).setSaleToken(token);
        // And the shop is opened: symbols of these lengths are on sale.
        for length in SYMBOL_SALE_LENGTHS {
            Symbol::call_as(Symbol::SERVICE).sellLength(
                length,
                Quantity::new(SYMBOL_SALE_PRICE),
                SYMBOL_SALE_TARGET,
                Quantity::new(SYMBOL_SALE_PRICE),
            );
        }
    }

    /// Sets the chain's resource billing to take the default token, with the
    /// first producer as the fee receiver. Runs as `vserver`.
    #[action]
    fn init_billing() {
        assert_eq!(get_sender(), VirtualServer::SERVICE, "Unauthorized");
        let producer = *Producers::call()
            .getProducers()
            .first()
            .expect("no producer");
        VirtualServer::call_as(VirtualServer::SERVICE).init_billing(producer, config().token);
    }

    /// The end of the boot: gives fuel to the accounts that act from the
    /// first block (each producer, `root` and `accounts`), gives the first producer the
    /// treasury, and switches billing on. Runs as `vserver`, once.
    #[action]
    fn start() {
        assert_eq!(get_sender(), VirtualServer::SERVICE, "Unauthorized");
        let table = ConfigTable::read_write();
        let mut config = config();
        assert!(!config.started, "the network has already been started");
        config.started = true;
        table.put(&config).unwrap();
        let token = config.token;

        let producers = Producers::call().getProducers();
        for producer in &producers {
            fuel(token, *producer, PRODUCER_FUEL);
        }
        if Accounts::call().exists(producers::ROOT) {
            fuel(token, producers::ROOT, ROOT_FUEL);
        }
        fuel(token, Accounts::SERVICE, ACCOUNTS_FUEL);
        if let Some(first) = producers.first() {
            // The treasury lands in the producer's balance: it accepts the
            // token. This is an acceptance made AS another account, which
            // `welcome` no longer makes for anybody: it is left here because
            // the first producer is the network's own account, set up by
            // the boot before anybody exists, and the treasury is the
            // network's to place (gofractally/psibase#2404).
            Tokens::call_from(*first).accept(token);
            Tokens::call_from(*first).setState(token, STATE_ACCEPT);
            pay(token, Address::own(*first), TREASURY, "treasury");
        }

        // As `vserver`, which sent this action and alone may switch billing on.
        VirtualServer::call_from(VirtualServer::SERVICE).enable_billing();
    }

    /// THE TERMS PAGE of each token this service issues, at
    /// `/token/<symbol or number>/terms` on this service's host: the one
    /// every issuer serves (`tokens-terms`; gofractally/psibase#2404,
    /// decision 33). This service's own text is its site's file
    /// `/token/terms.txt`. Every other request goes to the site.
    #[action]
    #[allow(non_snake_case, unused_variables)]
    fn serveSys(
        request: HttpRequest,
        socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        tokens_terms::serve(&request)
    }

    /// The default token.
    #[action]
    fn get_token() -> Option<u32> {
        ConfigTable::read().get_index_pk().get(&()).map(|c| c.token)
    }

    /// What is left to fund new accounts with.
    #[action]
    fn get_remaining() -> Quantity {
        Quantity::new(held())
    }

    /// Lets `account` fund the accounts it creates (`welcome`), or stops it.
    /// A sponsor is given fuel, since creating accounts is what it spends
    /// fuel on. For a producer, or this service.
    #[action]
    fn set_sponsor(account: AccountNumber, enabled: bool) {
        let sender = get_sender();
        assert!(
            sender == get_service() || Producers::call().getProducers().contains(&sender),
            "only a producer names a sign-up sponsor",
        );
        let table = SponsorTable::read_write();
        if enabled {
            assert!(Accounts::call().exists(account), "no such account");
            table.put(&SponsorRow { account }).unwrap();
            fuel(config().token, account, SPONSOR_FUEL);
        } else {
            table.erase(&account);
        }
    }

    /// Whether `account` is a sign-up sponsor.
    #[action]
    fn is_sponsor(account: AccountNumber) -> bool {
        SponsorTable::read().get_index_pk().get(&account).is_some()
    }

    /// Funds an account the sender has just created: 100 PSI that WAIT for
    /// it, and one standard resource buffer of fuel. For a sign-up sponsor,
    /// in the transaction that creates the account.
    ///
    /// NOTHING IS ACCEPTED FOR THE ACCOUNT, and nothing lands in its
    /// balance (gofractally/psibase#2404: nothing lands in an account's own
    /// balance without that account's act, and holding a token means having
    /// accepted its issuer's terms). The 100 PSI is a transfer that waits:
    /// it sits at `{genesis, account, waiting}`, held by this service for
    /// the account, until the account accepts PSI's terms (this service's
    /// page `/token/psi/terms`, or the wallet's accept step) and takes it.
    /// The account's own balance of PSI is 0 until then. As with every
    /// transfer that waits, the sender (this service) may take it back
    /// while it is unclaimed; no action of this service does.
    ///
    /// The fuel is held by `vserver` for the account (`{vserver, account,
    /// fuel}`): a beneficiary need not have accepted a token for a trustee
    /// to hold it for it, so the account can send transactions from its
    /// first minute, the one that accepts PSI among them.
    ///
    /// The sponsor's own fuel is topped back up, so that it can go on
    /// creating accounts. When what this service holds does not cover all of
    /// it, the action fails, and with it the sign-up.
    #[action]
    fn welcome(account: AccountNumber) {
        let sponsor = get_sender();
        assert!(
            SponsorTable::read().get_index_pk().get(&sponsor).is_some(),
            "only a sign-up sponsor funds new accounts",
        );
        assert!(Accounts::call().exists(account), "no such account");
        let token = config().token;

        // The sponsor's own fuel, asked of the billing service as the
        // sponsor (which is told its own and nobody else's): its fuel and
        // what waits in its fuel escrow, two figures
        // (gofractally/psibase#2408). The escrow alone would read as empty
        // whenever a refill has taken it into the fuel, and the sponsor
        // would be topped up every time.
        let has = VirtualServer::call_from(sponsor).get_resources(sponsor);
        let sponsor_fuel = has.fuel.saturating_add(has.escrow);
        let top_up = SPONSOR_FUEL.saturating_sub(sponsor_fuel);
        let welcome_fuel = VirtualServer::call().std_buffer_cost().value;
        let needed = WELCOME_BALANCE + welcome_fuel + top_up;
        let left = held();
        if left < needed {
            abort_message(&format!(
                "the funds for new accounts are used up: {left} left of the {needed} a new account takes (in 1/{PSI} PSI)"
            ));
        }

        // The welcome payment WAITS, whatever the account's settings (the
        // flag): this service accepts nothing as the account and sets
        // nothing for it. The account claims it by its own two acts:
        // accepting PSI, and the transfer out of the waiting address.
        Tokens::call().transfer(
            token,
            own(),
            Address::own(account),
            Quantity::new(WELCOME_BALANCE),
            "Welcome".into(),
            Vec::new(),
            FLAG_WAIT,
            0,
        );
        fuel(token, account, welcome_fuel);
        fuel(token, sponsor, top_up);
    }
}

#[cfg(test)]
mod tests;
