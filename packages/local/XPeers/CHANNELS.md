# Optional local service channels on psinode links

This review adds an application-independent, best-effort binary transport. An operator chooses the installed local services that can use it. No changes to chain state, transaction validation, block formats, peer selection or the native routing protocol. Install the accompanying XTimer update as well. The fired timer is removed before callbacks may reschedule themselves.

## Configuration

Use the x-peers admin host on a protected operator connection. The following replaces the entire allowlist. The example assumes the named service is installed. When there is no saved policy, only the installed XRooms service is enabled. An explicit empty list disables every service.

```sh
curl --unix-socket "$SOCKET" -X PUT -H 'Content-Type: application/json' \
  -d '{"services":["x-rooms"]}' http://x-peers.example.localhost/channels
curl --unix-socket "$SOCKET" http://x-peers.example.localhost/channels
```

PUT stores up to eight distinct local service accounts in the subjective database. Removing a service drops its queue and local permission immediately. To add or re-enable a service, establish a fresh peer connection. Requests with an Origin header are refused. GET returns active links only, including per-link inbound accepted bytes, transmitted bytes (both include tag 68), incoming budget drops and the two current incoming window counters. These counters exclude underlying WebSocket and network overhead.

## Contract

1. Advertise `Psibase-Peer-Services` on the existing P2P upgrade. Each token is `account/1`. The remote replies with the intersection. Missing header means ordinary P2P. No additional port, identity certificate, discovery list or per-user connection. Each endpoint assigns its own random nonzero 64-bit session handle. A reconnect changes the handle.
2. Data is a binary message with byte 68 followed by PSSZ `{service: AccountNumber, data: Vec<u8>}`. Only negotiated service names enter a bounded session queue. Local services receive opaque handles, never socket ownership.
3. Queue input, link attachment and disconnect schedule one coalesced callback for the affected service. An enabled local service can also call `x-peers::wake(delayMs: u32)` for a one-shot deadline, clamped to 10 ms through one hour. Earlier deadlines win. A callback can run early and must rearm outstanding work. There is no idle per-link timer. An empty peer list is meaningful. Implement `peerTick(data: Vec<u8>) -> Vec<u8>`. Verify the sender is x-peers. Decode the argument bytes as PSSZ `{peers: Vec<u64>, packets: Vec<Packet>}`. Return the PSSZ bytes of `Vec<Packet>`. A Packet is `{peer: u64, data: Vec<u8>}` in both directions. Inbound handles identify the adjacent peer only. Outbound handles choose a current neighbor. XPeers verifies handle, service and live socket again before sending.
4. The operator trusts the installed callback code. The peer and all content remain untrusted. Bind application protocols to the chain, schema and topic, validate all limits, authenticate actionable payloads independently and tolerate loss, duplication and reordering. No delivery receipt or persistent inbox is implied.

## Review limits

32 channel connections. Maximum frame size is 8,192 bytes plus the tag. Per 250 ms monotonic time window each link has 16 frames and 16 KiB per direction shared by services. Each service's receive queue is capped at 64 packets and 48 KiB. A reply is limited to 64 packets and 52 KiB of encoded output. The callback runs outside the receive path but shares execution resources. The same socket carries blocks. There is no strict traffic priority or independent congestion window. Queue caps do not bound the cost of parsing every incoming WebSocket frame. Each service has its own deadline. A slow callback can still occupy the node and delay other work. Keep this opt-in with reviewed local code and trusted links until scheduling isolation and adversarial traffic budgets have been tested.

Use `test_channels.py` with two disposable nodes to check policy, negotiation, revocation, disconnect and reconnect. Exercise timer rescheduling with a service that emits after rearming a deadline. For browser integration see [XIntro](../XIntro/STREAMS.md). Chat's public-room load test exercises this with multi-hop delivery.
