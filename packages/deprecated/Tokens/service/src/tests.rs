#![allow(non_snake_case)]

#[cfg(test)]
mod tests {
    use crate::helpers::to_fixed;
    use crate::Wrapper;
    use psibase::services::http_server;
    use psibase::services::token_types::{Decimal, Precision, Quantity, TokensError};
    use psibase::*;
    use std::str::FromStr;

    fn assert_error(result: ChainEmptyResult, message: &str) {
        let err = result.trace.error_text().unwrap();
        let contains_error = err.contains(message);
        assert!(
            contains_error,
            "Error \"{}\" does not contain: \"{}\"",
            err, message
        );
    }

    fn assert_query_error<T: std::fmt::Debug>(result: Result<T, psibase::Error>, message: &str) {
        let err = result.unwrap_err();
        let err_msg = err.to_string();
        let contains_error = err_msg.contains(message);
        assert!(
            contains_error,
            "Error \"{}\" does not contain: \"{}\"",
            err_msg, message
        );
    }

    fn get_shared_balance(
        chain: &psibase::Chain,
        token_id: u32,
        creditor: AccountNumber,
        debitor: AccountNumber,
    ) -> Quantity {
        Wrapper::push(&chain)
            .getSharedBal(token_id, creditor, debitor)
            .get()
            .unwrap()
    }

    fn claim_token_nft(chain: &psibase::Chain, account: AccountNumber, token_id: u32) {
        let nft_id = Wrapper::push(chain)
            .getToken(token_id)
            .get()
            .unwrap()
            .nft_id;
        psibase::services::nft::Wrapper::push_from(chain, account)
            .debit(nft_id, "".into())
            .get()
            .unwrap();
    }

    #[psibase::test_case(packages("Tokens"))]
    fn test_shared_tuple_index_and_lazy_ids(chain: psibase::Chain) -> Result<(), psibase::Error> {
        use crate::tables::tables::{InitTable, SharedBalanceTable};

        let alice = account!("alice");
        let bob = account!("bob");
        let carol = account!("carol");
        for user in [alice, bob, carol] {
            chain.new_account(user)?;
            Wrapper::push_from(&chain, user)
                .setUserConf(
                    psibase::services::tokens::BalanceFlags::AUTO_DEBIT.index(),
                    false,
                )
                .get()?;
        }
        let a = Wrapper::push_from(&chain, alice);
        let token = a.create(4.try_into().unwrap(), 1000.into()).get()?;
        claim_token_nft(&chain, alice, token);
        a.mint(token, 1000.into(), "".into()).get()?;
        a.credit(token, bob, 100.into(), "".into()).get()?;
        a.credit(token, carol, 200.into(), "".into()).get()?;
        let shared_row = |creditor, debitor| {
            chain
                .open::<_, SharedBalanceTable>()
                .get_index_by_creditor_debitor_token()
                .get(&(creditor, debitor, token))
        };
        let last_shared_id = || {
            chain
                .open::<_, InitTable>()
                .get_index_pk()
                .get(&())
                .unwrap()
                .last_used_shared_bal_id
        };
        let bob_row = shared_row(alice, bob).unwrap();
        let carol_row = shared_row(alice, carol).unwrap();
        assert_ne!(bob_row.shared_bal_id, carol_row.shared_bal_id);
        assert_eq!(bob_row.balance.value, 100);
        assert_eq!(carol_row.balance.value, 200);
        assert!(shared_row(bob, alice).is_none());

        let next_before = last_shared_id();
        for increment in 0..3 {
            assert_eq!(
                a.getSharedBal(token, alice, bob).get()?.value,
                100 + increment
            );
            a.credit(token, bob, 1.into(), "".into()).get()?;
        }
        assert_eq!(
            last_shared_id(),
            next_before,
            "existing shared balance lookups must not allocate IDs",
        );
        assert_eq!(shared_row(alice, bob).unwrap().balance.value, 103);

        // Native direct revocation removes both primary and secondary entries.
        a.uncredit(token, bob, 103.into(), "".into()).get()?;
        assert!(shared_row(alice, bob).is_none());
        assert!(chain
            .open::<_, SharedBalanceTable>()
            .get_index_pk()
            .get(&bob_row.shared_bal_id)
            .is_none());
        assert_eq!(shared_row(alice, carol).unwrap().balance.value, 200);

        a.credit(token, bob, 7.into(), "".into()).get()?;
        let recreated = shared_row(alice, bob).unwrap();
        assert_eq!(recreated.balance.value, 7);
        assert!(recreated.shared_bal_id > carol_row.shared_bal_id);
        Ok(())
    }

