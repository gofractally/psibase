# XRooms

Any Home app can discover public peers in its own namespace. XRooms is a local service with session storage. XDefault installs it with XIntro, XPeers and XTimer. Browser data uses binary WebRTC channels. App authors control their own payload encoding, admission rules, display and retention.

## Open a room

Use `openRoom` from `@psibase/common-lib`. A page built with an earlier SDK can load that same export from its network at `/common/common-lib.js`. Open after Home sign-in. Close the handle when leaving the page, changing accounts or switching rooms.

```ts
const room = openRoom({
    chain: chainId,
    ref: { room: "lobby", protocolOwner: "example", protocolName: "updates", major: 1 },
    policy: { revision: 1, ttl: 15, maxBytes: 960, keep: 64, every: 1000, perSecond: 20 },
    async admit(bytes, { now, available }) {
        const item = decode(bytes)
        if (!item || item.expires <= now || !available(item.author, item.issuedAt)) return
        if (!await verify(item, chainId)) return
        return { identity: item.author, issuedAt: item.issuedAt, expires: item.expires }
    },
    update: showConnectionStatus,
    receive: acceptVerifiedUpdate,
    report: showError,
})
await room.publish(messageBytes, 15000)
room.close()
```

The application supplies the decoder, verification, callbacks and message bytes. Wait for the joined update before publishing. A room with no neighbors can still be joined. A publish result counts current connections and gives no delivery guarantee. TTL is in seconds. Message times, intervals, publish lifetimes and the optional minimum remaining lifetime are in milliseconds. The minimum remaining lifetime cuts off stale data before relay or delivery.

Subscribers keep bounded inventories and fetch missing messages in batches. Peers determine local priorities independently. A short inventory identifier is a routing hint. Validate application content before admitting it. Optional signed-line channels take a verifier Wasm module from the application.

## Browser inventory

The [Rust PSIO definitions](tests/inventory.rs) describe the WebRTC datagram. The [SDK](../../user/CommonApi/common/packages/common-lib/src/rooms/inventory.mjs) loads the reflected schema, checks PSSZ and matches its scope to the receiving data channel. The public scope includes `psibase/inventory/pssz/v1`. Update participating browsers together because older inventories use different scopes. This change leaves node discovery and signaling intact.

Each datagram can carry 32 advertisements, 32 requests and 16 replies within 12 KiB. The 64-bit hints and full 16-byte IDs share each direction's allowance. A reply carries a full ID, an optional compressed public key and at most 2,500 payload bytes. Signed lines require the key. Application admission forbids it. The receiver selects the mode and verifies the body against its ID. The datagram boundary delimits the final PSSZ payload.

From the repository root, regenerate the schema and two interoperability fixtures after editing the types.

```sh
PSIO_WRITE_FIXTURES=1 cargo test --locked --manifest-path packages/local/XRooms/Cargo.toml --test inventory
```

Run the same test without the environment variable to check for drift. The common library's `yarn test` verifies both fixtures and checks that the JavaScript encoder reproduces the Rust bytes.

## Operators

XIntro handles the [local stream](../XIntro/STREAMS.md). XPeers carries [negotiated service traffic](../XPeers/CHANNELS.md) on the existing psinode connections. With no saved policy only installed XRooms is enabled. A saved list takes precedence, even an empty list. Replacing either list requires preserving other wanted services. On an existing database install or upgrade all four packages and review both lists. Reconnect node links after enabling a channel. Removing a channel disables routing. Removing the stream ends subscriptions.

A browser site needs both permissions. A transit node needs XRooms and XPeers with its timer. The local service uses XPeers wakeups even without remote links. Versions `roomlink/1` and `x-rooms/1` are distinct. Coordinate the change across nodes.

## Scope and limits

The [PSSZ messages](src/wire.rs) are shared with the [SDK codec](../../user/CommonApi/common/packages/common-lib/src/rooms/wire.ts). Only XIntro may deliver a UI event. Only XPeers may deliver a tick. Remote advertisements are chain scoped. A topic is a hash of the packed app and room. Signed-in Home supplies the app label for its frames. A custom client can choose a label. A label, an ephemeral routing key and a WebRTC connection confer no authority over an account.

Each node accepts up to 2,048 leases and six per app and local account. Each browser receives changes to at most eight assigned neighbors. Routing is bounded to 512 site records and eight hops. Signaling is limited to assigned neighbors and a 3,800-byte description. The service keeps no public transcript. Discovery and signaling reveal metadata to participating nodes. WebRTC can reveal network addresses to peers. Applications requiring confidential membership need an additional admission and privacy design.
