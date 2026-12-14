//! What a booted network starts with (gofractally/psibase#2331):
//!
//! * one default token, `PSI`: an ordinary transferable token of the
//!   `tokens` service, with the symbol `psi`, 4 decimal places and at most
//!   1,000,000,000 ever issued, all of it issued at boot;
//! * the chain's resource billing set to take it, and switched on;
//! * the accounts that act from the first block (the producers, `root`, and
//!   `accounts`, as which the command line approves a new account's name)
//!   given fuel, and the first producer a treasury;
//! * the rest held here, given to nobody, until a producer releases it
//!   (`release`). No sign-up draws on it: a new account enters by an invite
//!   and is given what the invite carries, at its inviter's cost
//!   (gofractally/psibase#2532).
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

/// What the first producer's account is given at boot, the network's first
/// treasury: HALF OF ALL THE PSI THERE WILL EVER BE (500,000,000 of
/// 1,000,000,000), said as half of `MAX_ISSUED` so that the two cannot
/// drift. The fuel below is beside it, out of the other half.
pub const TREASURY: u64 = MAX_ISSUED / 2;
/// The fuel each producer starts with.
pub const PRODUCER_FUEL: u64 = 100_000 * PSI;
/// The fuel `root` starts with: it is the account the command line acts as
/// (creating accounts, installing packages), which stores a great deal.
pub const ROOT_FUEL: u64 = 1_000_000 * PSI;
/// The fuel the `accounts` service starts with: when `root` creates an account,
/// the transaction's first action (approving the name) is sent as `accounts`,
/// which is therefore the account billed.
pub const ACCOUNTS_FUEL: u64 = 100_000 * PSI;

#[psibase::service(name = "genesis", tables = "tables::tables")]
pub mod service {
    use crate::tables::tables::{ConfigRow, ConfigTable};
    use crate::{
        ACCOUNTS_FUEL, MAX_ISSUED, PRECISION, PRODUCER_FUEL, PSI, ROOT_FUEL, SYMBOL,
        SYMBOL_SALE_LENGTHS, SYMBOL_SALE_PRICE, SYMBOL_SALE_TARGET, TREASURY,
    };
    use psibase::services::{
        accounts::Wrapper as Accounts,
        nft::Wrapper as Nft,
        producers::{self, Wrapper as Producers},
        symbol::Wrapper as Symbol,
        token_types::{Precision, Quantity},
        tokens::{Address, Wrapper as Tokens, STATE_ACCEPT},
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
            // nothing else here makes for anybody: it is left here because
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

    /// What this service still holds: the PSI given to nobody.
    #[action]
    fn get_remaining() -> Quantity {
        Quantity::new(held())
    }

    /// Pays `amount` of what this service still holds to `to`. For a
    /// producer, or this service; nothing else moves what is left after the
    /// boot, and nothing moves it by itself.
    ///
    /// It is an ordinary payment of PSI to the account `to`: it lands in the
    /// balance of an account that accepts PSI, and waits for one that has
    /// not accepted it, as every payment to that account does. Nothing is
    /// accepted for anybody.
    #[action]
    fn release(to: AccountNumber, amount: Quantity) {
        let sender = get_sender();
        assert!(
            sender == get_service() || Producers::call().getProducers().contains(&sender),
            "only a producer releases what the genesis service holds",
        );
        assert!(amount.value > 0, "nothing to release");
        assert!(Accounts::call().exists(to), "no such account");
        let left = held();
        if left < amount.value {
            abort_message(&format!(
                "more than the genesis service holds: {left} left (in 1/{PSI} PSI)"
            ));
        }
        pay(config().token, Address::own(to), amount.value, "release");
    }
}

#[cfg(test)]
mod tests;
