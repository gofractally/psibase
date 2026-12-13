import { readFileSync } from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";

import { FileId, cidFromText, cidText, fileCid } from "./cid";

// The vectors the chain's store is held to: ids computed by kubo and by
// ipfs-unixfs-importer under unixfs-v1-2025 (packages/user/Ipfs/vectors/vectors.json).
const vectors = JSON.parse(
    readFileSync(path.resolve(__dirname, "../../../../user/Ipfs/vectors/vectors.json"), "utf8"),
) as { vectors: { size: number; cid: string }[] };

const pattern = (size: number): Uint8Array => {
    const out = new Uint8Array(size);
    for (let i = 0; i < size; i++) out[i] = Math.imul(i, 2654435761) >>> 24;
    return out;
};

describe("content ids", () => {
    // (The vectors over 16 MiB are left to the chain store's own tests: 182 MiB and more.)
    const small = vectors.vectors.filter((v) => v.size <= 16 * 1048576);
    it("are the ids the IPFS tools compute, from the empty file to several chunks", async () => {
        expect(small.length).toBeGreaterThanOrEqual(8);
        for (const v of small) expect(await fileCid(pattern(v.size)), `${v.size} bytes`).toBe(v.cid);
    });
    it("do not depend on the pieces the bytes come in", async () => {
        const v = small.find((v) => v.size === 5242881)!;
        const bytes = pattern(v.size);
        for (const piece of [1048576, 65536, 1048577, 999983]) {
            const id = new FileId();
            for (let at = 0; at < bytes.length; at += piece) await id.add(bytes.subarray(at, at + piece));
            expect(await id.finish(), `pieces of ${piece}`).toBe(v.cid);
        }
    });
    it("are read back from text, and only from the one way of writing one", () => {
        const text = small[1].cid;
        const bytes = cidFromText(text)!;
        expect(bytes.length).toBe(36);
        expect(cidText(bytes)).toBe(text);
        for (const not of ["", text.toUpperCase(), text.slice(1), `${text}a`, `c${text.slice(1)}`, text.replace(/.$/, "1"), "bafy"])
            expect(cidFromText(not), not).toBeNull();
    });
});
