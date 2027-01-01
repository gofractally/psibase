# Local service subscriptions

Home multiplexes binary subscriptions and private introductions on its authenticated XIntro WebSocket. The operator installs the local service and allows it on each serving node. This example replaces the entire policy. When there is no saved policy, only the installed XRooms service is enabled. An explicit empty list disables every service.

```sh
curl -fsS --unix-socket "$SOCKET" -X PUT -H 'Content-Type: application/json' \
  -d '{"services":["x-rooms"]}' "http://x-intro.$DOMAIN/streams"
```

Use a protected admin connection. Up to 16 local services are allowed. Removing a service ends its streams. Disable subscriptions before uninstalling the service. Install matching Home and XIntro builds together. This protocol reserves the high message kinds starting at 240. Existing private introductions keep their own low message kinds and presence rules.

## Application interface

An app in a Home frame generates a fresh 16–64 character lowercase hex id per subscription. Send messages to the exact Home origin and consume only replies from the parent window at that origin. This example assumes a payload supplied by the app's binary codec.

```js
const id = Array.from(crypto.getRandomValues(new Uint8Array(16)),
    n => n.toString(16).padStart(2, "0")).join("")
const send = (op, data) => parent.postMessage({
    dock: 1, type: "service-stream", id, service: "x-rooms", op, data
}, homeOrigin)
function onEvent(e) {
    if (e.source !== parent || e.origin !== homeOrigin) return
    const m = e.data
    if (m?.dock !== 1 || m.id !== id) return
    if (m.type === "service-data" && m.data instanceof Uint8Array) receive(m.data)
    if (m.type === "service-end") {
        removeEventListener("message", onEvent)
        disconnected(m.reason)
    }
}
addEventListener("message", onEvent)
send("open", initialBytes)
// send("write", nextBytes)
// send("close") and removeEventListener("message", onEvent) when finished
```

Home uses the registered sending frame and current login, assigns its own wire id and enforces the page, app and destination on replies. A subscription holds the shared socket open without advertising a private presence label. Account changes, page closure and socket loss invalidate handles. Reopen with backoff and resynchronize application state. There is no durable queue.

## Local service interface

| Direction | Wire message | Meaning |
| --- | --- | --- |
| Home → XIntro | IntroSend 240, 241, 242 | Open, write, close. The destination is the service. The instance is the channel number. |
| XIntro → local service | `uiStream(handle: u64, user: AccountNumber, app: AccountNumber, kind: u8, data: Vec<u8>) -> bool` | Accept or reject the event. Close is also delivered on socket cleanup. |
| Service → XIntro | `publish(handles: Vec<u64>, data: Vec<u8>)` | Deliver to live handles owned by the calling service. |
| XIntro → Home | IntroDelivery 243, 244 | Data or administrative shutdown. The instance identifies the original channel. |

Use PSSZ. Verify the callback sender is `x-intro`. On open, save the opaque handle in session storage only if accepting. Validate lengths, scope and permissions before using data. Make close idempotent. Each socket supports 16 streams. Requests share an account budget of 2 messages per second with a burst of 20. Close remains available for cleanup. Requests carry up to 4,096 bytes. A publish accepts at most 512 handles and 65,536 bytes of data. The service must budget total fan-out and processing work itself.

XIntro authenticates the node-local user. The app label is a routing namespace supplied by the client. A custom client can choose its own label. Never treat it as proof of code identity, membership, spending authority or consent. The operator trusts installed service code. Services can see account names and payloads. Use separate end-to-end authentication and confidentiality where required.

Peer federation is optional. A service that also needs node events or deadlines can use [XPeers](../XPeers/CHANNELS.md). Both policies are independent of private peer settings and chain state.
