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

    #[table(name = "OldTable", index = 1)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Old {
        #[primary_key]
        pub id: u32,
        pub data: String,
        /// New in this release: the row type evolves
        pub note: Option<u32>,
    }
    impl Old {
        #[secondary_key(1)]
        fn by_data(&self) -> (String, u32) {
            (self.data.clone(), self.id)
        }
    }

    /// One row of `Kept`: the plain action that writes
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

    /// Deletes the row `id` of `Kept`
    #[action]
    fn untouch(id: u32) {
        KeptTable::new().erase(&id);
    }

    /// The data of row `id` of `Old`, or nothing
    #[action]
    fn data(id: u32) -> Option<String> {
        OldTable::new().get_index_pk().get(&id).map(|row| row.data)
    }

    /// Rows `first .. first + count` of `Old`, each with `size` bytes of data
    #[action]
    fn fill(first: u32, count: u32, size: u32) {
        let table = OldTable::new();
        for id in first..first + count {
            table
                .put(&Old {
                    id,
                    data: format!("{id:0>width$}", width = size as usize),
                    note: Some(id),
                })
                .unwrap();
        }
    }
}
