#[cfg(test)]
mod tests {
    use psibase::services::accounts::{self, NewAccountMode, Wrapper as Accounts};
    use psibase::services::{auth_any, auth_delegate, producers};
    use psibase::{
        account, AccountNumber, Chain, Push, ServiceWrapper, SignedTransaction, Transaction,
    };

    #[psibase::test_case(packages("Credentials"))]
    fn package_installs(_chain: psibase::Chain) -> Result<(), psibase::Error> {
        Ok(())
    }

    /// The names a plugin or a page of the base system takes at its word:
    /// the accounts of the package BaseNames. Its block in the build file
    /// says, name by name, who takes it at its word.
    const HELD: [&str; 8] = [
        "config",
        "home",
        "explorer",
        "profiles",
        "branding",
        "packages",
        "supervisor",
        "invite",
    ];

    /// The shortest name the accounts service gives to an account that asks.
    const SHORTEST_GIVEN: usize = 8;

    const ORDINARY: AccountNumber = account!("alice");

    /// FAULT (gofractally/psibase#3442): a chain of the smallest set on
    /// which one of these names is free. A plugin lets a caller through
    /// unasked by the NAME of its account, and a page hands its tab to a
    /// name: whoever registers the name has the right. So each of them is
    /// an account from the boot on, the network's own (its auth service is
    /// auth-delg, and auth-delg names `root` its owner), and stays so
    /// whichever way another account asks for it.
    ///
    /// A name of 8 characters or more is refused because it is taken. A
    /// shorter one is refused before that, by the length rule; it is held
    /// all the same, so that a way past the length rule finds it taken.
    #[test]
    fn the_smallest_chain_holds_the_names_the_base_takes_at_its_word() {
        let chain = Chain::new();
        chain
            .boot_with(&Chain::test_registry(), &["Minimal".to_string()])
            .unwrap();
        chain.new_account(ORDINARY).unwrap();

        let is_the_networks = |name: AccountNumber| {
            let made = accounts::Wrapper::push(&chain).exists(name).get().unwrap();
            let auth = made.then(|| {
                accounts::Wrapper::push(&chain)
                    .getAuthOf(name)
                    .get()
                    .unwrap()
            });
            let owner = auth_delegate::Wrapper::push(&chain)
                .getOwner(name)
                .get()
                .unwrap();
            (made, auth, owner)
        };
        let held = (true, Some(auth_delegate::SERVICE), Some(producers::ROOT));
        let ask = |name: AccountNumber, mode: NewAccountMode| {
            accounts::Wrapper::push_from(&chain, ORDINARY).newAccount(name, auth_any::SERVICE, mode)
        };

        for spelled in HELD {
            let name: AccountNumber = spelled.parse().unwrap();
            assert_eq!(
                is_the_networks(name),
                held,
                "{spelled}: (an account, its auth service, its owner by auth-delg)"
            );

            if spelled.len() >= SHORTEST_GIVEN {
                ask(name, NewAccountMode::RequireNew)
                    .match_error("account already exists")
                    .unwrap();
                chain.start_block();
                assert_eq!(
                    ask(name, NewAccountMode::KeepExisting).get().unwrap(),
                    false,
                    "{spelled}"
                );
            } else {
                for mode in [NewAccountMode::RequireNew, NewAccountMode::KeepExisting] {
                    ask(name, mode)
                        .match_error("account name must be at least 8 characters")
                        .unwrap();
                    chain.start_block();
                }
            }
            chain.start_block();
            assert_eq!(
                is_the_networks(name),
                held,
                "{spelled}, after it was asked for"
            );
        }
    }

    /// The accounts of the billing service, of the wallet and of Nft.
    const LEFT_OUT: [&str; 3] = ["vserver", "tokens", "nft"];

    /// FAULT: the smallest set installing the billing service or the
    /// wallet again, by a line of its own or by a line of a package it
    /// names (a plugin that imports the billing plugin brings the package
    /// with it: the transaction plugin's and auth-sig's did). A chain of
    /// the smallest set has no account of these names, and an ordinary
    /// account's action is taken on it all the same: nothing is billed,
    /// and nothing is asked of a service that is not there.
    #[test]
    fn the_smallest_chain_has_no_billing_service_and_no_wallet() {
        let chain = Chain::new();
        chain
            .boot_with(&Chain::test_registry(), &["Minimal".to_string()])
            .unwrap();
        chain.new_account(ORDINARY).unwrap();

        for spelled in LEFT_OUT {
            let name: AccountNumber = spelled.parse().unwrap();
            assert!(
                !accounts::Wrapper::push(&chain).exists(name).get().unwrap(),
                "{spelled} is an account of a chain of the smallest set"
            );
        }

        let made = accounts::Wrapper::push_from(&chain, ORDINARY).newAccount(
            account!("ordinary2"),
            auth_any::SERVICE,
            NewAccountMode::RequireNew,
        );
        assert_eq!(made.get().unwrap(), true, "an ordinary account's action");
    }

