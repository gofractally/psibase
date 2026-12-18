//! The `producers` service: the candidates, the changes of the producers
//! and of the form of finality, and the auth service of the producers'
//! accounts. The Rust form of `../../src/Producers.cpp`: the same tables,
//! rows, order of checks and texts. Privileged: it writes the status row.

#[psibase::service_tables]
pub mod tables {
    use psibase::*;

    #[table(name = "CandidateInfoTable", index = 0)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct CandidateInfo {
        pub account: AccountNumber,
        pub endpoint: String,
        pub claim: Claim,
        pub finality: Option<Claim>,
        pub proven: bool,
    }
    impl CandidateInfo {
        #[primary_key]
        fn pk(&self) -> AccountNumber {
            self.account
        }
    }

    #[table(name = "ProdsConfigTable", index = 1)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct ProdsConfig {
        pub maxProds: u8,
    }
    impl ProdsConfig {
        #[primary_key]
        fn pk(&self) {}
    }

    #[table(name = "FinalityKeyTable", index = 2)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct FinalityKeyRow {
        pub key: Checksum256,
        pub account: AccountNumber,
    }
    impl FinalityKeyRow {
        #[primary_key]
        fn pk(&self) -> Checksum256 {
            self.key
        }
    }
}

#[allow(non_snake_case, unused_variables)]
#[psibase::service(name = "producers", tables = "tables")]
pub mod service {
    use crate::tables::*;
    use psibase::services::accounts::{self, NewAccountMode};
    use psibase::services::transact::auth_interface::{AuthWrapper, OWNER_FLAG};
    use psibase::services::transact::ServiceMethod;
    use psibase::services::{verify_bls, verify_k1};
    use psibase::*;

    const DEFAULT_MAX_PRODS: u8 = 13;
    // Nothing proves or checks finality by one aggregated signature yet
    const AGGREGATE_FINALITY_ENABLED: bool = false;
    const WEAK: AccountNumber = account!("producers+2");
    const STRONG: AccountNumber = account!("producers+3");
    const ACCOUNTS: AccountNumber = account!("accounts");
    const AUTH_DELEGATE: AccountNumber = account!("auth-delg");
    const CANDIDATE_KEY_TAG: &[u8] = b"psibase:candidate-key:v1";
    const SENDER_IS_NOT_THE_SERVICE: &str = "sender must match service account";
    const PENDING: &str = "a change of consensus is pending";

    fn check(condition: bool, message: &str) {
        if !condition {
            abort_message(message)
        }
    }

    fn no_claim(claim: &Claim) -> bool {
        *claim == Claim::default()
    }

    fn native(mode: KvMode) -> KvHandle {
        KvHandle::new(DbId::Native, &[], mode)
    }

    fn status_row(native: &KvHandle) -> Option<StatusRow> {
        kv_get::<StatusRow, _>(native, &status_key()).unwrap()
    }

    fn get_status() -> StatusRow {
        status_row(&native(KvMode::Read)).unwrap()
    }

    fn code_row(service: AccountNumber) -> Option<CodeRow> {
        kv_get::<CodeRow, _>(&native(KvMode::Read), &code_key(service)).unwrap()
    }

    fn producers_of(data: &ConsensusData) -> &Vec<Producer> {
        match data {
            ConsensusData::CftConsensus(c) => &c.producers,
            ConsensusData::BftConsensus(c) => &c.producers,
        }
    }

    fn with_producers(data: &ConsensusData, producers: Vec<Producer>) -> ConsensusData {
        match data {
            ConsensusData::CftConsensus(_) => {
                ConsensusData::CftConsensus(CftConsensus { producers })
            }
            ConsensusData::BftConsensus(_) => {
                ConsensusData::BftConsensus(BftConsensus { producers })
            }
        }
    }

    fn current_producers() -> Vec<Producer> {
        producers_of(&get_status().consensus.current.data).clone()
    }

    fn next_producers() -> Vec<Producer> {
        match get_status().consensus.next {
            Some(next) => producers_of(&next.consensus.data).clone(),
            None => Vec::new(),
        }
    }

