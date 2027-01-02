#![allow(non_snake_case)]

use psibase::{AccountNumber, Keyed, TableRecord, ToDatabaseSchema};
use psio::pssz::schema_ir::SchemaBuilder;

const SERVICE: AccountNumber = AccountNumber::new(psibase::account_raw!("kept"));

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
}

#[psibase::service_tables(service = "crate::SERVICE")]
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

        #[secondary_key(1)]
        fn by_n(row: &Row) -> (u64, AccountNumber) {
            (row.n, row.owner)
        }

        #[secondary_key(2)]
        fn by_tag(row: &Row) -> (u8, AccountNumber) {
            (row.tag, row.owner)
        }
    }
}

#[psibase::service_tables(service = "crate::SERVICE")]
mod tables_on_the_record {
    use psibase::AccountNumber;

    #[table(name = "RowTable", index = 0)]
    #[derive(
        Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText,
    )]
    pub struct Row {
        #[primary_key]
        pub owner: AccountNumber,
        pub n: u64,
        pub tag: u8,
    }

    impl Row {
        #[secondary_key(1)]
        fn by_n(&self) -> (u64, AccountNumber) {
            (self.n, self.owner)
        }

        #[secondary_key(2)]
        fn by_tag(&self) -> (u8, AccountNumber) {
            (self.tag, self.owner)
        }
    }
}

fn alice() -> AccountNumber {
    "alice".parse().unwrap()
}

#[test]
fn a_table_over_a_record_stores_and_keys_it_as_the_table_declared_on_the_record() {
    let row = interface::Row {
        owner: alice(),
        n: 5,
        tag: 9,
    };
    let on_the_record = tables_on_the_record::Row {
        owner: alice(),
        n: 5,
        tag: 9,
    };
    assert_eq!(psio::to_pssz(&row), psio::to_pssz(&on_the_record));
    let stored = Keyed::<tables::RowTable>::of(&row);
    assert_eq!(psio::to_pssz(stored), psio::to_pssz(&on_the_record));
    assert_eq!(
        psio::from_pssz::<Keyed<tables::RowTable>>(&psio::to_pssz(&on_the_record))
            .unwrap()
            .0,
        row
    );
    assert_eq!(stored.get_primary_key(), on_the_record.get_primary_key());
    let secondary = stored.get_secondary_keys();
    assert_eq!(secondary, on_the_record.get_secondary_keys());
    assert_eq!(secondary.len(), 2);
    assert_ne!(secondary[0], secondary[1]);
    assert_eq!(
        <Keyed<tables::RowTable> as TableRecord>::SECONDARY_KEYS,
        <tables_on_the_record::Row as TableRecord>::SECONDARY_KEYS
    );
}

fn database_text<Tables: ToDatabaseSchema>() -> String {
    let mut builder = SchemaBuilder::new();
    let tables = Tables::to_schema(&mut builder);
    format!(
        "{}\n{}",
        psio::to_ijson(&tables),
        psio::to_ijson(&builder.finish())
    )
}

#[test]
fn a_table_over_a_record_has_the_schema_of_the_table_declared_on_the_record() {
    assert_eq!(
        database_text::<tables::TablesWrapper>(),
        database_text::<tables_on_the_record::TablesWrapper>()
    );
    let mut builder = SchemaBuilder::new();
    let tables = tables::TablesWrapper::to_schema(&mut builder).unwrap();
    let indexes: Vec<Vec<Vec<u32>>> = tables["service"][0]
        .indexes
        .iter()
        .map(|index| index.iter().map(|field| field.path.clone()).collect())
        .collect();
    assert_eq!(
        indexes,
        vec![
            vec![vec![0]],
            vec![vec![1], vec![0]],
            vec![vec![2], vec![0]]
        ]
    );
}

pub mod named_otherwise {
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
        #[psio(skip)]
        pub read_at: u32,
        pub owner: AccountNumber,
        pub r#type: u8,
        #[psio(name = "count")]
        pub n: u64,
    }
}

#[psibase::service_tables(service = "crate::SERVICE")]
mod tables_keyed_as_the_schema_names {
    use crate::named_otherwise::Row;
    use psibase::AccountNumber;

    #[table(index = 0, record = "Row")]
    pub struct RowTable;

    impl RowTable {
        #[primary_key]
        fn by_owner(row: &Row) -> AccountNumber {
            row.owner
        }

        #[secondary_key(1)]
        fn by_type(row: &Row) -> (u8, AccountNumber) {
            (row.r#type, row.owner)
        }
    }
}

#[psibase::service_tables(service = "crate::SERVICE")]
mod tables_keyed_on_a_renamed_member {
    use crate::named_otherwise::Row;

    #[table(index = 0, record = "Row")]
    pub struct RowTable;

    impl RowTable {
        #[primary_key]
        fn by_n(row: &Row) -> u64 {
            row.n
        }
    }
}

fn key_members<Tables: ToDatabaseSchema>() -> Vec<Vec<String>> {
    use psio::pssz::schema_ir::AnyValue;
    let mut builder = SchemaBuilder::new();
    let tables = Tables::to_schema(&mut builder).unwrap();
    let schema = builder.finish();
    let table = &tables["service"][0];
    let row = schema.resolve(&table.r#type).unwrap();
    let members = match &row.value {
        AnyValue::Object(record) => &record.members,
        AnyValue::Struct(record) => &record.members,
        _ => panic!("a table row is a record"),
    };
    table
        .indexes
        .iter()
        .map(|index| {
            index
                .iter()
                .map(|field| members[field.path[0] as usize].name.clone())
                .collect()
        })
        .collect()
}

#[test]
fn a_key_is_the_member_its_function_reads_where_the_schema_names_members_otherwise() {
    assert_eq!(
        key_members::<tables_keyed_as_the_schema_names::TablesWrapper>(),
        [vec!["owner"], vec!["type", "owner"]]
    );
}

#[test]
#[should_panic(expected = "the row of a table has no member n")]
fn a_key_on_a_member_the_schema_renames_is_refused_when_the_schema_is_built() {
    key_members::<tables_keyed_on_a_renamed_member::TablesWrapper>();
}