    // A NAME GIVES NO RIGHT TO PREAPPROVE (gofractally/psibase#3441), on a
    // chain booted from packages, so against the `accounts` service a
    // chain runs. It is here because that service has no test crate in
    // Rust and this package names AccountsService among its dependencies;
    // the service's own test of the same is
    // packages/system/Accounts/test/src/Accounts-names-test.cpp.
    //
    // `preapproveAcc` frees a name from the rules `newAccount` holds an
    // ordinary name to (eight characters at least). FAULT: it took the call
    // from a sender NAMED `namemarket` as well as from the service itself,
    // and no package makes that account: it has ten characters, so
    // `newAccount` gives it to whoever asks first, and its holder made any
    // ordinary name of any length in two actions of one transaction.
    #[psibase::test_case(packages("Credentials"))]
    fn accounts_gives_no_short_name_through_an_account_named_namemarket(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let auth_any = account!("auth-any");
        let market = account!("namemarket");
        let short = account!("qzx");
        // An ordinary account: no package's, and nobody's but its own
        let alice = account!("alice");
        chain.new_account(alice)?;
        let new = |sender: AccountNumber, name: AccountNumber| {
            Accounts::push_from(&chain, sender).newAccount(
                name,
                auth_any,
                NewAccountMode::RequireNew,
            )
        };

        // It is refused a name of three characters
        assert_eq!(
            new(alice, short).trace.error_text().as_deref(),
            Some("account name must be at least 8 characters: qzx")
        );
        // and is given `namemarket`, as it is given any free name of ten
        assert!(new(alice, market).get()?);

        // The holder of that name preapproves nothing, so the short name
        // is not made by the action after it either
        let mut trx = Transaction {
            tapos: Default::default(),
            actions: vec![
                Accounts::pack_from(market).preapproveAcc(short),
                Accounts::pack_from(market).newAccount(short, auth_any, NewAccountMode::RequireNew),
            ],
            claims: vec![],
        };
        chain.fill_tapos(&mut trx, 2);
        let trace = chain.push(&SignedTransaction {
            transaction: psio::pssz::Nested::new(&trx).unwrap(),
            proofs: vec![],
            subjectiveData: None,
        });
        chain.start_block();
        // (one assertion, so that a failure says both: how the transaction
        // ended, and whether the short name has an account)
        let made = Accounts::push_from(&chain, alice).exists(short).get()?;
        assert_eq!(
            (trace.error_text().as_deref(), made),
            (Some("unauthorized"), false),
            "preapproveAcc and newAccount of a short name, as the account `namemarket`"
        );
        Ok(())
    }

    use p256::ecdsa::{signature::hazmat::PrehashSigner, Signature, SigningKey};
    use psibase::services::{db, setcode, transact};
    use psibase::{
        Action, ActionTrace, Checksum256, Claim, CodeRow, InnerTraceEnum, MethodNumber, StatusRow,
        TransactionTrace, VERIFY_BR1, VERIFY_R1,
    };

    const CRED_SYS: AccountNumber = crate::CRED_SYS;
    const ISSUER: AccountNumber = accounts::SERVICE;
    const SAYS_YES: AccountNumber = account!("says-yes");
    const NOT_THE_VERIFIERS_CODE: &str = "Claim must name the code of the credential's verifier";
    const ONE_CHECK: u64 = 2_000_000_000;

