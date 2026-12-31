# Codex track · Psi Pit on psinodew

Implement the Rust side of the [common protocol](IMPLEMENTATION.md). Build Psi Pit separately from Psibase. The included [executable example](pit/example.mjs) covers the signed quotation and two-leg settlement model. It is a starting point for app tests. The browser node must execute deployed services for integration.

## 1 · Market without a shared trading account

Bob is the maker. Governance sets up a Sandboxed child `bob+2`, labels it `pit`, funds only the resources intended for that account and selects a hard- or soft-linked trading policy. Bob need not have account keys. Register a limited trading public key, trusted statement verifier digest, allowed markets, exposure limits and exact escrow conventions. Issuing a quote requires no chain action. An authorized trader signs only the quote. Alice, the taker, usually trades as **alice** with her existing transaction auth. An organization may explicitly choose `alice/bot` instead. A private quote then names that numeric bot ID.

In a pooled exchange such as `ex:bob/balance`, exchange-administered code owns the movement decision. Here the maker is the sender of its own leg. Code installed under a child can still spend what that child controls. With a soft link the service can also exercise runAs for that child. A pin reduces publisher upgrade power but does not secure mutable dependencies, key handling or parent governance. The UI must explain the selected trust model. The app operator need not hold funds, match centrally, sign for users or maintain a mandatory market list. Keep optional relays generic and minimize logs. This architecture does not determine any host's legal obligations.

## 2 · Discovery and order book

Use the existing public-room infrastructure only for transport, discovery and peer connectivity where it supports generic topics, data channels and private responses. Keep a separate binary app protocol so a public chat history never becomes the trading database. If room transport lacks binary, use an adjacent data channel on the same connections. Require no on-chain market registration. Resolve trustworthy token identities and precision from the chain.

```text
topic = SHA256(ASCII("psibase/pit/book/1\0") || chainId[32]
               || LE32(min(tokenA,tokenB)) || LE32(max(tokenA,tokenB)))
```

1. Peers subscribe by pair and exchange short snapshots then incremental signed ads. Carry maker, chain, market orientation, side, ad ID, revision, price as a rational, size bounds and expiry. Deduplicate by maker + ID. Keep only the highest revision. A newer withdrawal suppresses reappearance of older messages until their admissible deadline. Bound memory, verify origin and cap message size, per-peer rates and expiry. Sample peers and relay deltas instead of opening a full mesh. Bootstrap from multiple peers after reconnect.
2. Show a live two-sided book, cumulative depth chart, freshness, available size and a clearly separate firm quote panel. Merge by exact rational price. Remove stale ads without intervention. Aim for 500 simulated participants updating or retracting near-market ads every ten seconds, with slower ads refreshed for hours or days. Test out-of-order snapshots, spam, disconnected peers, floor/ceiling rounding and reconnect. Visible depth is indicative, never guaranteed.
3. Broadcast an RFQ with side, constraints, request ID and private reply address. A wallet may request quotes automatically when an ad is selected. Replies are private to the requesting peer and name the intended numeric taker. Default firm window 10 seconds. The maker chooses price, min and max. The taker chooses actual size. Avoid double-offering inventory with a local outstanding-quote ledger. No protocol reservation is implied.
4. A public, fully executable standing quote is optional. It has taker=0 and min=max. First successful settlement wins. Revisions of one live family share one replay key and immutable last deadline, typically 15 seconds. Older signed revisions remain executable until their own expiry absent a committed cancel or fill. Replacing an ad only changes peer views. Do not rely on the maker seeing the fill promptly enough to stop refreshing. Opening a fresh family can overlap exposure. Wait for finality/expiry or account for both.
5. An optional eligibility query can answer whether a presented valid quote is currently fundable, disclosing only a boolean. Require the exact signed quote and intended requester, bound probes and return no balance. Avoid an arbitrary threshold oracle. Results are advisory, reveal at least a lower bound and cannot hide otherwise public state. This optional query belongs to the app.

## 3 · Firm quote bytes and checker

