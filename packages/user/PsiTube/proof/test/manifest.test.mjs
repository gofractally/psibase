// The manifest is pssz, packed and opened by psitube-core (dist/manifest.wasm:
// `npm run manifest`). What is tested here is that the proof's JavaScript
// carries it faithfully and that what is not a manifest is refused by that
// code; the record's own rules are tested in the crate (core/src/lib.rs).
import test from "node:test";
import assert from "node:assert/strict";
import { cidText, fileCid, rawCid } from "../lib/cid.mjs";
import { MAX_BLOCK } from "../lib/manifest.mjs";
import { loadManifestCode, piecesOf } from "../cut.mjs";

const code = await loadManifestCode();
const id = async (seed) => cidText(await rawCid(Uint8Array.from([seed, 1, 2, 3])));
const shape = { codecs: "avc1.4d401e,mp4a.40.2", width: 640, height: 360 };
const pack = async (segments, more = {}) => code.pack({ ...shape, init: await id(0), segments, ...more });
const opened = async (block) => code.open(cidText(await rawCid(block)), block);

test("a manifest is pssz, and gives exactly this playlist", async () => {
    const [a, b] = [await id(1), await id(2)];
    const segments = [{ cid: a, bytes: 250000, duration_ms: 2000 }, { cid: b, bytes: 100000, duration_ms: 1500 }];
    const block = await pack(segments);
    assert.throws(() => JSON.parse(new TextDecoder().decode(block)), "the block is not text");
    const manifest = await opened(block);
    assert.equal(manifest.bandwidth, 1000000, "the peak: 250,000 bytes in 2 s");
    assert.deepEqual(manifest.named, [await id(0), a, b]);
    assert.deepEqual(manifest.segments, segments);
    assert.equal(manifest.init, await id(0));
    assert.equal(
        manifest.playlist("https://psitube.example"),
        [
            "#EXTM3U", "#EXT-X-VERSION:7", "#EXT-X-TARGETDURATION:2", "#EXT-X-MEDIA-SEQUENCE:0", "#EXT-X-PLAYLIST-TYPE:VOD", "#EXT-X-INDEPENDENT-SEGMENTS",
            `#EXT-X-MAP:URI="https://psitube.example/_block/${await id(0)}"`,
            "#EXTINF:2.000,", `https://psitube.example/_block/${a}`,
            "#EXTINF:1.500,", `https://psitube.example/_block/${b}`,
            "#EXT-X-ENDLIST", "",
        ].join("\n"),
    );
});

test("a segment over one block is refused, at the bound it is taken", async () => {
    const cid = await id(1);
    assert.ok(await pack([{ cid, bytes: MAX_BLOCK, duration_ms: 2000 }]));
    await assert.rejects(pack([{ cid, bytes: MAX_BLOCK + 1, duration_ms: 2000 }]), /not a manifest/);
    await assert.rejects(pack([]), /not a manifest/);
    await assert.rejects(pack([{ cid, bytes: 10, duration_ms: 0 }]), /not a manifest/);
});

test("what is not a raw block's id, or not plain codecs, never reaches a manifest", async () => {
    const good = { cid: await id(1), bytes: 10, duration_ms: 2000 };
    for (const cid of ["x\n#EXT-X-KEY:METHOD=AES-128,URI=\"https://evil.example/k\"", "https://evil.example/seg.m4s", await fileCid(new Uint8Array(1048577)), 7, null]) {
        await assert.rejects(pack([{ ...good, cid }]), /not a raw block's id/);
        await assert.rejects(pack([good], { init: cid }), /not a raw block's id/);
    }
    await assert.rejects(pack([good], { codecs: 'avc1"\n#EXT' }), /not a manifest/);
});

test("a block that is not the manifest its id names is not opened", async () => {
    const block = await pack([{ cid: await id(1), bytes: 10, duration_ms: 2000 }]);
    const cid = cidText(await rawCid(block));
    const changed = block.slice();
    changed[changed.length - 1] ^= 1;
    assert.throws(() => code.open(cid, changed), /not the block its id names/);
    // Its own id, and not a manifest: text, and the manifest cut short.
    for (const other of [new TextEncoder().encode('{"version":1,"renditions":[]}'), block.subarray(0, block.length - 3)]) {
        const own = cidText(await rawCid(other));
        assert.throws(() => code.open(own, other), /not a manifest/);
    }
});

test("the playlist's addresses are under an origin and nothing else", async () => {
    const good = await opened(await pack([{ cid: await id(1), bytes: 10, duration_ms: 2000 }]));
    assert.throws(() => good.playlist("https://psitube.example/path"));
    assert.throws(() => good.playlist("https://psitube.example/"));
    const lines = good.playlist("http://127.0.0.1:8000").split("\n").filter((l) => l && !l.startsWith("#EXT"));
    assert.equal(lines.length, 1);
    assert.ok(lines.every((l) => /^http:\/\/127\.0\.0\.1:8000\/_block\/b[a-z2-7]{58}$/.test(l)));
});

test("the fixture's cutter reads ffmpeg's playlist", () => {
    const text = '#EXTM3U\n#EXT-X-MAP:URI="init.mp4"\n#EXTINF:2.000000,\nseg000.m4s\n#EXTINF:1.966667,\nseg001.m4s\n#EXT-X-ENDLIST\n';
    assert.deepEqual(piecesOf(text), { init: "init.mp4", pieces: [{ file: "seg000.m4s", duration_ms: 2000 }, { file: "seg001.m4s", duration_ms: 1967 }] });
});
