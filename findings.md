# Security audit findings: bytemaster/head

Scope: the `bytemaster/head` branch of gofractally/psibase. Findings are grouped by area in priority order. Each one names the affected file, its severity, and how confident the audit is that it can be exploited as described.

## 1. Token theft or unauthorized token movement

### 1.1 The consent check doesn't limit fuel refills by fuel level or frequency
- **Severity:** Medium
- **Confidence:** Low
- **File:** consent.ts
- Any transaction signed for any app page may start with a pinned fuel prefix: a `tokens.transfer` from the user's own balance into their fuel at `vserver`, up to the full auto-fill capacity, followed by `vserver.refresh_res`. The check only bounds each transfer's amount. It never compares the user's current fuel with the auto-fill threshold or limits how often a refill happens. Fuel can't be withdrawn by its beneficiary (`FUEL_TERMS` in fuel.rs), so repeated refills turn spendable billing tokens into fuel for good. The only remaining limit is the broker's and the vserver plugin's decision about when to add the prefix.

### 1.2 The issuer of a recallable token can move any holder's balance at any time
- **Severity:** Medium (trust boundary)
- **Confidence:** High that the capability exists
- **File:** actions.rs
- When a token lacks `UNRECALLABLE`, the issuer's right lets the issuer account move funds out of any address: `leave` falls back to `Work::right`, which also overrides freezes and terms. For a proxied token, the issuer's service can do the same through `baseTransfer`. Holders of such tokens depend entirely on the issuer service's code and keys, so compromising that service or its keys means every holder's balance can be taken.

## 2. Database corruption or integrity attacks

No exploitable issue found in the reviewed paths: `kvOpen`, `kvOpenAt` (permissions can only narrow), `kvPut`, `check_open` (privileged services only), `get_db_write`, and the native-table write verifiers.

## 3. Wasm execution escapes or sandbox bypasses

No exploitable issue found. Every host memory access goes through `GuestMemory::slice` with overflow-safe span checks. The engine runs wasmtime with NaN canonicalization, deterministic relaxed SIMD, shared memory off, epoch interruption on, and a stack meter.

## 4. Browser interaction surface

### 4.1 Supervisor frames post state messages to any origin
- **Severity:** Low
- **Confidence:** Medium
- **Files:** guest-session.ts, main.ts, host-entry.ts, and main.ts (Bridge check page)
- `requestSignIn` posts `PSIBASE_SIGN_IN_REQUIRED` to the parent with the target `"*"`, along with the vault's `enter` request. The supervisor's startup announcement, the client host's ready message, and the Bridge check page's "here" message to its opener use `"*"` too. A parent or opener on any origin the frame policy allows learns the sign-in state and receives the vault's `enter` payload. These messages should use explicit target origins.

## 5. Consensus integrity

No exploitable issue found in the reviewed paths.

## 6. Key and authority management

### 6.1 Admin access to the node vault is decided by the caller's account name
- **Severity:** Low
- **Confidence:** Medium
- **File:** native_functions.rs
- The `vault` host function grants admin methods to the caller whose account is named `x-admin`, and lets any service flagged local reach the node vault. Unlike `readFile`, it doesn't also require the privileged flag. Whoever controls which code runs as a local service, or as `x-admin`, controls the vault's admin methods. The boundary is weaker than the one the other node-resource host functions use.

## 7. Replay and double-spend protection

### 7.1 Applied transactions are recorded under a 64-bit truncated id
- **Severity:** Low
- **Confidence:** High
- **File:** Transact.cpp
- `recordApplied` keys unsequenced transactions by their expiration plus `AppliedTrx::id64(id)`. A collision makes a valid transaction be refused as a duplicate (denial of service). It doesn't allow a replay, because expired transactions are refused by `checkTapos`.

## 8. Privilege boundaries across plugins and host calls

### 8.1 Read access to a service's standard database is granted on a 7-byte account prefix
- **Severity:** Low
- **Confidence:** High
- **Files:** db_mode.rs, Db.cpp
- `standard_open_allowed` (and `Db::open`) allow read-only opens when the prefix matches only the first 7 bytes of the caller's account key. Any account whose number differs from a service's only in the last byte can read that service's standard database. The rule exists so query services such as tokens+1 can read their sibling's rows, and it covers anyone who obtains such an account number.

## 9. Chain-state rewrite or impersonation

No exploitable issue found. `call` refuses a sender other than the calling service unless the caller is privileged. A callee's abort can be reported to its caller, but the caller must then abort itself: `fail_if_told` blocks any further host call or return, so no partial state survives.