    #[psibase::test_case(packages("Tokens"))]
    fn test_basics(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init();

        let alice = account!("alice");
        chain.new_account(alice).unwrap();
        let a = Wrapper::push_from(&chain, alice);

        let bob = account!("bob");
        chain.new_account(bob).unwrap();
        let b = Wrapper::push_from(&chain, bob);
        b.setUserConf(
            psibase::services::tokens::BalanceFlags::AUTO_DEBIT.index(),
            false,
        );

        let malicious_mike = account!("mike");
        chain.new_account(malicious_mike).unwrap();

        let memo = Memo::new("memo".to_string()).unwrap();

        // Alice cannot mint a token that does not yet exist.
        assert_error(a.mint(2, 12345.into(), memo.clone()), "Token DNE");

        // Alice can create a new token
        let tid = a.create(4.try_into().unwrap(), 80000.into()).get()?;
        claim_token_nft(&chain, alice, tid);

        // Alice can mint a portion of the token supply;
        assert_eq!(0, a.getBalance(tid, alice).get().unwrap().value);
        a.mint(tid, 12345.into(), memo.clone());
        assert_eq!(12345, a.getBalance(tid, alice).get().unwrap().value);

        // Alice credits her entire balance to bob, with the entire amount in their shared balance.
        a.credit(tid, bob, 12345.into(), memo.clone());
        assert_eq!(0, a.getBalance(tid, alice).get().unwrap().value);
        assert_eq!(12345, get_shared_balance(&chain, tid, alice, bob).value);
        assert_eq!(0, get_shared_balance(&chain, tid, bob, alice).value);

        // Bob can debit most of the balance, leaving 5 left.
        b.debit(tid, alice, 12340.into(), memo.clone());
        assert_eq!(12340, b.getBalance(tid, bob).get().unwrap().value);
        assert_eq!(5, get_shared_balance(&chain, tid, alice, bob).value);

        // Bob cannot debit more than whats in the shared balance
        assert_error(
            b.debit(tid, alice, 6.into(), memo.clone()),
            "Insufficient shared balance",
        );
        b.debit(tid, alice, 5.into(), memo.clone());
        assert_eq!(0, get_shared_balance(&chain, tid, alice, bob).value);

        assert_error(
            a.mint(tid, 67656.into(), memo.clone()),
            "Max issued supply exceeded",
        );

        Ok(())
    }

    #[psibase::test_case(packages("Tokens"))]
    fn test_reject(chain: psibase::Chain) -> Result<(), psibase::Error> {
        let memo = Memo::new("".to_string()).unwrap();

        let alice = account!("alice");
        chain.new_account(alice).unwrap();
        let a = Wrapper::push_from(&chain, alice);

        let bob = account!("bob");
        chain.new_account(bob).unwrap();
        let b = Wrapper::push_from(&chain, bob);

        let tid = a
            .create(Precision::new(4).unwrap(), 100_0000.into())
            .get()?;
        claim_token_nft(&chain, alice, tid);
        a.mint(tid, 100.into(), memo.clone());

        assert_eq!(100, a.getBalance(tid, alice).get()?.value);
        a.credit(tid, bob, 100.into(), memo.clone()).get()?;
        assert_eq!(0, a.getBalance(tid, alice).get()?.value);
        assert_eq!(0, b.getBalance(tid, bob).get()?.value);
        b.reject(tid, alice, memo.clone());
        assert_eq!(100, a.getBalance(tid, alice).get()?.value);
        assert_eq!(0, b.getBalance(tid, bob).get()?.value);

        Ok(())
    }

