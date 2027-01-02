#![allow(non_snake_case)]

use psibase::{
    GeneratedInterface, ModuleInterface, Psif, PsifError, QuerySchema, ServiceInterface,
    TablesSchema, ToServiceSchema,
};
use psio::pssz::dynamic::{self, Compare};

mod as_it_is {
    #[psibase::service_tables]
    pub mod tables {
        use psibase::AccountNumber;

        #[table(name = "RowTable", index = 0)]
        #[derive(
            Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText,
        )]
        pub struct Row {
            #[primary_key]
            pub owner: AccountNumber,
            pub held: Vec<u64>,
            pub memo: Option<String>,
        }
    }

    #[psibase::service(name = "svc", dispatch = false, tables = "tables")]
    #[allow(unused_variables)]
    pub mod service {
        use psibase::AccountNumber;

        #[action]
        fn credit(to: AccountNumber, amounts: Vec<u64>, memo: Option<String>) {
            unimplemented!()
        }
        #[action]
        fn held(account: AccountNumber) -> Vec<u64> {
            unimplemented!()
        }
    }
}

mod another_record {
    #[psibase::service_tables]
    pub mod tables {
        use psibase::AccountNumber;

        #[table(name = "RowTable", index = 0)]
        #[derive(
            Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText,
        )]
        pub struct Row {
            #[primary_key]
            pub owner: AccountNumber,
            pub held: Vec<u32>,
            pub memo: Option<String>,
            pub frozen: Option<bool>,
        }
    }

    #[psibase::service(name = "svc", dispatch = false, tables = "tables")]
    #[allow(unused_variables)]
    pub mod service {
        use psibase::AccountNumber;

        #[action]
        fn credit(to: AccountNumber, amounts: Vec<u64>, memo: Option<String>) {
            unimplemented!()
        }
        #[action]
        fn held(account: AccountNumber) -> Vec<u64> {
            unimplemented!()
        }
    }
}

mod another_argument {
    #[psibase::service_tables]
    pub mod tables {
        use psibase::AccountNumber;

        #[table(name = "RowTable", index = 0)]
        #[derive(
            Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText,
        )]
        pub struct Row {
            #[primary_key]
            pub owner: AccountNumber,
            pub held: Vec<u64>,
            pub memo: Option<String>,
        }
    }

    #[psibase::service(name = "svc", dispatch = false, tables = "tables")]
    #[allow(unused_variables)]
    pub mod service {
        use psibase::AccountNumber;

        #[action]
        fn credit(to: AccountNumber, amounts: Vec<u32>, memo: Option<String>) {
            unimplemented!()
        }
        #[action]
        fn held(account: AccountNumber) -> Vec<u64> {
            unimplemented!()
        }
    }
}

mod a_record_returned {
    #[psibase::service_tables]
    pub mod tables {
        use psibase::AccountNumber;

        #[table(name = "RowTable", index = 0)]
        #[derive(
            Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText,
        )]
        pub struct Row {
            #[primary_key]
            pub owner: AccountNumber,
            pub held: Vec<u64>,
        }
    }

    #[psibase::service(name = "svc", dispatch = false, tables = "tables")]
    #[allow(unused_variables)]
    pub mod service {
        use super::tables::Row;
        use psibase::AccountNumber;

        #[action]
        fn row(owner: AccountNumber) -> Option<Row> {
            unimplemented!()
        }
    }
}

mod that_record_changed {
    #[psibase::service_tables]
    pub mod tables {
        use psibase::AccountNumber;

        #[table(name = "RowTable", index = 0)]
        #[derive(
            Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText,
        )]
        pub struct Row {
            #[primary_key]
            pub owner: AccountNumber,
            pub held: Vec<u64>,
            pub memo: Option<String>,
        }
    }

    #[psibase::service(name = "svc", dispatch = false, tables = "tables")]
    #[allow(unused_variables)]
    pub mod service {
        use super::tables::Row;
        use psibase::AccountNumber;

        #[action]
        fn row(owner: AccountNumber) -> Option<Row> {
            unimplemented!()
        }
    }
}

mod asked_packed {
    #[psibase::service(name = "asked", dispatch = false, query = "Query")]
    pub mod service {
        #[action]
        fn hello() {}

        pub struct Query;

