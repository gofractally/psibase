//! `t-definer`: a definer for the tests of `auth-multi`. It answers the
//! definer's question from a row that anybody sets: what a real definer
//! (the producers service) answers from the producers in force.
#![allow(non_snake_case)]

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

    /// The definer's answer (`auth_multi::definer_interface`).
    #[action]
    fn authSet(account: AccountNumber) -> MemberSet {
        match DefinedTable::read().get_index_pk().get(&account) {
            Some(row) => row.set,
            None => abort_message("nothing is defined for the account"),
        }
    }
}
