// THE MANIFEST OF A VIDEO (what is stored) AND THE HLS PLAYLIST (what the
// page builds from it in memory and never stores). In the proof the
// manifest is JSON with the members the design's pssz record has.
import { cidFromText } from "./cid.mjs";
import { blockAddress } from "./verify.mjs";

/** The most bytes one block may have and still cross in one envelope. */
export const MAX_BLOCK = 1040000;
const RAW = 0x55;

const rawId = (cid) => {
    const id = typeof cid === "string" ? cidFromText(cid) : null;
    return id !== null && id[1] === RAW;
};
const whole = (n, least, most) => Number.isInteger(n) && n >= least && n <= most;

/** Why `manifest` is not one a page plays; [] when it is. */
export const manifestFaults = (manifest) => {
    const faults = [];
    if (manifest === null || typeof manifest !== "object") return ["not a record"];
    if (manifest.version !== 1) faults.push("version is not 1");
    if (!Array.isArray(manifest.renditions) || manifest.renditions.length !== 1) return [...faults, "not exactly one rendition"];
    const r = manifest.renditions[0];
    if (typeof r.codecs !== "string" || !/^[A-Za-z0-9.,]{1,64}$/.test(r.codecs)) faults.push("codecs");
    if (!whole(r.width, 1, 16384) || !whole(r.height, 1, 16384)) faults.push("size");
    if (!whole(r.bandwidth, 1, 0xffffffff)) faults.push("bandwidth");
    if (!rawId(r.init)) faults.push("init is not a raw block's id");
    if (!Array.isArray(r.segments) || r.segments.length === 0) return [...faults, "no segments"];
    r.segments.forEach((s, i) => {
        if (!rawId(s.cid)) faults.push(`segment ${i}: not a raw block's id`);
        if (!whole(s.bytes, 1, MAX_BLOCK)) faults.push(`segment ${i}: ${s.bytes} bytes is not 1 to ${MAX_BLOCK}`);
        if (!whole(s.duration_ms, 1, 60000)) faults.push(`segment ${i}: duration`);
    });
    return faults;
};

/**
 * A manifest from what a segmenter made: the init block's id, and each
 * segment's id, size and length. Throws where it would not be playable.
 */
export const buildManifest = ({ codecs, width, height, init, segments }) => {
    const seconds = segments.reduce((sum, s) => sum + s.duration_ms, 0) / 1000;
    const peak = segments.reduce((most, s) => Math.max(most, (s.bytes * 8000) / s.duration_ms), 0);
    const manifest = {
        version: 1,
        renditions: [{ codecs, width, height, bandwidth: Math.ceil(peak), init, segments: segments.map(({ cid, bytes, duration_ms }) => ({ cid, bytes, duration_ms })) }],
    };
    const faults = manifestFaults(manifest);
    if (faults.length || !(seconds > 0)) throw new Error(`not a manifest: ${faults.join("; ")}`);
    return manifest;
};

/** The ids a manifest names, the init first. */
export const namedBlocks = (manifest) => [manifest.renditions[0].init, ...manifest.renditions[0].segments.map((s) => s.cid)];

/**
 * The HLS media playlist of a checked manifest: every address is a block's
 * name under `origin` (an origin and nothing more), so the text holds
 * nothing but digits, ids and that origin.
 */
export const playlistText = (manifest, origin) => {
    const faults = manifestFaults(manifest);
    if (faults.length) throw new Error(`not a manifest: ${faults.join("; ")}`);
    if (new URL(origin).origin !== origin) throw new Error("not an origin");
    const r = manifest.renditions[0];
    const target = Math.ceil(Math.max(...r.segments.map((s) => s.duration_ms)) / 1000);
    const lines = [
        "#EXTM3U",
        "#EXT-X-VERSION:7",
        `#EXT-X-TARGETDURATION:${target}`,
        "#EXT-X-MEDIA-SEQUENCE:0",
        "#EXT-X-PLAYLIST-TYPE:VOD",
        "#EXT-X-INDEPENDENT-SEGMENTS",
        `#EXT-X-MAP:URI="${blockAddress(origin, r.init)}"`,
    ];
    for (const s of r.segments) {
        lines.push(`#EXTINF:${(s.duration_ms / 1000).toFixed(3)},`);
        lines.push(blockAddress(origin, s.cid));
    }
    lines.push("#EXT-X-ENDLIST", "");
    return lines.join("\n");
};
