#[psibase::service(name = "retiretest")]
#[allow(non_snake_case)]
pub mod service {
    use psibase::*;

    #[table(name = "KeptTable", index = 0)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Kept {
        #[primary_key]
        pub id: u32,
        pub count: u32,
    }

    /// Table 1 again, and not the rows it had. (Nothing of this release
    /// deletes rows: table 1 is live, and table 2 of the release before
    /// never had any.)
    #[table(name = "NewTable", index = 1)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct New {
        #[primary_key]
        pub owner: AccountNumber,
        pub value: u64,
    }

    #[action]
    fn touch(id: u32) {
        let table = KeptTable::new();
        let count = table.get_index_pk().get(&id).map_or(0, |row| row.count);
        table
            .put(&Kept {
                id,
                count: count + 1,
            })
            .unwrap();
    }

    #[action]
    fn untouch(id: u32) {
        KeptTable::new().erase(&id);
    }

    #[action]
    fn set(value: u64) {
        NewTable::new()
            .put(&New {
                owner: get_sender(),
                value,
            })
            .unwrap();
    }
}