    #[psibase::test_case(packages("Tokens"))]
    fn test_recall(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init();

        let alice = account!("alice");
        chain.new_account(alice).unwrap();
        let a = Wrapper::push_from(&chain, alice);

        let bob = account!("bob");
        chain.new_account(bob).unwrap();
        let b = Wrapper::push_from(&chain, bob);

        let carol = account!("carol");
        chain.new_account(carol).unwrap();
        let c = Wrapper::push_from(&chain, carol);

        let memo = Memo::new("memo".to_string()).unwrap();
        let savings = "savings".to_string();
        let checking = "checking".to_string();

        let issue = |amount: u64| -> Result<u32, psibase::Error> {
            let tid = a.create(4.try_into().unwrap(), 1_000_0000.into()).get()?;
            claim_token_nft(&chain, alice, tid);
            a.mint(tid, amount.into(), memo.clone()).get()?;
            a.credit(tid, bob, amount.into(), memo.clone()).get()?;
            b.debit(tid, alice, amount.into(), memo.clone()).get()?;
            Ok(tid)
        };

        // Recall from primary balance
        let tid = issue(100)?;
        a.recall(tid, bob, 100.into(), memo.clone(), None).get()?;
        assert_eq!(0, b.getBalance(tid, bob).get()?.value);

        // Tokens in a sub-account are not recalled from the primary balance
        let tid = issue(100)?;
        b.toSub(tid, savings.clone(), 100.into()).get()?;
        assert_error(
            a.recall(tid, bob, 100.into(), memo.clone(), None),
            "insufficient balance",
        );
        assert_eq!(
            Some(Quantity::from(100u64)),
            b.getSubBal(tid, savings.clone()).get()?
        );

        // Recall from a sub-account; auto-created sub-account is deleted
        a.recall(tid, bob, 100.into(), memo.clone(), Some(savings.clone()))
            .get()?;
        assert_eq!(0, b.getBalance(tid, bob).get()?.value);
        assert_eq!(None, b.getSubBal(tid, savings.clone()).get()?);

        // Burn still uses primary only
        let tid = issue(100)?;
        b.toSub(tid, savings.clone(), 100.into()).get()?;
        assert_error(b.burn(tid, 1.into(), memo.clone()), "insufficient balance");
        a.recall(tid, bob, 100.into(), memo.clone(), Some(savings.clone()))
            .get()?;

        // Outstanding credits are not recalled from the primary balance
        let tid = issue(100)?;
        b.credit(tid, carol, 100.into(), memo.clone()).get()?;
        assert_eq!(100, get_shared_balance(&chain, tid, bob, carol).value);
        assert_error(
            a.recall(tid, bob, 100.into(), memo.clone(), None),
            "insufficient balance",
        );

        // Recall from a shared balance
        a.recallShared(tid, bob, carol, 100.into(), memo.clone())
            .get()?;
        assert_eq!(0, b.getBalance(tid, bob).get()?.value);
        assert_eq!(0, get_shared_balance(&chain, tid, bob, carol).value);
        assert_eq!(0, c.getBalance(tid, carol).get()?.value);

        // Issuer cannot recall tokens from the reversed creditor/debitor pair
        let tid = issue(100)?;
        b.credit(tid, carol, 100.into(), memo.clone()).get()?;
        assert_error(
            a.recallShared(tid, carol, bob, 100.into(), memo.clone()),
            "Shared balance does not exist",
        );
        assert_eq!(100, get_shared_balance(&chain, tid, bob, carol).value);

        // Partial shared-balance recall
        a.recallShared(tid, bob, carol, 40.into(), memo.clone())
            .get()?;
        assert_eq!(60, get_shared_balance(&chain, tid, bob, carol).value);
        assert_error(
            a.recallShared(tid, bob, carol, 61.into(), memo.clone()),
            "Insufficient shared balance",
        );

        // Manual sub-account is kept after a full recall of its balance
        let tid = issue(50)?;
        b.createSub(savings.clone()).get()?;
        b.toSub(tid, savings.clone(), 50.into()).get()?;
        a.recall(tid, bob, 50.into(), memo.clone(), Some(savings.clone()))
            .get()?;
        assert_eq!(
            Some(Quantity::from(0u64)),
            b.getSubBal(tid, savings.clone()).get()?
        );
        b.deleteSub(savings.clone()).get()?;

        // Other tokens in the same sub-account are left alone
        let tid = issue(80)?;
        let tid2 = issue(30)?;
        b.toSub(tid, savings.clone(), 80.into()).get()?;
        b.toSub(tid2, savings.clone(), 30.into()).get()?;
        a.recall(tid, bob, 80.into(), memo.clone(), Some(savings.clone()))
            .get()?;
        assert_eq!(
            Some(Quantity::from(0u64)),
            b.getSubBal(tid, savings.clone()).get()?
        );
        assert_eq!(
            Some(Quantity::from(30u64)),
            b.getSubBal(tid2, savings.clone()).get()?
        );
        b.fromSub(tid2, savings.clone(), 30.into()).get()?;
        assert_eq!(None, b.getSubBal(tid2, savings.clone()).get()?);

        // Recalling one sub-account leaves another
        let tid = issue(100)?;
        b.toSub(tid, savings.clone(), 40.into()).get()?;
        b.toSub(tid, checking.clone(), 60.into()).get()?;
        a.recall(tid, bob, 40.into(), memo.clone(), Some(savings.clone()))
            .get()?;
        assert_eq!(None, b.getSubBal(tid, savings.clone()).get()?);
        assert_eq!(
            Some(Quantity::from(60u64)),
            b.getSubBal(tid, checking.clone()).get()?
        );

        Ok(())
    }

