# tokens: what is tested, and where

An inventory of every test that exercises the `tokens` service, measured against the
rule table of `ONE-TRANSFER-DESIGN.md`. Written from reading the test sources on branch
`t2-acceptance` (5 December). Nothing was built or run to write it: counts are of
`#[test]` / `#[psibase::test_case]` attributes, and "covers" means the test was read and
asserts the rule.

Short answer to "do we have tester scripts that exercise all of this in Rust?": the rules
that are BUILT are all asserted natively against the in-memory model (`core`). On a chain
(the psibase tester) about half of the rule lines have a directed test; the rest are
reached only by one random sequence compared with the model, which does not assert which
lines it reached. Several things have no chain test at all, and nothing of issuer
overrides or cancelling exists in code or tests. The list is in "Not covered today".

Terms used below:

- **native**: `cargo test` on the host, no chain; the real rules (`core/src/actions.rs`)
  run against `MemLedger` (`core/src/model.rs`).
- **chain**: `#[psibase::test_case]`, the installed wasm on a simulated chain (`psitest`).
- **random sequence**: `the_chain_agrees_with_the_model`. 900 steps from one fixed seed
  are played to the chain and to the model; the outcome of every step must agree, and
  every 50 steps every stored row and every UI event. It asserts only that more than 100
  actions succeeded and at least 10 transfers waited: it does not assert that a freeze, an
  issuer's take, a refusal of a given kind, etc. occurred. A rule marked "random sequence
  only" is therefore probably exercised on chain, but no test fails if it is not.

## What exists today

### 1. The rules, natively: `core`

| suite | file | tests | runs on |
|---|---|---|---|
| the rule table and the one rule | `core/src/rules.rs` | 35 | native |
| the view, events' bytes, what is not the rule | `core/src/tests.rs` | 11 | native |
| decimal text | `core/src/decimal.rs` | 3 | native |
| every refusal reads as the message written for it | `core/src/lib.rs` | 1 | native |

Support, not tests: `core/src/model.rs` (`MemLedger`, its `check` of the token's
invariants, and `fuzz::random_action` / `fuzz::likely_action`). The generators produce
Create, Mint, Burn, Transfer (with `WAIT` and `PROVE`), Freeze, SetOrder, Accept,
SetState, SetOffer, SetTokenConf, SetIcon, RemoveIcon, SetName, SetHolder (the model's one
action for the three verbs `allowHolder`, `denyHolder`, `forgetHolder`). They never
produce `Deposit`.

`rules.rs`, by rule:

- Leaving `from` 1 to 3, the "who may take" column and the issuer's column, every kind
  × trustee / beneficiary / stranger / issuer × whole or part × recallable or not ×
  frozen or not: `the_rule_table_who_may_take`.
- Arriving at `to`, every kind × who × ask / accept / reject × row open or not × `WAIT`
  × recallable × frozen: `the_rule_table_who_may_deposit_and_what_arrival_does`.
- Arrival rows that are not one cell:
  `an_own_balance_takes_what_its_account_sends_it_and_what_comes_back_from_what_it_held`,
  `a_stranger_deposits_nothing_withdrawable_for_an_account_that_rejects_the_token`,
  `funds_are_not_sent_to_a_name_that_is_nobodys`,
  `the_kinds_the_rule_does_not_use_below_sixteen_are_reserved`.
- Who creates a row: `only_the_trustee_creates_an_escrow_in_its_namespace`.
- Accepting a token (A, B, D, E):
  `a_first_payment_is_held_by_its_sender_until_the_receiver_accepts_the_token_and_claims_it`,
  `an_account_that_has_not_accepted_a_token_holds_none_of_it`.
- Accepting a token (C, D), `allowHolder` / `denyHolder` / `forgetHolder`, `approves-holders`, `open-to-all`, the callback:
  `the_issuer_approves_or_rejects_an_account_in_advance_and_is_asked_where_it_chose_to_be`.
  The "issuer that is a service" here is a function pointer in the model
  (`MemLedger.issuer_services`, `approves_ben`), not a service.
- Freeze: `a_freeze_stops_both_parties_both_ways_and_unfreezing_restores_them`,
  `only_the_issuer_sets_and_clears_the_freeze_bit`,
  `a_frozen_address_keeps_its_row_at_zero_and_an_escrow_that_is_not_open_is_not_frozen`,
  `a_waiting_transfer_whose_escrow_is_frozen_is_neither_accepted_nor_refused_until_unfrozen`.
- The two token settings: `the_issuer_gives_each_right_up_for_good_and_separately`;
  what they do not override:
  `the_issuers_rights_do_not_override_an_accounts_accept_ask_or_reject`.
- The issuer is an account: `the_issuer_is_the_account_that_created_the_token_for_good`
  (also over 20 random sequences of 300 actions),
  `whether_the_issuer_sees_all_is_given_at_creation_and_never_changed` (the setting, and
  the audiences of `Accepted` and `Transferred`).
- Offers: `an_offer_names_who_may_withdraw_and_only_what_can_be_offered`,
  `an_escrow_is_not_set_up_on_terms_its_trustees_offer_denies`.
- Deposit with expected terms:
  `a_deposit_that_states_its_terms_is_refused_where_the_rows_differ`.
- Flags and standing orders (section (c)):
  `a_merkle_event_is_emitted_when_any_of_the_three_bits_is_set`,
  `a_standing_order_covers_transfers_from_the_row_whoever_makes_them_and_not_transfers_into_it`,
  `a_standing_order_is_set_and_cleared_by_the_dedicated_action_each_party_its_own_bit`
  (also: unknown flag bits refused, a transfer changes no orders),
  `a_standing_order_keeps_its_row_at_zero_but_not_a_waiting_transfers_escrow`,
  `the_sender_of_a_transfer_that_waits_has_its_acceptance_proven_by_ordering_it_on_the_escrow`.
- Events (section (d)):
  `a_transfer_that_waits_is_two_transfers_with_a_memo_each_linked_by_its_escrow`,
  `two_transfers_alike_in_everything_wait_as_two_rows`,
  `mint_and_burn_are_transfers_and_emit_a_transfers_events` (and `Supply`),
  `memo_and_data_are_in_the_transfers_log_entry_and_in_no_other_row`,
  `a_trustee_opens_a_row_empty_with_no_order_to_clear`.