        #[psio::graphql_object]
        impl Query {
            /// What the service says to everybody.
            fn greeting(&self) -> String {
                unimplemented!()
            }
        }
    }
}

mod asked_as_text {
    #[psibase::service(name = "asked", dispatch = false, query = "Query")]
    pub mod service {
        #[action]
        fn hello() {}

        #[derive(Default)]
        pub struct Query;

        #[async_graphql::Object]
        impl Query {
            /// What the service says to everybody.
            async fn greeting(&self) -> String {
                String::new()
            }
        }
    }
}

type AsItIs = as_it_is::service::Wrapper;
type AnotherRecord = another_record::service::Wrapper;
type AnotherArgument = another_argument::service::Wrapper;

#[test]
fn a_table_change_leaves_the_service_interface_as_it_was() {
    let before = GeneratedInterface::of::<AsItIs>();
    let after = GeneratedInterface::of::<AnotherRecord>();
    assert_ne!(AsItIs::schema(), AnotherRecord::schema());
    assert_eq!(before.service, after.service);
    assert_ne!(before.table, after.table);
}

#[test]
fn an_action_change_moves_the_service_interface() {
    let before = GeneratedInterface::of::<AsItIs>();
    let after = GeneratedInterface::of::<AnotherArgument>();
    assert_ne!(before.service, after.service);
}

#[test]
fn an_action_change_alone_moves_the_tables_by_their_numbers() {
    let before = ModuleInterface::of::<AsItIs>().table.unwrap();
    let after = ModuleInterface::of::<AnotherArgument>().table.unwrap();
    assert_eq!(before.database, after.database);
    for table in before.database.values().flatten() {
        let same = dynamic::equivalent(
            &before.types,
            &table.r#type,
            &after.types,
            &table.r#type,
            Compare::Contract,
        );
        assert!(same.ok, "{} at {}", same.reason, same.path);
    }
    assert_ne!(before.types.get("Row"), after.types.get("Row"));
    assert_ne!(
        GeneratedInterface::of::<AsItIs>().table,
        GeneratedInterface::of::<AnotherArgument>().table
    );
}

#[test]
fn a_record_an_action_returns_is_in_the_service_interface() {
    type Returned = a_record_returned::service::Wrapper;
    type Changed = that_record_changed::service::Wrapper;
    let before = ModuleInterface::of::<Returned>();
    let after = ModuleInterface::of::<Changed>();
    for interface in [&before, &after] {
        let called = interface.service.schema.types.get("Row");
        let kept = interface.table.as_ref().unwrap().types.get("Row");
        assert!(called.is_some());
        assert_eq!(called, kept);
    }
    assert_eq!(before.schema(), Ok(Returned::schema()));
    assert_eq!(before.service.schema.actions, after.service.schema.actions);
    assert_ne!(
        before.service.schema.types.get("Row"),
        after.service.schema.types.get("Row")
    );
    assert_ne!(
        GeneratedInterface::of::<Returned>().service,
        GeneratedInterface::of::<Changed>().service
    );
}