The [signed wire example](pit/quote-vector.json) contains the 220-byte signed statement, signature, dynamic claim and detached proof. One quote profile supports a private range and a public full-size order. All time values are seconds from chain time. All integers are unsigned little-endian, fields contiguous, fixed size, exact order. Uncompressed 65-byte P-256 key. No JSON, decimal quantities or host memory padding. The peer signature is a strict 64-byte low-S P-256 signature (r || s) over SHA-256 of the following raw bytes. Use the chain's approved deterministic implementation and the usual verifier ABI. The custom checker must be deployed, held and admitted. Its hash belongs to the authorized policy configuration.

```text
"psibase/pit/1\0" | chainId[32] | pitService:u64
makerChild:u64 | authSequence:u64 | taker:u64 | quoteId[16] | revision:u32
validFrom:u64 | expires:u64 | baseToken:u32 | quoteToken:u32 | makerSide:u8
priceNum:u64 | priceDen:u64 | minBase:u64 | maxBase:u64 | tradingKey[65]
```

**On-chain projection.** Keep the original message and signature for peer transport. For settlement split the verified information as follows. Byte ranges are half-open and zero-based. The [codec](pit/evidence.mjs) and [test vector](pit/quote-vector.json) define the exact transformation.

```text
rawData[169] = statement[14..94] || statement[98..155] || SHA256(tradingKey[65])
proof[133]   = revision:u32 || tradingKey[65] || signature[64]
```

The static verifier checks exact lengths and key encoding, verifies the key fingerprint and rebuilds the 220-byte message from its fixed domain, rawData[0..80], proof[0..4], rawData[80..137] and proof[4..69]. Verify the final 64 bytes as the maker signature on that message. Dynamic policy matches the accepted checker hash, enrolled trading key fingerprint, chain, application, child, sequence, taker, family ID, time, assets, side, price and size bounds to the complete transaction and live state. It never reads the signature, full public key or peer revision. These fixed lengths describe this application format. They impose no limit on arbitrary client claims.

- `quoteId = LE64(finalDeadline) || random[8]`. Never reuse the nonce with the same deadline. Verify the deadline from the ID itself. The fixed family limit prevents a later-issued revision extending the replay horizon. Reject expiry beyond that limit. For the short-lived profile require a positive signed interval and finalDeadline − validFrom ≤ 15. The revision orders peer updates only. Replay identity excludes revision, price, taker, signature and action bytes.
- `makerSide=0` sells base. `makerSide=1` buys base. Price is quote **atoms** per base **atom**. Reject zero price components, zero amount, reversed or zero bounds, identical tokens, unapproved checker or key, self-match, or out-of-range values. Require exact private taker or public full fill. All account references are numeric. Chain, app, sender and current child authSequence must match. Policy records are keyed by actual child, separate from issuer keys for other uses.
- For maker sells compute `ceil(q × priceNum / priceDen)` in checked u128 using quotient and remainder. For maker buys use floor. Reject zero output or u64 overflow. A seller receiving 100,000 USD cents for 50,000,000 BTC atoms uses 1/500. No floating point. Taker enforces its own limit on the final rounded amounts. One partial selection consumes **the whole quote**. Request a new quote for any unfilled balance.
- If policy key or scope changes should invalidate outstanding offers, increment the child's authSequence via its current auth service. A rename never needs that. A new build of a soft-linked policy chooses whether to keep or retire old quote formats. It must preserve expired, cancelled and spent outcomes.

### Delivering the offer and checking it before signing

Use the numeric maker ID in the signed statement. Neither peer derives a plugin, verifier or authority from a slash label. Bob may rename the account without changing his quotes. Alice’s Pit plugin receives the statement and proof from a peer and splits the signed offer as above and attaches the result with prove (tx_prove_ref) using its own approved validator (e.g. pit+255). Its code hash belongs in the Claim. Bob’s child policy separately maps the enrolled trading key and accepted checker hash to that numeric child.

Pit and the Tokens plugin own the trade template. Tokens confirms the approved amounts, rate, numeric IDs, routes, deadline and aggregate spend across all fills. The following is application pseudocode. The owning plugin adds each action. The quote travels from the plugin that received it.

```text
Pit       tx = open_transaction()
Pit       ref = tx.prove("pit+255", rawData, proof)
Pit       ask Tokens to join this handle with the offer, size and ref
Tokens    tx.add_allowed(payment, how)                        // Alice
Tokens    tx.add_as_allowed(makerChild, delivery, [ref], how)
Pit       tx.submit()
```

