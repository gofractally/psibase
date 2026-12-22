# Transactions

[Client plugins](../client-plugins.md)

## One transaction across plugins

A plugin opens a transaction and adds actions **of its own service only**. It may pass the
handle to another app's plugin in a message, which adds its own service's actions; only the
opener submits. So "give a token an icon" (the file stored by sites' plugin, the icon set by the
wallet's) is one transaction built by two plugins, and
the rule that a plugin acts only on its own service holds.

## Before submission

- [Evidence](evidence.md) — which claims and proofs a plugin can attach.
- [Fuel](fuel.md) — when the resource app proposes a refill and what the host verifies.
- [Asking the user](permissions.md) — who presents a request and how the caller waits.
- [Signing checks](signing.md) — which actions the host may sign and how it checks the final bytes.

For the working paths and their tests, see [evidence support](status.md#evidence),
[browser consent](browser-status.md#consent) and [wallet payments](apps.md#wallet-and-payments).
