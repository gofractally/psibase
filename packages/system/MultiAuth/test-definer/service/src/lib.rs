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
//! - A SERVICE THAT ASKS WHAT RUNS IN IT (`transact::callFrame`): in an
//!   action (`frame`), after an action it called in turn (`relay`), and
//!   inside its auth check (`watchCheck`); and that asks as a service
//!   does, by the library's question (`frameOfCall`).
//! - AN ACCOUNT'S OWN CODE, RUN WHERE THE ACCOUNT IS ASKED WHETHER IT
//!   TAKES AN ACCOUNT AS ITS AUTH SERVICE: armed by a test
//!   (`sendInUserCheck`), `canAuthUserSys` first sends one action as this
//!   service.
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

    /// What `transact::callFrame` answered this service inside its auth
    /// checks, from when a test asked for that (`watchCheck`).
    #[table(name = "CheckFrameTable", index = 4)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct CheckFrame {
        #[primary_key]
        pub id: u8,
        pub seen: Vec<psibase::services::transact::CallFrame>,
    }

    /// The action `canAuthUserSys` sends next (`sendInUserCheck`).
    #[table(name = "InUserCheckTable", index = 5)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct InUserCheck {
        #[primary_key]
        pub id: u8,
        pub service: AccountNumber,
        pub method: MethodNumber,
        pub data: Vec<u8>,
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

/// What `relay` answers.
#[derive(
    Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText, psio::Serde,
)]
pub struct Relayed {
    /// What the action returned.
    pub returned: Vec<u8>,
    /// What `transact::callFrame` answered this service once the action
    /// had returned.
    pub after: psibase::services::transact::CallFrame,
}

#[psibase::service(name = "t-definer", tables = "tables")]
pub mod service {
    use crate::tables::*;
    use crate::Relayed;
    use auth_multi::MemberSet;
    use psibase::services::transact::CallFrame;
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
            let watched = CheckFrameTable::read_write();
            if let Some(mut row) = watched.get_index_pk().get(&0) {
                row.seen
                    .push(psibase::services::transact::Wrapper::call().callFrame());
                watched.put(&row).unwrap();
            }
        }
        true
    }

    /// From here on `checkAuthSys` keeps what `transact::callFrame`
    /// answers it, each time it is asked while a transaction runs.
    /// Anybody may: a test service.
    #[action]
    fn watchCheck() {
        CheckFrameTable::read_write()
            .put(&CheckFrame {
                id: 0,
                seen: Vec::new(),
            })
            .unwrap();
    }

    /// What `checkAuthSys` kept since `watchCheck`, in the order it was
    /// asked.
    #[action]
    fn seenInCheck() -> Vec<CallFrame> {
        let row = CheckFrameTable::read().get_index_pk().get(&0);
        row.map_or(Vec::new(), |row| row.seen)
    }

    /// What `transact::callFrame` answers this service about the action
    /// running in it: this one.
    #[action]
    fn frame() -> CallFrame {
        psibase::services::transact::Wrapper::call().callFrame()
    }

    /// What runs in this call of the service, as the service library
    /// answers (`psibase_service::call_frame`): what `frame` answers
    /// where this action is the outermost of the service that runs, and
    /// neither where the service was called while an action of it runs.
    #[action]
    fn frameOfCall() -> CallFrame {
        psibase_service::call_frame()
    }

    /// Calls `action` AS THIS SERVICE, whoever it names as its sender:
    /// directly, or with `through` by `transact::runAs`. The service may
    /// be called meanwhile, so the action may be one of its own. Answers
    /// what the action returned and what `transact::callFrame` says of
    /// this action once that has returned.
    #[action]
    fn relay(action: Action, through: bool) -> Relayed {
        let action = Action {
            sender: get_service(),
            ..action
        };
        let returned = {
            let _reentry = psibase::recurse();
            if through {
                psibase::services::transact::Wrapper::call().runAs(action, Vec::new())
            } else {
                call_or_abort(
                    action.sender,
                    action.service,
                    action.method,
                    &action.rawData,
                    0,
                )
            }
        };
        Relayed {
            returned,
            after: psibase::services::transact::Wrapper::call().callFrame(),
        }
    }

    /// Arms `checkAuthSys` with the proposal `id`. Anybody may: a test
    /// service.
    #[action]
    fn sendInCheck(id: u64) {
        InCheckTable::read_write().put(&InCheck { id }).unwrap();
    }

    /// Arms `canAuthUserSys` with `action`, which it sends as this
    /// service the next time it is asked. Anybody may: a test service.
    #[action]
    fn sendInUserCheck(action: Action) {
        InUserCheckTable::read_write()
            .put(&InUserCheck {
                id: 0,
                service: action.service,
                method: action.method,
                data: action.rawData,
            })
            .unwrap();
    }

    /// Yes, for anybody. Armed (`sendInUserCheck`): first sends that
    /// action as this service, once.
    #[action]
    #[allow(unused_variables)]
    fn canAuthUserSys(user: AccountNumber) {
        let table = InUserCheckTable::read_write();
        if let Some(armed) = table.get_index_pk().get(&0) {
            table.erase(&0u8);
            call_or_abort(get_service(), armed.service, armed.method, &armed.data, 0);
        }
    }

    #[action]
    #[allow(unused_variables)]
    fn canActAsSys(child: AccountNumber, parent: AccountNumber) -> bool {
        true
    }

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
