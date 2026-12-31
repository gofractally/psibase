# Programmable subaccounts
## Shared Psibase implementation specification · Revision 3

**Baseline** · [Psibase bytemaster/head, 2a384709f0e3a5e78e26756a0abf499eed9758c0](https://github.com/gofractally/psibase/tree/2a384709f0e3a5e78e26756a0abf499eed9758c0). Use the packaged Rust behavior for the baseline where C++ trails it. The account byte already exists. Naming and dispatch are proposed changes.

**Audience** · Two implementers starting independently. **Target** · A fresh chain, identical account state, ABI, dispatch and error behavior. One team exercises Invite in Psinet. The other builds Psi Pit as a separate package and exercises it in psinodew. Neither app needs parent dispatch. Both must implement the common contract, including the separate parent-dispatch tests.

Read [the handoff](README.md) for pinned sources and commands. Sections 2–8 and the [wallet contract](SUPERVISOR.md) define the shared changes. The specific action names, bit positions, index format, guard and test constants below are decisions for this draft. Record any proposed deviation in both tracks before merging. Examples and fixture models are explanatory. The deployed services and their conformance tests are the acceptance target.

### 1 · Why change a working credential system?

Today a guest can present a credential key to a shared sender, `cred-sys`. Its service looks up an issued credential by fingerprint, checks expiry and a permitted issuer method, and arranges a fuel reserve. Invite trusts the special sender and reads the active credential. This solves delegated signup. It makes every issuer pay for a record up front and makes policy, sender selection and fee accounting part of a common service.

We want a sponsor to send 100 different private links for ten places without making 100 reservations. We also want Bob to quote a trade before knowing the final quantity. Alice selects it and signs the transaction. Bob could be a company with a governance process and **no account key**. An arbitrary key signing a message establishes no authority over Bob. Bob's existing account governance approves a child and configures its auth service once. Only that service knows which limited issuing or trading keys it accepts and what the evidence means.

| Step | Existing signup | Proposed signup | Proposed exchange |
|---|---|---|---|
| Persistent authority | Shared credential sender | Sponsor's child | Maker's child |
| Setup | Fund issuer and configure credential path | Pool fuel, set issuer and cap | Choose trading policy, key and escrows |
| Issue | Create and fund credential | Sign link locally | Quote another peer locally |
| Submit | Guest acts via shared sender | Guest proves possession of link key | Taker signs final transaction |
| Consume | Look up active credential | Invite records one redemption | Maker auth records one fill |
| Durable cost | Issuance and use | Setup, use, explicit revocation | Setup, settlement, explicit revocation |

The reusable thing is an existing 64-bit sender. Policy code interprets claims. A grant is an app-defined signed statement. It never becomes another kind of actor. A child is a real account with its own resources, history, services and liabilities. Psibase has no exchange, escrow or token semantics in this change.

### 2 · Identity, storage and names

```text
Numeric owner                                        Wallet presentation
bob                  0x5c5dc00000000000              bob
  ├─ 01              0x5c5dc00000000001              bob/invites → bob/welcome
  └─ 02              0x5c5dc00000000002              bob/pit
                  high 56 bits | low 8 bits
```

The upper 56 bits include the existing hashed-name indicator. Compute `parent = id & ~u64(255)`, `n = id & 255`. Zero means primary. Child numbers are 1–255 under an existing primary. No nesting. Test names such as Bob are preseeded. User registration keeps its minimum-length and reserved-name rules. Treat IDs as unsigned exact integers, including in JS. Slash names are resolved through Accounts. The arithmetic name codec cannot derive an arbitrary label assignment.

**Existing row, unchanged field order and widths**

```text
Account {
    accountNum    AccountNumber   // u64
    authService   AccountNumber   // u64
    authSequence  u64
    txSequence    u32
    fullName      u128
    state         u8              // HELD = 0x01, AS_PRIMARY = 0x02
}
```

| Storage | Before | Revision 3 |
|---|---|---|
| Accounts tables 0, 1 | Status, Account | Identical layouts. Leave table 2 unused. |
| Primary fullName | Packed primary spelling | Identical, top two bits zero |
| Child fullName | Repeated primary spelling | Packed local label or zero. Bits 126 and 127 always zero. |
| Account.state | Bit 0 HELD | Keep bit 0. Allocate bit 1 AS_PRIMARY for children only. Bits 2–7 reserved zero. |
| Table 3, index 0 | Numeric spelling set | Same keys and empty values, including parent spelling plus numeric child |
| Table 4, index 0 | Absent at baseline | One entry per **named** child. Parent + label → child number |
| Code storage | Shared code, ref counts, stages, holds | Reuse the same storage |
| Transaction replay | AppliedTrx or first sender sequence | Unchanged. App replay is separate |

Define matching constants in Rust and C++. Validate `(state & 0xfc) == 0` and require bit 1 clear on primaries. Reject invalid state before interpretation. Use bit tests and masked writes throughout. In particular `state != 0` does not mean held. For new and genesis child rows write `fullName = 0` with promotion off. Every ordinary write preserves unrelated bits. There is no frozen-account side table in this layout. A blank label renders as registered parent spelling plus `+N`. Never interpret a primary's name as a child label. Reserved bits, bad padding or invalid nonzero label encodings are integrity errors. Retain all 128 bits when updating unrelated fields. Validate the top bits before decoding a child. Primary code paths must continue validating both the packed spelling and numeric ID, including hash collision handling.

A nonempty label uses existing `is_account_name` and `pack_account_name`. Length 1–24 ASCII bytes, lowercase letters, digits, internal single hyphens. No slash, plus, leading/trailing/doubled hyphens, implicit normalization, or global registration restrictions. Digits are numbered 1–37 in `-0123456789abcdefghijklmnopqrstuvwxyz`. Multiply by 38 and add the digit for each position, padding on the right with zeros to 24 positions. `38^24 < 2^126`. Empty string in the setter explicitly clears a label.

**Raw ordered lookup key** in the Accounts service database, independent of native struct padding

```text
to_key((accounts, 4u16, 0u8)) || BE64(parent) || BE128(packedLabel)
prefix = 0b1f639e7d000000000400
value  = one raw byte, n in 1..255
```

The new logical key and value occupy 35+1 bytes including the prefix, excluding trie, handle and billing overhead. There is no per-label sequence. Creation still pays for a real account, numeric index, optional label and app setup. Measure actual storage and fuel. Deleting an ID would give a future user old roles, residual service data and outstanding authorizations. **No deletion or reuse of a numeric identity.** Relabel, park or deliberately repurpose it. Other services keep their existing cleanup rules.

### 3 · ABI and exact mutations

Use the baseline action generator, PSIO method encoding, ordered arguments and normal PSSZ record encoding in both languages. `Account` in the schema above is a row. `A` below is AccountNumber, `H` is Checksum256, `string` is a UTF-8 string validated as above. `void` is the existing no-result convention. Preserve all current signatures. Add these actions in the listed order after existing actions in their respective interfaces.

```text
accounts.setSubName(child:A, label:string)                                -> void
accounts.getSub(parent:A, label:string)                                   -> optional<A>
accounts.codeChanged(account:A)                                           -> void
accounts.setActAs(child:A, enabled:bool, expectedAuth:A, expectedSeq:u64)   -> void
setcode.setCodeByHash(service:A, codeHash:H, vmType:u8, vmVersion:u8)      -> void
```

Compare the [frozen method numbers and argument bytes](conformance/wire.txt). The full Account row serializes to 46 bytes including the 0x2d PSSZ fixed-part length. Label strings stay unbounded in the reflected schema to match these bytes. Validate their 24-byte limit in the action.

The first three Accounts calls and SetCode are sufficient for both examples. The fourth Accounts call belongs to the parent-authority phase in §6. Only services that support that phase need the optional capability query described there.

**Create.** Use the existing parent-authorized `newAccount(child, initialAuth, requireNew)` followed by `setSubName` in the same atomic transaction. The wallet chooses a free number and retries a collision after refreshing. Preserve current preapproval rules. A preapproval for creation cannot label, enable delegation or grant a key. Require a real parent row even on preapproved creation. Check a child collision against its parent's canonical spelling, table 3 membership and the child ID. Never compare the child's own label bits to its parent's name. Keep existing keepExisting / matchExisting / requireNew behavior. A duplicate call cannot reset label, mode or counters. Genesis must complete parent checks before finishing initialization.

**Rename.** In order, require nonzero parent and nonzero low byte, sender equal to that parent, both rows present, valid label or clear, then verify existing reverse mapping. A same-label write does nothing. Require the new mapping vacant, insert it if nonempty using insert-only semantics, remove the old one if present, then write the row with its mode preserved. Execute atomically. Renaming changes no sequence, policy, signature, replay record or numeric index. Old spelling becomes available immediately. Use existing transaction history for changes. No new consensus event for a label. Clients invalidate cached label maps on applied changes and re-resolve before signing.

**Read.** `getSub` requires a nonzero primary ID and canonical nonempty label. Return none for a missing parent or mapping. For a hit, check value length, n, parent relation, row and label before returning the full child ID. A dangling or malformed hit aborts. Resolve the primary from its registered canonical spelling first. For display fetch the primary row, plus the child if needed, even for a hashed parent. Expose resolved ID, parent, number, label, raw state, held, mode, configured authService, effective decider and decimal authSequence in the account query. The existing `+N` parser and low-level numeric display remain supported. Never send a slash name through the stateless account encoder. Fix all consumers which decode child fullName as a primary, including the C++ parameterless display helper and index scans.

**Wallet and repurposing.** List each numeric child alongside the primary in the wallet’s “Act as” selector. Distinguish selecting bob/pit in the wallet from enabling the As Bob consensus bit. Display a stable ID, current label, auth service, pinned tuple or publisher, and the actual effective caller before granting authority. Save contacts and approvals by chain and numeric ID. If a previously displayed label now resolves elsewhere, require the user to confirm the new identity. A preferred label is never an authorization input.

A rename is a single setSubName action. Repurposing has a separate review. Disable parent authority, stop old signers, signOut, reconcile open obligations, reclaim any resources through their owning services, audit existing roles and callbacks, then bind the new code and auth service and optionally relabel. Invalidate local app permissions on revocation. Keep prior receipts and replay state through expiry. There is no service-wide garbage collection triggered by a label change.

**Errors.** Preserve existing baseline failures for untouched paths. For newly added predicates abort with the literal text below, in the order given for each operation. A failure rolls back all writes and events.

| Check | Literal |
|---|---|
| Child shape / parent argument shape | `expected subaccount` / `expected primary account` |
| Caller for child administration | `only primary may manage subaccount` |
| Required rows, parent first | `unknown primary account` / `unknown subaccount` |
| Bad label / label already used | `invalid subaccount label` / `subaccount label already exists` |
| Unknown state bits or promoted primary | `invalid account state` |
| Corrupt mapping or packed field | `invalid subaccount index` |
| Unauthorized code notification | `only setcode may report code changes` |
| Auth counter at u64 max | `auth sequence exhausted` |
| Invalid VM tuple / zero digest / absent bytes | `unsupported type or version` / `empty code hash` / `code is not stored` |
| Stale admin parameters / unavailable delegation | `stale subaccount authority` / `delegation unavailable` |
| Policy rejects opt-in / dispatch recheck fails | `parent authority unsupported` / `subaccount authority changed` |

### 4 · Use authSequence for all outstanding authorizations

Every issuing policy reads **the child's existing u64 authSequence** after setup and signs that value. At execution read it again from Accounts and compare for equality. An app may check multiple live constraints. Equality alone never authorizes a call. There is no extra grant generation, slot table, policy counter or transaction field.

| Operation | Change to the affected account's authSequence | Effect on previously issued child statements |
|---|---:|---|
| New account or genesis import | Start at 0 | No outstanding statements |
| Rename, clear label, register someone else's new name | 0 | Unchanged |
| Explicit signOut, or incAuthSeq by current auth service | +1 | Reject all older child statements |
| setAuthServ including reassigning the same value | +1 per assignment, preserve baseline | Reject |
| Accounts.freeze / unfreeze | 0 | Suspend during hold. Unused, valid statements may resume on release. |
| Toggle AS_PRIMARY | +1 per transition | Reject |
| Actual own code tuple change, including install, replacement or removal | +1 per transition on **the target** | Reject if the child was the target |
| Identical tuple, code hold/release, stage alone, change nonzero code entry | 0 | Unchanged |
| Publish H2 on a soft-linked service S | +1 on S, **0 on every follower** | S decides whether to accept unused, unexpired old statements |
| Successful use, ordinary transaction sequence update | 0 | The app records the individual use |

Accounts.freeze sets only HELD. Accounts.unfreeze clears only HELD. Preserve the existing authorization, event and missing-row rules. Preserve sign-ins, labels, authService, AS_PRIMARY and both counters. No AuthSeqMoved for either operation. Release never erases spent or cancelled IDs. For permanent revocation explicitly reset the child or cancel the affected grants.

On each increment do checked u64 addition, persist once and emit the existing `AuthSeqMoved{account}` once to that account. Never wrap. This moves sign-in and remembered-approval state too. Separate mutations add independently. Installing H1 then selecting self-auth moves a new child's counter from 0 to 2. Switching H1 → H2 → H1 moves it to 4. Reverting code cannot restore the earlier authorizations. A rollback restores the previous counter. `txSequence` remains the first sender's ordering field, changed only by the existing sequence path.

For governance key changes that should revoke grants, have the current auth service invoke `incAuthSeq(child)` in the same transaction, then check the resulting value. For a parent-directed reset use its existing authorized `runAs(child → accounts.signOut(), [])` from the parent's executing governance service. A UI setting alone cannot move this counter. Never make a successful fill revoke the maker's other offers.

### 5 · Installing and following code

**Concrete setup trace.** Assume an authorized parent called bob and a publisher with stored program H1. The following are ordered calls, grouped by account control. They can span committed transactions. The parent reaches these calls through its actual authorization mechanism.

```text
bob → accounts.newAccount(bob+2, auth-none, requireNew)
bob → accounts.setSubName(bob+2, "pit")
bob → setcode.authCode(bob+2, H1, 0, 1)
bob → setcode.setCodeByHash(bob+2, H1, 0, 1)   // same transaction as consent
bob → bob+2.configure(bob+2, approvedKey, limits)
bob → transact.runAs({bob+2 → accounts.setAuthServ(bob+2)}, [])
read accounts.getAccount(bob+2)                  // authSequence == 2
```

The configure call is app-specific. It must verify the real parent and must not invoke incAuthSeq during initial setup while the old auth binding remains active. For a soft link skip both SetCode calls, configure S keyed by bob+2 and choose S in setAuthServ. The resulting child counter is 1. Re-read the actual value rather than hardcoding either number. The approval to configure an account comes from the parent's current authority even when it holds no private key.

**Hard link.** The parent authorizes installing a reviewed program under the child. The child becomes its own authService. Use an account-independent WASM build that derives its instance from the receiver, supports the auth interface, and keeps configuration under that receiver. Verify that a relocated build can actually dispatch and access tables there. Set up the child first with a locked or controlled initial auth, install code, initialize config by parent authority, call `setAuthServ(child)` as the child through parent governance, then reread authSequence. Do not issue in a partially configured state. Separate transactions if the runtime has already loaded the old instance. No reliance on the publisher's mutable service state. A pin covers the installed program and concrete VM identity. Called dependencies remain separate trust decisions.

**Soft link.** Set `child.authService = S`, for example `pit/auth`, with policy records keyed by child at S. S controls upgrades and has the existing ability to use runAs as that child. Publishing S:H2 updates S's own counter only. No scan, backreferences, forced code-hash match or comparison against S's sequence. The upgraded auth service chooses whether existing offers remain valid. Test H2a that understands old terms and H2b that retires that statement format. Both must honor prior consumption, cancellation, expiry and the child's current counter. Keep spent state through compatible upgrades. For an intentional reset of a child, advance that child's counter explicitly. Moving between namespaces requires a new auth assignment, configuration and safe treatment of historical state. Setting auth-none on a service does not remove the parent's runAs rights over a child or a program's own call rights.

**Baseline parity before new features.** Resolve the existing C++ catch-up items separately. Mirror Rust in Accounts.cpp, Transact.cpp and AuthDelegate.cpp, including the held-state mutation, effective decider, useTxSeq result, Accounts denial stub and rejection of Accounts as a configured auth service. Remove any legacy FrozenTable path. Test held delegation graphs, runAs including the parent shortcut, MultiAuth and staged approvals against the packaged versions. An existing header field alone does not implement those behaviors. Check the other named catch-up items in these files against the pinned Rust services and record parity before testing new semantics.

The Rust SetCode service has holdCode, releaseCode, authEntry and setEntry. The C++ service lacks these four actions at this pin. Mirror their arguments, checks, tables, error strings, UI/proof events and order before adding the by-hash action.

- Mirror SetCode table 4, CodeHoldRow keyed by (holder, codeHash, vmType, vmVersion). This is in SetCode's own namespace, separate from Accounts table 4. Include holds alongside live and staged references in init. Duplicate hold is a no-op. Missing release fails. A release drops exactly one reference.
- Mirror authEntry and setEntry for nonzero kinds against the native CodeEntriesRow (table 34), including sorted kinds, per-transaction consent and zero-hash removal. No kind can stand in for the live code slot. Test that editing a nonzero entry never advances the account's authSequence.
- Check that the build actually deploys the intended language variant. A test kit silently selecting the Rust package for both sides cannot demonstrate independent C++ installation behavior.

**SetCode implementation.** Reuse the live-code change path. New `setCodeByHash` takes a concrete tuple. Require vmType 0 and concrete version 1 or 2 for this baseline. Reject 0 here. Reject the all-zero hash. Require the target as sender or consume a matching one-use `authCode(service,hash,type,version)` consent in this transaction. The target or its primary can give that consent under existing rules. Reuse the existing setCode consent failure text. Check the actual stored code and size under the exact tuple, even if the caller supplies a hash seen under another VM. No upload, recompression or caller-supplied size. Keep existing deployment authority, VM admission, service flags, holds and billing rules. The publisher may use `holdCode` to keep a build available before the first pin.

1. In setCode, setCodeStaged and setCodeByHash, compare old and final **live** tuples after version resolution. Absence is one canonical no-code state. Consume applicable consent even for a no-op. Staged same-code still releases the stage's extra reference. Do not advance any auth counter for staging, unstaging or that no-op.
2. On change preserve the existing old-reference release, verify-sequence rules, code row, CodeChanged event, new reference and proof logic. By-hash obtains one installed reference. Staged install transfers its staged reference exactly once. Removing a publisher cannot evict another account's pinned copy. Do not copy flags or grant verifier privilege from the source. The existing empty setCode route is the removal path.
3. After the normal code change and proof, before returning, call `accounts.codeChanged(target)` exactly once. Require sender `setcode`. Reuse the Accounts increment helper. The current `incAuthSeq` silently skips callers other than the active auth service and cannot serve this role. Run the hook for all live accounts, primary and child. The initial genesis image precedes Accounts initialization and creates rows at zero. Boot Accounts before any subsequent code change to a live account. Once initialized, missing target aborts using Accounts' existing missing-account message. Any failure undoes the full install. Prevent nesting from issuing duplicate notifications.
4. Preserve the existing verification-code change counter and restrictions. Keep `setEntry(kind=0)` forbidden. No update walks soft links. Exercise self-upgrade of Accounts, SetCode and Transact in boot tests. Report a boot dependency issue rather than silently suppressing the hook.

### 6 · Sandboxed and As Bob

Sandboxed is the default. Services see the child's numeric ID and use their own rules for it. A transfer can move only resources that the application lets this sender move. A Sandbox does not revoke preexisting outside permissions, and a parent's governance can still act for its own child.

**As Bob is explicit delegation of real parent authority.** For instance, a policy on bob/vote may authorize only `ballot.cast`. The ballot then sees Bob's voting identity. This optional behavior is implemented and tested as a separate change in both tracks. Leave all examples Sandboxed. No chain-wide build switch may change the meaning of a stored row.

**Administration.** `accounts.setActAs(child, enabled, expectedAuth, expectedSeq)` uses the same child-shape, parent-caller and row checks as setSubName. Compare expectedAuth to the configured service and expectedSeq to the child's live counter. A mismatch is stale. Same mode returns without writing. The authorized parent can disable even for a held child or unavailable policy. Enabling requires both rows unheld, neither configured with auth-none and the following voluntary opt-in by the child's current decider.

```text
Accounts → accounts.decider(child) → selectedPolicy.canActAsSys(child:A, parent:A) -> bool
```

Use the Accounts internal implementation of decider for a local lookup. A false reply gives the opt-in error in §3. Missing method, malformed reply or trap aborts. Snapshot both rows before the call and compare their authority fields afterward as in the dispatch algorithm. Changed authority aborts. On success set or clear only bit 1, advance the child's authSequence once and emit once. Neither app opts in. A generic whole-transaction key signature might have been given for a Sandboxed call. Requiring explicit policy support prevents that signature from silently gaining parent rights.

The opting-in policy must bind chain, numeric child, effective parent, enabled mode, current child authSequence, exact transaction intent and replay protection. Restrict methods, arguments and effects. Deny unrelated actions, account administration, code installation, arbitrary calls, runAs and redelegation. A malicious policy can disregard these restrictions. Treat enabling it as granting real parent authority, especially with a mutable publisher.

**Replacement.** A child auth assignment (even to the same value) or actual change of its own live code tuple clears bit 1 in that mutation's single increment. Preserve HELD. A new promotion needs fresh approval. signOut and incAuthSeq keep mode. Renaming, a hold or release, and a soft-linked publisher upgrade preserve the bit. The publisher sets compatibility for old statements. A held primary blocks As Bob. It does not by itself disable a Sandboxed child. Apps can impose an explicit additional condition on the parent, as Invite does.

**Choosing authority.** `getAuthOf` is a configuration read only. Use [decider(raw)](https://github.com/gofractally/psibase/blob/2a384709f0e3a5e78e26756a0abf499eed9758c0/packages/system/Accounts/service-rs/src/lib.rs#L378-L412) or the decider returned by useTxSeq for the first sequenced sender. HELD routes to Accounts, which refuses the request using its existing held-account error. It never routes to the configured policy while held. Keep the Rust check_auth call, flags, claim list and gateway plumbing intact. The sender is always raw during authorization.

**Root execution.** Only the authenticated root loop changes identity. See [Rust state.rs](https://github.com/gofractally/psibase/blob/2a384709f0e3a5e78e26756a0abf499eed9758c0/packages/system/Transact/service-rs/src/state.rs#L1086-L1106) and its C++ counterpart in Transact.cpp around line 1756. Retain strict PSSZ decoding and the original action data slice. Use these steps for each root in execution order.

```text
named = without_data(act)
raw = named.sender
effective = raw
if enforce_auth and is_child(raw):
    c = snapshot(raw)                   // check state, packed label
    d = accounts.decider(raw)
    if first sequenced root: require useTxSeq result == d
    if c.held: check_auth(named, claims, first, false, Some(d), gateway) // refuses
    if c.state & 0x02:
        p = snapshot(base(raw))
        require both available for delegation
    check_auth(named, claims, first, false, Some(d), gateway)
    require authority(snapshot(raw)) == authority(c)
    if c.state & 0x02:
        require authority(snapshot(base(raw))) == authority(p)
        require both still available
        effective = base(raw)
else if enforce_auth:
    existing check_auth path with first_auth_service when applicable
call_or_abort(effective, named.service, named.method, act.rawData().bytes(), 0)
```

A snapshot requires an existing valid row. Compare `authority = (accountNum, authService, authSequence, state)`. Live availability requires HELD clear and authService other than auth-none. Use §3's unavailable error for unavailable delegation and changed error for stale snapshots or a changed cached decider. A held raw child always fails. The re-reads cover policy calls that change authority even when a counter stays still. Do not charge ordinary primaries for extra reads. No second parent authorization call.

Keep raw payer, sequence, applied senders, transaction ID, claims, result ordinals, transaction view and signed bytes. The target sees the effective getSender(). Expose the raw and effective identities together in the trace, by signed ordinal. Preserve existing notifications. Keep checkFirstAuth read-only on the raw first sender through its decider. No substitution during admission, boot bypass, runAs, delegation graph queries, login, callbacks, staged execution or inline calls. Do not change a shared call helper. No recursive promotion.

### 7 · Claims, execution and replay

```text
Transaction       { tapos, actions: Action[], claims: Claim[] }
Action            { sender, service, method, rawData }
Claim             { verifier: Checksum256, rawData: bytes }
SignedTransaction { transaction: nested<Transaction>, proofs: bytes[], subjectiveData? }

admission        check TaPoS and proofs with baseline native verifier machinery
                 checkFirstAuth → first sender policy in READ_ONLY mode
execution        check TaPoS → useTxSeq(first) or record_applied(id)
                 → startTransaction(raw first sender)
                 → auth(root 0) → call(root 0)
                 → auth(root 1) → call(root 1) → ... → callbacks → endTransaction
```

The admission line lists responsibilities. Local implementations may order those preliminary checks differently. Native code still checks every proof before accepting a transaction. A verifier is the 32-byte hash of stored checker code, never a service account ID. A dedicated statement verifier may reconstruct a signed statement from its domain, rawData and proof, and verify the statement signature. It must parse exactly, use the supported deterministic verifier environment, reject malformed or trailing bytes, charge the standard proof budget and have no dependence on mutable state. Deploy and retain that checker under the existing rules. A normal transaction verifier continues to cover the entire transaction and TaPoS signing context. Never pass a quote signature to the normal transaction verifier.

**Evidence split.** Place only the data required by dynamic authorization in Claim.rawData. Use the detached proof for signatures, key material and auxiliary verification inputs. The checker must cryptographically bind every dynamic field to the signed statement. Where an action already supplies the full statement, a digest may suffice if the policy recomputes it. No separate per-claim size limit for the new client path. Bound aggregate bytes, transaction size and verification work. Existing ordinary key claims and all chain encodings remain unchanged.

**Each root goes through the raw sender's decider.** Every policy sees the entire verified claim list. There is no proof-to-sender binding in the transaction. For a mixed-sender wallet request follow [Supervisor](SUPERVISOR.md) in addition to the consensus checks. Preserve head's execTrx caller rules including transact+1, hash-mode whole-second comparisons, ten-second window and existing claim, proof and TaPoS formats.

**Application authorization.** Match an allowed checker hash, exact key and role, canonical claim, chain, application, numeric child, current authSequence, method, validity interval and policy limits. Reject ambiguous matches, hidden extensions that change meaning, duplicate role claims or keys reused across incompatible roles. Calling a public checkAuthSys directly proves nothing. Require the real Transact caller for the execution branch and compare supplied claims to the actual transaction. Deny a policy's unrelated login, delegation and authorization-graph paths by default. Gateway flags and node-local state can never manufacture consent.

- `checkFirstAuth` checks only the first action with READ_ONLY. The baseline does not populate getTransaction there. Validate all available first-sender evidence, including accountable authorization to pay within policy bounds. Write nothing. Never accept an arbitrary key or skip authorization because this is read-only. If fee admission needs a hard bound the available fields cannot establish, add a signed bounded admission statement and enforce actual caps at execution. Document the residual precheck cost and retain baseline rate limits.
- At application invoke full checks again. The first real auth has FIRST_AUTH. Subsequent auth calls do not. `checkAuthSys` receives a ServiceMethod. It has neither calldata nor a root index. Parse `transact.getTransaction()` during actual execution. Match the **entire** template, senders, amounts and order. Require exactly one consumption point. A speculative execution in a rolled-back database may run ordinary writes. Never keep a process-local spent set across executions.
- Only the application owns its business replay key. Use a partition by chain and app, primary key `(child:u64, authSequence:u64, id:bytes[16])`, state `{usedCount:u32, cancelled:bool, deadline:u64, termsDigest:bytes[32]}`. A one-shot accepts only an absent key. A multi-use invite additionally enforces identical terms and its signed cap. Use insert-if-absent or the corresponding serialized read/update. Duplicate signatures, new TaPoS, other takers and amended prices cannot create a new identity. One fill consumes a quote even below the maximum.
- Use chain seconds from the applying block and half-open intervals `validFrom <= now < expires <= deadline`. At issue pick an unpredictable, never-reused ID. For each family the issuer fixes the final deadline across **all** revisions. For firm revisions make this enforceable by encoding deadline in the ID (§PIT). Keep cancelled and spent entries until that deadline. Remove at most 16 due entries per successful use in sorted `(deadline,child,authSequence,id)` order, also offer explicit bounded sweep. Expiry always works even if cleanup is late.
- Order races by successful chain execution. Validate and consume atomically with business effects. Any later transfer, activation, billing or hook failure rolls back all consensus writes. A one-ID cancel is an authorized app write. Reject a cancellation by a different parent, a stale sequence, a zero ID or an expired family. Store the actual current sequence and never accept a mutable later deadline from a taker. A signOut invalidates all earlier statements for that child. Peer retractions are advisory. No new AppliedTrx table, `transact.dedup`, conditional root, speculative in-block fallback, embedded credential transaction or generic `transact.dynamic` is required.

### 7.1 · Generic wallet submission

Use [the add_as contract](SUPERVISOR.md) for the shared client change. Normal `add` uses the entered identity. Each `add_as(sender, action, refs)` overrides only its own raw sender. Allow any ordered list, including many distinct senders, repeated senders, the same evidence on several actions and multiple references on an action. An explicit sender may occur first. Preserve raw payer semantics. The identity may be a primary or child. Neither the As Bob bit nor a new login is involved.

The broker binds authenticated plugin ownership and stores one sender choice per action. Resolve references only within the open request. Validate consent for all actions, including those labeled with another sender. Freeze the complete action and claim arrays. Run static checkers over the finished transaction before signing. The node performs dynamic authorization on submission. Send a definite failure back to the requesting UI. No preview RPC, new chain field, sender-specific auth recursion or change to checkFirstAuth.

Keep application-specific decisions with the participating plugins and policies. No action count, ordering, asset, account-label, pricing, deadline format or business rule in the host. Preserve legacy request checks. Negotiate the new evidence bounds and fail closed against old hosts. The resource limits in the client contract apply independently of the transaction format.

### 8 · Remove cred-sys from the deliverable

A fresh chain needs no compatibility registry, imported credential rows or historical wire migration. Retire every live dependency. Keep the old code only in source history or a separate baseline test checkout. The final boot must work with the credential package absent. Do this in both build trees even when developing Pit alone.

| Area | Required work |
|---|---|
| Psibase service and SDK | Remove `packages/system/Credentials/`, its package, authorization account and plugin, export in `rust/psibase/src/services/mod.rs`, `credentials.rs`, WIT worlds/imports and generated clients. Remove the services::credentials export in `rust/psibase/sdk/guest.txt` and run `tools/check-guest-sdk.py` per its CLI. Remove boot creation, index entries, default dependencies and test installations. |
| Build and tooling | Inspect top-level and packages CMakeLists, `packages/system/Cargo.toml`, `rust/CMakeLists.txt`, package indices, `tools/basesdk`, stored-module checks, manifests, lockfiles and generated schemas. Regenerate rather than editing generated output in isolation. |
| Tests and consumers | Replace issuer-specific reserve and credential-sender tests including CredResThief and XSignup fixtures as applicable. Keep independent reserve authorization and sponsorship tests. Search both repos including SDK/UI code, development networks and boot images. |
| Psinet | Remove `[part.credentials]` and Invite's Credentials requirement in `network.toml`. Update app manifests and both pins. Replace XSignup issuance on billed and unbilled networks. Use the configured billing service. Port Invite contract, query, plugin, WIT, UI, signup routes, fuel references and tests per [Invite](INVITE.md). |
| Keep | General claims, verifier infrastructure, user auth, account subnumbers, generic fuel reserves used elsewhere, passkeys and unrelated login/TLS credentials. |

Start with `git grep -nEi 'cred-sys|credentials:plugin|Credentials[.](psi|hpp)|CREDENTIAL_SENDER|CredResThief|packages/system/Credentials|services::credentials|get_active|part[.]credentials'`. Then search `Credentials` in package declarations and dependency graphs. Classify every remaining match. Do not delete human-auth credentials by substring. Build the replacement while comparing against a separate old signup fixture, remove dependencies, clean-build fresh SDK and boot archives, then scan each new archive and runtime account list. Test that attempts to route through the old sender fail. A mock package satisfying an old import fails this gate.

### 9 · Source map and integration order

All paths below are relative to the source roots in the handoff.

| Area | C++ track | Rust track |
|---|---|---|
| Account mutation | `packages/system/Accounts/src/Accounts.cpp` and `include/services/system/{Accounts,AccountIndex}.hpp` under Accounts | `packages/system/Accounts/service-rs/src/lib.rs` and `rust/psibase/src/services/accounts.rs` |
| Live code | `packages/system/SetCode/src/SetCode.cpp` and its service header | `packages/system/SetCode/service-rs/src/lib.rs`, `rust/psibase/src/services/setcode.rs` |
| Root dispatch | `packages/system/Transact/src/Transact.cpp` and its header | `packages/system/Transact/service-rs/src/{state,lib,auth}.rs`, `rust/psibase/src/services/transact.rs` |
| Queries and clients | RAccounts.cpp, RTransact.cpp, Account::displayName callers, C++ tests | Accounts cli-view, client-plugin, accounts/query plugins, PQL and SDK views |
| Client signing | [Shared broker and host contract](SUPERVISOR.md), Tokens client plugin, host tests and generated bindings | Pit plugin, checker and browser replay against the same client |
| Shared inputs | `doc/src/specifications/data-formats/account-numbers.md`, service schemas, wallet, build and boot | `rust/psibase_names/src/account_number.rs`, `rust/psibase/src/block.rs`, same schema and boot inputs |

1. Freeze the commit, ABI, test fixtures and raw response format. Use clean worktrees. Read local repository instructions. Prove baseline boot and record old signup totals.
2. Establish baseline parity from §5. Implement storage, genesis and aliases. Test hashed names, zero labels, scans, duplicate creation and ID stability. Patch every lookup and index reader in the same change.
3. Add code-by-hash and the counter hook. Test three install routes, hard/soft links and state restoration. Add the separate opt-in authority change and dispatch tests.
4. Run both apps in Sandboxed mode. Route through normal proof checks. Migrate all callers and remove Credentials before declaring a fresh build complete. Integrate the two implementations as consensus twins. Run `python3 tools/check-consensus-twins.py BASE..TIP` on the combined change.
5. Compare service behavior on identical input. Compare complete state roots only where both sides replay the **same** set of deployed modules, initial state, block inputs and subjective data. Independent C++ and Rust WASM binaries can have different code hashes, sizes and measured resource costs. Document expected build differences separately. Do not normalize away application results, action arguments, sequences, errors, events or replay decisions.

### 10 · Conformance gates

[Fixtures](conformance/vectors.json) fix test numbers, encoded labels, lookup bytes and expected transitions. [Runner instructions](conformance/README.md) define how to attach both real implementations. Run the independent model checks first. Then require chain-backed evidence for every row below.

| ID | Experiment | Required observation |
|---|---|---|
| N1 | n=1, 255, hashed parent, same label under two primaries, genesis child | Both directions resolve. Primary bytes and numeric table 3 keys stay stable. |
| N2 | Rename, same rename, clear, reuse old label on sibling, duplicate primary collision, duplicate creation modes | No counter movement. Current label resolves to intended ID. Old contacts and signatures stay on the original ID. No partial index writes. |
| N3 | Bad punctuation, upper case, 25 characters, reserved bit, wrong caller, malformed mapping, simultaneous allocation | Ordered errors, no partial state, one winner. |
| S1 | Install H1, self-assign, rename, no-op reinstall, H2, H1, signOut | 0 → 1 → 2 → 2 → 2 → 3 → 4 → 5. Old signatures never revive. |
| S2 | setAuthServ to same target, incAuthSeq by outsider, current auth, failed install, overflow | +1, 0, +1, rollback, checked failure. txSequence stays fixed. One event per committed increment. |
| S3 | Missing hash, wrong tuple, absent or reused consent, stage transfer, stage same, hold/release, last reference, removal | No privilege copying, leaked hold, counter double-count or premature eviction. |
| S4 | S:H1→H2a or S:H1→H2b, one outstanding and one spent offer | Child unchanged. H2a accepts outstanding, H2b rejects it. Neither accepts spent. No follower writes. |
| D1 | Same ballot call with each mode and freshly bound evidence | Raw child throughout auth, billing, hashes and notifications. Only target caller changes. No second parent auth. |
| D2 | Stale activation, unsupported policy, frozen parent/child, changed mode during auth, unauthorized nested call | Refusal or unpromoted existing path. Code or auth replacement clears promotion. Old Sandboxed signature cannot exercise parent rights. |
| D3 | Hash mode, sequenced first child, first primary plus later child, login and gateway, callback, runAs, staged execution | Existing precheck flags, fee payer, sequence and signed action bytes. No substitution outside authenticated roots. |
| H1 | For both modes, hold and release child, then parent. Also change hold during auth. | State 0 → 1 → 0 or 2 → 3 → 2. No counter or login changes. Held child decider is Accounts. Held parent blocks promotion. Mid-check change cannot dispatch. |
| H2 | Hash and sequenced admission, runAs, delegated, multisig and staged flows during hold | Denial matches head. Release restores eligibility only for unexpired, unused, uncancelled authority. |
| W1 | [Generic add_as matrix](SUPERVISOR.md) on real broker and browser | Legacy requests reject overrides. Mixed and repeated raw senders preserve order and attribution. One local signing operation. |
| W2 | Three accounts, five actions, shared evidence, several proofs for one action, unrelated services | No application-specific host changes. All evidence checked. A following add returns to the local user. |
| W3 | Missing reference, changed bytes, missing owner consent, unsupported checker, reused handle | No key use. No send. |
| W4 | Valid static statement, stale live authorization | One submission, node refusal returned to the UI, no partial application. |
| R1 | Same grant, different transaction bytes, two peers, failed later root and billing failure | At most one successful consumption. Rollback leaves the grant usable. No writes in precheck. |
| R2 | Expiry equality, cancel race, sweep 17 due entries | Equality rejects. Chain order decides cancel versus use. Sweep removes 16 and then 1. No early resurrection. |
| C1 | Remove Credentials and build clean | No boot package, contract, sender, import, generated dependency or reachable legacy redemption. |
| I1 / P1 | Run app acceptance suites | [Invite](INVITE.md) and [Pit](PIT.md) pass on their own tracks. Replay the other team's finalized examples as integration evidence. |

Report exact source revisions, feature choices, toolchain, test commands, traces, error strings, ABI/row byte diffs, event order, code references, resource measurements and unresolved failures. No production readiness claim follows from the fixture models alone.