    fn threshold_of(data: &ConsensusData, account: AccountNumber) -> usize {
        match data {
            ConsensusData::CftConsensus(c) => {
                if account == WEAK {
                    1
                } else {
                    c.producers.len() / 2 + 1
                }
            }
            ConsensusData::BftConsensus(c) => {
                if account == WEAK {
                    (c.producers.len() + 2) / 3
                } else {
                    c.producers.len() * 2 / 3 + 1
                }
            }
        }
    }

    fn count_overlapping(producers: &[AccountNumber], authorizers: &[AccountNumber]) -> usize {
        producers.iter().filter(|p| authorizers.contains(p)).count()
    }

    // Whether two of the claims are the same one
    fn has_duplicate(mut keys: Vec<Claim>) -> bool {
        keys.sort_by(|a, b| (a.service.value, &a.rawData).cmp(&(b.service.value, &b.rawData)));
        keys.windows(2).any(|pair| pair[0] == pair[1])
    }

    #[action]
    fn init() {
        check(get_sender() == get_service(), SENDER_IS_NOT_THE_SERVICE);

        let producers = current_producers();
        check(!producers.is_empty(), "no producers");

        for prod in producers {
            accounts::Wrapper::call_from(ACCOUNTS).newAccount(
                prod.name,
                AUTH_DELEGATE,
                NewAccountMode::RequireNew,
            );
        }
    }

    // Verifies that all the auth services have the correct flags set
    fn check_verify_services(producers: &[Producer], aggregate_finality: Option<AccountNumber>) {
        let mut accounts: Vec<AccountNumber> = Vec::new();
        for prod in producers {
            if !no_claim(&prod.auth) {
                accounts.push(prod.auth.service);
            }
            if let Some(finality) = &prod.finality {
                accounts.push(finality.service);
            }
        }
        if let Some(service) = aggregate_finality {
            accounts.push(service);
        }
        accounts.sort_by_key(|account| account.value);
        accounts.dedup();
        for account in accounts {
            let Some(code) = code_row(account) else {
                abort_message(&format!("Unknown service account: {}", account))
            };
            if code.flags & CodeRow::IS_VERIFY == 0 {
                abort_message(&format!(
                    "Service account {} cannot be used for block production",
                    account
                ));
            }
        }
    }

    // The finality keys of a set of producers: a producer's finality key is
    // the one it registered; no two producers have the same one; where
    // finality is proved by one aggregated signature, every producer has
    // one, of the service that checks the proof.
    fn check_finality(producers: &[Producer], aggregate_finality: Option<AccountNumber>) {
        let candidates = CandidateInfoTable::read();
        let mut keys: Vec<Claim> = Vec::new();
        for prod in producers {
            if let Some(finality) = &prod.finality {
                let candidate = candidates.get_index_pk().get(&prod.name);
                if !candidate.is_some_and(|candidate| candidate.finality == prod.finality) {
                    abort_message(&format!(
                        "The finality key of {} is not the one it registered",
                        prod.name
                    ));
                }
                keys.push(finality.clone());
            }
            if let Some(service) = aggregate_finality {
                if !prod
                    .finality
                    .as_ref()
                    .is_some_and(|finality| finality.service == service)
                {
                    abort_message(&format!(
                        "Producer {} has no finality key of {}",
                        prod.name, service
                    ));
                }
            }
        }
        check(
            !has_duplicate(keys),
            "Two producers have the same finality key",
        );
    }

    // The keys producers sign blocks with: a producer with a key is a
    // producer of the current consensus with that same key, or a
    // registered candidate whose proven key it is; no two producers have
    // the same key. While the consensus in force has no producers (the
    // chain's first block) the producers are taken as they are given.
    fn check_keys(producers: &[Producer], current: &Consensus) {
        let in_force = producers_of(&current.data);
        let first = in_force.is_empty();
        let candidates = CandidateInfoTable::read();
        let mut keys: Vec<Claim> = Vec::new();
        for prod in producers {
            if no_claim(&prod.auth) {
                continue;
            }
            keys.push(prod.auth.clone());
            if first {
                continue;
            }
            if in_force
                .iter()
                .any(|p| p.name == prod.name && p.auth == prod.auth)
            {
                continue;
            }
            let candidate = candidates.get_index_pk().get(&prod.name);
            if !candidate.is_some_and(|candidate| candidate.proven && candidate.claim == prod.auth)
            {
                abort_message(&format!(
                    "The key of {} is not one it registered with a proof",
                    prod.name
                ));
            }
        }
        check(!has_duplicate(keys), "Two producers have the same key");
    }