fn parts_give_back<T: ToServiceSchema>() {
    let whole = T::schema();
    let interface = ModuleInterface::of::<T>();
    assert_eq!(interface.schema().as_ref(), Ok(&whole));
    assert_eq!(interface.schema_json(), Ok(psio::to_ijson(&whole)));

    let calls = &interface.service.schema;
    assert_eq!(calls.database, Some(Default::default()));
    assert_eq!(calls.actions, whole.actions);
    assert_eq!(
        calls.types.types,
        whole.types.types[..calls.types.types.len()]
    );
    assert!(calls.types.get("Row").is_none());

    let tables = interface.table.as_ref().expect("the service has a table");
    assert_eq!(Some(&tables.database), whole.database.as_ref());
    for table in tables.database.values().flatten() {
        let same = dynamic::equivalent(
            &tables.types,
            &table.r#type,
            &whole.types,
            &table.r#type,
            Compare::Contract,
        );
        assert!(same.ok, "{}: {} at {}", T::SERVICE, same.reason, same.path);
    }
    for action in whole.actions.values() {
        let psio::pssz::schema_ir::AnyValue::Type(arguments) = &action.params.value else {
            panic!("an argument list is an entry of the schema");
        };
        assert!(tables.types.get(&arguments.r#type).is_none());
    }
    assert!(tables.types.types.len() < whole.types.types.len());
}

#[test]
fn the_interface_and_the_tables_give_back_the_whole_schema() {
    parts_give_back::<AsItIs>();
    parts_give_back::<AnotherRecord>();
    parts_give_back::<AnotherArgument>();
}

fn custom(name: &str, contents: &[u8]) -> Vec<u8> {
    let body = [&[name.len() as u8][..], name.as_bytes(), contents].concat();
    assert!(body.len() < 0x4000);
    let size = [(body.len() & 0x7f) as u8 | 0x80, (body.len() >> 7) as u8];
    [&[0u8][..], &size, &body].concat()
}

fn module(sections: &[(&str, &[u8])]) -> Vec<u8> {
    let mut module = b"\0asm\x01\0\0\0".to_vec();
    for (name, contents) in sections {
        module.extend(custom(name, contents));
    }
    module
}

#[test]
fn a_module_carries_each_part_in_the_section_of_its_name() {
    let printed = GeneratedInterface::of::<AsItIs>();
    let interface = printed.interface().unwrap();
    assert_eq!(interface, ModuleInterface::of::<AsItIs>());
    assert_eq!(
        printed
            .sections()
            .iter()
            .map(|(name, _)| *name)
            .collect::<Vec<_>>(),
        ["service.psif", "table.psif"]
    );

    let framed = psio::wasm_section::framed;
    let service = framed(&printed.service);
    let table = framed(printed.table.as_ref().unwrap());
    assert_eq!(
        service,
        Psif::Service(interface.service.clone()).to_section()
    );
    assert_eq!(
        ServiceInterface::from_section(&service).ok().as_ref(),
        Some(&interface.service)
    );
    assert_eq!(TablesSchema::from_section(&table).ok(), interface.table);
    assert!(TablesSchema::from_section(&service)
        .unwrap_err()
        .to_string()
        .ends_with("it holds a service's interface"));
    assert!(ServiceInterface::from_section(&table)
        .unwrap_err()
        .to_string()
        .ends_with("it holds a service's tables"));

    let carried = module(&[
        ("name", b"x"),
        ("service.psif", &service),
        ("table.psif", &table),
    ]);
    assert_eq!(ModuleInterface::from_module(&carried), Ok(interface));
    assert_eq!(
        ModuleInterface::from_module(&module(&[("name", b"x"), ("table.psif", &table)])),
        Err(PsifError::NoSection("service.psif"))
    );
    assert_eq!(
        ModuleInterface::from_module(&module(&[
            ("service.psif", &service),
            ("table.psif", &table),
            ("table.psif", &table),
        ]))
        .unwrap_err()
        .to_string(),
        "the module has more than one custom section named table.psif"
    );
    assert_eq!(
        ModuleInterface::from_module(&module(&[
            ("service.psif", &service),
            ("table.psif", &service),
        ]))
        .unwrap_err()
        .to_string(),
        "the custom section table.psif does not hold what its name says: it holds a service's \
         interface"
    );

    let as_it_is = ModuleInterface::of::<AsItIs>();
    let mut with_tables = as_it_is.service;
    with_tables.schema.database = as_it_is.table.map(|tables| tables.database);
    let mut with_tables = Psif::Service(with_tables);
    assert!(Psif::from_pssz(&with_tables.to_pssz())
        .unwrap_err()
        .to_string()
        .ends_with("it names tables, which a service's interface does not"));
    for without in [Some(Default::default()), None] {
        if let Psif::Service(service) = &mut with_tables {
            service.schema.database = without;
        }
        assert_eq!(
            Psif::from_pssz(&with_tables.to_pssz()).as_ref(),
            Ok(&with_tables)
        );
    }
}

struct NoDatabase;

impl psibase::ToDatabaseSchema for NoDatabase {
    fn to_schema(
        _builder: &mut psio::pssz::schema_ir::SchemaBuilder,
    ) -> Option<psibase::DatabaseMap> {
        None
    }
}

struct WithoutDatabase;

impl ToServiceSchema for WithoutDatabase {
    type HistoryEvents = <AsItIs as ToServiceSchema>::HistoryEvents;
    type MerkleEvents = <AsItIs as ToServiceSchema>::MerkleEvents;
    type Actions = <AsItIs as ToServiceSchema>::Actions;
    type Database = NoDatabase;
    type UiEvents = <AsItIs as ToServiceSchema>::UiEvents;
    const SERVICE: psibase::AccountNumber = <AsItIs as ToServiceSchema>::SERVICE;
}

#[test]
fn the_interface_says_whether_the_schema_has_a_database() {
    let database_in = |interface: &ModuleInterface| {
        let json = interface.schema_json().unwrap();
        serde_json::from_str::<serde_json::Value>(&json).unwrap()["database"].clone()
    };

    let whole = WithoutDatabase::schema();
    assert_eq!(whole.database, None);
    let interface = ModuleInterface::of::<WithoutDatabase>();
    assert_eq!(interface.table, None);
    assert_eq!(interface.service.schema.database, None);
    assert_eq!(interface.schema().as_ref(), Ok(&whole));
    assert_eq!(database_in(&interface), serde_json::Value::Null);

    type NoTable = asked_packed::service::Wrapper;
    let whole = NoTable::schema();
    assert_eq!(whole.database, Some(Default::default()));
    let interface = ModuleInterface::of::<NoTable>();
    assert_eq!(interface.table, None);
    assert_eq!(interface.service.schema.database, whole.database);
    assert_eq!(interface.schema().as_ref(), Ok(&whole));
    assert_eq!(database_in(&interface), serde_json::json!({}));
}

#[test]
fn the_parts_of_two_builds_do_not_join() {
    let as_it_is = ModuleInterface::of::<AsItIs>();
    let another = ModuleInterface::of::<AnotherArgument>();
    assert_eq!(as_it_is.schema(), Ok(AsItIs::schema()));
    assert_eq!(another.schema(), Ok(AnotherArgument::schema()));
    const NOT_THE_SAME: &str = "the service's interface and the tables do not agree on the type ";

    let mixed = ModuleInterface {
        service: as_it_is.service.clone(),
        table: another.table.clone(),
        query: None,
    };
    assert_eq!(mixed.schema(), Err(format!("{NOT_THE_SAME}@5")));
    assert_eq!(mixed.schema_json(), Err(format!("{NOT_THE_SAME}@5")));
    let the_other_way = ModuleInterface {
        service: another.service.clone(),
        table: as_it_is.table.clone(),
        query: None,
    };
    assert_eq!(the_other_way.schema(), Err(format!("{NOT_THE_SAME}@3")));

    let service = Psif::Service(mixed.service.clone());
    let table = Psif::Table(mixed.table.clone().unwrap());
    let carried = module(&[
        ("service.psif", &service.to_section()),
        ("table.psif", &table.to_section()),
    ]);
    assert_eq!(
        ModuleInterface::from_module(&carried)
            .unwrap_err()
            .to_string(),
        format!(
            "the sections service.psif and table.psif are not parts of one schema: \
             {NOT_THE_SAME}@5"
        )
    );
    let printed = GeneratedInterface {
        service: service.to_pssz(),
        table: Some(table.to_pssz()),
        query: None,
        query_text: None,
    };
    assert_eq!(
        printed.interface(),
        Err(PsifError::Parts(format!("{NOT_THE_SAME}@5")))
    );

    let mut without_the_record = as_it_is.clone();
    let tables = without_the_record.table.as_mut().unwrap();
    tables.types.types.retain(|entry| entry.name != "Row");
    assert_eq!(
        without_the_record.schema(),
        Err(
            "the tables reach the type Row, which neither they nor the service's interface hold"
                .to_string()
        )
    );

    let mut without_database = as_it_is.clone();
    without_database.service.schema.database = None;
    assert_eq!(
        without_database.schema(),
        Err(
            "there are tables, and the service's interface says its schema has no database"
                .to_string()
        )
    );
}

#[test]
fn a_part_that_is_not_its_services_is_refused() {
    let refused = |psif: &Psif| Psif::from_pssz(&psif.to_pssz()).unwrap_err().to_string();
    let taken = |psif: &Psif| Psif::from_pssz(&psif.to_pssz()).as_ref() == Ok(psif);
    let as_it_is = ModuleInterface::of::<AsItIs>();

    let long_name = "abcdefghijklmnopqrstuvwx";
    let mut long = as_it_is.service.clone();
    long.schema.service = long_name.parse::<psibase::AccountName>().unwrap().number();
    assert!(long.schema.service.is_hashed());
    assert!(refused(&Psif::Service(long.clone()))
        .ends_with("is the hash of a long name, and \"svc\" is not that name"));
    long.name = long_name.to_string();
    assert!(taken(&Psif::Service(long)));

    let mut short = as_it_is.service.clone();
    short.schema.service = psibase::AccountNumber::from_exact("bob").unwrap();
    short.name = "alice".to_string();
    assert!(refused(&Psif::Service(short.clone()))
        .ends_with("\"alice\" is not the name of the account bob"));
    short.name = "bob".to_string();
    assert!(taken(&Psif::Service(short.clone())));
    short.name = String::new();
    assert!(taken(&Psif::Service(short)));

    let events_of = |service: &str| psibase::UiEventsSchema {
        service: psibase::AccountNumber::from_exact(service).unwrap(),
        types: psio::pssz::schema_ir::SchemaBuilder::new().finish(),
        events: Vec::new(),
    };
    let mut with_events = as_it_is.service.clone();
    with_events.ui_events = Some(events_of("another"));
    assert!(refused(&Psif::Service(with_events.clone()))
        .ends_with("the UI events are those of the account another, not of svc"));
    with_events.ui_events = Some(events_of("svc"));
    assert!(taken(&Psif::Service(with_events)));

    let mut tables = as_it_is.table.clone().unwrap();
    assert!(taken(&Psif::Table(tables.clone())));
    tables.database.clear();
    assert!(refused(&Psif::Table(tables)).ends_with("it names no table"));
}

#[test]
fn the_query_schema_is_the_packed_one_and_holds_no_description() {
    type Packed = asked_packed::service::Wrapper;
    type Root = asked_packed::service::Query;
    let words = "What the service says to everybody.";

    let described = psio::graphql::schema_of::<Root>().unwrap();
    assert!(described.is_described());
    let (published, _) = psio::graphql::service::published_schema::<Root>().unwrap();
    assert_eq!(
        published,
        described.clone().undescribed().to_bytes().unwrap()
    );

    let printed = GeneratedInterface::of::<Packed>();
    assert_eq!(printed.query.as_ref(), Some(&published));
    assert_eq!(printed.table, None);
    assert_eq!(
        printed
            .sections()
            .iter()
            .map(|(name, _)| *name)
            .collect::<Vec<_>>(),
        ["service.psif", "query.pqls"]
    );
    let text = printed.query_text.clone().unwrap();
    assert_eq!(Some(&text), Packed::query_sdl().as_ref());
    assert!(text.contains(words));

    let query = printed.interface().unwrap().query.unwrap();
    assert_eq!(query.to_pssz(), published);
    assert_eq!(
        QuerySchema::from_section(&query.to_section()).ok().as_ref(),
        Some(&query)
    );
    assert!(!query.schema().is_described());
    assert!(!query.sdl().contains(words));
    assert!(query.sdl().contains("greeting: String!"));
    assert_eq!(
        query.to_json(),
        serde_json::Value::from(query.sdl()).to_string()
    );

    let mut with_words = query.schema().clone();
    with_words.describe(&text).unwrap();
    assert_eq!(psio::graphql::to_sdl(&with_words), text);

    assert!(QuerySchema::from_pssz(&printed.service).is_err());
}

#[test]
fn a_query_root_with_no_packed_form_gives_text_and_no_section() {
    type TextOnly = asked_as_text::service::Wrapper;
    let printed = GeneratedInterface::of::<TextOnly>();
    assert_eq!(printed.query, None);
    assert!(printed
        .query_text
        .as_ref()
        .is_some_and(|text| text.contains("greeting: String!")));
    assert_eq!(printed.sections().len(), 1);
    assert_eq!(printed.interface().unwrap().query, None);

    let mut without_text = GeneratedInterface::of::<asked_packed::service::Wrapper>();
    without_text.query_text = None;
    assert!(without_text
        .interface()
        .unwrap_err()
        .to_string()
        .starts_with("the custom section query.pqls does not hold what its name says: "));
}