    /// Keep in step with this text:
    ///
    /// ```text
    /// (module
    ///   (import "env" "setRetval" (func $setRetval (param i32 i32)))
    ///   (memory (export "memory") 1)
    ///   (data (i32.const 0) "\01")
    ///   (func (export "start") (param i64))
    ///   (func (export "called") (param i64 i64 i64 i32 i32)
    ///     (call $setRetval (i32.const 0) (i32.const 1)))
    ///   (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024)))
    /// ```
    const SAYS_YES_WASM: &[u8] = b"\0asm\x01\0\0\0\
        \x01\x17\x04\x60\x02\x7f\x7f\0\x60\x01\x7e\0\x60\x05\x7e\x7e\x7e\x7f\x7f\0\x60\x01\x7f\x01\x7f\
        \x02\x11\x01\x03env\x09setRetval\0\0\
        \x03\x04\x03\x01\x02\x03\
        \x05\x03\x01\0\x01\
        \x07\x2b\x04\x06memory\x02\0\x05start\0\x01\x06called\0\x02\x0dpsibase_alloc\0\x03\
        \x0a\x13\x03\x02\0\x0b\x08\0\x41\0\x41\x01\x10\0\x0b\x05\0\x41\x80\x08\x0b\
        \x0b\x07\x01\0\x41\0\x0b\x01\x01";

    fn key(seed: u8) -> (SigningKey, Vec<u8>) {
        let signing = SigningKey::from_slice(&[seed; 32]).unwrap();
        let mut public = vec![
            0x30, 0x39, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06,
            0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x22, 0x00,
        ];
        public.extend_from_slice(signing.verifying_key().to_encoded_point(true).as_bytes());
        (signing, public)
    }

    fn signature(signing: &SigningKey, signed: &Checksum256) -> Vec<u8> {
        let signature: Signature = signing.sign_prehash(signed).unwrap();
        signature
            .normalize_s()
            .unwrap_or(signature)
            .to_bytes()
            .to_vec()
    }

    fn issue(chain: &Chain, key: &[u8], verifier: AccountNumber) -> psibase::ChainResult<u32> {
        crate::Wrapper::push_from(chain, ISSUER).issue(
            psibase::sha256(key),
            verifier,
            None,
            vec![MethodNumber::from("exists")],
        )
    }

    fn claim_naming_the_code_of(chain: &Chain, holder: AccountNumber, key: &[u8]) -> Claim {
        let code = chain
            .code_hash_of(holder)
            .unwrap_or_else(|| panic!("{holder} holds no code on this chain"));
        psibase::key_claim(&code, key)
    }

    fn budget_for_one_check(chain: &Chain) -> u16 {
        let head = chain.signing_head().expect("the chain has a block");
        let pair = psibase::claim_gas::Pair {
            limit: head.claimGasLimit,
            setup: head.claimGasSetup,
        };
        psibase::claim_gas::budget(pair, &[ONE_CHECK]).expect("the chain's limit covers one check")
    }

    fn push_claiming(
        chain: &Chain,
        action: Action,
        claim: Claim,
        prove: impl Fn(&Checksum256) -> Vec<u8>,
    ) -> TransactionTrace {
        chain.start_block();
        let mut transaction = Transaction {
            tapos: Default::default(),
            actions: vec![action],
            claims: vec![claim],
        };
        chain.fill_tapos(&mut transaction, 2);
        transaction.tapos.claimBudget = budget_for_one_check(chain);
        let packed = psio::to_pssz(&transaction);
        let proof = prove(&chain.signed_hash(&packed));
        let trace = chain.push(&SignedTransaction {
            transaction: psio::pssz::Nested::unchecked(packed),
            proofs: vec![proof.into()],
            subjectiveData: None,
        });
        chain.start_block();
        trace
    }

    fn use_credential(
        chain: &Chain,
        claim: Claim,
        prove: impl Fn(&Checksum256) -> Vec<u8>,
    ) -> TransactionTrace {
        push_claiming(
            chain,
            Accounts::pack_from(CRED_SYS).exists(ORDINARY),
            claim,
            prove,
        )
    }

    fn active_credential(
        chain: &Chain,
        claim: Claim,
        prove: impl Fn(&Checksum256) -> Vec<u8>,
    ) -> Vec<u8> {
        let trace = push_claiming(
            chain,
            crate::Wrapper::pack_from(ORDINARY).get_active(),
            claim,
            prove,
        );
        assert_eq!(
            trace.error_text(),
            None,
            "an ordinary account's transaction that asks which credential is active"
        );
        let answer = &trace.action_traces.last().unwrap().raw_retval;
        let returned: Vec<Vec<u8>> = if answer.is_empty() {
            Vec::new()
        } else {
            psio::from_pssz(answer).unwrap()
        };
        returned.into_iter().next().unwrap_or_default()
    }

