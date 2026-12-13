#[psibase::service_tables]
mod tables {

    #[table(name = "SubjectiveTable", index = 0, db = "Subjective")]
    #[derive(psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct SubjectiveRow {
        #[primary_key]
        pub id: i32,
        pub value: i32,
    }
}
#[psibase::service(name = "subjective", tables = "tables")]
mod service {
    use psibase::*;

    use crate::tables::{SubjectiveRow, SubjectiveTable};

    #[action]
    fn inc() -> i32 {
        if services::transact::Wrapper::call().isTransaction() {
            return Wrapper::rpc().inc();
        }
        let key = 0;
        subjective_tx! {
            let subjective_table = SubjectiveTable::new();
            let mut value = subjective_table.get_index_pk().get(&key).unwrap_or(SubjectiveRow {id: key, value: 0});
            value.value += 1;
            subjective_table.put(&value).unwrap();
            value.value
        }
    }
    #[action]
    fn b() {
        if services::transact::Wrapper::call().isTransaction() {
            return Wrapper::rpc().b();
        }
        let key = 0;
        subjective_tx! {
            let subjective_table = SubjectiveTable::new();
            let mut value = subjective_table.get_index_pk().get(&key).unwrap_or(SubjectiveRow {id: key, value: 0});
            value.value += 1;
            subjective_table.put(&value).unwrap();
            return;
        }
    }
}

#[psibase::test_case(packages("TestSubjective"))]
fn test1(chain: psibase::Chain) -> Result<(), psibase::Error> {
    use psibase::*;
    psibase::services::setcode::Wrapper::push(&chain)
        .setFlags(
            SERVICE,
            psibase::CodeRow::IS_PRIVILEGED | psibase::CodeRow::ALLOW_SUBJECTIVE_MODE,
        )
        .get()?;
    assert_eq!(Wrapper::push(&chain).inc().get()?, 1);
    chain.start_block();
    assert_eq!(Wrapper::push(&chain).inc().get()?, 2);
    chain.start_block();
    Wrapper::push(&chain).b().get()?;
    assert_eq!(Wrapper::push(&chain).inc().get()?, 3);
    Ok(())
}

/// The tester's vault through the SDK (`Chain::unlock_vault`,
/// `set_vault_secret`, `lock_vault`): a chain test of a service that keeps
/// its keys in the node's vault calls these, so they are called here as
/// such a test calls them (psitest-rs: the C++ tester has no vault).
#[psibase::test_case(packages("TestSubjective"))]
fn a_test_asks_for_its_chains_vault(chain: psibase::Chain) -> Result<(), psibase::Error> {
    chain.unlock_vault();
    chain.set_vault_secret("subjective.pepper", b"salt");
    // (asked for again, it is the same vault)
    chain.unlock_vault();
    chain.lock_vault();
    chain.unlock_vault();
    chain.set_vault_secret("subjective.pepper", b"");
    Ok(())
}