For several fills attach the additional offers and let Tokens append the authorized actions before the same submit. A digest alone would leave the dynamic policy without the complete signed terms, since the ordinary transfer arguments do not contain them.

[Supervisor](SUPERVISOR.md) validates static evidence on the completed transaction. A valid signature alone says nothing about the key’s current role. There is no additional node query. At submission the node verifies the proofs, authorizes each root and returns any refusal through the host. Pit reports a rejected settlement separately from an unknown submission. The optional discovery probe in §2 has no role in signing.

## 4 · Settlement trace

Let A be Alice's token-specific `{alice,alice,16,0}` escrow and B be `{bob+2,bob+2,16,0}`. Kind 16 is a draft app convention under the trustee. Check that it is available when enrolling. Each party explicitly opens its own rows per token, e.g. `tokens.setOrder(token,address,false,39)`. Terms 39 = both withdraw bits (1+2), third-party deposits (4), keep at zero (32). Require the exact terms and no standing-order indirection. Only plain, reviewed assets with no relevant proxies or alternate transfer semantics qualify. Reject frozen and unsupported paths. No change to Tokens, no exchange-owned reserve and no implicit acceptance of unsolicited balance credits.

```text
maker sells 0.10 .. 0.80 BTC at 2,000 USD/BTC  ·  Alice selects 0.50 BTC

claim[0]    Alice's ordinary transaction-verifier claim
proof[0]    Alice signs the complete transaction including claim[1]
claim[1]    Approved Pit checker hash, dynamic terms and key fingerprint
proof[1]    Peer revision, public trading key and maker signature

root[0]     alice → tokens.transfer(USD, A, B,   100000, "", [], 0, 39)
root[1]     bob+2 → tokens.transfer(BTC, B, A, 50000000, "", [], 0, 39)
```

When the maker buys, the taker sends base first and the maker sends quote second. The address owner follows the sender. If trading as a bot, use its numeric ID in every taker field. The example uses one ordinary local key and one offer. The host handles arbitrary app evidence counts within its resource budget. A different local signing scheme needs the corresponding signer support. The senders can have independent auth services.

| Phase | Calls and effects |
|---|---|
| Proof stage | Native checker validates the taker's transaction proof(s) and the distinct maker statement proof. No exchange authority is inferred from the proof alone. |
| Admission | Transact.checkFirstAuth asks only accounts.decider(alice) under READ_ONLY. No maker consume. |
| Root 0 | Transact starts billing to the raw taker, calls the decider for Alice, then executes her exact payment. |
| Root 1 | Transact calls accounts.decider(bob+2) and checks the maker as the actual sender. Policy requires the Transact caller, Sandboxed mode, honest matching checker and entire live template, amount and both routes. It marks the ID once in its own table during actual auth. Tokens executes delivery. |
| End | Both legs and marker commit atomically with billing. Failure at any point rolls them back together. Final settlement discloses the exercised terms and transfers. Unused ads and quotes stay off chain. |

There is no maker signature over Alice's final transaction, no taker-to-maker auth recursion and no additional Pit submit action. The single-fill Pit policy accepts exactly these two roots. This constraint belongs entirely to Pit. Compare every argument including sender, service, method, token, addresses, amounts, memo, data, flags and terms. Reject extra roots, duplicate maker calls, proxy routes, waiting deposits or unrelated authorization. Check positive immediate credit by the exact supported Tokens behavior and escrow constraints. Never infer receipt merely from a similarly shaped untrusted service call.

**Node-side state checks.** Require raw and effective identities to agree on both legs. For a child require `state == 0`. HELD routes the raw child to Accounts for denial. AS_PRIMARY is incompatible with this profile. A hold is temporary and does not advance authSequence. Eligibility after release is determined by current policy, deadline, consumption and cancellation. Read the actual account state at execution even after a successful admission.

**Revocation.** Offer `cancel(child,authSequence,quoteId)` on the selected Pit policy. Require the actual parent, an enrolled child and matching current sequence. Decode the signed family deadline from the ID and reject a horizon outside the short-window limit. Record a terminal cancellation unless already spent. Prune on the same schedule as fills. Never let a public ad withdrawal mark an on-chain quote spent. The maker can normally stop signing and wait for the short window to close.

