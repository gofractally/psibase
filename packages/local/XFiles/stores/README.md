# @psibase/host-stores

For a page (`import "@psibase/host-stores"`): the network's store over the Files plugin (`ChainStore`), the shapes
of the plugin's hosts interface, content ids and hex.

**`@psibase/host-stores/test-client` is a TEST-ONLY client of a host** (`HostStore`, the seam and its transports,
`DeviceStore`, `Transfers`). No page imports it. A page reaches a host through its own plugin (`host::outside`);
see `../XFILES.md`, "Reaching a host: one path". IT SPEAKS THE HOST'S PROTOCOL OF BEFORE THE LIVE SET (drops, the sweep) and cannot run against a host of today; only its played tests still pass. It stays only for the live walk (`src/walk.live.test.ts`), and
`../XFILES.md` says what the Rust live walks must cover before it is removed. Build nothing new on it.