    #[test]
    fn test_to_fixed() {
        // test_padding_fractional
        assert_eq!(to_fixed("123.4", 2), "123.40");
        assert_eq!(to_fixed("123", 2), "123.00");
        assert_eq!(to_fixed("0.5", 3), "0.500");

        // test_truncating_fractional
        assert_eq!(to_fixed("123.456", 2), "123.45");
        assert_eq!(to_fixed("123.456789", 3), "123.456");

        // test_removing_leading_zeros
        assert_eq!(to_fixed("00123.4", 2), "123.40");
        assert_eq!(to_fixed("000123", 2), "123.00");
        assert_eq!(to_fixed("000.5", 3), "0.500");

        // test_zero_precision
        assert_eq!(to_fixed("123.4", 0), "123");
        assert_eq!(to_fixed("00123.456", 0), "123");
        assert_eq!(to_fixed("0.5", 0), "0");

        // test_zero_integer_part
        assert_eq!(to_fixed("0.5", 2), "0.50");
        assert_eq!(to_fixed("0", 2), "0.00");
        assert_eq!(to_fixed("000", 3), "0.000");

        // test_only_fractional_part
        assert_eq!(to_fixed(".5", 2), "0.50");
        assert_eq!(to_fixed(".123", 3), "0.123");

        // test_exact_precision
        assert_eq!(to_fixed("123.45", 2), "123.45");
        assert_eq!(to_fixed("0.123", 3), "0.123");

        // test_large_precision
        assert_eq!(to_fixed("123.4", 8), "123.40000000");
        assert_eq!(to_fixed("0", 5), "0.00000");
    }

    #[derive(serde::Deserialize)]
    struct SubaccountBalance {
        balance: String,
    }

    #[derive(serde::Deserialize)]
    struct SubaccountBalanceData {
        subaccountBalance: Option<SubaccountBalance>,
    }

    #[derive(serde::Deserialize)]
    struct GraphQLError {
        message: String,
    }

    #[derive(serde::Deserialize)]
    struct Response<T> {
        data: Option<T>,
        errors: Option<Vec<GraphQLError>>,
    }