**Multiple fills in Pit.** For N makers require exactly 2N roots in adjacent taker/maker pairs. One raw taker throughout. One unique maker child and grant per pair so a checkAuthSys without an index can identify exactly one pair. Each grant funds a distinct consideration leg. One Alice payment cannot satisfy two makers. If Alice sells 1 BTC, roots 0/1 sell 0.5 BTC to buyerA/pit for 1,000 USD and roots 2/3 sell 0.5 BTC to buyerB/pit for 1,005 USD. Alice signs the complete list. Reject extra debits, overlapping evidence and multiple grants for one child in this profile. Any failure rejects the bundle. If transaction alternatives are available, submit separately signed complete variants under the same first-sender sequence through node submission. Only one can commit. Never make nondeterministic action failure an in-block control flow mechanism.

## 5 · Wallet, build and validation

- Use [generic add_as](SUPERVISOR.md). Keep the code that understands offers and trading inside Pit and the code that evaluates token movements inside the Tokens client plugin. Use one explicit sender per maker leg. Bind local permissions to origin, numeric actor, market, escrow routes, direction, rate, cumulative spend and deadline. Check the exact ordered exchange before signing. Do not broaden ordinary transfer grants. Include a multi-maker client test and a separate unrelated-service test with the identical host build.
- In builds with `psibase_sdk` the guest manifest excludes the Tokens action wrappers. Use the app's own matching typed interface. Compare its encoded arguments with the deployed Tokens schema. Keep the existing service's deposit and withdrawal semantics.
- Keep app code, signer, auth WASM and statement verifier independent of Psibase packages. Start in a fresh app worktree. The `pit/` folder here contains runnable model code. Port the wire encoder and fixtures to the actual SDK, use normal PSSZ transaction packing and TaPoS head selection, ordinary wallet signers and real on-chain storage. Include the exact checker build digest and VM tuple in the test deployment.
- Apply [the browser compatibility patch](psinodew-head.patch) from the PsiSDK root at the pinned revision. It stages head and passes checked proofs directly into native replay and push. Repin prepare.py to the integrated commit when available. The patch alone does **not** enable Pit. In tools/psinodew/src/sandbox.rs preserve the existing fork restrictions. Add a distinct test profile allowing the reviewed single-fill and multi-fill fixtures, the fork's selected taker key in slot 0 and the approved quote verifier with one evidence item per maker in the following slots. Validate the signed template, size, current reference, hash-mode flags, time, budget and proof order. Keep the default key-only profile unchanged. Never bypass native proof checks.
- In the PsiSDK browser-node tree start from `tools/psinodew/README.md`, `prepare.py`, `home/STATIC.md`, `home/build-test-host.mjs`, `home/export.py` and the local worker. Point an isolated build at the new Psibase kit. The supplied checkpoint contains older deployed code. Rebuild the service bundle, boot a fresh test chain without Credentials, deploy Tokens, Pit, its auth and checker, seed accounts and export a **new signed test checkpoint** with Files, Supervisor and the app. Use a fresh origin and storage. Record SHA-256 of the checkpoint and modules. Do not alter old signed bytes in place.
- Let the native test node and psinodew execute identical signed transaction bytes against the same artifact set and block context. Confirm the browser worker checks proofs and applies service WASM. Do not implement consensus in UI JavaScript. Reload offline and replay to the same root. Separate browser origins make independent private forks. Use one shared test producer/branch for peer settlement and race tests. Never mistake two local confirmations on disconnected forks for one settlement.

**Exit tests** · Two valid directions and rounding, min/max/below/above, zero and overflow, malformed keys and signatures, substituted checker, wrong chain/maker/taker, user and bot, expired quote, rename, auth reset, hard and soft upgrades, duplicate/repriced quote, rollback after marker, missing deposit approval, extra actions and race between two takers. Show a 500-peer simulation with reconnect, stale cleanup, private quote routing and public full-fill competition. Measure median and p95 book update delay, bytes per peer, failed submissions, state per fill and fuel. Compare results with actual browser replay. The included model tests are a subset of this exit gate.

