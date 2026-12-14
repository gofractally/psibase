// THE ONE PLACE the sharing library's configuration is made. The library's
// own defaults name three public trackers and two public STUN servers
// (p2p-media-loader-core 5.0.0, core-config.ts): a caller that leaves
// `announceTrackers` or `rtcConfig` out would use them. Nothing else in
// PsiTube constructs the engine's configuration.
import { validateP2PSegment } from "./blocks.mjs";

/**
 * `sharing`: the person's setting. `swarm`: where peers are found and what
 * admits this viewer there, ONE SEAM: `{ tracker, pass, stun }` (the
 * tracker's address, the host's signed pass, and the network's own STUN
 * addresses: none today), or null with sharing off. `manifest`: the
 * manifest's content id, which names the swarm.
 */
export const engineConfig = ({ sharing, swarm, manifest }) => {
    if (typeof manifest !== "string" || manifest.length !== 59) throw new Error("the swarm is named by the manifest's content id");
    const on = sharing === true;
    if (on && !(swarm && typeof swarm.tracker === "string" && typeof swarm.pass === "string")) throw new Error("sharing needs a tracker and a pass");
    const stun = on ? (swarm.stun ?? []) : [];
    for (const address of stun) if (!/^stun:[a-z0-9.-]+(:\d+)?$/.test(address)) throw new Error("only a stun: address; the swarm uses no relay");
    return {
        // Off: no tracker socket, no peer connection, nothing to or from any viewer.
        isP2PDisabled: !on,
        isP2PUploadDisabled: !on,
        // ALWAYS SET, on or off: an empty list is not the library's default.
        announceTrackers: on ? [`${swarm.tracker}?pass=${encodeURIComponent(swarm.pass)}`] : [],
        rtcConfig: { iceServers: stun.length ? [{ urls: stun }] : [] },
        swarmId: manifest,
        validateP2PSegment,
    };
};

const ADDRESS = /\b(?:wss?|https?|stuns?|turns?):\/?\/?[A-Za-z0-9.-]+(?::\d+)?/g;

/**
 * Every network address anywhere in a configuration (the engine's own
 * `getConfig()`, with the library's defaults merged in) that does not
 * is one of `allowed` (scheme, host and port). The test and the page both require [].
 */
export const outsideAddresses = (config, allowed) => {
    const found = new Set();
    const walk = (value) => {
        if (typeof value === "string") for (const hit of value.match(ADDRESS) ?? []) found.add(hit);
        else if (Array.isArray(value)) value.forEach(walk);
        else if (value && typeof value === "object") Object.values(value).forEach(walk);
    };
    walk(config);
    // Compared whole, as scheme, host and port: a prefix would let `…:88610` pass for `…:8861`.
    const own = new Set(allowed.flatMap((address) => address.match(ADDRESS) ?? []));
    return [...found].filter((address) => !own.has(address));
};
