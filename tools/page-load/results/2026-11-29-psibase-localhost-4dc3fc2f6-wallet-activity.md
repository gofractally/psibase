# Wallet activity after load: https://psibase.localhost:8563

- commit `4dc3fc2f6`; 2026-11-29T18:02:03.073Z; Apple M5 Max, 18 cores; 1-minute load average 3.2; Chromium 159.0.8154.6, headless
- account `plumdsxy` (signed in by importing its key file); transfers go to `plumdsxyc1`

## The data set, as queried

| | tokens held | precisions | waiting for the account | awaiting others | history entries | by kind | counterparties | auto-accept |
|---|---|---|---|---|---|---|---|---|
| tokens2 | 5 | 0, 2, 4, 6, 8 | 3 | 3 | 1013 | 500× kind 6, b = the account; 502× kind 6, a = the account; 3× kind 7, a = the account; 3× kind 7, b = the account; 5× kind 3, a = the account | 6 | true |
| old | 5 | 0, 2, 4, 6, 8 | 3 | 3 | 1003 | 503× credited; 500× debited | 6 | true |

Old wallet, the activity query as the page sends it (no paging), per token: #11: 200 rows, 21910 B; #12: 199 rows, 22394 B; #13: 202 rows, 23145 B; #14: 200 rows, 23317 B; #15: 202 rows, 23954 B. All entries per token: {"11":200,"12":199,"13":202,"14":200,"15":202}.

tokens2, the first history page as the plugin asks it (last: 25): 4437 B.

## Idle (120 s, nobody touching the page)

| Wallet | HTTP requests | per minute | of them preflights | WebSocket frames in / out | per minute | what |
|---|---|---|---|---|---|---|
| old wallet (network.<root>/tokens) | 100 | 50 | 48 | 0 / 0 | 0 | 16× POST accounts/graphql getAccounts; 16× GET chainmail/api/messages; 16× preflight chainmail/api/messages; 12× preflight accounts/graphql; 12× POST tokens/graphql balChanges; 12× preflight tokens/graphql; 8× POST chainmail/graphql getSavedMsgs; 8× preflight chainmail/graphql; frames: none; sockets: none |
| tokens2 wallet (tokens2.<root>/) | 0 | 0 | 0 | 0 / 0 | 0 | none; frames: none; sockets: wss://x-events/subscribe |

## One transfer of 1 token

"submit" is from the click that sends until the page had been quiet for 3 s (or 20 s had passed: "not settled" means the page was still asking, i.e. it polls).

| Wallet | step | seconds | HTTP requests | of them preflights | WebSocket frames in / out | what |
|---|---|---|---|---|---|---|
| old wallet (network.<root>/tokens) | filling the form | 4.1 | 9 | 1 | 0 / 0 | 3× GET profiles/avatar/plumdsxyc1; 2× GET network/common/chainid; 1× POST accounts/graphql getAccounts; 1× preflight accounts/graphql; 1× POST accounts/graphql getAccount; 1× GET profiles/avatar/plumdsxy |
| old wallet (network.<root>/tokens) | submit (toast after 1807 ms) | 5.1 | 42 | 5 | 0 / 0 | 13× POST accounts/graphql getAccounts; 6× POST tokens/graphql token; 2× POST accounts/graphql getAccount; 2× GET network/common/chainid; 2× GET profiles/avatar/plumdsxyc1; 1× preflight tokens/graphql; 1× POST vserver/graphql getBillingConfig; 1× preflight vserver/graphql; 1× POST auth-sig/graphql account; 1× preflight auth-sig/graphql; 1× GET transact/common/tapos/head; 1× preflight transact/common/tapos/head; 1× POST transact/push_transaction; 1× preflight transact/push_transaction; 1× POST tokens/graphql userBalances; 1× POST tokens/graphql userTokensWithActivity; 1× POST tokens/graphql balChanges; 1× GET profiles/avatar/plumdsxyc2; 1× GET profiles/avatar/plumdsxyc4; 1× GET profiles/avatar/plumdsxyc3; 1× GET profiles/avatar/plumdsxyc5; 1× POST tokens/graphql userPending; frames: none; largest answers: POST transact/push_transaction: 52135 B, POST tokens/graphql balChanges: 22017 B, POST tokens/graphql userPending: 1214 B |
| tokens2 wallet (tokens2.<root>/) | filling the form | 1.8 | 0 | 0 | 0 / 0 | none |
| tokens2 wallet (tokens2.<root>/) | submit (toast after 1452 ms) | 4.4 | 14 | 6 | 1 / 0 | 2× POST accounts/graphql getAccounts; 1× preflight accounts/graphql; 1× POST tokens2/graphql token; 1× preflight tokens2/graphql; 1× POST vserver/graphql getBillingConfig; 1× preflight vserver/graphql; 1× POST accounts/graphql getAccount; 1× POST auth-sig/graphql account; 1× preflight auth-sig/graphql; 1× GET transact/common/tapos/head; 1× preflight transact/common/tapos/head; 1× POST transact/push_transaction; 1× preflight transact/push_transaction; frames: 1× wss://x-events/subscribe in events; largest answers: POST transact/push_transaction: 28773 B, POST auth-sig/graphql account: 199 B, POST tokens2/graphql token: 154 B |
| tokens2 wallet (tokens2.<root>/) | History open and untouched; a transfer made in a second tab of the same account (rows 28 → 29, new row after 2253 ms) | 5.2 | 3 | 0 | 1 / 0 | 1× POST accounts/graphql getAccounts; 1× POST tokens2/graphql history; 1× POST tokens2/graphql tokens; frames: 1× wss://x-events/subscribe in events; largest answers: POST tokens2/graphql history: 4463 B, POST tokens2/graphql tokens: 741 B, POST accounts/graphql getAccounts: 77 B |
