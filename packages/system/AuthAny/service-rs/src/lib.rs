//! The `auth-any` service: the chain checks nothing for an account that
//! selects it. The Rust form of `../../src/AuthAny.cpp`: the same table,
//! rows, rule and texts.
//!
//! An account with no host data is open: every transaction sent as it is
//! authorized, everywhere. An account with host data (`setHost`) is left
//! to the node that hosts it: in a block, and for a transaction received
//! from another node, the answer is still yes; where a node's own gateway
//! asks (`GATEWAY_FLAG`) it is yes only when the request carries that
//! account's own sign-in.

#[psibase::service_tables]
pub mod tables {
    use psibase::*;

    /// What the node that hosts an account keeps for it: bytes that are
    /// the host's alone to read a meaning into. Nothing on the chain
    /// looks inside them.
    ///
    /// A row never holds a secret. It is public in three places:
    /// `getHost` answers anybody, the row lies in every node's state, and
    /// the transaction that carried `setHost` lies in a block. A value
    /// kept here must stand guessing by anybody.
    #[table(name = "HostTable", index = 0)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct HostRecord {
        pub account: AccountNumber,
        pub data: Vec<u8>,
    }
    impl HostRecord {
        #[primary_key]
        fn pk(&self) -> AccountNumber {
            self.account
        }
    }
}

#[allow(non_snake_case, unused_variables)]
#[psibase::service(name = "auth-any", tables = "tables")]
pub mod service {
    use crate::tables::*;
    use psibase::services::accounts::{self, NewAccountMode};
    use psibase::services::transact::auth_interface::GATEWAY_FLAG;
    use psibase::services::transact::ServiceMethod;
    use psibase::*;

    /// The most bytes of host data an account has
    const MAX_HOST_DATA: usize = 2048;

    /// Refuses more host data than an account has
    fn check_size(data: &[u8]) {
        if data.len() > MAX_HOST_DATA {
            abort_message(&format!("host data is at most {} bytes", MAX_HOST_DATA));
        }
    }

    /// `signedIn`: the account whose sign-in the request carries, where a
    /// node's gateway asks; otherwise none.
    #[action]
    fn checkAuthSys(
        flags: u32,
        sender: AccountNumber,
        action: ServiceMethod,
        claims: Vec<Claim>,
        signedIn: Option<AccountNumber>,
    ) -> bool {
        // A block, a transaction received from another node: yes, and
        // nothing is read.
        if flags & GATEWAY_FLAG == 0 {
            return true;
        }
        // The one read: an account with no host data is open, as before.
        if HostTable::read().get_index_pk().get(&sender).is_none() {
            return true;
        }
        // A node's gateway asks about an account that is left to its host:
        // only the account's own sign-in. No sign-in and another account's
        // are a no.
        signedIn == Some(sender)
    }

    #[action]
    fn canAuthUserSys(user: AccountNumber) {}

    #[action]
    fn getDlgsSys(sender: AccountNumber) -> Vec<AccountNumber> {
        Vec::new()
    }

    #[action]
    fn isAuthSys(sender: AccountNumber, authorizers: Vec<AccountNumber>) -> bool {
        authorizers.contains(&sender)
    }

    #[action]
    fn isRejectSys(sender: AccountNumber, rejecters: Vec<AccountNumber>) -> bool {
        rejecters.contains(&sender)
    }

    /// Sets the host data of the sender's account: `data` as it is given,
    /// at most `MAX_HOST_DATA` bytes. Empty `data` removes what is kept:
    /// the account is open again. `data` is public: see `HostRecord`.
    ///
    /// The account's number in `accounts` (`authSequence`), the number a
    /// sign-in's token is held to, moves on EVERY call that is not
    /// refused, also one that changes nothing, as it moves when a key is
    /// replaced. `accounts` moves it only for an account whose auth
    /// service this is.
    ///
    /// A sign-in made before is then no longer the account, and no new
    /// one is made at a node's door: `/login` and a push over HTTP ask
    /// with `GATEWAY_FLAG` and nobody signed in, which is refused for an
    /// account with host data. A block is not asked about with the flag:
    /// host data keeps an account from a gateway, not from producers.
    #[action]
    fn setHost(data: Vec<u8>) {
        let sender = get_sender();
        check_size(&data);
        let table = HostTable::read_write();
        if data.is_empty() {
            table.erase(&sender);
        } else {
            table
                .put(&HostRecord {
                    account: sender,
                    data,
                })
                .unwrap();
        }
        // On every call that is not refused, also one that changed
        // nothing: the account's number moves, as it does when a key is
        // replaced, and a sign-in made before is no longer the account.
        // Accounts acts on this only for an account whose auth service
        // this is.
        accounts::Wrapper::call().incAuthSeq(sender);
    }

    /// Makes the account `name` on this service with `data` as its host
    /// data, in one action: the account is left to its host from the
    /// start and is open at no time. `data` as for `setHost`, and not
    /// empty: an account with no host data is an open account, which
    /// `accounts` makes. Refused if the name is an account already.
    ///
    /// Anybody may send it, as anybody may make an account: the rules of
    /// `accounts` for a new name hold (its length, its first characters).
    /// A numbered name of this service's own (`auth-any+1` to
    /// `auth-any+255`) is refused here, in the words `accounts` has for a
    /// numbered name: `accounts` lets a base make its numbered names, and
    /// the base it would see is this service, whoever asked.
    #[action]
    fn newAccount(name: AccountNumber, data: Vec<u8>) {
        create_account(name, None, data);
    }

    /// `newAccount` for a name that is kept by its spelling (a name too
    /// long to be its own number)
    #[action]
    fn newNamed(name: String, data: Vec<u8>) {
        // (the number first, zero for a spelling that cannot be read,
        // then the one check of the spelling: the order of the C++ form)
        let id = AccountNumber::from_exact(&name).unwrap_or_default();
        if !is_account_name(&name) || !id.is_hashed() {
            abort_message("expected a hashed account name");
        }
        create_account(id, Some(name), data);
    }

    fn create_account(name: AccountNumber, spelling: Option<String>, data: Vec<u8>) {
        // A numbered name is its base's to make: `accounts` asks that the
        // sender be the base, and the sender it sees here is this service.
        // So a numbered name of this service's own would be made for
        // whoever asks. It is nobody's to make here.
        if name.is_subaccount() && name.base() == get_service() {
            abort_message("Subaccounts can only be created by the primary account");
        }
        if data.is_empty() {
            abort_message("no host data: an account made here is left to its host");
        }
        check_size(&data);
        HostTable::read_write()
            .put(&HostRecord {
                account: name,
                data,
            })
            .unwrap();
        // Aborts, and with it the row above, if the account exists.
        match spelling {
            Some(text) => {
                accounts::Wrapper::call().newNamed(text, get_service(), NewAccountMode::RequireNew)
            }
            None => accounts::Wrapper::call().newAccount(
                name,
                get_service(),
                NewAccountMode::RequireNew,
            ),
        };
    }

    /// The host data of `account`, or none. Answers anybody: a row never
    /// holds a secret (see `HostRecord`).
    #[action]
    fn getHost(account: AccountNumber) -> Option<Vec<u8>> {
        HostTable::read()
            .get_index_pk()
            .get(&account)
            .map(|row| row.data)
    }
}
