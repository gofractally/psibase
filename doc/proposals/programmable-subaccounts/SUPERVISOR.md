# Supervisor · Generic add_as

**Revision 3 · [Psibase 2a384709](https://github.com/gofractally/psibase/tree/2a384709f0e3a5e78e26756a0abf499eed9758c0)**

One wallet session can assemble an ordered transaction for any number of senders, actions and evidence items within ordinary resource limits. Each call to `add_as` sets the **raw sender of one action**. The next `add` still uses the signed-in account. The application owns its business rules. Supervisor has no service-specific decoder, trading rules, fixed root count, prescribed ordering or counterparty registration.

## 1 · Client contract

```rust
// Proposed client syntax. The broker knows which plugin is calling.
let tx = open_transaction();
let e0 = tx.prove(verifier_a, claim_a, proof_a);
let e1 = tx.prove(verifier_b, claim_b, proof_b);

tx.add(a);                           // Alice
tx.add_as(bob, b, [e0]);             // Bob
tx.add_as(carol, c, [e0, e1]);       // Carol
tx.add_as(bob, d, [e0]);             // Bob again
tx.add(e);                           // Alice
tx.submit();
```

This example has five actions, three senders and two static evidence items. A verifier can cover several actions. Several pieces of evidence can support one action. A single explicit action is also valid. No local action is required. No sender is implicitly designated as a maker, taker or subaccount. A sender may be any valid numeric account, primary or child, even an account with no private key.

| App operation | Broker behavior |
|---|---|
| `prove(service, claim, proof) -> EvidenceRef` | Check origin, ownership, bounds and verifier eligibility. Copy the data. Append evidence, record its plugin and return a handle-scoped opaque reference. |
| `add(action)` | Existing local operation. The builder fixes the sender to the entered account. Joined plugins use their existing allowed variant. |
| `add_as(sender, action, refs)` | Require a valid nonzero u64 sender and one or more distinct live references on this handle. Stamp the actual owning plugin and record the choice at that ordinal. The service and sender have different roles. |
| `submit()` | Opener only. Close the handle to changes, check final consent, pack once, validate all static evidence, sign once through the existing selected signer and push once. |
| `drop()` | Invalidate the handle and references. Release unsigned reservations. No signature or push. |

The SDK should mirror the current asynchronous Result-returning API. For a joined plugin expose `add_as_allowed(sender, action, refs, how)` with existing Allowed semantics. The shorthand above omits awaits and method/data splitting. Do not expose arbitrary plugin identity or service ownership parameters. An explicit action naming the local user still requires evidence and ordinary local consent. Use `add` to omit evidence for that case.

**Three different concepts.** Wallet sign-in picks the available local signer. The builder chooses raw senders. The optional Accounts As Bob bit changes the effective caller only at authorized root dispatch. Building an action for a child neither enables that bit nor requests a login as its parent.

## 2 · Encoding the extension

Keep existing `TxAction{service, method, data}`, single-sender submit and its host checks unchanged. Add negotiated client capability `action_senders_v1`. These proposed types are internal to the SDK, broker and host. Encode fields in the order shown using their existing PSSZ conventions. Use exact unsigned values across JS boundaries.

```text
tx_prove_ref(handle:u64, evidence:Evidence) -> EvidenceRef
tx_add_as(handle:u64, sender:u64, action:Action,
          refs:Vec<EvidenceRef>, how:Option<Allowed>) -> ()
EvidenceRef = opaque 16-byte handle-local token
Action      = existing client input {method, data}
Source      = Entered | Explicit{sender:u64, evidence:Vec<u32>}
SubmitAsV1  = {base:Submit, sources:Vec<Source>}
driver      = submit_as_v1(SubmitAsV1)
```

1. Use the existing tx_open request and ownership model. Implement tx_prove_ref through the existing tx_prove validation and stamping logic. Keep the old method's return type intact. Scope references to chain, session, handle and request. Only a participant in the opener's request can receive a reference. A detached or copied token cannot authorize another request. The joining plugin must obtain its own consent.
2. Store one source beside **every** append, including local adds before the first explicit action. Reject unknown, duplicate within a list, forward or cross-handle references. Reuse across actions is allowed. At seal, resolve references to zero-based evidence ordinals in attachment order. Keep evidence attribution stable. Do not merge different entries by verifier or key. Retain ordinary evidence that supports a local action. Verify even unreferenced entries.
3. The broker alone constructs sources, service names, joined records, evidence_by and response ownership. Enforce one source per action, including any host-generated additions. Keep all ordinals aligned. Reject edits after sealing. Any sanctioned insertion for fuel or publication has to precede approval, use the entered sender and be included in the approved bytes. Otherwise omit the insertion or refuse. Never silently prepend a different payer.
4. Reuse tx_submit. A request using either new method must reach a supporting driver under the new discriminant, including a request using prove with only ordinary sends. Old parsers must never silently drop a sender. Fail before signing if a participant lacks this capability. No fallback or reinterpretation. Invalid or unrecognized variants, spoofed fields and inconsistent arrays fail closed.
5. For action i the host derives the sender from sources[i] or the entered user. It makes a normal chain Action. Local signing claims precede app evidence in the same existing order. With k local claims, evidence j maps to claim and proof k+j. On head the evidence path supports one selected local key, so k=1. More senders require no extra vault lookups. Multiple local keys are a separate signer capability.

```text
Client only    Source[], EvidenceRef, approval records, ownership, request ID
Signed body    Transaction { tapos, actions[], claims[] }
On submission  SignedTransaction { transaction, proofs[], subjectiveData absent }
```

There is no on-chain sender-to-proof map. All policies can see all claims. References organize construction and consent. They cannot prove that a key speaks for an account or restrict how an auth service uses a claim. The auth service derives all relationships it needs from the signed transaction and its own state. Never use an unsigned reference as a grant.

## 3 · Consent and signing

**Before assembling.** Keep the existing same-sender check for all old routes. No page-supplied sender in a legacy action. Accept the new driver message only on an authenticated broker channel. Derive the app from the actual requesting frame and bound opener instance. Retain existing service-owner, front, guarded-service, dock, session and descendant checks. No background escalation, generic confirmation bypass or mixing with submit_under. Covered joined-plugin decisions can be once or standing.

**Before signing.** Every action, including a different sender's action, is subject to its owning plugin's consent rules. A local signature covers the complete transaction. Another account may share the key or delegate to the signer. A valid unrelated proof is never permission to add an otherwise disallowed call. Fail closed when a plugin cannot approve an explicit sender. Do not extend old grants implicitly.

- Each owner approves its exact actions with raw sender, ordinal, service, method and data. Bind approvals to chain, entered account and key, origin, request, referenced evidence, payer and resource terms. An owner can require the full ordered transaction for a decision about interactions across actions. Make the sealed plan available to the trusted owners before their final approval. Cancel on refusal or material change. The host records the reviewed snapshot. No app-controlled summary replaces those bytes.
- The first raw sender keeps the existing payer and sequencing semantics. Show it explicitly. Require approval for that payer and applicable costs. For an explicit first sender use hash mode and never allocate or advance a wallet sequence on its behalf. The node checks that sender's actual authority to pay. A valid proof alone does not commit someone else's resources. If the first sender is local, existing sequence rules remain available. A short-lived application may request a tighter hash-mode deadline.
- Under the existing host lock recheck entered sessions, grant revisions, reservations, origin and signer. Use the current signing head and ordinary budget calculation. Bound transaction size, verifier work and claim gas. Where requested, use `hash_tapos_expiring` with the shortest approved lifetime within the SDK limit. Expired, unsupported or contradictory bounds fail before signature. The host treats deadlines as generic approval constraints.
- Strictly decode the final PSSZ. Compare count, order, sender and all action bytes, full verifier hashes, claim bytes, header, budget and signing digest with the approved snapshot. Reject unknown extensions and trailing data. Maintain a private copy before asynchronous work. Run **every static evidence checker** in a bounded, isolated environment identified by its approved code hash. Use the same signed context, claim and proof as the native checker. Run once per attached evidence item, even when referenced many times. Checkers receive only normal verifier inputs. They cannot query chain state. A missing implementation, trap, budget failure or false result stops before signing.
- Do not ask another account's policy for an advance decision. Do not simulate a block or add an RPC. Normal signer, head and allowed-verifier lookups remain. Only the selected local key signs the approved digest. Recheck session and grant eligibility after asynchronous checks. Compare the nested transaction byte for byte and match proofs in order before sending. No plugin callback between final validation and signing. Never disclose raw signatures to the page.
- Keep spend accounting in the responsible plugin. Reserve exposures atomically across tabs. A one-time grant must not authorize a changed or repeated request. Refusal before submission releases unused reservations. An unknown result retains exposure until reconciled. Revoke pending permissions on sign-out. Never blindly re-sign after a failure.

Consent and integrity checks follow the principles in [OWASP’s transaction authorization guidance](https://cheatsheetseries.owasp.org/cheatsheets/Transaction_Authorization_Cheat_Sheet.html). No host code guesses business semantics from an account name, decodes a particular service's arguments or tries to prove the independence of two accounts.

## 4 · Bounds and compatibility

The [current client SDK](https://github.com/gofractally/psibase/blob/2a384709f0e3a5e78e26756a0abf499eed9758c0/rust/psibase_client_plugin/src/host.rs#L207-L254) and [host](https://github.com/gofractally/psibase/blob/2a384709f0e3a5e78e26756a0abf499eed9758c0/packages/user/Supervisor/ui/src/host/consent.ts#L264-L305) distinguish evidence claim bytes from detached proof bytes. [The original client commit](https://github.com/gofractally/psibase/commit/86307380fbc14b1a4e6edee2aab7e133d6d0b775) introduced a 64-byte claim guard. [Chain Claim.rawData](https://github.com/gofractally/psibase/blob/2a384709f0e3a5e78e26756a0abf499eed9758c0/rust/psibase/src/block.rs#L176-L185) is a byte vector. The [older signing plugin](https://github.com/gofractally/psibase/blob/2a384709f0e3a5e78e26756a0abf499eed9758c0/packages/system/Transact/plugin/shared/open_tx_table.rs#L116-L128) has separate bounds.

| Resource | Current client contract | Proposed action_senders_v1 |
|---|---|---|
| Actions | Broker MAX_ACTIONS = 64 | Same resource limit. No extra sender count. |
| Evidence items | 8 | Up to the broker action capacity, initially 64, subject to aggregate and gas limits |
| Each app claim | 1–64 bytes | Nonempty, no separate upper bound. Charge actual bytes to the combined budget. |
| Proofs | 1 MiB each and in total, subject to signer limits | Same proof limits, plus 1 MiB total app claim and proof bytes |
| Additional limits | Actual signer, verifier and chain | Always enforce the strictest applicable limits |

**Claim contents.** A claim contains only the information the dynamic validator needs. Signatures, full public keys when a fingerprint suffices, witness paths and other verification-only material belong in the proof. A static checker binds every field it authenticates to the dynamic inputs. A digest can suffice when all required terms are also present in the signed actions. Do not assume a policy can read proof bytes.

These are proposed **client resource defaults**. The shape is variable. No constants for a particular app, root count, participant count or checker. Share the new bounds between SDK, broker, frame and host and test both versions. Account for serialization overhead separately. Never relax a lower native or signer limit. A legacy signer cannot process larger requests through a fallback. The new path uses the host maker. Test claims of 64, 65 and 65,537 bytes within budget and reject aggregate overflow even when every element is individually small.

## 5 · Submission, refusal and UI

```text
Browser   finalize → approve → verify static evidence → sign → submit once
Node      verify proofs → first-sender admission → authorize and execute each root in order
Result    node reply → Supervisor → requesting plugin → UI
```

At application Transact checks each raw sender via its decider. checkFirstAuth alone only sees the first action. The policy can examine the whole transaction and live state, record a use and refuse. A failure aborts the transaction and rolls back its tentative effects. No attempt to continue past an action failure. No consensus changes for this client feature.

Use the [existing result parser](https://github.com/gofractally/psibase/blob/2a384709f0e3a5e78e26756a0abf499eed9758c0/packages/user/Supervisor/transaction-maker/src/lib.rs#L198-L293). Correlate by operation and transaction ID. Preserve the available cause, actionIndex, service, method and bounded plain-text message. Respect Submit.own when returning results. Exclude joined owners' private response bytes, proof bytes and raw signatures. No inference of the failing policy from free text.

| Result | Required behavior |
|---|---|
| Static or consent failure | Local refusal. No vault call or submission. |
| Dynamic authorization or service refusal | Return the actual failed step if supplied. Report no settlement. Reconcile charges. |
| Block or final success | Return receipt and confirmation level to the UI. |
| Provisional, mismatched, lost or unreadable response | Report unknown, retain exposure and reconcile by ID. No blind retry. |

## 6 · Implementation map and gates

| At the pinned revision | Change |
|---|---|
| [SharedTransaction](https://github.com/gofractally/psibase/blob/2a384709f0e3a5e78e26756a0abf499eed9758c0/rust/psibase_client_plugin/src/host.rs#L1850-L1949) | Add prove, add_as and joined variant, preserve legacy methods, regenerate bindings. |
| [Broker](https://github.com/gofractally/psibase/blob/2a384709f0e3a5e78e26756a0abf499eed9758c0/rust/psibase_broker/src/broker.rs#L2401-L2750) | Extend the existing handle, source vector, reference resolution, frozen plan, ownership and typed driver message. |
| [Consent](https://github.com/gofractally/psibase/blob/2a384709f0e3a5e78e26756a0abf499eed9758c0/packages/user/Supervisor/ui/src/host/consent.ts#L676-L720) | Keep legacy checks. Factor common session, owner, checkedEvidence, keyHashes and evidenceHashes validation. Require verifier attribution and the existing app+255 ownership rule. Reject key checkers as app evidence by service and full hash. |
| [Host signing](https://github.com/gofractally/psibase/blob/2a384709f0e3a5e78e26756a0abf499eed9758c0/packages/user/Supervisor/ui/src/host/host-makes.ts) | Update frame.ts, host.ts, consent.ts, maker.ts, transaction-maker, host-makes.ts and signing-head.ts. Preserve sameActions, whyNotSignedFor, whyNotForHead and whyNotSigned for the resolved ordered actions. |

Run [the generic model tests](supervisor/add_as.test.mjs) and repeat them in the actual SDK, broker and browser. Require independent service owners, multiple nonadjacent sends by one account, first and last explicit senders, local-only use, shared and multiple references, cross-request rejection, exact-byte checks, grant revocation, stale clients, action and evidence limits and node failure routing. No application module may be imported by the generic host tests. See [the common spec](IMPLEMENTATION.md) for node conformance.
