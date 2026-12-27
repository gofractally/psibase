# Psibase Dev

These are internal design principles for the Psibase development team. Third-party developers may follow them, but are not required to.

## Principles

The [client plugins spec](../doc/src/specifications/app-architecture/client-plugins.md#the-principles) holds
the eight design principles shared by every host. Read them before changing a client plugin, a view or a host.

These rules cover front-end infrastructure only:

- **`host:db` plugin storage is encrypted at rest.** AES-256-GCM encrypted values bound to
  their HMAC'd storage key; ephemeral storage stays plaintext in memory. The records are in the
  browser's `localStorage`. **Open:** whether to keep them on the node instead.
- **Cross-tab initialization is serialized.** Client-key and device setup run under
  `navigator.locks`, and nothing uses a key that wasn't persisted. (PR #2134, hostdb client data.)
- **Sessions follow their query token.** A token lasts as long as its expiration says, the cookie
  expires with it, and expired or unreadable tokens are deleted on first read.
- **Connect and disconnect are user consent.** An app cannot log a user in. Only the supervisor and
  `host` can, and they reuse a valid token or mint a new one. Disconnect always gives up the token.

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
