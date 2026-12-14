// A VIDEO'S BLOCKS IN THE PAGE (DESIGN.md, 3.2): the one check of a block
// against its content id, the ONE FUNCTION that reaches the host for a
// block, and the page's answer to the sharing library's `fetch`.
//
// A segment is one raw block: its id is sha2-256 of exactly its bytes,
// whoever sent them (the host through the plugin, or another viewer).
import { cidFromText, sha256 } from "/common/common-lib.js";

/** The one path under the page's own origin by which a block is named. A constant, never a parameter. */
export const BLOCK_PREFIX = "/_block/";
const RAW = 0x55;
/** One block at most (what a host stores as one). */
export const MAX_BLOCK = 1_040_000;

export const toHex = (bytes) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
export const fromHex = (hex) => {
    // (Either case: the library that carries a plugin's answer writes bytes in capitals.)
    if (typeof hex !== "string" || hex.length % 2 || /[^0-9a-fA-F]/.test(hex)) throw new Error("not bytes");
    const out = new Uint8Array(hex.length / 2);
    for (let i = 0; i < out.length; ++i) out[i] = parseInt(hex.slice(2 * i, 2 * i + 2), 16);
    return out;
};

/**
 * The content id an address names, as text; null: it names none. ONLY
 * `<origin>/_block/<id>`, the id written the one way, with no query and no
 * fragment (`origin` given: only under that origin).
 */
export const cidOfAddress = (address, origin = null) => {
    let url;
    try {
        url = new URL(address);
    } catch {
        return null;
    }
    if (origin !== null && url.origin !== origin) return null;
    if (!url.pathname.startsWith(BLOCK_PREFIX) || url.search !== "" || url.hash !== "" || address.includes("#") || address.includes("?")) return null;
    const text = url.pathname.slice(BLOCK_PREFIX.length);
    const id = cidFromText(text);
    return id && id[1] === RAW ? text : null;
};

/** Whether `bytes` are the raw block `cid` (text) names. */
export const isBlock = async (cid, bytes) => {
    const id = cidFromText(cid);
    if (!id || id[1] !== RAW || !(bytes instanceof Uint8Array)) return false;
    const digest = await sha256(bytes);
    let differ = 0;
    for (let i = 0; i < 32; i++) differ |= digest[i] ^ id[4 + i];
    return differ === 0;
};

/**
 * What the sharing library calls for every download that holds a peer's
 * bytes. A segment is a whole block: a byte range is never right. False
 * closes the connection to that peer.
 */
export const validateP2PSegment = async (address, byteRange, data) => {
    if (byteRange) return false;
    const cid = cidOfAddress(address);
    return cid !== null && (await isBlock(cid, data instanceof Uint8Array ? data : new Uint8Array(data)));
};

/**
 * THE ONE FUNCTION THAT REACHES THE HOST FOR A BLOCK. `read(id)`: the
 * plugin's answer for the block whose 36-byte id is given (bytes). What it
 * answers is CHECKED HERE AGAIN, by the check a peer's bytes pass: the
 * page plays nothing on the plugin's word alone.
 */
export const checkedBlocks = (read) => async (cid) => {
    const id = cidFromText(cid);
    if (!id || id[1] !== RAW) throw new Error("not a block's id");
    const bytes = await read(id);
    if (!(bytes instanceof Uint8Array) || bytes.length > MAX_BLOCK || !(await isBlock(cid, bytes))) throw new Error("not the block");
    return bytes;
};

/**
 * THE PAGE ANSWERS THE SHARING LIBRARY'S `fetch` FOR A BLOCK'S NAME (the
 * library asks with `window.fetch` and has no hook for another way). Only
 * a GET of `<this page's origin>/_block/<id>`; every other request goes
 * to the network untouched. The answer is a `Response` made here from the
 * checked bytes, handed to the caller and kept nowhere: 200, or 206 for a
 * `Range` OF THE WHOLE CHECKED BLOCK (no range is ever passed to the
 * host), with a data content type and its length, and no other header.
 * Returns the function that puts the page's own `fetch` back.
 */
export const answerBlocks = (win, block) => {
    const network = win.fetch;
    const answered = async (input, init) => {
        let request;
        try {
            request = input instanceof win.Request ? input : new win.Request(input, init);
        } catch {
            return network.call(win, input, init);
        }
        const cid = cidOfAddress(request.url, win.location.origin);
        if (cid === null || request.method !== "GET") return network.call(win, input, init);
        let bytes;
        try {
            bytes = await block(cid);
        } catch {
            return new win.Response(null, { status: 502, statusText: "not the block" });
        }
        if (request.signal?.aborted) throw new win.DOMException("aborted", "AbortError");
        const type = { "Content-Type": "application/octet-stream" };
        const range = /^bytes=(\d+)-(\d*)$/.exec(request.headers.get("Range") ?? "");
        if (!range) return new win.Response(bytes, { status: 200, headers: { ...type, "Content-Length": `${bytes.length}` } });
        const from = Number(range[1]);
        const to = range[2] === "" ? bytes.length - 1 : Math.min(Number(range[2]), bytes.length - 1);
        if (from > to) return new win.Response(null, { status: 416, headers: { "Content-Range": `bytes */${bytes.length}` } });
        return new win.Response(bytes.subarray(from, to + 1), { status: 206, headers: { ...type, "Content-Range": `bytes ${from}-${to}/${bytes.length}`, "Content-Length": `${to - from + 1}` } });
    };
    win.fetch = answered;
    return () => {
        if (win.fetch === answered) win.fetch = network;
    };
};