    fn actions_in(trace: &TransactionTrace) -> Vec<(AccountNumber, AccountNumber, MethodNumber)> {
        fn walk(action: &ActionTrace, out: &mut Vec<(AccountNumber, AccountNumber, MethodNumber)>) {
            out.push((
                action.action.sender,
                action.action.service,
                action.action.method,
            ));
            for inner in &action.inner_traces {
                if let InnerTraceEnum::ActionTrace(below) = &inner.inner {
                    walk(below, out);
                }
            }
        }
        let mut out = Vec::new();
        for action in &trace.action_traces {
            walk(action, &mut out);
        }
        out
    }

    fn who_bills(chain: &Chain) -> AccountNumber {
        transact::Wrapper::push_from(chain, ORDINARY)
            .getBillingService()
            .get()
            .unwrap()
    }

    fn finish_blocks_until_no_change_of_consensus_waits(chain: &Chain) {
        for _ in 0..20 {
            let status = chain
                .kv_get::<StatusRow, _>(StatusRow::DB, &psibase::status_key())
                .unwrap()
                .expect("the chain's status");
            if status.consensus.next.is_none() {
                return;
            }
            chain.start_block();
        }
        panic!("a change of consensus did not end in 20 blocks");
    }

    #[psibase::test_case(packages("Credentials"))]
    fn a_claim_counts_where_it_names_the_code_of_the_verifier_the_key_was_issued_with_and_no_other(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        chain.new_account(ORDINARY)?;
        assert_ne!(
            chain.code_hash_of(VERIFY_R1),
            chain.code_hash_of(VERIFY_BR1),
            "the two verify services of a P-256 key hold two codes"
        );
        let (signing, public) = key(7);
        issue(&chain, &public, VERIFY_R1).get()?;
        let used_naming = |holder: AccountNumber| {
            use_credential(
                &chain,
                claim_naming_the_code_of(&chain, holder, &public),
                |signed| signature(&signing, signed),
            )
            .error_text()
        };

        assert_eq!(
            used_naming(VERIFY_R1),
            None,
            "a claim that names the code of verify-r1, which the key was issued with"
        );
        let other = used_naming(VERIFY_BR1);
        assert!(
            other
                .as_deref()
                .is_some_and(|text| text.contains(NOT_THE_VERIFIERS_CODE)),
            "a claim that names the code of verify-br1, for a key issued with verify-r1: {other:?}"
        );
        Ok(())
    }

    #[psibase::test_case(packages("Credentials"))]
    fn a_credential_is_issued_only_with_a_verify_service_of_this_chain(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        chain.new_account(ORDINARY)?;
        let (_, public) = key(7);
        for not_a_verifier in [auth_any::SERVICE, ORDINARY, account!("nosuchacct")] {
            issue(&chain, &public, not_a_verifier).match_error(&format!(
                "{not_a_verifier} is not a verify service of this chain"
            ))?;
        }
        issue(&chain, &public, VERIFY_R1).get()?;
        Ok(())
    }

    #[psibase::test_case(packages("Credentials"))]
    fn the_active_credential_is_found_only_by_a_claim_that_names_the_code_of_its_verifier(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        chain.new_account(ORDINARY)?;
        let (signing, public) = key(7);
        let id = issue(&chain, &public, VERIFY_R1).get()?;
        let active_naming = |holder: AccountNumber| {
            active_credential(
                &chain,
                claim_naming_the_code_of(&chain, holder, &public),
                |signed| signature(&signing, signed),
            )
        };

        assert_eq!(
            (active_naming(VERIFY_R1), active_naming(VERIFY_BR1)),
            (psio::to_pssz(&Some(id)), psio::to_pssz(&None::<u32>)),
            "the active credential by a claim that names (the code of verify-r1, which the key \
             was issued with; the code of verify-br1)"
        );
        Ok(())
    }

    #[psibase::test_case(packages("Credentials"))]
    fn a_key_of_a_type_the_kit_does_not_know_is_used_with_the_verify_service_it_was_issued_with(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        chain.new_account(ORDINARY)?;
        let key = b"a key of a type the kit's table of key types does not name".to_vec();
        assert_eq!(psibase::key_type(&key), None);
        chain.deploy_service_with_flags(SAYS_YES, SAYS_YES_WASM, CodeRow::IS_VERIFY)?;

        let id = issue(&chain, &key, SAYS_YES).get()?;
        let claim = claim_naming_the_code_of(&chain, SAYS_YES, &key);
        let proof = |_: &Checksum256| b"what the key's verify service takes".to_vec();
        assert_eq!(
            (
                use_credential(&chain, claim.clone(), proof).error_text(),
                active_credential(&chain, claim, proof)
            ),
            (None, psio::to_pssz(&Some(id))),
            "(the transaction the credential signed, the active credential by its claim)"
        );
        Ok(())
    }

