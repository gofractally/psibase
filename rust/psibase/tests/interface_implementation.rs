#![allow(non_snake_case)]

use psibase::{AccountNumber, ToServiceSchema};

pub mod interface {
    use psibase::AccountNumber;

    #[derive(
        Debug,
        Clone,
        PartialEq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
    )]
    pub struct Row {
        pub owner: AccountNumber,
        pub n: u64,
        pub tag: u8,
    }

    #[psibase::service(name = "kept", dispatch = false, gql = false)]
    #[allow(unused_variables)]
    pub mod service {
        use super::Row;
        use psibase::AccountNumber;

        #[action]
        fn put(owner: AccountNumber, n: u64) {
            unimplemented!()
        }

        #[action]
        fn get(owner: AccountNumber, tag: u8) -> Option<Row> {
            unimplemented!()
        }

        #[event(history)]
        pub fn stored(owner: AccountNumber, n: u64) {}
    }
}

#[psibase::service_tables(service = "crate::interface::service::SERVICE")]
mod tables {
    use crate::interface::Row;
    use psibase::AccountNumber;

    #[table(index = 0, record = "Row")]
    pub struct RowTable;

    impl RowTable {
        #[primary_key]
        fn by_owner(row: &Row) -> AccountNumber {
            row.owner
        }
    }
}

#[psibase::service(
    name = "kept",
    interface = "crate::interface::service",
    tables = "crate::tables"
)]
mod implementation {
    use crate::interface::Row;
    use psibase::AccountNumber;

    #[action]
    fn put(owner: AccountNumber, n: u64) {
        let _ = (owner, n);
    }

    #[action]
    fn get(owner: AccountNumber, tag: u8) -> Option<Row> {
        (tag != 0).then_some(Row { owner, n: 7, tag })
    }
}

fn alice() -> AccountNumber {
    "alice".parse().unwrap()
}

#[test]
fn an_implementation_is_deployed_with_its_interfaces_schema_and_its_own_tables() {
    let deployed = implementation::Implementation::schema();
    let declared = interface::service::Wrapper::schema();
    assert_eq!(deployed.service, declared.service);
    assert_eq!(
        <implementation::Implementation as ToServiceSchema>::SERVICE_NAME,
        "kept"
    );
    assert_eq!(
        deployed.actions.keys().collect::<Vec<_>>(),
        vec!["get", "put"]
    );
    assert_eq!(deployed.actions, declared.actions);
    assert_eq!(deployed.history, declared.history);
    assert_eq!(deployed.history.keys().collect::<Vec<_>>(), vec!["stored"]);
    assert!(declared.database.unwrap().is_empty());
    let tables = deployed.database.unwrap();
    assert_eq!(tables["service"].len(), 1);
    assert_eq!(tables["service"][0].name.as_deref(), Some("RowTable"));
}

#[test]
fn a_call_in_the_interfaces_encoding_reaches_the_implementations_action() {
    use interface::service::psio_actions::{args, dispatch};
    let call = |tag: u8| {
        let arguments = psio::to_pssz(&args::get {
            owner: alice(),
            tag,
        });
        let answer = dispatch(
            &mut implementation::Implementation,
            args::get::INDEX,
            &arguments,
        )
        .unwrap();
        psio::from_pssz::<Option<interface::Row>>(&answer).unwrap()
    };
    assert_eq!(call(0), None);
    assert_eq!(
        call(3),
        Some(interface::Row {
            owner: alice(),
            n: 7,
            tag: 3
        })
    );
}