    fn change_made_in_this_block(status: &StatusRow) -> bool {
        status
            .consensus
            .next
            .as_ref()
            .is_some_and(|next| next.blockNum == status.current.blockNum)
    }

    // The rules of the node for a change of consensus, as far as a service
    // can see them: one change at a time; a change is of the producers or
    // of the verify services, not both; every claim names a verify service
    // that the current consensus has. The chain's first block is held to
    // none but the first.
    fn check_change(status: &StatusRow, producers: &[Producer]) {
        check(
            status.consensus.next.is_none() || change_made_in_this_block(status),
            PENDING,
        );
        let current = &status.consensus.current;
        if producers_of(&current.data).is_empty() {
            return;
        }
        if let Some(next) = &status.consensus.next {
            let asked = &next.consensus;
            check(
                asked.services == current.services && asked.wasmConfig == current.wasmConfig,
                "a change of consensus changes the producers or the verify services, not both",
            );
        }
        let has = |claim: &Claim| {
            no_claim(claim)
                || current
                    .services
                    .iter()
                    .any(|service| service.codeNum == claim.service)
        };
        for prod in producers {
            check(
                has(&prod.auth) && prod.finality.as_ref().is_none_or(|finality| has(finality)),
                "a producer's claim names a verify service the chain does not have yet",
            );
        }
    }

    // What a change of consensus made in this block starts from: the
    // change already made in this block, if there is one, or else the
    // current consensus.
    fn pending_or_current(status: &StatusRow) -> &Consensus {
        match &status.consensus.next {
            Some(next) if next.blockNum == status.current.blockNum => &next.consensus,
            _ => &status.consensus.current,
        }
    }

    fn max_prods() -> u8 {
        ProdsConfigTable::read_write()
            .get_index_pk()
            .get(&())
            .map_or(DEFAULT_MAX_PRODS, |config| config.maxProds)
    }

    fn check_count(producers: &[Producer], max: u8) {
        check(!producers.is_empty(), "There must be at least one producer");
        if producers.len() > max as usize {
            abort_message(&format!("Maximum producers ({}) exceeded", max));
        }
    }

    fn set_next(
        native: &KvHandle,
        mut status: StatusRow,
        data: ConsensusData,
        aggregate_finality: Option<AccountNumber>,
    ) {
        status.consensus.next = Some(PendingConsensus {
            consensus: Consensus {
                data,
                services: status.consensus.current.services.clone(),
                wasmConfig: status.consensus.current.wasmConfig.clone(),
                aggregateFinality: aggregate_finality,
            },
            blockNum: status.current.blockNum,
        });
        kv_put(native, &status_key(), &status);
    }

    #[action]
    fn setConsensus(consensus: ConsensusData) {
        check(get_sender() == get_service(), SENDER_IS_NOT_THE_SERVICE);
        let native = native(KvMode::ReadWrite);
        let status = status_row(&native);

        let producers = producers_of(&consensus);
        check_count(producers, max_prods());
        check_verify_services(producers, None);
        let Some(status) = status else {
            abort_message("Missing status row")
        };
        check_change(&status, producers);
        let aggregate_finality = pending_or_current(&status).aggregateFinality;
        check(
            aggregate_finality.is_none() || matches!(consensus, ConsensusData::BftConsensus(_)),
            "Finality by one aggregated signature needs BFT consensus",
        );
        check_finality(producers, aggregate_finality);
        check_keys(producers, &status.consensus.current);
        set_next(&native, status, consensus, aggregate_finality);
    }

    // Asks for the producers `prods`, with the algorithm of `from` (the
    // current consensus, or the change this block already asked for).
    fn put_producers(status: StatusRow, from: ConsensusData, prods: Vec<Producer>, max: u8) {
        check_count(&prods, max);
        check_verify_services(&prods, None);
        check_change(&status, &prods);
        let aggregate_finality = pending_or_current(&status).aggregateFinality;
        check_finality(&prods, aggregate_finality);
        check_keys(&prods, &status.consensus.current);
        let data = with_producers(&from, prods);
        set_next(&native(KvMode::ReadWrite), status, data, aggregate_finality);
    }

