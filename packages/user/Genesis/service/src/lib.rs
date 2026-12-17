//! What a booted network starts with (gofractally/psibase#2331):
//!
//! * one default token, `psi`: an ordinary transferable token of the
//!   `tokens` service, ISSUED BY THE ACCOUNT `psi` and named `psi` (a
//!   token whose name is its issuer's account name is called by that
//!   name alone), 4 decimal places and at most 1,000,000,000 ever
//!   issued, all of it issued at boot;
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
/// THE TOKEN'S ISSUER: the account `psi`, a plain account of this
/// package (`accounts` in the package's manifest), made at the boot and
/// held by the network as the system's other accounts are. It has no
/// code. This service acts as it once, at the boot, to create the token;
/// afterwards nothing here does.
pub const ISSUER: psibase::AccountNumber = psibase::account!("psi");
/// What the issuer calls the token (`tokens.setName`): its own account's
/// name, so that the token is called `psi` and nothing else.
pub const TOKEN_NAME: &str = "psi";
/// The issuer's own text for the token, which its terms page shows: a
/// file of the issuer's site.
pub const TERMS_TEXT: &str = include_str!("../terms.txt");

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
        ACCOUNTS_FUEL, ISSUER, MAX_ISSUED, PRECISION, PRODUCER_FUEL, PSI, ROOT_FUEL, TERMS_TEXT,
        TOKEN_NAME, TREASURY,
    };
    use psibase::services::{
        accounts::Wrapper as Accounts,
        http_server::Wrapper as HttpServer,
        producers::{self, Wrapper as Producers},
        sites::Wrapper as Sites,
        token_types::{Precision, Quantity, TokenName},
        tokens::{
            Address, Kind, Proxies, Terms, TokenSettings, TransferFlags, Wrapper as Tokens,
            STATE_ACCEPT, STATE_ASK,
        },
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
                TransferFlags::NONE,
                Terms::NONE,
            );
        }
    }

    /// Gives `account` fuel.
    fn fuel(token: u32, account: AccountNumber, amount: u64) {
        pay(token, fuel_address(account, None), amount, "");
    }

    /// Creates the default token, as the account `psi`, and issues all of
    /// it to this service, which holds what is given to nobody.
    ///
    /// THIS SERVICE ACTS AS `psi` HERE AND NOWHERE ELSE: `psi` is the
    /// network's own account, made by the boot with no code and no key,
    /// and the token has to be its to issue (the issuer of a token is the
    /// account that created it, for good).
    #[action]
    fn create_token() {
        assert_eq!(get_sender(), get_service(), "Unauthorized");
        let table = ConfigTable::read_write();
        assert!(
            table.get_index_pk().get(&()).is_none(),
            "the default token already exists"
        );
        assert!(
            Accounts::call().exists(ISSUER),
            "the account that issues the default token does not exist"
        );
        let as_issuer = || Tokens::call_from(ISSUER);

        // (Named as its issuer's account: the token is called `psi`.)
        let token = as_issuer().createNamed(
            Precision::new(PRECISION).unwrap(),
            MAX_ISSUED.into(),
            TokenSettings::NONE,
            Proxies::NONE,
            TokenName::from_exact(TOKEN_NAME).unwrap(),
        );
        // All of it is issued, straight to this service: a transfer out of
        // the issuer's unissued address lands in a balance that takes the
        // token, which this service's does for the length of this action.
        Tokens::call().accept(token);
        Tokens::call().setState(token, STATE_ACCEPT);
        as_issuer().transfer(
            token,
            // (What the issuer may still mint: `{issuer, issuer, 2}`.)
            Address::held(ISSUER, ISSUER, Kind::UNISSUED),
            own(),
            MAX_ISSUED.into(),
            "initial issue".into(),
            Vec::new(),
            TransferFlags::NONE,
            Terms::NONE,
        );
        Tokens::call().setState(token, STATE_ASK);
        // THE NETWORK'S TOKEN IS BILLED IN, so its issuer gives up, for
        // good, every power an issuer has over other accounts' addresses:
        // to transfer from them (unrecallable), to freeze them
        // (unfreezable) and to cancel the issuance (uncancellable).
        // `createNamed` with no proxy right gives a token that can never
        // be proxied. An issuer that kept any of these could halt the
        // chain; `init_billing` takes no token whose issuer kept one.
        as_issuer().setTokenConf(
            token,
            TokenSettings::UNRECALLABLE | TokenSettings::UNFREEZABLE | TokenSettings::UNCANCELLABLE,
        );
        // THE TERMS PAGE (`/token/psi/terms` on the issuer's host): the
        // issuer is a plain account, so it names the token package's
        // `terms` service as the server of its host, and its own text is
        // a file of its site.
        HttpServer::call_from(ISSUER).registerServer(account!("terms"));
        Sites::call_from(ISSUER).storeSys(
            "/token/terms.txt".to_string().into(),
            "text/plain".to_string(),
            None,
            TERMS_TEXT.as_bytes().to_vec(),
        );
        table
            .put(&ConfigRow {
                token,
                started: false,
            })
            .unwrap();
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