    #[psibase::test_case(packages("Credentials"))]
    fn a_claim_stops_counting_when_the_keys_verifier_is_no_verify_service_any_more(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        chain.new_account(ORDINARY)?;
        let key = b"a key the test's verify service takes".to_vec();
        chain.deploy_service_with_flags(SAYS_YES, SAYS_YES_WASM, CodeRow::IS_VERIFY)?;
        let id = issue(&chain, &key, SAYS_YES).get()?;
        let claim = claim_naming_the_code_of(&chain, SAYS_YES, &key);
        let proof = |_: &Checksum256| b"what the key's verify service takes".to_vec();
        let used = || use_credential(&chain, claim.clone(), proof).error_text();
        let active = || active_credential(&chain, claim.clone(), proof);

        assert_eq!(
            (used(), active()),
            (None, psio::to_pssz(&Some(id))),
            "(the transaction the credential signed, the active credential) while the \
             verifier carries the flag"
        );

        finish_blocks_until_no_change_of_consensus_waits(&chain);
        setcode::Wrapper::push(&chain).setFlags(SAYS_YES, 0).get()?;
        assert_eq!(
            chain.code_hash_of(SAYS_YES),
            Some(claim.verifier),
            "the account holds the code it held"
        );

        let refused = used();
        assert!(
            refused
                .as_deref()
                .is_some_and(|text| text.contains(NOT_THE_VERIFIERS_CODE)),
            "the transaction the credential signed, the flag gone: {refused:?}"
        );
        assert_eq!(
            active(),
            psio::to_pssz(&None::<u32>),
            "the active credential, the flag gone"
        );
        Ok(())
    }

    #[test]
    fn a_credential_is_issued_used_and_consumed_on_a_chain_with_no_billing_token_or_nft_service(
    ) -> Result<(), psibase::Error> {
        let chain = Chain::new();
        chain
            .boot_with(
                &Chain::test_registry(),
                &["Minimal".to_string(), "Credentials".to_string()],
            )
            .unwrap();
        chain.new_account(ORDINARY)?;
        for spelled in LEFT_OUT {
            let name: AccountNumber = spelled.parse().unwrap();
            assert_eq!(
                (
                    Accounts::push(&chain).exists(name).get()?,
                    chain.code_hash_of(name)
                ),
                (false, None),
                "(whether `{spelled}` is an account, its code) on the smallest set and this package"
            );
        }
        assert_eq!(who_bills(&chain), AccountNumber::new(0), "who bills");

        let (signing, public) = key(7);
        let id = issue(&chain, &public, VERIFY_R1).get()?;
        let used = || {
            use_credential(
                &chain,
                claim_naming_the_code_of(&chain, VERIFY_R1, &public),
                |signed| signature(&signing, signed),
            )
        };
        let sent_by_this_service =
            |trace: &TransactionTrace| -> Vec<(AccountNumber, MethodNumber)> {
                actions_in(trace)
                    .into_iter()
                    .filter(|(sender, service, method)| {
                        *sender == crate::SERVICE
                            && (*service, *method) != (db::SERVICE, MethodNumber::from("open"))
                    })
                    .map(|(_, service, method)| (service, method))
                    .collect()
            };

        let signed = used();
        assert_eq!(
            signed.error_text(),
            None,
            "the transaction the credential signed"
        );
        assert!(
            actions_in(&signed).contains(&(
                transact::SERVICE,
                crate::SERVICE,
                MethodNumber::from("checkAuthSys")
            )),
            "the trace holds the check of the credential: {:?}",
            actions_in(&signed)
        );
        let consumed = crate::Wrapper::push_from(&chain, ISSUER).consume(id);
        consumed.get()?;
        assert_eq!(
            (
                sent_by_this_service(&signed),
                sent_by_this_service(&consumed.trace)
            ),
            (vec![], vec![]),
            "what this service sent besides opening its own tables (while a credential was \
             used, while it was consumed)"
        );

        let again = used().error_text();
        assert!(
            again
                .as_deref()
                .is_some_and(|text| text.contains("Claim uses an invalid credential")),
            "after it was consumed: {again:?}"
        );
        Ok(())
    }
}
