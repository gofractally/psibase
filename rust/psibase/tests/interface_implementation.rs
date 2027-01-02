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
        fn get(owner: AccountNumber, n: u64, below: u64) -> Option<Row> {
            unimplemented!()
        }

        #[event(history)]
        pub fn stored(owner: AccountNumber, n: u64) {}

        #[event(merkle)]
        pub fn sealed(n: u64) {}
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
        crate::LAST_PUT.with(|last| last.set(Some((owner, n))));
    }

    #[action]
    fn get(owner: AccountNumber, n: u64, below: u64) -> Option<Row> {
        (n < below).then_some(Row { owner, n, tag: 0 })
    }
}

thread_local! {
    static LAST_PUT: std::cell::Cell<Option<(AccountNumber, u64)>> =
        const { std::cell::Cell::new(None) };
}

fn alice() -> AccountNumber {
    "alice".parse().unwrap()
}

#[test]
fn an_implementation_is_deployed_with_its_interfaces_schema_and_its_own_tables() {
    let deployed = implementation::Implementation::schema();
    assert_eq!(
        deployed.service,
        AccountNumber::new(psibase::account_raw!("kept"))
    );
    assert_eq!(
        <implementation::Implementation as ToServiceSchema>::SERVICE_NAME,
        "kept"
    );
    assert_eq!(
        deployed.actions.keys().collect::<Vec<_>>(),
        vec!["get", "put"]
    );
    assert_eq!(deployed.history.keys().collect::<Vec<_>>(), vec!["stored"]);
    assert_eq!(deployed.merkle.keys().collect::<Vec<_>>(), vec!["sealed"]);
    let tables = deployed.database.unwrap();
    assert_eq!(tables["service"].len(), 1);
    assert_eq!(tables["service"][0].name.as_deref(), Some("RowTable"));
}

#[test]
fn psios_dispatch_hands_the_implementation_each_argument_under_its_name() {
    use interface::service::psio_actions::{args, dispatch};
    let get = |n: u64, below: u64| {
        let arguments = psio::to_pssz(&args::get {
            owner: alice(),
            n,
            below,
        });
        let answer = dispatch(
            &mut implementation::Implementation,
            args::get::INDEX,
            &arguments,
        )
        .unwrap();
        psio::from_pssz::<Option<interface::Row>>(&answer).unwrap()
    };
    assert_eq!(
        get(3, 9),
        Some(interface::Row {
            owner: alice(),
            n: 3,
            tag: 0
        })
    );
    assert_eq!(get(9, 3), None);

    let arguments = psio::to_pssz(&args::put {
        owner: alice(),
        n: 5,
    });
    dispatch(
        &mut implementation::Implementation,
        args::put::INDEX,
        &arguments,
    )
    .unwrap();
    assert_eq!(LAST_PUT.with(|last| last.get()), Some((alice(), 5)));
}