- The numbers and the history log (`core/src/log_tests.rs`; gofractally/psibase#2582):
  `every_movement_takes_one_number_and_they_only_grow`,
  `an_action_that_fails_gives_its_numbers_back`,
  `a_waiting_transfers_tag_is_its_number_and_its_entry_is_there`,
  `every_party_has_the_entry_once_in_each_of_its_lists`,
  `the_issuers_list_starts_when_it_is_turned_on_and_stops_when_off`,
  `set_history_is_the_issuers_and_only_on_a_token_that_sees_all`,
  `an_expired_entry_goes_with_all_its_index_entries_and_no_other_does`,
  `each_new_entry_removes_at_most_two_oldest_first`,
  `clean_log_removes_at_most_n_at_most_64_only_expired_and_says_how_many`,
  `a_waiting_transfer_outlives_its_entry`,
  `a_sweep_logs_each_row_that_held_funds`, `a_token_change_is_logged_with_its_value`,
  `a_day_that_closes_is_a_row_and_old_days_go_two_at_a_close`; the chains of pairs
  (`terms::LINKS`): `a_linked_rows_transfers_are_a_chain_for_each_pair_newest_first`,
  `an_unlinked_transfer_touches_no_head`,
  `a_move_within_one_trustee_is_on_the_chain_of_the_trustee_and_the_person`,
  `a_head_goes_with_the_record_it_points_at_and_a_walk_ends_at_the_first_missing_record`,
  and in `rules.rs`
  `a_linked_row_costs_one_get_and_one_put_for_each_pair_and_an_unlinked_row_none`. That the log replayed
  gives every balance is held by `MemLedger::check` (`replay`), which the tests of the
  rules call, while no entry has expired.
- Totals (section (e)): `the_totals_add_up_over_every_way_funds_move` (60 seeds × 400
  actions; also "only the trustee creates a row" and "a trustee has accepted" after
  every action), `retired_never_pays_out`.
- Errors: `a_token_that_does_not_exist_is_said_to_be_not_found`.
- Reads and writes (section (f)): `each_case_reads_and_writes_what_the_design_says`,
  `no_key_is_read_twice_and_no_row_written_twice_in_any_action`.

`tests.rs`: `query_plus_events_is_the_next_query` (400 seeds × 200 blocks: a view kept
current by events equals a fresh query, for every account and a signed-out reader; every
kind of action succeeded at least 20 times, every way of moving funds at least 300 times,
frozen / ordered / proven at least 100 times each; `check` after every block);
`a_memo_is_at_most_80_bytes_and_data_at_most_256_of_pjson`;
`an_icon_is_a_content_id_the_issuer_sets_replaces_and_removes`;
`a_setting_is_turned_on_by_its_bit_value_one_or_several_and_never_off`;
`packed_events_carry_their_readers_and_read_back`;
`an_issuer_names_its_token_once_and_no_two_of_its_tokens_alike`;
`a_tokens_totals_count_what_changes_hands_and_what_changes_keeper_and_a_day_closes_once`;
`a_state_is_the_accounts_own_and_is_told_to_it_alone`;
`the_tokens_an_account_issues_are_listed_from_their_creation` (and the holders list);
four tests of the view (`a_view_*`).

### 2. The service on a chain: `service`

| suite | file | tests | runs on |
|---|---|---|---|
| tokens on a simulated chain | `service/src/tests.rs` | 15 | chain via tester (`packages("Tokens")`), ctest `rs-test-Tokens` |

- Model == chain: `the_chain_agrees_with_the_model` (see "random sequence" above). It
  compares tokens with their totals and issuer, address rows, offers, holder records,
  the three display indexes, the history log with its three indexes, the day rows and
  the UI events; the answer of every action, a transfer's number among them (the model
  makes the chain's numbers: the block's seconds and the count in the block); and at the
  end the chain's log replayed into balances against the address rows. It does not
  compare merkle events.
- Reading (who is answered): `reads_for_other_services` (`getBalance`, `getEscrow`,
  `getToken`, `getOffer`; a first payment waits; the claim; `setState` then lands; pjson;
  a tag with kind 0 refused).
- The issuer is an account; accepting; the issuer's say; issuer-sees-all:
  `the_issuer_is_an_account_and_what_it_may_read_is_fixed_at_creation` (`createWith`,
  `issuedTokens`, the setting refused by `setTokenConf`, a claim and `setState` refused
  before `accept`, `getBalance` and the queries `address`, `holders`, `tokenHistory`
  answered or refused, the audiences of the UI events `Transferred` and `Accepted`,
  the issuer's record of a holder with the query `holder`, `approves-holders`
  with a plain-account issuer, `open-to-all`).
- What this step added, each a directed chain test:
  `an_issuer_names_its_token_and_a_page_reads_what_it_is_called`,
  `a_tokens_icon_is_a_handle_the_issuer_sets_replaces_and_removes`,
  `the_issuer_allows_denies_and_forgets_a_holder`,
  `a_setting_is_turned_on_by_its_bit_value_as_create_with_takes_it`,
  `the_bytes_of_the_interface_have_names_and_are_one_byte`,
  `a_volume_above_64_bits_is_one_number_in_the_tokens_record`,
  `an_address_packs_to_its_25_bytes_and_the_final_records_to_theirs`.
- Merkle event: `a_transfer_is_proven_by_a_merkle_event_when_its_flags_or_the_row_it_leaves_say_so`
  (counts the calls to `events::event` in the trace: `PROVE`, the sender's order on a
  waiting escrow, an order on an own balance set and withdrawn, a non-party's `setOrder`
  refused, an unknown flag refused). The content of the merkle event is not asserted.
- The log and the link of a waiting transfer:
  `memo_and_data_are_in_the_log_row_and_in_no_other`,
  `history_keeps_a_waiting_transfers_own_tag_when_it_is_passed_on`,
  `transfers_in_one_transaction_wait_apart_also_when_alike_in_everything`.
- The numbers and the history log on a chain (`service/src/history_tests.rs`):
  `numbers_grow_within_a_transaction_across_transactions_of_a_block_and_across_blocks`,
  `the_log_row_and_its_index_entries_are_these_bytes`,
  `an_entry_older_than_18_months_is_removed_by_the_next_transfer_and_by_clean_log`,
  `history_is_the_only_writer_of_the_log` (a source test),
  `a_linked_rows_transfers_are_read_by_counterparty_newest_first_and_cost_this` (the
  chain read through `transfersIn`, the measured bytes of a link, the head removed at
  clean-up),
  `every_party_of_a_move_between_two_escrows_finds_it_in_its_history_in_order`,
  `history_of_one_token_is_only_that_token_and_pages_by_number_newest_first`,
  `history_takes_no_filter`,
  `the_issuer_reads_token_history_only_while_opted_in_and_only_from_then`,
  `a_non_party_is_refused_a_transfer_by_its_number_and_a_sees_all_issuer_is_not`,
  `a_waiting_rows_memo_is_read_by_its_tag_and_a_claim_names_the_transfer_that_waited`,
  `token_days_are_rows_read_by_token_days_and_removed_with_the_record`.
- History and list queries: `a_new_accounts_history_is_read_from_a_long_table`,
  `one_accounts_activity_is_read_by_its_address`,
  `an_accounts_two_lists_are_read_a_page_at_a_time_in_the_order_of_their_keys`,
  `a_query_sent_as_pql_is_answered_as_the_same_query_sent_as_text`.
