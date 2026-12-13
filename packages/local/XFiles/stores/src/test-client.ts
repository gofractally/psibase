// THE TEST-ONLY TYPESCRIPT CLIENT OF A HOST. NO PAGE IMPORTS THIS: a page reaches a host through its own plugin
// (`host::outside`, ../../XFILES.md "Reaching a host: one path"), and the transports here do not work in a browser
// as packaged (no site's policy names a host). It is kept because the live walk (./walk.live.test.ts, from Node,
// against running nodes) is the live proof of a host's doors, statements, the relay, deposits and the cap.
// XFILES.md says what the Rust live walks must cover before this goes. Nothing new is built on it.
export * from "./seam";
export * from "./ping";
export { DeviceStore, MemoryDir, browserDir, type Dir } from "./device-store";
export { HostStore, READ, SEALED_PART, SWEEP_AFTER_MS, readAddress, sweepCandidates, type HostFile, type HostKeys, type Kept, type KeptBlock, type AccountUse, type AppUse, type HostStats, type Ice, type ReadLevel, type Statement } from "./host-store";
export { pluginKeys } from "./plugin-keys";
export * from "./transfer";