    fn get_sub_balance(
        chain: &psibase::Chain,
        account: AccountNumber,
        subaccount: &str,
        token_id: u32,
        auth_token: &String,
    ) -> Result<u64, psibase::Error> {
        let query = format!(
            r#"query {{
                subaccountBalance(user: "{}", subAccount: "{}", tokenId: {}) {{
                    balance
                }}
            }}"#,
            account, subaccount, token_id
        );
        let response: Response<SubaccountBalanceData> =
            chain.graphql_auth(Wrapper::SERVICE, &query, auth_token)?;

        if let Some(errors) = response.errors {
            return Err(anyhow!("GraphQL error: {}", errors[0].message).into());
        }

        let Some(data) = response.data else {
            return Err(anyhow!("GraphQL response has no data").into());
        };

        let d = Decimal::from_str(&data.subaccountBalance.unwrap().balance)
            .map_err(|e: TokensError| anyhow!("Failed to parse balance: {}", e))?;

        Ok(d.quantity.value)
    }

    #[psibase::test_case(packages("Tokens"))]
    fn test_subaccounts(chain: psibase::Chain) -> Result<(), psibase::Error> {
        chain.finish_block();

        let alice = account!("alice");
        chain.new_account(alice).unwrap();

        let bob = account!("bob");
        chain.new_account(bob).unwrap();

        let auto_debit_user = |account| {
            psibase::services::tokens::Wrapper::push_from(&chain, account)
                .setUserConf(
                    psibase::services::tokens::BalanceFlags::AUTO_DEBIT.index(),
                    true,
                )
                .get()
                .unwrap();
        };
        auto_debit_user(alice);
        auto_debit_user(bob);

        let token_a = chain.login(account!("alice"), Wrapper::SERVICE)?;
        let token_b = chain.login(account!("bob"), Wrapper::SERVICE)?;

        let a = Wrapper::push_from(&chain, alice);
        let b = Wrapper::push_from(&chain, bob);

        let tid = a.create(4.try_into().unwrap(), 100_0000.into()).get()?;
        claim_token_nft(&chain, alice, tid);
        a.mint(tid, 10_0000.into(), "".into()).get()?;
        assert_eq!(10_0000, a.getBalance(tid, alice).get()?.value);
        a.credit(tid, bob, 10_0000.into(), "".into()).get()?;
        a.mint(tid, 10_0000.into(), "".into()).get()?;

        let checking = "checking".to_string();
        let savings = "savings".to_string();

        // Check send to a sub-account
        a.toSub(tid, savings.clone(), 5_0000.into()).get()?;
        assert_eq!(5_0000, a.getBalance(tid, alice).get()?.value);
        let balance = get_sub_balance(&chain, alice, &savings, tid, &token_a)?;
        assert_eq!(5_0000, balance);
        a.toSub(tid, savings.clone(), 3_0000.into()).get()?;
        assert_eq!(2_0000, a.getBalance(tid, alice).get()?.value);
        let balance = get_sub_balance(&chain, alice, &savings, tid, &token_a)?;
        assert_eq!(8_0000, balance);

        // Check retrieve from a sub-account
        a.fromSub(tid, savings.clone(), 2_0000.into()).get()?;
        assert_eq!(4_0000, a.getBalance(tid, alice).get()?.value);
        let balance = get_sub_balance(&chain, alice, &savings, tid, &token_a)?;
        assert_eq!(6_0000, balance);

        // Check overdraw from a sub-account
        assert_error(
            a.fromSub(tid, savings.clone(), 6_0001.into()),
            "Insufficient sub-account balance",
        );

        // Check auto-deleted sub-account
        a.fromSub(tid, savings.clone(), 6_0000.into()).get()?;
        assert_eq!(10_0000, a.getBalance(tid, alice).get()?.value);
        assert_query_error(
            get_sub_balance(&chain, alice, &savings, tid, &token_a),
            "not found",
        );

        // Check overdraw from primary
        assert_error(
            a.toSub(tid, savings.clone(), 100_0000.into()),
            "insufficient balance",
        );

        // Check multiple sub-accounts
        a.toSub(tid, savings.clone(), 3_0000.into()).get()?;
        a.toSub(tid, checking.clone(), 5_0000.into()).get()?;
        assert_eq!(2_0000, a.getBalance(tid, alice).get()?.value);
        let savings_balance = get_sub_balance(&chain, alice, &savings, tid, &token_a)?;
        let checking_balance = get_sub_balance(&chain, alice, &checking, tid, &token_a)?;
        assert_eq!(3_0000, savings_balance);
        assert_eq!(5_0000, checking_balance);

        a.toSub(tid, savings.clone(), 1_0000.into());
        assert_eq!(1_0000, a.getBalance(tid, alice).get()?.value);
        let savings_balance = get_sub_balance(&chain, alice, &savings, tid, &token_a)?;
        let checking_balance = get_sub_balance(&chain, alice, &checking, tid, &token_a)?;
        assert_eq!(4_0000, savings_balance);
        assert_eq!(5_0000, checking_balance);

        a.fromSub(tid, checking.clone(), 2_0000.into());
        assert_eq!(3_0000, a.getBalance(tid, alice).get()?.value);
        let savings_balance = get_sub_balance(&chain, alice, &savings, tid, &token_a)?;
        let checking_balance = get_sub_balance(&chain, alice, &checking, tid, &token_a)?;
        assert_eq!(4_0000, savings_balance);
        assert_eq!(3_0000, checking_balance);

        // Check auto-delete sub-account
        assert_error(
            a.deleteSub(savings.clone()),
            "Sub-account with non-zero balances cannot be deleted",
        );
        a.fromSub(tid, savings.clone(), 4_0000.into()).get()?;
        a.fromSub(tid, checking.clone(), 3_0000.into()).get()?;
        assert_eq!(10_0000, a.getBalance(tid, alice).get()?.value);

        assert_query_error(
            get_sub_balance(&chain, alice, &savings, tid, &token_a),
            "Sub-account 'savings' not found",
        );

        assert_query_error(
            get_sub_balance(&chain, alice, &checking, tid, &token_a),
            "Sub-account 'checking' not found",
        );

        // Check manually deleted sub-accounts
        a.toSub(tid, savings.clone(), 4_0000.into()).get()?;
        a.createSub(savings.clone()).get()?; // Upgrades to manual deletion
        assert_error(
            a.createSub(savings.clone()),
            "Sub-account was 'created' twice",
        );
        a.fromSub(tid, savings.clone(), 4_0000.into()).get()?;
        let savings_balance = get_sub_balance(&chain, alice, &savings, tid, &token_a)?;
        assert_eq!(0, savings_balance);
        a.deleteSub(savings.clone()).get()?;

        a.createSub(savings.clone()).get()?;
        assert_error(
            a.createSub(savings.clone()),
            "Sub-account was 'created' twice",
        );
        a.toSub(tid, savings.clone(), 1_0000.into()).get()?;
        a.fromSub(tid, savings.clone(), 1_0000.into()).get()?;
        let savings_balance = get_sub_balance(&chain, alice, &savings, tid, &token_a)?;
        assert_eq!(0, savings_balance);
        a.deleteSub(savings.clone()).get()?;

        // Check sub-account key length validation
        let long_key = "a".repeat(80);
        a.createSub(long_key.clone()).get()?;
        a.deleteSub(long_key.clone()).get()?;

        let too_long_key = "a".repeat(81);
        assert_error(
            a.createSub(too_long_key.clone()),
            "Sub-account key must be 80 bytes or less",
        );

        // Avoid cross-account sub-account contamination
        a.toSub(tid, savings.clone(), 1_0000.into()).get()?;
        b.toSub(tid, savings.clone(), 2_0000.into()).get()?;
        let a_savings_bal = get_sub_balance(&chain, alice, &savings, tid, &token_a)?;
        let b_savings_bal = get_sub_balance(&chain, bob, &savings, tid, &token_b)?;
        assert_eq!(1_0000, a_savings_bal);
        assert_eq!(2_0000, b_savings_bal);
        a.fromSub(tid, savings.clone(), a_savings_bal.into())
            .get()?;
        b.fromSub(tid, savings.clone(), b_savings_bal.into())
            .get()?;

        // Check multiple tokens in same sub-account
        a.toSub(tid, savings.clone(), 2_0000.into()).get()?;
        assert_eq!(8_0000, a.getBalance(tid, alice).get()?.value);

        let tid2 = a.create(4.try_into().unwrap(), 100_0000.into()).get()?;
        claim_token_nft(&chain, alice, tid2);
        a.mint(tid2, 5_0000.into(), "".into()).get()?;
        a.toSub(tid2, savings.clone(), 3_0000.into()).get()?;
        assert_eq!(2_0000, a.getBalance(tid2, alice).get()?.value);

        let savings_balance_1 = get_sub_balance(&chain, alice, &savings, tid, &token_a)?;
        let savings_balance_2 = get_sub_balance(&chain, alice, &savings, tid2, &token_a)?;
        assert_eq!(2_0000, savings_balance_1);
        assert_eq!(3_0000, savings_balance_2);

        Ok(())
    }

    fn get_icon_hash(
        chain: &psibase::Chain,
        token_id: u32,
    ) -> Result<Option<Checksum256>, psibase::Error> {
        #[derive(psio::JsonText, psio::Serde)]
        #[serde(rename_all = "camelCase")]
        struct TokenIcon {
            icon_hash: Option<Checksum256>,
        }
        #[derive(serde::Deserialize)]
        struct TokenData {
            token: TokenIcon,
        }

        let query = format!(r#"query {{ token(tokenId: "{token_id}") {{ iconHash }} }}"#);
        let response: Response<TokenData> = chain.graphql(Wrapper::SERVICE, &query)?;
        if let Some(errors) = response.errors {
            return Err(anyhow!("GraphQL error: {}", errors[0].message).into());
        }
        Ok(response.data.unwrap().token.icon_hash)
    }

    #[psibase::test_case(packages("Tokens"))]
    fn test_icons(chain: psibase::Chain) -> Result<(), psibase::Error> {
        use psibase::image_content_type::{GIF, PNG, WEBP};
        use psibase::services::tokens::MAX_ICON_SIZE;

        Wrapper::push(&chain).init();

        let alice = account!("alice");
        let bob = account!("bob");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();
        let a = Wrapper::push_from(&chain, alice);
        let b = Wrapper::push_from(&chain, bob);

        let tid = a.create(4.try_into().unwrap(), 80000.into()).get()?;
        claim_token_nft(&chain, alice, tid);

        let icon = vec![1u8, 2, 3];
        let target = format!("/icon/{tid}");

        // Only the token owner can set or remove the icon
        assert_error(
            b.setIcon(tid, icon.clone().into(), PNG),
            "Missing required authority",
        );

        assert_error(
            a.setIcon(tid, vec![0; MAX_ICON_SIZE + 1].into(), PNG),
            "Icon exceeds max size",
        );
        assert_error(
            a.setIcon(tid, icon.clone().into(), GIF),
            "Icon content type not allowed",
        );
        assert_error(
            a.setIcon(tid, icon.clone().into(), 99),
            "Icon content type not allowed",
        );
        assert_error(a.removeIcon(tid), "Token has no icon");
        assert_eq!(get_icon_hash(&chain, tid)?, None);

        a.setIcon(tid, icon.clone().into(), PNG).get()?;
        let reply = chain.get(Wrapper::SERVICE, &target)?;
        assert_eq!(reply.status, 200);
        assert_eq!(reply.contentType, "image/png");
        assert_eq!(reply.body, icon);

        assert_eq!(get_icon_hash(&chain, tid)?, Some(sha256(&icon)));

        let replacement = vec![4u8, 5, 6];
        a.setIcon(tid, replacement.clone().into(), WEBP).get()?;
        assert_eq!(
            chain.get(Wrapper::SERVICE, &target)?.contentType,
            "image/webp"
        );
        assert_eq!(get_icon_hash(&chain, tid)?, Some(sha256(&replacement)));

        assert_error(b.removeIcon(tid), "Missing required authority");
        a.removeIcon(tid).get()?;
        assert_eq!(chain.get(Wrapper::SERVICE, &target)?.status, 404);
        assert_eq!(get_icon_hash(&chain, tid)?, None);

        Ok(())
    }
}
