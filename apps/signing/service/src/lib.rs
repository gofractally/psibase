use psibase::*;
#[psibase::service_tables]
pub mod tables {
    use super::*;
    #[table(name = "SigningConfigTable", index = 0)]
    #[derive(
        Clone,
        Debug,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct SigningConfig {
        pub deployment: String,
        pub providers: Vec<AccountNumber>,
        pub next_key: u32,
        pub next_request: u64,
    }
    impl SigningConfig {
        #[primary_key]
        fn pk(&self) {}
    }
    #[table(name = "KeyTable", index = 1)]
    #[derive(
        Clone,
        Debug,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Key {
        #[primary_key]
        pub id: u32,
        pub owner: AccountNumber,
        pub provider: AccountNumber,
        pub public_root: String,
        pub requested_block: u32,
        pub published_block: u32,
    }
    impl Key {
        #[secondary_key(1)]
        fn by_provider(&self) -> (AccountNumber, u32) {
            (self.provider, self.id)
        }
    }
    #[table(name = "HashRequestTable", index = 2)]
    #[derive(
        Clone,
        Debug,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct HashRequest {
        #[primary_key]
        pub id: u64,
        pub key: u32,
        pub provider: AccountNumber,
        pub path: Vec<u32>,
        pub hash: String,
        pub public_key: String,
        pub requested_block: u32,
        pub signature: String,
        pub complete: bool,
    }
    impl HashRequest {
        #[secondary_key(1)]
        fn by_pending(&self) -> (AccountNumber, bool, u64) {
            (self.provider, self.complete, self.id)
        }
    }
    #[table(name = "PendingKeyTable", index = 3)]
    #[derive(
        Clone,
        Debug,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct PendingKey {
        #[primary_key]
        pub id: u32,
        pub provider: AccountNumber,
    }
    impl PendingKey {
        #[secondary_key(1)]
        fn by_provider(&self) -> (AccountNumber, u32) {
            (self.provider, self.id)
        }
    }
}
pub use tables::*;
fn must<T>(r: signing_core::Result<T>) -> T {
    r.unwrap_or_else(|e| abort_message(&e))
}
fn config() -> SigningConfig {
    SigningConfigTable::read()
        .get_index_pk()
        .get(&())
        .expect("Signing service not initialized")
}
/// THE REQUEST, SAID PROVABLY: a merkle event under this block's header,
/// kept as long as the merkle service keeps one. A provider's daemon signs
/// only what it is shown this event's proof for, in a block the producers
/// made final: so a node that invents a request gets nothing signed. (A
/// key request gets no event: what answers it is a public key, the same
/// whoever asks.)
///
/// The event is made from the request's row and from nothing else, so a
/// request said again (`sayAgain`) is said in the same bytes. `digest`:
/// the 32 bytes the row's `hash` writes, which the caller has read.
fn say(request: &HashRequest, digest: [u8; 32]) {
    psibase::services::merkle::Wrapper::call().emit(
        0,
        signing_core::request_key(request.id).to_vec(),
        signing_core::Requested {
            id: request.id,
            key: request.key,
            provider: request.provider.value,
            path: psio::pssz::BoundedList(request.path.clone()),
            digest,
            public_key: must(signing_core::public_bytes(&request.public_key)),
        }
        .packed(),
        signing_core::REQUEST_DAYS,
    );
}
/// The last block the chain says is final: what THE HEAD BLOCK's header
/// says, never the block an action runs in.
///
/// A node first tries a transaction in a block it starts for the try and
/// never makes, and a query runs in one too. With one producer such a
/// block names the head as final; with more it names block 0. An action
/// that read its own block's `commitNum` was therefore refused at that
/// first try on every chain with two producers, and its transaction never
/// reached a block. The head block is the same in a try, in a query and
/// in the block that is made, so the snapshot (`query`) and these checks
/// say one thing.
fn last_final() -> BlockNum {
    psibase::services::transact::Wrapper::call()
        .headBlock()
        .commitNum
}
#[psibase::service(name = "signhash", tables = "tables")]
#[allow(non_snake_case)]
pub mod service {
    use super::*;
    #[action]
    fn init(deployment: String, providers: Vec<AccountNumber>) {
        assert_eq!(
            get_sender(),
            Wrapper::SERVICE,
            "Signing initialization authority"
        );
        assert!(
            SigningConfigTable::read().get_index_pk().get(&()).is_none(),
            "Signing service already initialized"
        );
        assert!(
            deployment.len() == 64 && deployment.bytes().all(|b| b.is_ascii_hexdigit()),
            "Deployment identity must be 32-byte hex"
        );
        assert!(
            !providers.is_empty() && providers.len() <= 32,
            "Provider limit"
        );
        let mut distinct = providers.clone();
        distinct.sort_by_key(|a| a.value);
        distinct.dedup();
        assert_eq!(
            distinct.len(),
            providers.len(),
            "Duplicate signing provider"
        );
        SigningConfigTable::read_write()
            .put(&SigningConfig {
                deployment,
                providers,
                next_key: 1,
                next_request: 1,
            })
            .unwrap();
    }
    #[action]
    fn newKey(provider: AccountNumber) -> u32 {
        let mut c = config();
        assert!(c.providers.contains(&provider), "Unknown signing provider");
        let id = c.next_key;
        assert!(id < 1 << 31, "Key namespace exhausted");
        c.next_key += 1;
        KeyTable::read_write()
            .put(&Key {
                id,
                owner: get_sender(),
                provider,
                public_root: String::new(),
                requested_block: psibase::services::transact::Wrapper::call()
                    .currentBlock()
                    .blockNum,
                published_block: 0,
            })
            .unwrap();
        PendingKeyTable::read_write()
            .put(&PendingKey { id, provider })
            .unwrap();
        SigningConfigTable::read_write().put(&c).unwrap();
        id
    }
    #[action]
    fn publishKey(key: u32, public_root: String) {
        let mut k = KeyTable::read()
            .get_index_pk()
            .get(&key)
            .expect("Unknown signing key");
        assert_eq!(
            get_sender(),
            k.provider,
            "Key publication requires designated provider"
        );
        assert!(k.public_root.is_empty(), "Public key is immutable");
        assert!(
            last_final() >= k.requested_block,
            "Key request is not final"
        );
        must(signing_core::child_public(&public_root, &[]));
        k.public_root = public_root;
        k.published_block = psibase::services::transact::Wrapper::call()
            .currentBlock()
            .blockNum;
        KeyTable::read_write().put(&k).unwrap();
        if let Some(p) = PendingKeyTable::read().get_index_pk().get(&key) {
            PendingKeyTable::read_write().remove(&p);
        }
    }
    #[action]
    fn requestHash(key: u32, path: Vec<u32>, hash: String) -> u64 {
        let k = KeyTable::read()
            .get_index_pk()
            .get(&key)
            .expect("Unknown signing key");
        assert_eq!(
            get_sender(),
            k.owner,
            "Only key owner may request signatures"
        );
        assert!(!k.public_root.is_empty(), "Public key is not ready");
        let digest = must(signing_core::valid_hash(&hash));
        let public_key = must(signing_core::child_public(&k.public_root, &path));
        let mut c = config();
        let id = c.next_request;
        c.next_request = c
            .next_request
            .checked_add(1)
            .expect("Signing request IDs exhausted");
        let row = HashRequest {
            id,
            key,
            provider: k.provider,
            path,
            hash,
            public_key,
            requested_block: psibase::services::transact::Wrapper::call()
                .currentBlock()
                .blockNum,
            signature: String::new(),
            complete: false,
        };
        say(&row, digest);
        HashRequestTable::read_write().put(&row).unwrap();
        SigningConfigTable::read_write().put(&c).unwrap();
        id
    }
    /// SAYS A WAITING REQUEST AGAIN (gofractally/psibase#2732): the same
    /// event, in this block. A request's proof is kept 30 days, and a
    /// daemon proves a request from the producers it has followed to and
    /// never from an earlier set. A request whose first event can no
    /// longer be proven to its provider (the days passed; the producers
    /// changed and no node kept the commits across the change) would wait
    /// for ever: said again, it is in a block the producers of today make
    /// final.
    ///
    /// Anyone may ask, and pays for the transaction as for any other.
    /// Only a request that is still waiting: one that is answered is never
    /// said again. Nothing is stored: the row stays as it was.
    #[action]
    fn sayAgain(request: u64) {
        let r = HashRequestTable::read()
            .get_index_pk()
            .get(&request)
            .expect("Unknown hash request");
        assert!(!r.complete, "Signing request is not waiting");
        say(&r, must(signing_core::valid_hash(&r.hash)));
    }
    #[action]
    fn publishSig(request: u64, signature: String) {
        let mut r = HashRequestTable::read()
            .get_index_pk()
            .get(&request)
            .expect("Unknown hash request");
        assert!(r.signature.is_empty(), "Signature already published");
        assert!(
            last_final() >= r.requested_block,
            "Signing request is not final"
        );
        must(signing_core::verify(&r.public_key, &r.hash, &signature));
        r.signature = signature;
        r.complete = true;
        HashRequestTable::read_write().put(&r).unwrap();
    }
    #[action]
    fn getKey(key: u32) -> Key {
        KeyTable::read()
            .get_index_pk()
            .get(&key)
            .expect("Unknown signing key")
    }
    /// A request, or none. For another app's query service, which cannot
    /// open this service's tables: it asks.
    #[action]
    fn findRequest(request: u64) -> Option<HashRequest> {
        HashRequestTable::read().get_index_pk().get(&request)
    }
    #[action]
    fn getRequest(request: u64) -> HashRequest {
        HashRequestTable::read()
            .get_index_pk()
            .get(&request)
            .expect("Unknown hash request")
    }
}

#[cfg(test)]
mod tests;
