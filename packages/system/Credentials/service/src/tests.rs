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

    // ------------------------------------------------------------------
    // WHO BILLS (gofractally/psibase#3553, #3559). This service names no
    // billing account. What is a billing service's (a credential's reserve
    // billed for the transaction the credential signs; that reserve
    // emptied when the credential is consumed) is asked of the account
    // `transact` names as the service that bills (`getBillingService`),
    // whatever account that is; where it names nobody, nothing is asked of
    // anybody and a credential works all the same.
    //
    // The credential in these cases is issued by the account `accounts`
    // for its action `exists`: an account that holds a service on every
    // chain, and an action anybody may send, so the transaction the
    // credential signs is a whole one (its authority checked by this
    // service, its action run) and no service is written for the test.
    //
    // NOT HELD HERE: a billing service under ANOTHER NAME than `vserver`.
    // The base has one billing service, and its code refuses to be started
    // unless `transact` names the account `vserver`
    // (packages/system/VirtualServer/service/src/lib.rs, `startBilling`),
    // so no second account can be named with real code on a chain of this
    // tree.
    //
    // A RESERVE THAT IS BILLED (billing switched on, the reserve paid) is
    // the last case here: the credential's transaction goes through on its
    // reserve alone. What a reserve cannot be made to pay for (another
    // credential's action): packages/system/Credentials/service/cpp/test.

    use p256::ecdsa::{signature::hazmat::PrehashSigner, Signature, SigningKey};
    use psibase::services::transact;
    use psibase::tester::PRODUCER_ACCOUNT;
    use psibase::{ActionTrace, InnerTraceEnum, MethodNumber, TransactionTrace};

    const CRED_SYS: AccountNumber = crate::CRED_SYS;
    const ISSUER: AccountNumber = accounts::SERVICE;
    const VSERVER: AccountNumber = account!("vserver");

    /// A P-256 key, and its DER SubjectPublicKeyInfo (the point compressed):
    /// what a claim for the key carries.
    fn key(seed: u8) -> (SigningKey, Vec<u8>) {
        let signing = SigningKey::from_slice(&[seed; 32]).unwrap();
        // SubjectPublicKeyInfo { id-ecPublicKey, prime256v1 }, compressed point
        let mut public = vec![
            0x30, 0x39, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06,
            0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x22, 0x00,
        ];
        public.extend_from_slice(signing.verifying_key().to_encoded_point(true).as_bytes());
        (signing, public)
    }

    /// `accounts` issues a credential for the key, for its action `exists`.
    fn issue(chain: &Chain, public: &[u8]) -> u32 {
        crate::Wrapper::push_from(chain, ISSUER)
            .issue(
                psibase::sha256(public),
                None,
                vec![MethodNumber::from("exists")],
            )
            .get()
            .unwrap()
    }

    /// THE TRANSACTION A CREDENTIAL SIGNS: `accounts.exists`, sent as
    /// `cred-sys`, with the claim for the credential's key and the key's
    /// proof. Its authority is this service's to check (`checkAuthSys`,
    /// called by `transact` for the transaction's first action).
    fn use_credential(chain: &Chain, signing: &SigningKey, public: &[u8]) -> TransactionTrace {
        chain.start_block();
        let mut transaction = Transaction {
            tapos: Default::default(),
            actions: vec![Accounts::pack_from(CRED_SYS).exists(ORDINARY)],
            claims: vec![chain.key_claim(public)],
        };
        chain.fill_tapos(&mut transaction, 2);
        let verifier = psibase::verifier_for(public).expect("a key of a known type");
        transaction.tapos.claimBudget = chain.signature_budget(&[verifier]);
        let packed = psio::to_pssz(&transaction);
        let signature: Signature = signing
            .sign_prehash(&chain.signed_hash(&packed)[..])
            .unwrap();
        // (The verifiers take the low-S form only.)
        let proof = signature
            .normalize_s()
            .unwrap_or(signature)
            .to_bytes()
            .to_vec();
        let trace = chain.push(&SignedTransaction {
            transaction: psio::pssz::Nested::unchecked(packed),
            proofs: vec![proof.into()],
            subjectiveData: None,
        });
        chain.start_block();
        trace
    }

    /// Every action a trace holds that was sent to `service`, at any depth:
    /// (its sender, its method).
    fn sent_to(trace: &TransactionTrace, service: AccountNumber) -> Vec<(AccountNumber, String)> {
        fn walk(
            action: &ActionTrace,
            service: AccountNumber,
            out: &mut Vec<(AccountNumber, String)>,
        ) {
            if action.action.service == service {
                out.push((action.action.sender, action.action.method.to_string()));
            }
            for inner in &action.inner_traces {
                if let InnerTraceEnum::ActionTrace(below) = &inner.inner {
                    walk(below, service, out);
                }
            }
        }
        let mut out = Vec::new();
        for action in &trace.action_traces {
            walk(action, service, &mut out);
        }
        out
    }

    fn who_bills(chain: &Chain) -> AccountNumber {
        transact::Wrapper::push_from(chain, ORDINARY)
            .getBillingService()
            .get()
            .unwrap()
    }

    /// NOBODY BILLS, AND THE NAME `vserver` IS NO ACCOUNT: a chain of the
    /// smallest set and this package. A credential is issued, signs a
    /// transaction and is consumed.
    ///
    /// The chain is booted here: the chain `psibase::test_case` gives holds
    /// TestDefault whatever the case names, and TestDefault names the
    /// billing package.
    ///
    /// FAULT: this service asked the account `vserver` by its name whether
    /// billing is on, at every transaction a credential signs, and told it
    /// to empty the reserve of every credential consumed. An action sent
    /// to an account that holds no code fails its transaction: on a chain
    /// without that account no credential could be used or consumed, so no
    /// invite either. (And the package named VirtualServer among its
    /// dependencies, so a chain with credentials always had the account.)
    #[test]
    fn a_credential_is_used_and_consumed_where_nobody_bills() -> Result<(), psibase::Error> {
        let chain = Chain::new();
        chain
            .boot_with(
                &Chain::test_registry(),
                &["Minimal".to_string(), "Credentials".to_string()],
            )
            .unwrap();
        chain.new_account(ORDINARY)?;
        assert_eq!(
            (
                who_bills(&chain),
                Accounts::push(&chain).exists(VSERVER).get()?,
                chain.code_hash_of(VSERVER)
            ),
            (AccountNumber::new(0), false, None),
            "(who bills, whether `vserver` is an account, its code) on the smallest set and this package"
        );

        let (signing, public) = key(7);
        let id = issue(&chain, &public);
        let used = use_credential(&chain, &signing, &public);
        assert_eq!(
            used.error_text(),
            None,
            "the transaction the credential signed"
        );

        crate::Wrapper::push_from(&chain, ISSUER)
            .consume(id)
            .get()?;
        chain.start_block();
        // It is gone: no transaction is signed with it again.
        let again = use_credential(&chain, &signing, &public);
        assert!(
            again
                .error_text()
                .is_some_and(|text| text.contains("Claim uses an invalid credential")),
            "after it was consumed: {:?}",
            again.error_text()
        );
        Ok(())
    }

    /// THE ACCOUNT `transact` NAMES IS ASKED, AND NO OTHER. On a chain with
    /// the billing package, first while `transact` names its account, then
    /// after `transact` was told that nobody bills: the account `vserver`
    /// still holds its code then, and is sent nothing.
    ///
    /// FAULT: the billing account called by its name, whoever `transact`
    /// names: a consumed credential's reserve was emptied at `vserver`
    /// (and a credential's transaction asked `vserver`) on a chain where
    /// it bills nobody.
    #[psibase::test_case(packages("Credentials", "VirtualServer", "StagedTx"))]
    fn what_is_a_billing_services_is_asked_of_the_account_transact_names(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        chain.new_account(ORDINARY)?;
        assert_eq!(who_bills(&chain), VSERVER, "who bills after the boot");

        // While it is named: the reserve of a consumed credential is
        // emptied there, as `cred-sys`.
        let (signing, public) = key(7);
        let id = issue(&chain, &public);
        let used = use_credential(&chain, &signing, &public);
        assert_eq!(
            used.error_text(),
            None,
            "a credential's transaction, `vserver` named"
        );
        let consumed = crate::Wrapper::push_from(&chain, ISSUER).consume(id);
        assert_eq!(
            consumed.trace.error_text(),
            None,
            "consume, `vserver` named"
        );
        assert_eq!(
            sent_to(&consumed.trace, VSERVER)
                .into_iter()
                .filter(|(_, method)| method == "del_res_sub")
                .collect::<Vec<_>>(),
            vec![(CRED_SYS, "del_res_sub".to_string())],
            "what consume sent the billing service"
        );
        chain.start_block();

        // `transact` is told that nobody bills.
        chain
            .propose::<transact::Wrapper>(PRODUCER_ACCOUNT, transact::SERVICE)
            .setBillingService(AccountNumber::new(0))
            .get()?;
        chain.start_block();
        assert_eq!(
            (who_bills(&chain), chain.code_hash_of(VSERVER).is_some()),
            (AccountNumber::new(0), true),
            "(who bills, whether `vserver` still holds code)"
        );

        let (signing, public) = key(8);
        let id = issue(&chain, &public);
        let used = use_credential(&chain, &signing, &public);
        assert_eq!(
            used.error_text(),
            None,
            "a credential's transaction, nobody named"
        );
        assert_eq!(
            sent_to(&used, VSERVER),
            vec![],
            "what a credential's transaction sent `vserver`, which bills nobody"
        );
        let consumed = crate::Wrapper::push_from(&chain, ISSUER).consume(id);
        assert_eq!(consumed.trace.error_text(), None, "consume, nobody named");
        assert_eq!(
            sent_to(&consumed.trace, VSERVER),
            vec![],
            "what consume sent `vserver`, which bills nobody"
        );
        Ok(())
    }

    /// WITH BILLING ON, THE TRANSACTION A CREDENTIAL SIGNS IS PAID BY THE
    /// CREDENTIAL'S RESERVE, ALL OF IT, ITS BYTES TOO, on a chain where
    /// `cred-sys` holds no fuel of its own. The reserve is named in the
    /// CHECK OF THE FIRST ACTION'S AUTHORITY (`checkAuthSys` of this
    /// service calls the billing service's `bill_to_sub` as `cred-sys`):
    /// not by an action of the payer's own, which is the only way the
    /// billing service's own tests name one.
    ///
    /// FAULT: the billing service charged a transaction's size to the
    /// payer's own fuel whatever reserve the transaction was billed to
    /// (from 8f0b45bc3e, which moved that charge to the transaction's
    /// end). The payer of a credential's transaction is `cred-sys`,
    /// which holds no fuel on a fresh chain: the transaction was refused
    /// at its end, "cred-sys has insufficient resource balance", with
    /// the reserve paid and untouched. No credential could sign anything
    /// on a network that bills, so no invite could be used there. This
    /// case would have been red from that commit on.
    ///
    /// (Billing is switched on as the billing service's own tests do it:
    /// a token of the token service that its issuer can no longer take,
    /// freeze or cancel; `init_billing`; fuel for the producer, whose
    /// proposal switches billing on. The credential is issued and its
    /// reserve paid before that, so that nobody else sends a transaction
    /// while billing is on.)
    #[psibase::test_case(packages("Credentials", "VirtualServer", "StagedTx"))]
    fn a_credentials_reserve_pays_all_of_its_transaction_where_cred_sys_holds_no_fuel(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        use psibase::services::token_types::{Precision, Quantity};
        use psibase::services::tokens::{self, Address, STATE_ACCEPT};
        use psibase::services::virtual_server::{self, fuel_address};
        type Tokens = tokens::Wrapper;
        type Billing = virtual_server::Wrapper;
        const MINTER: AccountNumber = account!("minter");
        const FEES: AccountNumber = account!("fees");

        chain.new_account(ORDINARY)?;
        for name in [MINTER, FEES] {
            chain.new_account(name)?;
        }
        let supply: u64 = 21_000_000_000_0000;
        let token = Tokens::push_from(&chain, MINTER)
            .create(Precision::new(4).unwrap(), Quantity::from(supply))
            .get()?;
        Tokens::push_from(&chain, MINTER)
            .mint(token, Quantity::from(supply), "".into())
            .get()?;
        for setting in [
            tokens::TokenSettings::UNRECALLABLE,
            tokens::TokenSettings::UNFREEZABLE,
            tokens::TokenSettings::UNCANCELLABLE,
        ] {
            Tokens::push_from(&chain, MINTER)
                .setTokenConf(token, setting)
                .get()?;
        }
        for account in [FEES, PRODUCER_ACCOUNT] {
            Tokens::push_from(&chain, account).accept(token).get()?;
            Tokens::push_from(&chain, account)
                .setState(token, STATE_ACCEPT)
                .get()?;
        }
        chain.finish_block();

        Billing::push(&chain).init().get()?;
        chain.finish_block();
        chain
            .propose::<Billing>(PRODUCER_ACCOUNT, VSERVER)
            .init_billing(FEES, token)
            .get()?;

        // What is in an escrow, asked as a query, which is not billed.
        let escrow = |address: Address| -> u64 {
            let trace = chain.run_action(
                psibase::RunMode::RPC,
                false,
                Tokens::pack_from(address.beneficiary).getEscrow(token, address),
            );
            assert!(trace.error.is_none(), "{:?}", trace.error_text());
            psio::from_pssz::<tokens::Escrow>(&trace.action_traces[0].raw_retval)
                .unwrap()
                .amount
                .value
        };
        // What `cred-sys` itself has to pay with, as the billing service
        // tells it to that account alone: (the fuel its transactions are
        // charged to, what waits in its fuel escrow). Asked as a query.
        let own_fuel = || -> (u64, u64) {
            let trace = chain.run_action(
                psibase::RunMode::RPC,
                false,
                Billing::pack_from(CRED_SYS).get_resources(CRED_SYS),
            );
            assert!(trace.error.is_none(), "{:?}", trace.error_text());
            let has = psio::from_pssz::<virtual_server::Fuel>(&trace.action_traces[0].raw_retval)
                .unwrap();
            (has.fuel, has.escrow)
        };
        let pay = |to: Address, amount: u64| {
            Tokens::push_from(&chain, MINTER)
                .transfer(
                    token,
                    Address::own(MINTER),
                    to,
                    amount.into(),
                    "".into(),
                    vec![],
                    tokens::TransferFlags::NONE,
                    tokens::Terms::NONE,
                )
                .get()
        };

        // The credential, and its reserve: the reserve of `cred-sys`
        // named by the credential's number. Nothing is paid into the fuel
        // of `cred-sys` itself, here or anywhere on this chain.
        let (signing, public) = key(9);
        let id = issue(&chain, &public);
        let name = id.to_string();
        let reserve = fuel_address(CRED_SYS, Some(name.as_str()));
        const PAID: u64 = 100_0000;
        pay(reserve, PAID)?;
        pay(fuel_address(PRODUCER_ACCOUNT, None), 1000_0000)?;

        // (Asked while a transaction is still free: `transact` names the
        // billing service from the boot on.)
        assert_eq!(who_bills(&chain), VSERVER, "who bills");

        chain
            .propose::<Billing>(PRODUCER_ACCOUNT, VSERVER)
            .enable_billing()
            .get()?;
        chain.start_block();
        // THE CASE'S GROUND, held and not taken for granted: `cred-sys`
        // itself can pay for nothing, and the reserve is paid.
        assert_eq!(
            (own_fuel(), escrow(reserve)),
            ((0, 0), PAID),
            "((the fuel of `cred-sys` itself, what waits in its fuel escrow), \
             what waits in the reserve) before the credential is used"
        );

        let used = use_credential(&chain, &signing, &public);
        assert_eq!(
            used.error_text(),
            None,
            "the transaction the credential signed, billed to its reserve"
        );
        // The reserve was drawn on (its escrow is taken whole into the
        // credential's fuel when the transaction is first billed to it).
        // `cred-sys` itself had nothing and has nothing: the reserve is
        // the only fuel there was to pay for the transaction's bytes.
        assert_eq!(
            (escrow(reserve), own_fuel()),
            (0, (0, 0)),
            "(what waits in the reserve, (the fuel of `cred-sys` itself, what \
             waits in its fuel escrow)) after it"
        );
        Ok(())
    }
}