    fn status_to_change() -> StatusRow {
        match status_row(&native(KvMode::ReadWrite)) {
            Some(status) => status,
            None => abort_message("Missing status row"),
        }
    }

    #[action]
    fn setProducers(producers: Vec<Producer>) {
        check(get_sender() == get_service(), SENDER_IS_NOT_THE_SERVICE);
        let status = status_to_change();
        let from = status.consensus.current.data.clone();
        put_producers(status, from, producers, max_prods());
    }

    // The producers a change made by addProducer or removeProducer starts
    // from: those of the current consensus, or of the change this block
    // already asked for. A change announced by an earlier block is
    // pending, and nothing is added to it or taken from it.
    fn producers_to_change(status: &StatusRow) -> Vec<Producer> {
        check(
            status.consensus.next.is_none() || change_made_in_this_block(status),
            PENDING,
        );
        producers_of(&pending_or_current(status).data).clone()
    }

    #[action]
    fn addProducer(name: AccountNumber) {
        check(get_sender() == get_service(), SENDER_IS_NOT_THE_SERVICE);
        let status = status_to_change();
        let mut prods = producers_to_change(&status);
        let Some(candidate) = CandidateInfoTable::read().get_index_pk().get(&name) else {
            abort_message(&format!("{} is not a registered candidate", name))
        };
        // (A candidate's key is stored only with its proof checked.)
        if !(candidate.proven || no_claim(&candidate.claim)) {
            abort_message(&format!("{} has not proven its key", name));
        }
        let prod = Producer {
            name,
            auth: candidate.claim,
            finality: candidate.finality,
        };
        match prods.iter_mut().find(|p| p.name == name) {
            Some(existing) => {
                if *existing == prod {
                    abort_message(&format!(
                        "{} is already a producer, with the keys it has registered",
                        name
                    ));
                }
                *existing = prod;
            }
            None => prods.push(prod),
        }
        let from = pending_or_current(&status).data.clone();
        put_producers(status, from, prods, max_prods());
    }

    #[action]
    fn removeProducer(name: AccountNumber) {
        check(get_sender() == get_service(), SENDER_IS_NOT_THE_SERVICE);
        let status = status_to_change();
        let mut prods = producers_to_change(&status);
        let before = prods.len();
        prods.retain(|p| p.name != name);
        if prods.len() == before {
            abort_message(&format!("{} is not a producer", name));
        }
        check(!prods.is_empty(), "The last producer cannot be removed");
        let from = pending_or_current(&status).data.clone();
        put_producers(status, from, prods, max_prods());
    }

    #[action]
    fn setFinality(service: Option<AccountNumber>) {
        check(get_sender() == get_service(), SENDER_IS_NOT_THE_SERVICE);
        let native = native(KvMode::ReadWrite);
        let Some(status) = status_row(&native) else {
            abort_message("Missing status row")
        };
        check(
            status.consensus.next.is_none() || change_made_in_this_block(&status),
            PENDING,
        );
        let next = pending_or_current(&status).clone();
        if service.is_some() {
            check(
                AGGREGATE_FINALITY_ENABLED,
                "Finality by one aggregated signature cannot be chosen yet: no node proves or checks it",
            );
            check(
                matches!(next.data, ConsensusData::BftConsensus(_)),
                "Finality by one aggregated signature needs BFT consensus",
            );
        }
        check_verify_services(producers_of(&next.data), service);
        check_finality(producers_of(&next.data), service);
        set_next(&native, status, next.data, service);
    }

    fn candidate_key_digest(account: AccountNumber, claim: &Claim) -> Checksum256 {
        let mut bytes = CANDIDATE_KEY_TAG.to_vec();
        bytes.extend_from_slice(&account.value.to_le_bytes());
        bytes.extend_from_slice(&psio::to_pssz(claim));
        sha256(&bytes)
    }

    fn check_is_verify(service: AccountNumber) {
        if !code_row(service).is_some_and(|code| code.flags & CodeRow::IS_VERIFY != 0) {
            abort_message(&format!(
                "Service account {} cannot be used for block production",
                service
            ));
        }
    }

