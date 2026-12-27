# The host and the broker

The browser's Supervisor and the terminal client both host plugins. Each host routes every message through its broker.

Treat client plugins and pages as untrusted. **The host validates messages.**

**Who checks callers, the plugin or the broker, is an open design question.** Until it is decided, leave the access checks already in the code as they are. Do not remove them, or move them between a plugin and the broker.

## Messages

- **Pass packed bytes without conversion.** The broker reads only what it needs through typed accessors. The page reads packed answers through a typed view. *Not built:* the broker still converts plugin method results to JSON. Support for typed views of PJSON and PSSZ in JavaScript PSIO is unconfirmed.
- **Validate every input.** Before reading or forwarding anything, the broker checks it against its declared type. *Not built:* the broker decodes page calls by type but skips unknown keys. It does not check packed calls from terminal views.
- **Check messages between plugins** against the receiver's published schema. Validate the method, argument types and packed form before running the receiver. Check the reply against the declared result before returning it. *Not built.*
- **Check every outgoing plugin query** against the query service's schema before sending it to the node. Reject invalid queries with a reason. Enable this debug check by default. *Not built:* only query text is checked, during compilation.
- **Define the broker's own schema** for what plugins may post and what the broker may deliver. *Partly built:* messages have a typed envelope and host services have a declared interface.

## Events

- **Keep plugins nonblocking.** A plugin can only send a message, log and read the clock. The host rejects modules that import anything else, apart from a few inert WASI functions the Rust toolchain adds.
- **Deliver events in block order.** The broker and plugin can split or merge batches from the node, even within a block. They can update views per batch without exposing batch boundaries to them.
- **Signal forks and gaps in the stream.** Treat a reset, gap or closed socket as a break. Apply only block events to the picture. *Not built:* neither host tracks open queries or restarts individual plugins to reissue them.
- **Only the host retries subscriptions with the node.** Space retries out and schedule them for all plugins together. If the node lacks capacity, refresh app data only when the user acts or navigates.

## Checking a plugin's answers

In debug mode, the plugin answers immediately from its picture and reports the answer to the host. The host asynchronously runs the same query against the same block. The results must match. *Built in the audit harness only.*

## Where the host runs

- **Today:** the broker, plugins and socket run in a SharedWorker on the supervisor's origin. Home forwards messages to the worker. Make changes in the existing broker; do not move it into Home yet.
- **Target:** Home acts as supervisor for embedded apps. It holds the single socket, routes messages between app frames, plugins and the node, and forwards block updates to each service's plugin.