- Other: `a_transfers_data_is_well_formed_pjson`,
  `the_disk_a_transfer_uses_is_what_it_was` (bytes written by waits / accepted /
  deposited under an offer / settled / row to row / emptied),
  `the_declared_layout_of_an_address_row_is_this_services`,
  `the_action_service_uses_no_more_memory_than_it_did` (the memory guard: pages, grow sites; the data bytes and the wasm's size are printed, not limited).

### 3. Billing on a chain: `packages/system/VirtualServer/service/src/tests/`

| suite | file | tests | runs on |
|---|---|---|---|
| billing in a tokens token | `chain.rs` | 14 | chain (`packages("VirtualServer", "StagedTx")`, one adds Invite and Credentials), ctest `rs-test-VirtualServer` |
| old service against new, trace for trace | `differential.rs` | 2 | chain |
| what settlement leaves in a trace | `trace_size.rs` | 1 | chain |
| resource providers | `resource_providers.rs` | 1 | chain |
| pricing arithmetic | `curve_math.rs`, `billed_balance.rs` | 6 + 1 | native |

Read in full and asserting tokens rules:

- `billing_takes_only_a_token_whose_issuer_gave_up_freezing_and_taking`: `init_billing`
  refuses a token with neither right given up, with only `unrecallable`, with only
  `unfreezable`; with both, the issuer's `freeze` says "token is unfreezable" and its
  transfer from another's address "not authorized"; nobody else freezes; settlement
  goes on.
- `a_transfer_proven_by_a_merkle_event_is_settled_like_any_other`: `PROVE` on a network
  that bills.
- `a_payer_with_a_standing_order_on_its_fuel_is_settled`: the beneficiary's `setOrder`
  on its fuel escrow and on a named reserve; settlement still charges. (It does not
  count the merkle events.)
- `metering`: fuel is bought by a transfer into the fuel escrow, by the payer and by a
  third party; its beneficiary cannot take it out (any error is accepted).
- `fees_are_owed_at_settlement_and_paid_on_request`: among the rest, an account that
  sets its state to reject is not paid (any error is accepted).

Read in outline only (they bill in a tokens token and move it; what each asserts of
the token rules beyond balances was not checked line by line):
`server_storage`,
`settlement_exhausts_resource_buffer`, `resources_bought_in_a_transaction_pay_for_the_rest_of_it`,
`named_reserves`, `disk_accounting_invariant`, `invites`,
`the_service_does_what_it_did_before_its_reads_were_removed`,
`every_capacity_priced_resource_is_settled`, `a_billed_transfer_moves_no_tokens_at_settlement`,
`register_and_query_resource_provider`.

### 4. Genesis on a chain

| suite | file | tests | runs on |
|---|---|---|---|
| the network token | `packages/user/Genesis/service/src/tests.rs` | 3 | chain (`packages("Genesis", "StagedTx")`), ctest `rs-test-Genesis` |

- Genesis: `a_booted_network_has_its_token_and_billing` (the token's record, all of it
  issued, billing in it and switched on);
  `what_is_left_is_released_by_a_producer_only` (`release`);
  `the_network_tokens_terms_are_served_on_the_issuers_host` (the terms page of the
  token `psi` on the host of its issuer, the account `psi`). The network's token is
  id 1, issuer `psi`, name `psi`, label `psi`.
- The package `Symbol` is deleted, and its seven chain tests with it
  (`a_symbol_goes_on_a_token_and_comes_off`, `a_token_and_its_symbol_in_one_action`,
  `a_symbol_is_bought_in_the_networks_token_and_put_on_a_token`,
  `a_symbol_is_bought_with_no_token_to_put_it_on` and three more). There is no ctest
  `rs-test-Symbol`.

No Rust chain test of Invite or Credentials references tokens directly; Invite's use of
it is exercised by VirtualServer's `invites`.

### 5. Plugin, client plugin, terminal view, query service: native unit tests, no chain

| crate | file | tests |
|---|---|---|
| `tokens-plugin` | `plugin/src/logic/tests.rs` | 20 |
| `tokens-plugin` | `plugin/src/standing.rs` | 10 |
| `tokens-plugin` | `plugin/tests/replay.rs` | 1 (replays the recording `test_tokens_live.py` writes; passes having checked nothing if there is none) |
| `tokens-client-plugin` | `client-plugin/tests/wallet.rs` | 37 |
| `tokens-client-plugin` | `client-plugin/tests/words.rs` | 19 |
| `tokens-client-plugin` | `client-plugin/tests/payment.rs` | 17 |
| `tokens-client-plugin` | `client-plugin/tests/standing_rows.rs` | 7 |
| `tokens-client-plugin` | `client-plugin/tests/view_cases.rs` | 1 |
| `tokens-cli-view` | `cli-view/tests/screen.rs` | 20 |
| `r-tokens` (query service) | `query-service/src/lib.rs`, `pages.rs` | 4 + 2 |

They test what a wallet shows and sends against a scripted host, not the ledger's rules.
Also `ui/src/lib/*.test.ts` and `ui/src/approve/ask.test.ts` (4 files, vitest).

### 6. C++ tests (one line each)

- `packages/user/Tokens/test/src/Tokens-test.cpp` (`t-Tokens-test`): 1 case, the C++
  header's schema equals the package's.
- `packages/system/Credentials/service/cpp/test/Credentials-test.cpp`
  (`t-Credentials-test`): 2 cases; creates a tokens token and buys fuel with it.
- `packages/user/Events/test/EventsTest.cpp` (`t-Events-test`): 10 cases; names tokens
  only in comments (index shapes modelled on its history); does not call the service.
- `packages/user/Tokens/test/src/TransferBench.cpp`: a benchmark with `tokens-direct`
  and `tokens-waiting` cases (its ctest name was not checked).
- `t-Invite-test`, `t-Transact-test`, `t-XSignup-test`: their sources contain no
  reference to tokens; whether the chain they boot reaches it was not determined.

### 7. Scripts that are not Rust (one line each)

- `programs/psinode/tests/test_tokens_live.py` (ctest `psinode_test_tokens_live`): one
  test on a real node, who is sent which event over WebSockets; writes the recording for
  `replay.rs` to `TOKENS_RECORDING` when that names a path (no recording without it).
- `rust/clpsi/tests/wallet_test.py`: the terminal client against a real node, phases M1
  to C9. `wallet_test.py [--keep] [--tcp]`; `CLPSI` and `CLPSI_NODE` must be given.
- `packages/user/Tokens/ui/e2e/wallet.mjs`: the wallet in Chromium with virtual
  passkeys. `PLAYWRIGHT_CORE=<dir holding node_modules/playwright-core> node wallet.mjs [port] [nameA] [nameB]`.
- `packages/user/Tokens/ui/e2e/addresses.mjs`: one token's addresses in Chromium
  (held payment, accept and claim, a set-up escrow with its order, FREEZE and the
  issuer's take, the issuer's say over holders, the holders list; and, with the test
  package TestIssuers installed and `ui/e2e/issuers.mjs` run, a FEE token and an
  OWN-BOOKS token through the standard wallet pages, then cancel and sweep). Same
  arguments; the port has no default. Asserts what the page shows.
- RUN ON THIS BRANCH (6 December, Chromium, a scratch chain of the branch's build with
  TestIssuers): `addresses.mjs` 39 passed, 0 failed (steps 8.1 to 8.3 the fee token,
  9.1 to 9.3 the own-books token, 10.1 to 10.3 cancel and sweep); `wallet.mjs` 62
  passed, 0 failed. `wallet.mjs` has no fee or own-books steps: they are in
  `addresses.mjs`.
- NOT RUN SINCE THE BALANCES WERE LAID OUT IN THREE GROUPS (branch
  `claude/wallet-groups-2404`, gofractally/psibase#2404): the token's screen is its
  three groups (yours, held for you, held by you for others) and the addresses page
  leads to it, so the steps of `wallet.mjs`, `addresses.mjs`, `terms.mjs` and
  `welcome.mjs` that read what waits, what is held, fuel or the addresses page read
  the groups now, through `ui/e2e/groups.mjs` (so do the balance steps of
  `rust/clpsi/tests/wallet_test.py`; `Www/ui/e2e/home.mjs`, which had one such
  step and once the standing-permission steps s1 to s4, is removed, and those
  steps have no walk at present: a standing permission is covered by the native
  tests of `client-plugin/tests/payment.rs` and `plugin/src/standing.rs` only). The figures above are of the layout before.
  What was run for the layout: the client plugin's tests (`tests/groups.rs`, the
  shared `groups` and `figures` cases), the terminal view's screen tests and the
  page's `src/components/balance-groups.test.tsx`, each drawing every shared case.
- `packages/user/Tokens/ui/e2e/own-list.mjs`: the person's own list of their tokens
  (gofractally/psibase#2848, stage A) in Chromium, at the wallet's own address, at a
  desk's width and at a phone's: no count, no line of zeros, a name of one's own (a
  hidden character refused), the box to find a token in, Arrange (arrows, and a row
  dragged with a mouse), By issuer (fold, no fold on what a search found, a group
  moved), a second tab following the first. `PSIBASE_HOST=<host>
  NODE_EXTRA_CA_CERTS=<ca.pem> node own-list.mjs <port>` from a directory holding
  `node_modules/playwright-core`; `HASHED_USER=1` for an account, and so an issuer,
  whose name is hashed. Not walked by it: a finger's drag, the list kept for each
  account apart (`client-plugin/tests/own_list.rs` holds that), WebKit.
- `packages/user/Tokens/ui/e2e/chain-cli.mjs`: a helper for the two above, not a test.
- `packages/user/Tokens/ui/e2e/groups.mjs`: the selectors of a token's three groups
  for every browser suite; not a test.
- `packages/user/Tokens/ui/e2e/approve-foot.mjs`: the answers of the wallet's question
  stay in sight (`approve.html`, `#decide .foot`), in Chromium or Playwright's WebKit
  (`WALK_BROWSER=webkit`), WITH NO CHAIN: it loads `approve.html` without its program
  and puts a question's words in by hand, so it checks the style sheet and nothing the
  page writes. On a phone in the dock's sheet (390 x 700) and in a low window, for two
  and four transfers of one action and for one payment with its second button: the
  question is taller than its window and, with nothing scrolled, Approve, Decline and
  the line a press answers in are whole inside it; a press at a button's middle reaches
  the button; scrolled to the end, every line is above the foot. On a desk nothing
  scrolls. `PLAYWRIGHT_CORE=<dir holding node_modules/playwright-core> node
  approve-foot.mjs [approve.html]`. No unit test can make this check (nothing is laid
  out there).
- `tools/tokens-demo/*.sh`, `tools/page-load/*.mjs`: demos and timing, not tests.

## Rule table coverage

"native" tests are in `core/src/rules.rs` unless a file is named; "chain" tests are in
`service/src/tests.rs` unless a suite is named (VS = VirtualServer, Gen = Genesis). "random sequence only" is explained at the top.

| rule line | covered natively | covered on chain | not covered |
|---|---|---|---|
| Leaving 1: `from` frozen, sender not the issuer, refused; the issuer passes and the bit stays | `the_rule_table_who_may_take`, `a_freeze_stops_both_parties_both_ways_and_unfreezing_restores_them`, `a_waiting_transfer_whose_escrow_is_frozen_...` | random sequence only | a directed chain test of a freeze that takes effect |
| Leaving 2: trustee / beneficiary by its withdraw bit | `the_rule_table_who_may_take` | `the_disk_a_transfer_uses_is_what_it_was`, `memo_and_data_...` (trustee takes); VS `metering` (beneficiary of fuel refused, any error) | |
| Leaving 2: the issuer by its right | `the_rule_table_who_may_take`, `each_case_reads_and_writes_...` | random sequence only; the refusal once the right is given up: VS `billing_takes_only_...` | a directed chain test of the issuer taking |
| Leaving 3: amount there; whole if all-or-nothing; issuer may take part | `the_rule_table_who_may_take` | random sequence only | directed chain test |
| Arrival: frozen address, anyone but the issuer refused | `the_rule_table_who_may_deposit_...`, `a_frozen_address_keeps_its_row_at_zero_...` | random sequence only | directed chain test |
| Arrival: own balance, from X or from an address whose trustee is X: lands | `an_own_balance_takes_what_its_account_sends_it_...` | the claim: `reads_for_other_services`, `the_issuer_is_an_account_...`; a take-back by the sender: random sequence only | |
| Arrival: own balance that refuses | `the_rule_table_who_may_deposit_...`, `the_issuers_rights_do_not_override_...` | VS `fees_are_owed_at_settlement_and_paid_on_request` (any error) | the error text on chain |
| Arrival: own balance, anyone deposits, no `WAIT`: lands | `the_rule_table_who_may_deposit_...` | `reads_for_other_services` and most others | |
| Arrival: own balance otherwise (ask, no row): waits under the sender | `a_first_payment_is_held_by_its_sender_...`, `an_account_that_has_not_accepted_...` | `reads_for_other_services`, `the_issuer_is_an_account_...` | |
| Arrival: waiting or unissued as destination refused | `the_rule_table_who_may_deposit_...`, `retired_never_pays_out` | random sequence only | |
| Arrival: retired lands; must be the token's issuer's | `the_rule_table_who_may_deposit_...`, `the_issuer_is_the_account_...`, `mint_and_burn_...` | a burn: `memo_and_data_...`; a wrong issuer named: random sequence only | |
| Arrival: an escrow that exists, its trustee or beneficiary | `the_rule_table_who_may_deposit_...` | `the_disk_a_transfer_uses_is_what_it_was`; VS fuel | |
| Arrival: an escrow that exists, the issuer by its right | `the_rule_table_who_may_deposit_...` | random sequence only | directed chain test |
| Arrival: an escrow that exists, anyone else (third-party bit; beneficiary refuses the token) | `the_rule_table_who_may_deposit_...`, `a_stranger_deposits_nothing_withdrawable_...` | a third party's deposit lands: VS `metering`; the two refusals: random sequence only | directed chain test of the refusals |
| Arrival: opens under the trustee's offer, on its terms | `only_the_trustee_creates_...`, `an_offer_names_...` | `the_disk_a_transfer_uses_is_what_it_was`, `memo_and_data_...`; VS fuel; Sym payment | |
| Arrival: not offered, its trustee opens it with both withdraw bits; others refused | `only_the_trustee_creates_...` | opened by its trustee: `one_accounts_activity_is_read_by_its_address`, `the_declared_layout_...`; a non-trustee refused: random sequence only | |
| Arrival: an escrow, with `WAIT`: refused | `the_rule_table_who_may_deposit_...` | random sequence only | |
| Kinds: own balance, treasury, unissued, retired, waiting, one-way, long-lived, one-way with third-party bit | both `the_rule_table_*` tests | each kind is used in some chain test (mint, burn, waiting, fuel, kind 16 and 31 offers); the per-kind who-may table is random sequence only | a chain test of the table by kind |
| `freeze` (who sets it, what cannot be frozen, kept at zero while frozen) | `only_the_issuer_sets_and_clears_the_freeze_bit`, `a_frozen_address_keeps_its_row_at_zero_...` | refusals: VS `billing_takes_only_...` ("token is unfreezable", "only the token's owner"), Gen `a_new_account_is_funded_and_can_act`; a freeze that succeeds: random sequence only | directed chain test |
| `unrecallable`, `unfreezable`: effect, cannot be turned off | `the_issuer_gives_each_right_up_for_good_and_separately` | effect: VS `billing_takes_only_...`, Gen; "cannot be turned off" for these two: random sequence only | |
| Flag `PROVE` | `a_merkle_event_is_emitted_when_any_of_the_three_bits_is_set` | `a_transfer_is_proven_by_a_merkle_event_...`; VS `a_transfer_proven_by_a_merkle_event_is_settled_like_any_other` | |
| Flag `WAIT` | `the_rule_table_who_may_deposit_...`, `an_account_that_has_not_accepted_...` | random sequence only | directed chain test |
| Unknown flag bits refused | `a_standing_order_is_set_and_cleared_...` | `a_transfer_is_proven_by_a_merkle_event_...` | |
| Standing orders: each party its own bit; cover transfers out; kept at zero | the four `a_standing_order_*` tests, `the_sender_of_a_transfer_that_waits_...` | `a_transfer_is_proven_by_a_merkle_event_...`; VS `a_payer_with_a_standing_order_on_its_fuel_is_settled`; "kept at zero by an order": random sequence only | |
| `setOrder` opening a row (trustee only, the offer's terms or the given ones) | `only_the_trustee_creates_...`, `an_escrow_is_not_set_up_on_terms_its_trustees_offer_denies` | random sequence only (every directed chain test calls `setOrder` on a row that exists) | directed chain test |
| Offers (`setOffer`: what can be offered, reserved kinds, an open row keeps its terms) | `an_offer_names_who_may_withdraw_...`, `the_kinds_the_rule_does_not_use_...` | set and read back: `reads_for_other_services`; the refusals: random sequence only | |
| Deposit with expected terms (`deposit`) | `a_deposit_that_states_its_terms_is_refused_where_the_rows_differ` | none | not on chain at all |
| Accepting A: `accept`, a claim does not accept, twice is nothing | `a_first_payment_...`, `an_account_that_has_not_accepted_...` | `the_issuer_is_an_account_...` | "twice emits nothing" on chain is random sequence only |
| Accepting B: trustees must have accepted (`setOffer`, `setOrder`, opening a row) | `an_account_that_has_not_accepted_...`, `the_totals_add_up_...` | `setState` and a claim refused: `the_issuer_is_an_account_...`; `setOffer` / `setOrder` / opening refused: random sequence only | |
| Accepting C: `allowHolder`, `denyHolder`, `forgetHolder`, `approves-holders`, `open-to-all` | `the_issuer_approves_or_rejects_an_account_in_advance_...` | `the_issuer_allows_denies_and_forgets_a_holder`, `the_issuer_is_an_account_...` | |
| Accepting C: the callback `holderAsks` | the same test, against a function in the model | only the case of a plain-account issuer, where the call cannot be made (any error) | an issuer SERVICE that answers |
| Accepting D: a rejection does nothing to what is held | `the_issuer_approves_or_rejects_...` | random sequence only | |
| Accepting E: `setState` | `a_state_is_the_accounts_own_and_is_told_to_it_alone` (`core/src/tests.rs`) | `reads_for_other_services`, `the_issuer_is_an_account_...` | |
| Accepting F: nothing is accepted for a new account at sign-up | none (it is another service) | none in Genesis now: `genesis` has no `welcome` action and the test `a_new_account_is_funded_and_can_act` is gone (a new account is given what its invite carries) | a chain test of it in the package that funds a new account |
| The issuer is the creator, for good; no NFT | `the_issuer_is_the_account_that_created_the_token_for_good` | `the_chain_agrees_with_the_model` (`getToken().issuer` after every create), `the_issuer_is_an_account_...` | |
| issuer-sees-all: fixed at creation; `getBalance` / `getEscrow`; audiences | `whether_the_issuer_sees_all_is_given_at_creation_...` | `the_issuer_is_an_account_...`, `reads_for_other_services` | |
| Queries `holders`, `tokenHistory`, `address`, `issuedTokens`, `holder` | lists only: `the_tokens_an_account_issues_are_listed_from_their_creation` (`core/src/tests.rs`) | `the_issuer_is_an_account_...` | |
| The history log: a transfer's entry under its number, two per waiting transfer, linked by the number | `a_transfer_that_waits_is_two_transfers_...`, `memo_and_data_are_in_the_transfers_log_entry_and_in_no_other_row`, `core/src/log_tests.rs` | `memo_and_data_are_in_the_log_row_and_in_no_other`, `history_keeps_a_waiting_transfers_own_tag_...`, `a_new_accounts_history_...`, `one_accounts_activity_...`, `service/src/history_tests.rs` | |
| Events: UI `Transferred`, `Supply`, `StateSet`, `OfferSet`, `OrdersSet`, `HolderSet`, `Accepted` | `query_plus_events_is_the_next_query`, `packed_events_...` (`core/src/tests.rs`), and the tests above per event | `the_chain_agrees_with_the_model` (every UI event equals the model's); audiences of `Transferred` and `Accepted` directed in `the_issuer_is_an_account_...` | |
| Events: merkle `proven` | `a_merkle_event_is_emitted_...` (count and content) | counted: `a_transfer_is_proven_by_a_merkle_event_...` | its content on chain; verifying a proof |
| An acceptance is a balance row and a UI event, and no stored history (the stored `accepted` event, its indexes and the query `accepted` are gone) | | `an_acceptance_is_a_balance_row_and_a_ui_event_and_no_stored_history`; `issuer_tests::an_issuers_service_approves_who_holds_its_token` asks `accepted(..)` and is refused | |
| Totals: sum = issued − retired; unissued = authorized − issued; retired only grows | `the_totals_add_up_over_every_way_funds_move`, `retired_never_pays_out`, `MemLedger::check` in most tests | through the model: `the_chain_agrees_with_the_model` compares each token's totals and every row with the model, and checks the model | a sum taken over the chain's own rows |
| Model == chain | n/a | `the_chain_agrees_with_the_model` (rows, the log and its indexes, day rows, UI events, every action's answer and number) | merkle events are not compared; `SetHistory` and `CleanLog` are not in the random sequence |
| Reads and writes per action | `each_case_reads_and_writes_what_the_design_says`, `no_key_is_read_twice_...` | disk bytes: `the_disk_a_transfer_uses_is_what_it_was`; VS `a_billed_transfer_moves_no_tokens_at_settlement` | gets and puts counted on chain |
| Billing: fuel deposit | none | VS `metering` and most of `chain.rs`; Gen | |
| Billing: settlement | none | VS `chain.rs`, `trace_size.rs`, `differential.rs` | |
| Billing: `init_billing` refusals | none | VS `billing_takes_only_...`: neither right given up, only `unrecallable`, only `unfreezable` | a fee receiver that does not exist; a token that does not exist; a sender that is not the service; `may_proxy` and `uncancellable` (not built) |
| The network token (`psi`, issued by the account `psi`) | none | Gen, all three tests | that `approves-holders` and `issuer-sees-all` are off is not asserted |
| The name: the issuer names its token once, unique for the issuer; what the token is called | `an_issuer_names_its_token_once_and_no_two_of_its_tokens_alike` (`core/src/tests.rs`); the rule and what is typed: `core/src/name.rs` (`how_a_token_is_called`, `what_a_person_types_for_a_token_is_what_it_is_called`, `what_an_issuer_may_call_a_token`, `a_number_that_is_no_names_code_has_no_text`) | `an_issuer_names_its_token_and_a_page_reads_what_it_is_called` | |
| The icon: a content id the issuer sets, replaces and removes | `an_icon_is_a_content_id_the_issuer_sets_replaces_and_removes` (`core/src/tests.rs`) | `a_tokens_icon_is_a_handle_the_issuer_sets_replaces_and_removes` | that the content store has the file (the service does not ask) |
| Settings by bit value (`setTokenConf`) | `a_setting_is_turned_on_by_its_bit_value_one_or_several_and_never_off` (`core/src/tests.rs`) | `a_setting_is_turned_on_by_its_bit_value_as_create_with_takes_it` | |
| The interface's named bytes (`Kind`, `TransferFlags`, `Terms`, `Orders`, `TokenSettings`, `Proxies`); the record's 128-bit volumes | none | `the_bytes_of_the_interface_have_names_and_are_one_byte`, `a_volume_above_64_bits_is_one_number_in_the_tokens_record` | |
| The address: 25 fixed bytes, a 64-bit tag (0 for none), never text; its digits as text | `an_address_is_25_bytes_fixed_and_reads_back`, `a_tag_is_its_number_in_binary_and_its_digits_in_text`, `a_tag_of_a_name_is_the_names_code_and_shows_as_the_name`, `the_key_of_an_address_row_ends_with_the_tag` (`rust/psibase/src/services/tokens.rs`); cursors: `a_cursor_is_the_rows_key_and_reads_back` (`query-service/src/pages.rs`) | `the_declared_layout_of_an_address_row_is_this_services`; an address row is 40 + 40 bytes, billed 117: `the_disk_a_transfer_uses_is_what_it_was` | the size of the by-trustee display index entry (70 bytes by that test's comment) is asserted by no test |
| A transfer's number (`Seq`): 8 bytes, digits as text, its high half the block's time | `rust/psibase/src/services/tokens.rs` (scalar tests) | `numbers_grow_within_a_transaction_across_transactions_of_a_block_and_across_blocks` | |
| The query schema: named scalars and their text forms; the list forms `addresses`, `tokensStats`, `tokensByName`, `holderStates` | none | `the_schemas_values_have_named_types_and_their_text_forms`, `the_list_forms_answer_in_the_order_asked_and_refuse_what_the_single_form_refuses` | |
| A tag as a person sees and types it; a sub-account's name is a name's 64-bit code | `a_name_that_is_a_tag_is_the_names_64_bit_code_and_reads_back`, `a_tag_is_shown_as_its_name_or_its_decimal_number_and_typed_back`, `an_address_says_its_tag_as_the_name_it_is_or_as_its_number` (`client-plugin/api/src/lib.rs`); `a_sub_account_is_made_under_its_names_code_as_the_tag_and_what_is_no_name_is_refused_in_words` (`client-plugin/tests/payment.rs`) | none | |
| Issuer overrides (DESIGNED, NOT BUILT) | none | none | all of it |
| Cancelling an issuance (DESIGNED, NOT BUILT) | none | none | all of it |

## Not covered today

1. **An issuer that is a real on-chain service answering the accept callback.** No
   service in the repository implements `holderAsks` (searched `packages/`, `rust/`,
   `programs/`, `libraries/`: only the token service's own call site, the shared
   declaration and the C++ header name it). Natively the issuer "service" is a function
   in the model. On chain every issuer is a plain account, so the only path run is the
   call that cannot be made, and the test accepts any error for it.
2. (Closed: the stored `accepted` history event is removed. Who accepted is state: the
   balance row, and for a token whose issuer sees all the display index behind
   `holders`. Test: `an_acceptance_is_a_balance_row_and_a_ui_event_and_no_stored_history`.)
3. **Issuer overrides / proxies.** Nothing exists in code: no `proxies` or `may_proxy`
   on the token row, no `TRANSFER` / `ACCEPT` / `SET_UP` / `READ` handlers, no
   `baseTransfer` / `baseDeposit` / `baseSetOrder` / `baseSetOffer` / `baseGetEscrow`,
   no `setProxies`, `giveUpProxy` or `issuerEvent`, and none of the hostile-issuer tests
   the design lists in its section d.
4. **Cancel and sweep.** Nothing exists in code: no `uncancellable`, `cancel`, `sweep`,
   and none of the tests the design lists.
5. **Billing refusing an unsuitable token.** Tested: both rights kept, only
   `unrecallable`, only `unfreezable`. Not tested: a fee receiver that does not exist, a
   token that does not exist, `init_billing` sent by anybody but the service. Not built,
   so not testable: `may_proxy` = 0 and `uncancellable`.
6. **Freeze on chain.** No directed chain test freezes an address and then shows a
   party refused, the issuer passing, or the unfreeze restoring it. On chain there are
   only the refusals to freeze (unfreezable token, not the issuer) and the random
   sequence. The browser script `addresses.mjs` step 6 walks a real freeze, by hand-run.
7. **The merkle event on chain.** Covered as a count of calls to `events::event`
   (when it is emitted and when not) and as "settlement still works". Not covered: the
   event's content on chain, and verifying a proof made from it.
8. **Deposit with expected terms on chain.** `deposit` is called by no chain test, and
   the random generators never produce it. Natively only.
9. **Rule lines that on chain are reached only by the random sequence**, with no test
   that fails if they are not reached: the issuer taking and depositing by its right;
   all-or-nothing; a frozen destination; the `WAIT` flag; `setOrder` opening a row and
   its refusals; `setOffer`'s refusals; `setOffer` / `setOrder` before `accept`; a
   rejection in advance leaving a holder as it was; the two refusals of a stranger's
   deposit into an escrow; an escrow with `WAIT`; the per-kind table.
10. The network token's `approves-holders` and `issuer-sees-all` being off are not
    asserted. (`genesis` has no `welcome` action any more.)
11. (Answered: Genesis's chain tests, three now, run as ctest `rs-test-Genesis`.)
12. (Answered: `README.md`'s "Testing" table names tests that exist; its browser rows
    were not re-read against the walk scripts.)

Not determined while writing this: which rule lines the fixed seed of the random
sequence actually reaches (it would have to be run with counters); what the thirteen
VirtualServer tests read in outline assert beyond balances; whether `t-Invite-test`,
`t-Transact-test` and `t-XSignup-test` reach tokens.

## Added on this branch (proxies, cancel, example issuer services)

State as of the run of 5 December on this Mac (arm64, wasmtime). "done" names the tests.

| what | where | state |
|---|---|---|
| Proxies in the core, with a mock issuer: every outcome for every group, base actions, the mutual exclusion, the hostile cases, damage confined, `issuerEvent` | `core/src/proxies.rs` (12 tests, native) | done |
| Cancel and sweep in the core | `core/src/cancel.rs` (5 tests, native) | done |
| `transfer`'s `terms` byte: stated and differing refused, 0 lands; no stored row has terms 0 | `core/src/rules.rs` (native); chain: `issuer_tests::a_freeze_a_proof_and_stated_terms_on_a_chain` | done |
| Example issuer services (Rust, test-only): the package `TestIssuers`, `test-issuers/`: `ti-approve` (`ACCEPT`: its list, or everybody, by token), `fee-issuer` (`TRANSFER`: 1% by the base transfer, then continue), `ti-allow` (`TRANSFER`: non-transferable or allow-listed, by token), `bk-issuer` (all four groups handled: its own books, `issuerEvent`), `ti-hostile` (modes), `ti-fuzz` (the model's handler, for the model == chain test). The own-books issuer is `bk-issuer`: `books-issuer` is too long for an account name | `test-issuers/*/src/lib.rs` | done |
| An issuer that is a real service answering `onAccept` on a chain (abort, continue, advance records not asked, the token's number honoured, a stranger calling the handler refused); who accepted read from state (the balance rows), and the query `accepted` refused as no field of the schema | `issuer_tests::an_issuers_service_approves_who_holds_its_token` | done |
| A fee token through the ordinary transfer (fee by `baseTransfer`, then continue; no fee on burns, to the issuer, the issuer's own, or out of an escrow; too little fails whole) | `issuer_tests::a_fee_token_charges_its_fee_through_the_ordinary_transfer` | done |
| A non-transferable and an allow-listed token of one issuer (abort / continue by token) | `issuer_tests::a_token_moves_only_where_its_issuers_contract_allows` | done |
| A token that keeps its own books: accept, transfer, burn, `getBalance`, the query `address` (through `readAs`), set-up refused, history with flag 128, nothing in the token service's own tables | `issuer_tests::a_token_whose_books_are_its_issuers_answers_the_same_calls` | done |
| The hostile issuer on a chain: takes by the base transfer then continue; freezes then continue; calls the proxied transfer again from inside the handler (bounded, see below); clears its bit then continue; handled; abort; the issuer's own top-level transfer proxied; base actions refused for a stranger, without the bit, and for another issuer's token; ten kinds of attempt on another issuer's token, each from inside the handler and as its own action, the other token compared whole (every table) after each; then cancels and sweeps its own token | `issuer_tests::a_hostile_issuers_damage_stays_in_its_own_token` | done |
| Every group with continue / handled / abort on a chain (a service on the issuer's account that answers by the question), `mint` never asked, base read, giving the rights up, the mutual exclusion in `createWith` and `setTokenConf` | `issuer_tests::every_group_of_actions_is_proxied_with_every_outcome` | done, except an `ACCEPT` abort by that service (every account number tried is even; the abort is in the `ti-approve` test) |
| A freeze, directed; the content of a merkle event; stated terms and the withdraw / re-open / re-publish sequence | `issuer_tests::a_freeze_a_proof_and_stated_terms_on_a_chain` | done |
| Cancel and sweep end to end: who may cancel; every action refused afterwards (holder, stranger, issuer, base actions); reads still answer; the issuer sweeps before the deadline, a stranger is refused; after it a stranger sweeps rows, the offer, the holder record and the record; leftovers under the number swept by anybody; a number that never was refused; the next token gets a new number | `issuer_tests::a_cancelled_token_moves_no_more_and_is_swept` | done |
| What a stranger who sweeps is paid, with billing on | `VirtualServer`: `whoever_sweeps_a_cancelled_token_is_not_credited_rows_it_did_not_pay_for` | done: eight address rows freed each time, each 80 bytes with its key (40 + 40) and billed 117; the sweeper is credited nothing (its fuel falls by its transaction's cost, as when it frees nothing), and the freed bytes go to the pool |
| The model == chain property test with proxied tokens, cancel and sweep (the model's handler on every issuing account, `ti-fuzz`) | `tests::the_chain_agrees_with_the_model` | done: 621 actions succeeded on both, 121 questions put to issuers |
| A ctest target for Genesis's chain tests | `packages/CMakeLists.txt`: `rs-test-Genesis` | done |
| A trustee's own query service reads its rows and its transfers (#2410): `heldBy`, and from the history log `transfersOf` and `transfersIn` (in place of `eventsOf`) | core `proxies::a_trustees_own_sub_account_reads_what_its_trustee_holds`; chain tests in `service/src/issuer_tests.rs` with the test trustee `ti-hold` and `r-ti-hold` (in TestIssuers; its doors `/transfers` and `/transfer`) | done |

Not done, or limited:

- `rust/clpsi/tests/wallet_test.py`: M1 to M3 pass (66 checks: the wallet's tokens
  operations through clpsi); it STOPS IN M4 at its second headless start, where clpsi
  shows "alice's key was replaced ... Sign in again" and never the balance. That text
  is clpsi's own sign-in check (`rust/clpsi/src/signin.rs`, the stored session's key
  against the account's), not a tokens answer. Run with `CLPSI_HOST` set to another
  host name because `psibase.localhost` was another session's node; whether the host
  override or a defect in clpsi's sign-in at this tip causes it is not established.
- `programs/psinode/tests/test_tokens_live.py` passes (78 s), run directly with a
  Python that has `websockets`; its recording feeds `plugin/tests/replay.rs`
  (`TOKENS_RECORDING=/tmp/t2-proxies/tokens-recording.json`).
- The action service's wasm grew: code 248,774 bytes (was 201,934), module 272,721 (was
  225,177); data 22,867, within its unchanged limit of 23,000. The limits on the wasm's
  size were removed by the owner's word (2026-12-06: "size guard can be removed for
  .wasm size"); the memory limits (pages, grow sites, data) stand.
- A handler that calls the proxied action without end cannot be shown ending at the
  node's bound in the tester: the tester's own packing of a trace stops at 64 levels of
  nesting (about four per call), and psitest then dies with "pssz: max depth exceeded".
  `ti-hostile` therefore stops itself after four questions (and shows two levels deep
  succeeding). What a node does with such a trace is not tested here.
  (On head's node, merged into the demo line 2026-12-06, the bound is the call depth of
  gofractally/psibase#2409: "call depth exceeded: at most 14 nested calls", held by
  VirtualServer's `call_limits` tests. The 26 tests here pass under it unchanged; none
  expected the old endings "transaction has expired" or "Too many database handles".)

## How to run every suite

Build tree assumed: `~/psibase-t2-build/cmake`. Each says where its text comes from; those run on this branch are in the block
"Commands run on this branch" below.

Native Rust (from `packages/user`; the workspace builds for wasm by default, so the host
target is named):

```sh
# core and plugin. Verified from packages/user/Tokens/README.md ("Testing").
cargo test --release --target "$(rustc -vV | sed -n 's/host: //p')" -p tokens-core -p tokens-plugin
# client plugin. Verified from client-plugin/README.md.
cargo test -p tokens-client-plugin --target "$(rustc -vV | sed -n 's/host: //p')"
# terminal view. Verified from cli-view/README.md.
cargo test -p tokens-cli-view --target "$(rustc -vV | sed -n 's/host: //p')"
# query service's unit tests: NOT verified from any file; by analogy, -p r-tokens.
```

The client plugin's tests, its interface's and the terminal view's are the ctest entry
`Tokens-client-tests` (`rust/CMakeLists.txt`, in the form of `Profiles-client-tests`; added on
`claude/long-names-walk-fixes` and not run through ctest there: no full build).

Chain tests through the tester. The test names and commands are verified from
`packages/CMakeLists.txt` (`add_usr_cargo_psibase_test`, `add_sys_cargo_psibase_test`)
and from `wasm/packages/CTestTestfile.cmake` in the build tree:

```sh
# ctest names: rs-test-Tokens, rs-test-Genesis, rs-test-VirtualServer (also rs-test-Nft, rs-test-Credentials)
ctest --test-dir ~/psibase-t2-build/cmake -R '^rs-test-(Tokens|Genesis|VirtualServer)$'
# what rs-test-Tokens runs (verbatim from the build tree):
~/psibase-t2-build/cmake/rust/release/cargo-psibase test \
  --manifest-path ~/psibase-t2/packages/user/Tokens/service/Cargo.toml \
  --target-dir ~/psibase-t2/packages/user/target \
  --psitest=$HOME/psibase-t2-build/cmake/psitest
# VirtualServer: the same with packages/system/VirtualServer/service/Cargo.toml and
# --target-dir packages/system/target (verbatim from the build tree).
```

The `ctest --test-dir ... -R` form is standard ctest and is not taken from a file; the
top-level `CTestTestfile.cmake` of the build tree includes `native`, `rust` and `wasm`.

Genesis: `rs-test-Genesis` (added on this branch; `ninja` once so that ctest knows it).

Commands run on this branch on 5 December (each as written; `<host>` is
`aarch64-apple-darwin` here):

```sh
# core, native (plain `cargo test` in the crate builds for wasm and cannot run):
cd packages/user/Tokens/core && cargo test --release --target <host>            # 66 passed
# Tokens chain suite; a name runs the tests that contain it (one failing test stops the module):
~/psibase-t2-build/cmake/rust/release/cargo-psibase test \
  --manifest-path ~/psibase-t2/packages/user/Tokens/service/Cargo.toml \
  --target-dir ~/psibase-t2/packages/user/target \
  --psitest=$HOME/psibase-t2-build/cmake/psitest [issuer_tests | <test name>]      # 22 of 23; the footprint test fails
# the same command with packages/user/Genesis/service/Cargo.toml                    # 2 passed
# the same with packages/system/VirtualServer/service/Cargo.toml and --target-dir packages/system/target
#   (after `ninja`, which rebuilds the Tokens package it installs)                 # 26 passed, the differential test SKIPPED (no baseline set)
ctest --test-dir ~/psibase-t2-build/cmake -R '^t-(Tokens|Credentials|Invite|Transact|Events|XSignup)-test$'   # 6 passed
```

The example issuers on a scratch chain (run on this branch for the browser scripts; the
package is in the build tree's index after `ninja`; `ui/e2e/issuers.mjs` does the
second line and the issuers' fuel):

```sh
~/psibase-t2-build/cmake/rust/release/psibase install -a http://<host name>/ \
  --package-source ~/psibase-t2-build/cmake/share/psibase/packages -y TestIssuers --proxy unix:<chain dir>/socket
# then, as each service's own account: fee-issuer newToken, bk-issuer newToken; anybody: fund(account, amount)
```

C++ (names and commands verified from the build tree's `CTestTestfile.cmake` files;
working directory is the build tree):

```sh
ctest --test-dir ~/psibase-t2-build/cmake -R '^t-(Tokens|Credentials|Events|Invite|Transact|XSignup)-test$'
# each is: ./psitest -v <Name>-test.wasm -s
```

On a node (verified from `programs/psinode/CMakeLists.txt`, `add_psinode_test`, and the
build tree; working directory `programs/psinode/tests`, `PYTHONPATH` set by ctest):

```sh
ctest --test-dir ~/psibase-t2-build/cmake -R '^psinode_test_tokens_live$'
# then, to replay its recording (from the header of test_tokens_live.py):
cargo test -p tokens-plugin --test replay
```

Terminal client (verified from the header of `rust/clpsi/tests/wallet_test.py`; `CLPSI`
and `CLPSI_NODE` have no default, `rust/clpsi/dev-build.sh` says where the binary is):

```sh
CLPSI=<clpsi binary> CLPSI_NODE=<dir with psinode, rust/release/psibase, share/psibase/packages> \
  python3 rust/clpsi/tests/wallet_test.py [--keep] [--tcp]
```

Browser (verified from the headers of `ui/e2e/wallet.mjs` and `ui/e2e/addresses.mjs`;
they need a running node, and the port has no default in `addresses.mjs`; `PSIBASE`,
`CHAIN_DIR` and `PSIBASE_HOST` as `chain-cli.mjs` reads them):

```sh
PLAYWRIGHT_CORE=<dir holding node_modules/playwright-core> node packages/user/Tokens/ui/e2e/wallet.mjs <port> [nameA] [nameB]
PLAYWRIGHT_CORE=<dir holding node_modules/playwright-core> node packages/user/Tokens/ui/e2e/addresses.mjs <port> [nameA] [nameB]
```

As run on this branch (a scratch chain `<name>` on port 8664; each from a copy of
`ui/e2e` in a directory of the run's own):

```sh
PSIBASE_HOST=<name>.lvh.me PSIBASE_CA=$HOME/.psibase-dev-ca-lvh tools/page-load/boot-chain.sh ~/psibase-t2-build/cmake 8664 /tmp/<name>-chain
(cd ~/psibase-t2-build/cmake && ./rust/release/psibase install -a http://<name>.lvh.me/ --package-source share/psibase/packages -y TestIssuers --proxy unix:/tmp/<name>-chain/socket)
export PSIBASE_HOST=<name>.lvh.me PSIBASE=$HOME/psibase-t2-build/cmake/rust/release/psibase CHAIN_DIR=/tmp/<name>-chain PLAYWRIGHT_CORE=<dir holding node_modules/playwright-core>
node issuers.mjs 8664        # fuel for fee-issuer and bk-issuer, and their tokens
node addresses.mjs 8664      # 39 passed, 0 failed
node wallet.mjs 8664         # 62 passed, 0 failed
```

The page's own unit tests (verified from `ui/package.json`: `"test": "vitest run"`; the
`yarn` invocation itself is not taken from a file):

```sh
export PATH="$(brew --prefix node@22)/bin:$PATH"   # UI builds need node 22
cd packages/user/Tokens/ui && yarn test
```

## The terms page and the read grant (branch `claude/token-terms-page-2404`)

What is tested, where, and how it was run on 5 December on this Mac (arm64): `TERMS-PAGE.md`
and `APP-READ-GRANT.md`, each under "Tests". The chain suites were run with the tools and
the unchanged packages of the build tree of the base (`~/psibase-t2-build/cmake`, at the
commit this branch starts from) and this branch's own target directory:

```sh
~/psibase-t2-build/cmake/rust/release/cargo-psibase test \
  --manifest-path packages/user/Tokens/service/Cargo.toml \
  --target-dir ~/psibase-terms-build/user-target --psitest=$HOME/psibase-t2-build/cmake/psitest
# the same with packages/user/Genesis/service/Cargo.toml
cd packages/user && cargo test --release --target <host> --target-dir ~/psibase-terms-build/target \
  -p tokens-terms -p tokens-plugin -p tokens-client-plugin -p tokens-cli-view
cd packages/user/Tokens/ui && yarn vitest run
```

`ui/e2e/terms.mjs` (the page in a browser) needs a running chain and has not been run.
