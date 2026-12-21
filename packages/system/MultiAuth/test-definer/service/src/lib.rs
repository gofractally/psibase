//! `t-definer`: stand-ins for the tests of `auth-multi`.
//!
//! - A DEFINER. It answers the definer's question from a row that
//!   anybody sets: what a real definer (the producers service) answers
//!   from the producers in force.
//! - ANOTHER AUTH SERVICE'S PROPOSAL, of which `auth-multi` knows
//!   nothing: a matter that seats agree to, each once, until it is
//!   closed. An account under `auth-multi` agrees by sending `agree`
//!   like any action.
//! - AN AUTH SERVICE THAT IS NOT `auth-multi`: any account may select
//!   it, it authorizes everything, and it answers the roles menu's
//!   question (`roles::RoleInfo`) with a count a test sets.
//! - A MEMBER THAT IS ITS OWN AUTH SERVICE, WITH CODE THAT RUNS BEFORE
//!   ITS ACTION: armed by a test (`sendInCheck`), its auth check sends
//!   one proposal of `auth-multi` as this service, from inside the check
//!   of whatever transaction comes next. What `auth-multi` must refuse.
#![allow(non_snake_case)]

/// The types a test names when it sets what this service answers.
pub use auth_multi;

#[psibase::service_tables]
pub mod tables {
    use psibase::*;

    #[table(name = "DefinedTable", index = 0)]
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
    pub struct Defined {
        #[primary_key]
        pub account: AccountNumber,
        pub set: auth_multi::MemberSet,
    }

    /// What `roleInfo` says waits at a role.
    #[table(name = "WaitingTable", index = 2)]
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
    pub struct Waiting {
        #[primary_key]
        pub role: AccountNumber,
        pub waiting: u32,
        pub ready: u32,
    }

    /// The proposal of `auth-multi` that the next auth check inside a
    /// transaction sends as this service, once (`sendInCheck`).
    #[table(name = "InCheckTable", index = 3)]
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
    pub struct InCheck {
        #[primary_key]
        pub id: u64,
    }

    /// A matter some other auth service holds open, and who agreed.
    #[table(name = "MatterTable", index = 1)]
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
    pub struct Matter {
        #[primary_key]
        pub id: u64,
        pub agreed: Vec<AccountNumber>,
    }
}

#[psibase::service(name = "t-definer", tables = "tables")]
pub mod service {
    use crate::tables::*;
    use auth_multi::MemberSet;
    use psibase::*;

    /// Sets what this service answers for `account`. Anybody may: a test
    /// service.
    #[action]
    fn define(account: AccountNumber, set: MemberSet) {
        DefinedTable::read_write()
            .put(&Defined { account, set })
            .unwrap();
    }

    /// The definer's answer (`auth_multi::ask_definer`).
    #[action]
    fn authSet(account: AccountNumber) -> MemberSet {
        match DefinedTable::read().get_index_pk().get(&account) {
            Some(row) => row.set,
            None => abort_message("nothing is defined for the account"),
        }
    }

    /// As an auth service: yes to everything, for anybody. A test service.
    ///
    /// Armed (`sendInCheck`), and asked while a transaction runs: first
    /// sends that proposal of `auth-multi` as this service, once. That is
    /// code of a member's own, run in the transaction BEFORE the action
    /// the check is about.
    #[action]
    #[allow(unused_variables)]
    fn checkAuthSys(
        flags: u32,
        sender: AccountNumber,
        action: psibase::services::transact::ServiceMethod,
        claims: Vec<Claim>,
    ) -> bool {
        if psibase::services::transact::Wrapper::call().isTransaction() {
            let table = InCheckTable::read_write();
            let armed = table.get_index_pk().iter().next();
            if let Some(row) = armed {
                table.erase(&row.id);
                auth_multi::Wrapper::call().sendPreApproved(row.id);
            }
        }
        true
    }

    /// Arms `checkAuthSys` with the proposal `id`. Anybody may: a test
    /// service.
    #[action]
    fn sendInCheck(id: u64) {
        InCheckTable::read_write().put(&InCheck { id }).unwrap();
    }

    #[action]
    #[allow(unused_variables)]
    fn canAuthUserSys(user: AccountNumber) {}

    /// Sets what `roleInfo` says waits for anybody at `role`.
    #[action]
    fn setWaiting(role: AccountNumber, waiting: u32, ready: u32) {
        WaitingTable::read_write()
            .put(&Waiting {
                role,
                waiting,
                ready,
            })
            .unwrap();
    }

    /// The roles menu's question, as any auth service may answer it: to
    /// the registry's query service and to the person, nobody else.
    #[action]
    fn roleInfo(role: AccountNumber, person: AccountNumber) -> roles::RoleInfo {
        let sender = get_sender();
        if sender != roles::QUERY_SERVICE && sender != person {
            abort_message("not authorized: a person is answered about itself");
        }
        let row = WaitingTable::read().get_index_pk().get(&role);
        roles::RoleInfo {
            public: false,
            waiting: row.as_ref().map_or(0, |row| row.waiting),
            ready: row.map_or(0, |row| row.ready),
        }
    }

    /// Sends `action` through `transact::runAs`: what a service does with
    /// a consent the action's sender gave it (the `allowedActions` of the
    /// runAs that called this).
    #[action]
    fn sendAs(action: Action) {
        psibase::services::transact::Wrapper::call().runAs(action, Vec::new());
    }

    /// Opens the matter `id`. Anybody may: a test service.
    #[action]
    fn open(id: u64) {
        MatterTable::read_write()
            .put(&Matter {
                id,
                agreed: Vec::new(),
            })
            .unwrap();
    }

    /// Closes the matter `id`: withdrawn, decided or run out, which is
    /// this service's to know.
    #[action]
    fn close(id: u64) {
        MatterTable::read_write().erase(&id);
    }

    /// The sender agrees to the matter `id`: once, and while it is open.
    #[action]
    fn agree(id: u64) {
        let table = MatterTable::read_write();
        let Some(mut matter) = table.get_index_pk().get(&id) else {
            abort_message("the matter is closed")
        };
        if matter.agreed.contains(&get_sender()) {
            abort_message("this seat has agreed already");
        }
        matter.agreed.push(get_sender());
        table.put(&matter).unwrap();
    }
}
