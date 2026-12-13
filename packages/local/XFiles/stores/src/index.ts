// WHAT A PAGE TAKES FROM THIS PACKAGE (import "@psibase/host-stores"): the network's store over the Files plugin,
// the shapes of the plugin's hosts interface, content ids, hex, and how often to sweep. A PAGE REACHES A HOST
// THROUGH ITS OWN PLUGIN (`host::outside`, the one path: ../../XFILES.md) and never from here.
//
// The TypeScript client of a host (`HostStore`, the seam and its transports, `DeviceStore`, `Transfers`) is NOT
// exported here: it is a TEST-ONLY client, "@psibase/host-stores/test-client" (./test-client.ts, README.md).
export * from "./types";
// Content ids are common-lib's (`@psibase/common-lib/cid`): the one implementation, said again here for the pages
// that have this library open.
export * from "@psibase/common-lib/cid";
export { ChainStore } from "./chain-store";
export * from "./chain-plugin";
export { fromHex, toHex } from "./hex";
export type { HostMethods, HostsPlugin } from "./plugin-keys";
export { SWEEP_EVERY_MS, sweepDue } from "./sweep-due";
