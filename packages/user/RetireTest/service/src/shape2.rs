#[psibase::service(name = "retiretest")]
#[allow(non_snake_case)]
pub mod service {
    use psibase::*;

    /// The table numbers this release dropped
    const RETIRED: &[u16] = &[1];

    #[table(name = "KeptTable", index = 0)]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Kept {
        #[primary_key]
        pub id: u32,
        pub count: u32,
    }

    fn touch_row(id: u32) {
        let table = KeptTable::new();
        let count = table.get_index_pk().get(&id).map_or(0, |row| row.count);
        table.put(&Kept { id, count: count + 1 }).unwrap();
    }

    /// One row of `Kept`: the plain action that writes
    #[action]
    fn touch(id: u32) {
        touch_row(id);
    }

    /// `touch`, and one key of the retired table deleted on the way
    #[action]
    fn touchSweep(id: u32) {
        psibase_retire::sweep_one(RETIRED);
        touch_row(id);
    }

    /// Deletes the row `id` of `Kept`
    #[action]
    fn untouch(id: u32) {
        KeptTable::new().erase(&id);
    }

    /// For the tests of this crate, which have only this release: `count`
    /// rows of the table that is gone, as the release before left them (a
    /// key of index 0 and a key of index 1 for each).
    #[action]
    fn plant(count: u32) {
        let handle = KvHandle::new(DbId::Service, &psibase_retire::table_prefix(RETIRED[0]), KvMode::ReadWrite);
        for id in 0..count {
            for index in [0u8, 1] {
                let mut key = vec![index];
                key.extend_from_slice(&psio::to_key(&id));
                kv_put_bytes(&handle, &key, b"row");
            }
        }
    }

    /// Deletes up to `max` keys of the retired tables. Anyone may call it.
    #[action]
    fn cleanup(max: u32) -> u32 {
        psibase_retire::sweep_retired(max)
    }
}
