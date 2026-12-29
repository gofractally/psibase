# Transactions

[Client plugins](../client-plugins.md)

## One transaction across plugins

A plugin opens a transaction and adds actions **of its own service only**. It asks another
app's plugin, which adds its own service's actions to the transaction it was asked into; only
the opener submits. So "give a token an icon" (the file stored by sites' plugin, the icon set by
the wallet's) is one transaction built by two plugins, and
the rule that a plugin acts only on its own service holds.

**The broker decides which transaction a plugin joins, by the chain of requests.** A plugin
that is asked takes `host::callers_transaction()` (or `host::join_callers_transaction()`, which
fails in words where there is none): the transaction open for the request it is
serving, opened by the plugin that asked it or by one further up the chain (the nearest, where
several are open; none, where nobody above opened one). No handle passes between plugins, so a
method that adds to its caller's transaction takes none as an argument. No plugin reads what
another added, and each is answered only what its own actions returned. Where the client
opened one for a request (the purchase of fuel) and the plugin serving that request opened one
of its own, a plugin it asks is asked into the plugin's. Two transactions one plugin opened for
one request cannot be told apart by the chain and are not joined that way.

Every plugin of the packages joins this way, and the plugin library has no call that takes a
handle from another plugin. The client's own transaction for a purchase of fuel is joined the
same way: the fuel app's plugin is asked `top_up()` and is asked into it.

## Before submission

- [Evidence](evidence.md) — which claims and proofs a plugin can attach.
- [Asking the user](permissions.md) — who presents a request and how the caller waits.
- [Signing checks](signing.md) — which actions the host may sign and how it checks the final bytes.

For the working paths and their tests, see [evidence support](status.md#evidence),
[browser consent](browser-status.md#consent) and [wallet payments](apps.md#wallet-and-payments).
