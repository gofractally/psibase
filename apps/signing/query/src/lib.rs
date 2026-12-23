//! signhash+1: the signing app's query service.
//!
//! `GET /snapshot?provider=<account>` is what a provider's daemon polls: the
//! service's configuration, that provider's keys still to be published and
//! requests still to be signed (at most 256 of each), and the block the
//! answer is of. Rows are found by the provider's number, and each row of
//! that provider's says its provider IN THE SPELLING THE QUESTION USED: an
//! account's number has more than one spelling (a name that does not fit
//! the short form is also written `#...`), and the daemon tells an answer
//! to its own question by the name it asked with. It reads `signhash`'s tables as its numbered sub-account
//! (the sub-accounts of one primary share read access), so it needs no flag.
#[psibase::service(name = "signhash+1")]
#[allow(non_snake_case)]
pub mod service {
    use psibase::*;
    use signing::{HashRequestTable, KeyTable, PendingKeyTable, SigningConfigTable};
    #[action]
    #[allow(unused_variables)]
    fn serveSys(
        request: HttpRequest,
        socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        assert_eq!(
            get_sender(),
            psibase::services::http_server::SERVICE,
            "Native HTTP server required"
        );
        let target = request.target.to_string_lossy();
        if request.method == "GET" && target.starts_with("/snapshot?provider=") {
            let asked = target.strip_prefix("/snapshot?provider=")?;
            let provider: AccountNumber = asked.parse().ok()?;
            // A row of the asked provider's, with its provider written as
            // the question wrote it. A row of anybody else's keeps the
            // number's own text.
            let written = |mut row: serde_json::Value, of: AccountNumber| {
                if of == provider {
                    row["provider"] = asked.into();
                }
                row
            };
            // THE HEAD BLOCK, not the block this query runs in. A query's
            // own block is one the node starts for it and never makes:
            // with one producer its `commitNum` is the head's number, and
            // with more it is 0, so a snapshot that read it said, on any
            // chain with two producers, that nothing was ever final.
            // (The service's own checks read the same block: `last_final`.)
            let block = psibase::services::transact::Wrapper::call().headBlock();
            let requests: Vec<_> = HashRequestTable::read()
                .get_index_by_pending()
                .range((provider, false, 0)..=(provider, false, u64::MAX))
                .take(256)
                .collect();
            let mut keys = std::collections::BTreeMap::new();
            for pending in PendingKeyTable::read()
                .get_index_by_provider()
                .range((provider, 0)..=(provider, u32::MAX))
                .take(256)
            {
                if let Some(key) = KeyTable::read().get_index_pk().get(&pending.id) {
                    keys.insert(key.id, key);
                }
            }
            for r in &requests {
                if let Some(key) = KeyTable::read().get_index_pk().get(&r.key) {
                    keys.insert(key.id, key);
                }
            }
            let keys: Vec<_> = keys
                .values()
                .map(|k| written(serde_json::json!(k), k.provider))
                .collect();
            let requests: Vec<_> = requests
                .iter()
                .map(|r| written(serde_json::json!(r), r.provider))
                .collect();
            let body=serde_json::json!({"config":SigningConfigTable::read().get_index_pk().get(&()),"keys":keys,"requests":requests,"block_num":block.blockNum,"commit_num":block.commitNum,"now":block.time.floor::<psibase::psio::time::Seconds>().ticks()}).to_string();
            return Some(HttpReply {
                status: 200,
                contentType: "application/json".into(),
                body: body.into_bytes().into(),
                headers: vec![HttpHeader {
                    name: "Cache-Control".into(),
                    value: "no-store".into(),
                }],
            });
        }
        // Then the two helpers a command line uses to pack an action, and
        // last the app's folder: its listing, manifest and schemas are served
        // from there (an account with a query service gets no site behind
        // its back: packages/user/Ipfs/APP.md).
        serve_action_templates::<signing::Wrapper>(&request)
            .or_else(|| serve_pack_action::<signing::Wrapper>(&request))
            .or_else(|| serve_site(&request, "site"))
    }
}
