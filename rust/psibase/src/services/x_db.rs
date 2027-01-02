#[crate::service(name = "x-db", dispatch = false, psibase_mod = "crate")]
#[allow(unused_variables)]
mod service {
    use crate::DbId;
    #[action]
    fn open(db: DbId, prefix: Vec<u8>, mode: u8) -> u32 {
        unimplemented!()
    }
}