    #[action]
    fn regCandidate(endpoint: String, claim: Claim, proof: Vec<u8>) {
        let sender = get_sender();
        let table = CandidateInfoTable::read_write();
        let existing = table.get_index_pk().get(&sender);
        // The finality key is registered apart (regFinality) and stays.
        let finality = existing.as_ref().and_then(|row| row.finality.clone());
        let proven;
        if no_claim(&claim) {
            // No key: nothing to prove, and nothing is proven.
            check(
                proof.is_empty(),
                "A candidate with no key has nothing to prove",
            );
            proven = false;
        } else if existing
            .as_ref()
            .is_some_and(|row| row.proven && row.claim == claim)
        {
            // The key it has proven already: another endpoint.
            proven = true;
        } else {
            check_is_verify(claim.service);
            // The proof that the account holds the key: the key's signature
            // of a digest made here, for this account and this claim. The
            // verify service aborts if it is not one.
            verify_k1::Wrapper::call_to(claim.service).verifySys(
                candidate_key_digest(sender, &claim),
                claim.clone(),
                proof,
            );
            proven = true;
        }
        table
            .put(&CandidateInfo {
                account: sender,
                endpoint,
                claim,
                finality,
                proven,
            })
            .unwrap();
    }

    fn finality_key_id(claim: &Claim) -> Checksum256 {
        sha256(&psio::to_pssz(claim))
    }

    #[action]
    fn regFinality(finality: Option<Claim>, proof: Vec<u8>) {
        let sender = get_sender();
        let table = CandidateInfoTable::read_write();
        let keys = FinalityKeyTable::read_write();
        let Some(mut candidate) = table.get_index_pk().get(&sender) else {
            abort_message("Not a registered candidate")
        };
        if candidate.finality == finality {
            return;
        }

        if let Some(finality) = &finality {
            check_is_verify(finality.service);
            // One holder for a key. (The sender's own key is not found
            // here: registering it again returned above.)
            let id = finality_key_id(finality);
            if let Some(holder) = keys.get_index_pk().get(&id) {
                abort_message(&format!(
                    "Finality key already registered by {}",
                    holder.account
                ));
            }
            // Nor a key that the consensus still names for another account
            for set in [current_producers(), next_producers()] {
                for prod in set {
                    if prod.name != sender && prod.finality.as_ref() == Some(finality) {
                        abort_message(&format!(
                            "Finality key is still the key of producer {}",
                            prod.name
                        ));
                    }
                }
            }
            // The proof of possession, made for this account. The service
            // aborts if it is not one.
            verify_bls::Wrapper::call_to(finality.service).verifyPop(
                sender,
                finality.rawData.clone(),
                proof,
            );
            keys.put(&FinalityKeyRow {
                key: id,
                account: sender,
            })
            .unwrap();
        }
        if let Some(old) = &candidate.finality {
            keys.erase(&finality_key_id(old));
        }
        candidate.finality = finality;
        table.put(&candidate).unwrap();
    }

    #[action]
    fn unregCand() {
        let sender = get_sender();

        check(
            !current_producers().iter().any(|p| p.name == sender),
            "Cannot unregister: account is an active producer",
        );
        check(
            !next_producers().iter().any(|p| p.name == sender),
            "Cannot unregister: account is scheduled to become a producer",
        );

        let table = CandidateInfoTable::read_write();
        // Its finality key is free for another account
        if let Some(finality) = table
            .get_index_pk()
            .get(&sender)
            .and_then(|candidate| candidate.finality)
        {
            FinalityKeyTable::read_write().erase(&finality_key_id(&finality));
        }
        table.erase(&sender);
    }

    #[action]
    fn getCandidate(account: AccountNumber) -> Option<CandidateInfo> {
        CandidateInfoTable::read().get_index_pk().get(&account)
    }

    fn producer_names() -> Vec<AccountNumber> {
        current_producers().into_iter().map(|p| p.name).collect()
    }

    #[action]
    fn getProducers() -> Vec<AccountNumber> {
        producer_names()
    }

    #[action]
    fn setMaxProds(maxProds: u8) {
        check(get_sender() == get_service(), SENDER_IS_NOT_THE_SERVICE);
        ProdsConfigTable::read_write()
            .put(&ProdsConfig { maxProds })
            .unwrap();
    }

    #[action]
    fn getMaxProds() -> u8 {
        max_prods()
    }

    fn threshold(account: AccountNumber) -> u32 {
        check(account == WEAK || account == STRONG, "Invalid account");
        threshold_of(&get_status().consensus.current.data, account) as u32
    }

