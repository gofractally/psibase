// WHAT A PAGE TAKES FROM THIS PACKAGE (import "@psibase/host-stores"): the shapes of the Files plugin's chain
// methods, content ids and hex. A PAGE REACHES A HOST THROUGH ITS OWN PLUGIN (`host::outside`, the one path:
// ../../XFILES.md) and never from here. There is no TypeScript client of a host: the client is the Rust library
// (../client), and its live walks are the proof (../client/tests/live.rs).
//
// Content ids are common-lib's (`@psibase/common-lib/cid`): the one implementation, said again here for the pages
// that have this library open.
export * from "@psibase/common-lib/cid";
export * from "./chain-plugin";
export { fromHex, toHex } from "./hex";
