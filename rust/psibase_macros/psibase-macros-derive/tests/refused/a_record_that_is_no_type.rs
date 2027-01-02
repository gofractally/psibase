use psibase_macros_derive::service_tables;

#[service_tables]
mod tables {
    #[table(index = 0, record = "the row")]
    pub struct RowTable;
}

fn main() {}
