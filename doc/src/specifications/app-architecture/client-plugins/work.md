# Open work

[Client plugins](../client-plugins.md)

[Implementation status](status.md) records what works now. The questions here
are not adopted policy. The terminology decision is settled: see [the vault](hosts.md#the-vault).

- [Plugin lifetime and loading](#plugin-lifetime-and-loading)
- [Design decisions](#design-decisions)
- [Deferred observations](#deferred-observations)
- [Engineering tasks](#engineering-tasks)

## Plugin lifetime and loading

- **Memory pressure.** Each app's [plugin instance](model.md) stays alive for the
  session. There is no specified memory budget per plugin or broker, eviction policy
  or recovery plan for exhausted memory. Since a plugin can rebuild from the node,
  should the host unload idle instances? What would trigger that decision?
- **First-call latency.** The legacy loader walked `world.wit` and `impl.wit` imports
  before execution, downloading even dependencies a call never used. A client plugin's
  [schema](modules.md) lists its own interface, not the plugins it might call. Without a
  manifest, call history or preloading, each `psi.send` can reveal another dependency.
  How much do serial downloads cost on a realistic first call through several plugins?
  Compare that with the legacy loader before settling on a loading policy.

## Design decisions

### Browser vault

Should the browser run the terminal's `vault.wasm`? The [two implementations](hosts.md#the-vault)
share key derivations. Explore the cost and benefits of sharing the module as well.

- Keep `vault.wasm` as the target for both hosts and mark the browser vault as TypeScript for now.
- Define a common vault contract and let each host choose its implementation.
- Plan to port the browser vault onto `vault.wasm`.

### Safari sessions and grants

Where should session and permission records live? Moving them to the vault origin alone
does not undo [Safari's partitioning](signing.md#safari-and-session-isolation). Until
the host can establish the other app's session, standing permissions fail closed.

- Keep the records on the node, as upstream did for the legacy store (gofractally/psibase#2134).
- Use the cookie-backed record, cookies being the one store shared across apps' pages.
- Accept that STANDING is refused on Safari indefinitely, and say so to users.

### Signing and frame policy

When can the [host-only frame](browser.md#frames-and-content-policy) drop the permissions
needed by the legacy loader? Is replacing transaction packing and hashing in the legacy
runtime sufficient, or do the fallback paths still need it? See the [bridge task](#engineering-tasks).

### Ownership of implementation status

Who keeps [What is built](status.md) accurate as changes land?

- Rewrite it as a current-state table: area, built or not, files, tests. Have whoever merges a change update it.
- Track status in an issue or a separate record outside the specification.
- Keep the prose, describe only the current state, and assign an owner.

## Deferred observations

### Refill limits

The [per-refill bound](fuel.md#what-the-host-checks) does not prevent repeated
transfers up to the limit. The tokens remain the user's, but fuel cannot be withdrawn
back into the spendable balance. Should the host also bound the total?

- Keep the current check as the only limit.
- Have the host also read the fuel balance and refuse a refill above `level - balance`.
- Add a per-session or per-time cap on refills in the broker or host.
- Make auto-fill off by default until the user turns it on.

### Terminal access and revocation

The [browser hand-off](handoff.md) gives the terminal the vault secret `P` itself.
`terminal-secret.ts` supplies it; `signin.rs` offers `Stage::Paste` if the listener
cannot bind or times out. Signing out locally clears the secret. Should another
device be able to revoke it?

- Keep the current trust model and fallback.
- Hand over a derived, revocable terminal key instead of `P`.
- Remove the paste path.
- Add a way to revoke a terminal's copy, for example by rotating the derivation epoch of `P`.

## Engineering tasks

- **Replace the legacy browser signing bridge.** Move from `Supervisor.hostSubmit`
  to `ks/sign-tx`, so the vault receives the transaction itself from the broker.
  Plan removal of the legacy `transact` dependency and its [proof limit](evidence.md).
  Resolve the [frame policy](#signing-and-frame-policy) as part of that work.

- **Test [broker behavioral parity](hosts.md#broker-behavioral-parity).** Run one set
  of conformance cases against native `psibase_broker` and `supervisor.wasm`. Give
  both the same initial state, host capabilities and sequence of requests. Check
  both against the same expected recipients, sender identities, refusals and
  confirmation requirements. Include allowed and denied requests.

- **Research permission granting.** Trace the [approval flow](permissions.md) from
  the owning plugin's decision on each call through the broker's transaction tags
  and the host's denylist. When should a standing grant give way to a fresh prompt?

- **Review app commands for auto-generation.** Authors write [app commands](files.md#an-apps-commands)
  as `cmd_` methods in addition to the typed interface. Can the plugin schema generate
  them so that a terminal, script and web view all use the same interface?

- **Research cross-device preference sharing.** The [preferences cookie](settings.md)
  shares the active account's preferences across pages on one device. Determine
  how to secure and synchronize the account-wide settings across devices and sessions,
  and whether the cookie should remain part of that design.

- **Build cross-network carry for the browser.** [The terminal](terminal-status.md#network-transfers)
  completes the receive on the destination network after a one-time confirmation.
  Design a browser flow that does not require opening the other network's window.

- **Define legacy migration rules.** Turn the [coexistence constraints](migration.md)
  into a migration process for apps that ship both plugin types. Identify how each
  app can retire dependencies on the legacy supervisor.

- **Decide whether WebSockets need authentication.** If they do, evaluate tickets
  as a way to keep the session token out of app JavaScript, as Steven suggested
  in [#2110](https://github.com/gofractally/psibase/pull/2110).