    fn anti_threshold(account: AccountNumber) -> u32 {
        let producers = current_producers().len() as u32;
        producers.wrapping_sub(threshold(account)).wrapping_add(1)
    }

    #[action]
    fn getThreshold(account: AccountNumber) -> u32 {
        threshold(account)
    }

    #[action]
    fn antiThreshold(account: AccountNumber) -> u32 {
        anti_threshold(account)
    }

    // Whether checkAuthSys is asking the producers' accounts. The question
    // can come back to this service (a producer's account whose authority
    // ends at the producers): it is answered "no" while this is set.
    static mut ASKING_PRODUCERS: bool = false;

    // The producers' authority over a transaction is proven by the
    // producers' ACCOUNTS (gofractally/psibase#2536). Each producer of the
    // consensus in force is asked through its own account's auth service,
    // with the transaction's claims, as transact asks the auth service of
    // any sender; those that say yes are counted against the threshold of
    // `sender` (one of the two accounts of the producers).
    //
    // - A key that signs blocks signs nothing else: a producer's claim
    //   (`Producer::auth`) is not looked at, and neither is its absence
    //   (gofractally/psibase#2538).
    // - A producer whose name is no account's is not counted.
    // - Asking stops when the threshold is met.
    // - Asked while it is asking (a producer's account that is itself the
    //   producers'), this service says no. Any other chain of accounts
    //   that does not end is cut by the chain's limit of nested calls.
    // - A change of the producers that is pending changes nothing here.
    //
    // While the chain has no producers (its first block) nothing is needed.
    #[action]
    fn checkAuthSys(
        flags: u32,
        sender: AccountNumber,
        action: ServiceMethod,
        claims: Vec<Claim>,
    ) -> bool {
        if unsafe { ASKING_PRODUCERS } {
            return false;
        }

        let producers = current_producers();
        if producers.is_empty() {
            return true;
        }
        let needed = threshold(sender) as usize;

        unsafe { ASKING_PRODUCERS = true };
        let mut agreeing = 0;
        {
            let _reentry = recurse();
            for prod in &producers {
                let Some(account) = accounts::Wrapper::call().getAccount(prod.name) else {
                    continue;
                };
                // THE QUESTION KEEPS ITS LEVEL (gofractally/psibase#2593): a
                // producer is asked as the transaction service asks an
                // account. As an owner: its owner (its manager, where it
                // set none). As a manager: its manager; only after its no,
                // its owner, if it set one, as an owner.
                let ask = |auth: AccountNumber, flags: u32| {
                    AuthWrapper::call_to(auth).checkAuthSys(
                        flags,
                        prod.name,
                        action.clone(),
                        claims.clone(),
                    )
                };
                let agrees = if flags & OWNER_FLAG != 0 {
                    let owner = accounts::Wrapper::call().getOwnerRow(prod.name);
                    ask(owner.unwrap_or(account.authService), flags)
                } else if ask(account.authService, flags) {
                    true
                } else {
                    match accounts::Wrapper::call().getOwnerRow(prod.name) {
                        Some(owner) => ask(owner, flags | OWNER_FLAG),
                        None => false,
                    }
                };
                if agrees {
                    agreeing += 1;
                    if agreeing >= needed {
                        break;
                    }
                }
            }
        }
        unsafe { ASKING_PRODUCERS = false };
        agreeing >= needed
    }

    #[action]
    fn canAuthUserSys(user: AccountNumber) {
        check(
            user == STRONG || user == WEAK,
            "Can only authorize predefined accounts",
        );
    }

    #[action]
    fn getDlgsSys(sender: AccountNumber) -> Vec<AccountNumber> {
        producer_names()
    }

    #[action]
    fn isAuthSys(sender: AccountNumber, authorizers: Vec<AccountNumber>) -> bool {
        let producers = producer_names();
        let needed = if producers.is_empty() {
            0
        } else {
            threshold(sender) as usize
        };
        count_overlapping(&producers, &authorizers) >= needed
    }

    #[action]
    fn isRejectSys(sender: AccountNumber, rejecters: Vec<AccountNumber>) -> bool {
        let producers = producer_names();
        if producers.is_empty() {
            return false;
        }
        count_overlapping(&producers, &rejecters) >= anti_threshold(sender) as usize
    }
}
