use psibase_macros_derive::service_tables;

#[service_tables]
mod tables {
    #[table(index = 0, record = "Row")]
    pub struct RowTable;

    impl RowTable {
        #[primary_key]
        fn by_id(row: &Row) -> u64 {
            row.id
        }

        #[secondary_key(1)]
        fn by_owner(&self) -> u64 {
            self.owner
        }
    }
}

fn main() {}
