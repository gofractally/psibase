// THE MANIFEST OF A VIDEO (what is stored: pssz) AND THE HLS PLAYLIST
// (what the page builds from it in memory and never stores).
//
// There is no manifest code here: the record is packed, opened, checked
// and turned into a playlist by PsiTube's own Rust (`psitube-core`), built
// for a browser as `../dist/manifest.wasm` (the crate in `../manifest`).
// In PsiTube that same code runs in the client plugin. This file only
// carries bytes in and out of it.
import { cidFromText, cidText } from "./cid.mjs";

/** The most bytes one block may have and still cross in one envelope. */
export const MAX_BLOCK = 1040000;

/**
 * The manifest code, from the module's bytes. `pack` gives a manifest's
 * block; `open` gives a CHECKED manifest (or throws, with the code's own
 * words).
 */
export const manifestCode = async (wasm) => {
    const { exports: code } = (await WebAssembly.instantiate(wasm, {})).instance;
    const give = (bytes) => {
        // (The place first: making it may grow the memory, which makes a buffer taken before it stale.)
        const at = code.space(bytes.length);
        new Uint8Array(code.memory.buffer, at, bytes.length).set(bytes);
    };
    const take = (count) => {
        const words = count < 0;
        const at = code.out();
        const bytes = new Uint8Array(code.memory.buffer, at, Math.abs(count)).slice();
        if (words) throw new Error(new TextDecoder().decode(bytes));
        return bytes;
    };
    const id = (text) => {
        const cid = typeof text === "string" ? cidFromText(text) : null;
        if (cid === null) throw new Error("not a raw block's id");
        return cid;
    };

    /** A manifest's block from what a segmenter made: ids as text, sizes, lengths. */
    const pack = ({ codecs, width, height, init, segments }) => {
        give(id(init));
        take(code.begin());
        for (const s of segments) {
            give(id(s.cid));
            take(code.segment(s.bytes, s.duration_ms));
        }
        give(new TextEncoder().encode(codecs));
        return take(code.pack(width, height));
    };

    /** The manifest that `bytes`, the block `cid` names, hold. */
    const open = (cid, bytes) => {
        const name = id(cid);
        const input = new Uint8Array(name.length + bytes.length);
        input.set(name);
        input.set(bytes, name.length);
        give(input);
        take(code.open());
        give(new Uint8Array(0));
        const ids = take(code.named());
        const named = [];
        for (let at = 0; at < ids.length; at += 36) named.push(cidText(ids.subarray(at, at + 36)));
        const segments = named.slice(1).map((cid, i) => ({ cid, bytes: code.segment_bytes(i), duration_ms: code.segment_ms(i) }));
        const bandwidth = code.bandwidth();
        // The module holds ONE open manifest: the playlist is made now, per origin asked, from this one.
        return {
            init: named[0],
            named,
            segments,
            bandwidth,
            /** The HLS media playlist: every address a block's name under `origin`. */
            playlist: (origin) => {
                give(input);
                take(code.open());
                give(new TextEncoder().encode(origin));
                return new TextDecoder().decode(take(code.playlist()));
            },
        };
    };
    return { pack, open };
};
