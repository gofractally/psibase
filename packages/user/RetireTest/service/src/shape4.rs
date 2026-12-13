#[psibase::service(name = "retiretest")]
#[allow(non_snake_case)]
pub mod service {
    use psibase::*;

    /// Table 1 is gone again
    const RETIRED_TABLES: &[u16] = &[1];

    /// Table 0 with another row type: `count` was a u32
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
        pub count: String,
    }

    #[action]
    fn touch(id: u32) {
        KeptTable::new()
            .put(&Kept {
                id,
                count: "1".into(),
            })
            .unwrap();
    }

    #[action]
    fn untouch(id: u32) {
        KeptTable::new().erase(&id);
    }

    /// Only the service's own account may call it: each service guards
    /// its cleanup as it sees fit
    #[action]
    fn cleanup(max: u32) -> u32 {
        if get_sender() != get_service() {
            abort_message("cleanup is the service's own");
        }
        psibase_retire::sweep_tables(RETIRED_TABLES, max)
    }
}
