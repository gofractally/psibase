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
    /// the host's alone. Nothing on the chain looks inside them.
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
    use psibase::services::accounts;
    use psibase::services::transact::auth_interface::GATEWAY_FLAG;
    use psibase::services::transact::ServiceMethod;
    use psibase::*;

    /// The most bytes of host data an account has
    const MAX_HOST_DATA: usize = 2048;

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
    /// the account is open again. The account's sign-ins end, as they do
    /// when a key is replaced.
    #[action]
    fn setHost(data: Vec<u8>) {
        let sender = get_sender();
        if data.len() > MAX_HOST_DATA {
            abort_message(&format!("host data is at most {} bytes", MAX_HOST_DATA));
        }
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
        // What the host keeps for the account changed: the sign-ins made
        // before it end, as they do when a key is replaced. Accounts acts
        // on this only for an account whose auth service this is.
        accounts::Wrapper::call().incAuthSeq(sender);
    }

    /// The host data of `account`, or none
    #[action]
    fn getHost(account: AccountNumber) -> Option<Vec<u8>> {
        HostTable::read()
            .get_index_pk()
            .get(&account)
            .map(|row| row.data)
    }
}
