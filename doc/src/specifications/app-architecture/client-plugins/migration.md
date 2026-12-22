# Legacy coexistence

[Client plugins](../client-plugins.md) / [Hosts and views](hosts.md)

## While legacy plugins exist

The file name selects (`/plugin.wasm` is legacy; `/client/client-plugin.wasm` is this), the module's
imports confirm, and a view's API decides which it talks to. An app may ship both. A legacy
plugin may call a client plugin. **A client plugin never calls a legacy plugin**: legacy
plugins block. Apps move one at a time; an app that a client plugin depends on gets a client
plugin first.

## Where legacy code departs from these principles

Recorded so that new work does not copy it: pages calling other apps' plugins and fetching
other services (principle 2 is a convention in legacy code, not enforced); supervisor
JavaScript calling non-host plugins by the name `"supervisor"`; who an app is entered as, and the query token,
kept in the supervisor's own origin (the legacy key store's sealed records); raw events relayed to a page; prompts as web pages reached by a redirect that
abandons the call; sessions as cookies; sign-in logic in TypeScript; synchronous XHR under
every legacy plugin call.

See [migration work](work.md#engineering-tasks) for the remaining questions.
