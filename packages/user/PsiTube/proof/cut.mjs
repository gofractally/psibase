// FROM A CLIP ALREADY CUT INTO fMP4 HLS (by ffmpeg, for the proof) TO
// BLOCKS AND A MANIFEST: each piece becomes a file named by its content id,
// and the manifest (pssz, packed by psitube-core) names them. Stands in
// for the upload of the design: nothing is encoded here.
//   node cut.mjs <directory with out.m3u8> <directory for blocks>
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { cidText, rawCid } from "./lib/cid.mjs";
import { manifestCode } from "./lib/manifest.mjs";

/** PsiTube's manifest code, built for a browser: `npm run manifest` makes it (package.json). */
export const MANIFEST_WASM = path.join(path.dirname(fileURLToPath(import.meta.url)), "dist/manifest.wasm");
export const loadManifestCode = () => manifestCode(fs.readFileSync(MANIFEST_WASM));

/** The init file and the pieces with their lengths, from ffmpeg's own playlist. */
export const piecesOf = (playlist) => {
    const init = /#EXT-X-MAP:URI="([^"]+)"/.exec(playlist)?.[1];
    const pieces = [];
    let seconds = null;
    for (const line of playlist.split("\n").map((l) => l.trim())) {
        const inf = /^#EXTINF:([0-9.]+)/.exec(line);
        if (inf) seconds = Number(inf[1]);
        else if (line && !line.startsWith("#") && seconds !== null) {
            pieces.push({ file: line, duration_ms: Math.round(seconds * 1000) });
            seconds = null;
        }
    }
    return { init, pieces };
};

export const cut = async (from, to, shape) => {
    fs.mkdirSync(to, { recursive: true });
    const store = async (bytes) => {
        const cid = cidText(await rawCid(bytes));
        fs.writeFileSync(path.join(to, cid), bytes);
        return cid;
    };
    const { init, pieces } = piecesOf(fs.readFileSync(path.join(from, "out.m3u8"), "utf8"));
    const segments = [];
    for (const piece of pieces) {
        const bytes = fs.readFileSync(path.join(from, path.basename(piece.file)));
        segments.push({ cid: await store(bytes), bytes: bytes.length, duration_ms: piece.duration_ms });
    }
    const code = await loadManifestCode();
    const block = code.pack({ ...shape, init: await store(fs.readFileSync(path.join(from, path.basename(init)))), segments });
    const cid = await store(block);
    // What is given back is the manifest AS IT IS READ from its block, not what went in.
    return { manifest: code.open(cid, block), cid };
};

if (import.meta.url === `file://${process.argv[1]}`) {
    const [from, to] = process.argv.slice(2);
    if (!from || !to) throw new Error("usage: node cut.mjs <directory with out.m3u8> <directory for blocks>");
    const { manifest, cid } = await cut(from, to, { codecs: "avc1.4d401e,mp4a.40.2", width: 640, height: 360 });
    console.log(`manifest ${cid}: ${manifest.segments.length} segments, ${manifest.segments.reduce((n, s) => n + s.bytes, 0)} bytes, the largest ${Math.max(...manifest.segments.map((s) => s.bytes))}`);
}
