// THE CHECK OF A BLOCK AGAINST ITS CONTENT ID. A segment is one raw block:
// its id is sha2-256 of exactly the bytes received, from a host or a peer.
import { cidFromText, sha256 } from "./cid.mjs";

/** The one path under the page's own origin by which a block is named. */
export const BLOCK_PREFIX = "/_block/";
const RAW = 0x55;

/** The address of a block under `origin`. */
export const blockAddress = (origin, cid) => `${origin}${BLOCK_PREFIX}${cid}`;

/** The content id an address names, as text; null: it names none. */
export const cidOfAddress = (address) => {
    let url;
    try {
        url = new URL(address);
    } catch {
        return null;
    }
    if (!url.pathname.startsWith(BLOCK_PREFIX) || url.search !== "" || url.hash !== "") return null;
    const text = url.pathname.slice(BLOCK_PREFIX.length);
    return cidFromText(text) ? text : null;
};

/** Whether `bytes` are the raw block `cid` names. */
export const isBlock = async (cid, bytes) => {
    const id = cidFromText(cid);
    if (!id || id[1] !== RAW) return false;
    const digest = await sha256(bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes));
    let differ = 0;
    for (let i = 0; i < 32; i++) differ |= digest[i] ^ id[4 + i];
    return differ === 0;
};

/**
 * What p2p-media-loader calls for every download that holds a peer's bytes
 * (`validateP2PSegment`). A segment is a whole block: a byte range is never
 * right. False closes the connection to that peer.
 */
export const validateP2PSegment = async (address, byteRange, data) => {
    if (byteRange) return false;
    const cid = cidOfAddress(address);
    return cid !== null && (await isBlock(cid, data));
};
