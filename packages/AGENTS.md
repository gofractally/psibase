# Psibase packages

These instructions are for contributors to this repository. Start with the
[client architecture](../AGENTS.md#client-architecture) for client work.

## Which package are you changing?

- **App service or query service:** [App workflow](../.agents/skills/psibase-app/SKILL.md). For a new user package, follow [package registration](../.agents/skills/psibase-app/SKILL.md#6-register-a-new-package).
- **Node-local service under `local/`:** [Local services](../doc/src/development/services/local.md) covers subjective transactions, authentication and HTTP callbacks.
- **Client plugin, page, terminal view or event:** [Client state](../.agents/skills/psibase-client-state/SKILL.md) and [verification](../.agents/skills/psibase-client-state/SKILL.md#verify).

## Which component enforces access?

- **Host and broker:** [Message validation](../.agents/skills/psibase-client-state/references/host-and-broker.md#messages) and [consistent decisions across hosts](../doc/src/specifications/app-architecture/client-plugins/hosts.md#broker-behavioral-parity).
- **Receiving app:** [Caller identity and private data](../.agents/skills/psibase-app/SKILL.md#boundaries), [field access today](../.agents/skills/psibase-client-state/references/plugin-interface.md) and [cross-app approvals](../.agents/skills/psibase-app/references/asking-another-app.md).
- **Sign-in and signing:** [Browser sessions](../doc/src/specifications/app-architecture/client-plugins/browser.md#sessions-and-query-tokens), [vault responsibilities](../doc/src/specifications/app-architecture/client-plugins/hosts.md#the-vault) and [signing checks](../doc/src/specifications/app-architecture/client-plugins/signing.md).

## Front-end infrastructure

- **`host:db` plugin storage is encrypted at rest.** AES-256-GCM encrypted values bound to
  their HMAC'd storage key; ephemeral storage stays plaintext in memory. The records are in the
  browser's `localStorage`. **Open:** whether to keep them on the node instead.
- **Cross-tab initialization is serialized.** Client-key and device setup run under
  `navigator.locks`, and nothing uses a key that wasn't persisted. (PR #2134, hostdb client data.)
- **Sessions follow their query token.** A token lasts as long as its expiration says, the cookie
  expires with it, and expired or unreadable tokens are deleted on first read.
- **Connect and disconnect are user consent.** An app cannot log a user in. Only the supervisor and
  `host` can, and they reuse a valid token or mint a new one. Disconnect always gives up the token.

## Maintaining legacy infrastructure plugins

For privileged entry points in the legacy `plugin/` tree, enforce named
caller allowlists with `check_caller` and document allowed callers in the
WebAssembly Interface Types (WIT) interface. See the Host login
[implementation](user/Host/plugin/login/src/lib.rs) and
[interface](user/Host/plugin/login/wit/world.wit).
