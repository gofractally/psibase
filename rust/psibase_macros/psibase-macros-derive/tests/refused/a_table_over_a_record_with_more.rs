use psibase_macros_derive::service_tables;

#[service_tables]
mod tables {
    #[table(index = 0, record = "Row")]
    pub struct WithFields {
        pub n: u64,
    }

    #[table(name = "Named", index = 1, record = "Row")]
    pub struct WithAName;
}

fn main() {}
