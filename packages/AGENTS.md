# Psibase Dev

These are internal design principles for the Psibase development team. Third-party developers may follow them, but are not required to.

## Principles

1. **The client plugin's API is the UI.** Everything that is data model, storage, permission,
   local state and front-end business logic is in the client plugin. Every user action is a
   method on it; every display need is answered by it. A web page, a terminal view and a native
   window then share one data source and one command path, and a generic tool can drive an app
   with no view at all (`clpsi call`, `clpsi describe`).
2. **A view talks only to its own app's client plugin.** No other app's plugin, no fetch, no
   query text, no socket, no credential. *Why:* whatever a view can do, any other view can do,
   and the broker can enforce it with one comparison.
3. **Every message crosses `supervisor.wasm`.** View to plugin, plugin to plugin, plugin to a
   host service, host to the vault: all are messages the broker carries, stamps and may refuse.
   Plugins never call each other. *Why:* one place enforces and can log every interaction
   between apps; a callee can be loaded on demand; plugins can be moved to other workers or
   processes; and there is no re-entrancy.
4. **Only the host touches the outside**, and only as the broker directs: the network, the
   screen, storage, the vault. A plugin or a view has nothing to reach anything else with: its
   only imports are `psi.send`, `psi.log` and `psi.now_ms`.
5. **Keys live in a vault that no app code can reach.** The vault is its own security domain
   running `vault.wasm`: in a browser the origin `vault.<network>`, for `clpsi` a separate
   process. Only the broker can address it.
6. **Events go to the plugin; a view is told that something changed.** The host owns the one
   socket; decoding, folding events into state and deciding what is shown are plugin work.
7. **Nothing above the host knows it is in a browser.** No origins, cookies, redirect URLs,
   popups or `localStorage` in a client plugin or its interface.
8. **Server-side plugin storage is encrypted at rest.** AES-256-GCM encrypted values bound to
   their HMAC'd storage key; ephemeral storage stays plaintext in memory. (PRs #2131 and #2134,
   hostdb node storage.)
9. **Cross-tab initialization is serialized.** Client-key and device setup run under
   `navigator.locks`, and nothing uses a key that wasn't persisted. (PR #2134, hostdb client data.)
10. **Sessions follow their query token.** A token lasts as long as its expiration says, the cookie
    expires with it, and expired or unreadable tokens are deleted on first read. (PRs #2455 and
    #2619, query token lifetime.)
11. **Connect and disconnect are user consent.** Direct login only resumes from a valid cached token
    and never mints, and disconnect always gives up the token. (PR #2455, query token lifetime.)

## Security Concerns

*To be filled in.*

## MISC

- Auth-service ownership: Each account's auth service plugin owns session import-credential and session login-claim; the host does not verify keys or construct claims itself.
- Host-only session endpoints: Auth-service session functions enforce that the sender is host in code and declare it in WIT.

## Security Guidance

- Infrastructure plugins must control who can call them themselves.
- They do that via whitelist and caller checking.
- Privileged entry points — admin, login, resume, and token minting — enforce named caller allowlists via check_caller and document allowed callers in WIT.
- Client plugins enforce their own caller checks and allowlists using the broker-stamped immediate caller and originating app identities, backed by central broker-enforced invariants in the supervisor (such as restricting each view to its own app's plugin) and plugin-owned standing permission tables.
- Auth material is handled by infrastructure. As an application, leverage the infrastructure rather than manually manipulating the material.

# Third-Party Developers

This section is for external developers cloning the model repo.

*To be filled in.*
