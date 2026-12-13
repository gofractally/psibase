import test from "node:test";
import assert from "node:assert/strict";
import { cidText, fileCid, rawCid } from "../lib/cid.mjs";
import { MAX_BLOCK, buildManifest, manifestFaults, namedBlocks, playlistText } from "../lib/manifest.mjs";
import { piecesOf } from "../cut.mjs";

const id = async (seed) => cidText(await rawCid(Uint8Array.from([seed, 1, 2, 3])));
const shape = { codecs: "avc1.4d401e,mp4a.40.2", width: 640, height: 360 };
const made = async (segments) => buildManifest({ ...shape, init: await id(0), segments });

test("a manifest gives exactly this playlist", async () => {
    const [a, b] = [await id(1), await id(2)];
    const manifest = await made([{ cid: a, bytes: 250000, duration_ms: 2000 }, { cid: b, bytes: 100000, duration_ms: 1500 }]);
    assert.equal(manifest.renditions[0].bandwidth, 1000000, "the peak: 250,000 bytes in 2 s");
    assert.deepEqual(namedBlocks(manifest), [await id(0), a, b]);
    assert.equal(
        playlistText(manifest, "https://psitube.example"),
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
    assert.ok(await made([{ cid, bytes: MAX_BLOCK, duration_ms: 2000 }]));
    await assert.rejects(made([{ cid, bytes: MAX_BLOCK + 1, duration_ms: 2000 }]), /1040001 bytes/);
    await assert.rejects(made([]), /no segments/);
    await assert.rejects(made([{ cid, bytes: 10, duration_ms: 0 }]), /duration/);
});

test("what is not a raw block's id never reaches a playlist", async () => {
    const good = await made([{ cid: await id(1), bytes: 10, duration_ms: 2000 }]);
    const withCid = (cid) => ({ version: 1, renditions: [{ ...good.renditions[0], segments: [{ cid, bytes: 10, duration_ms: 2000 }] }] });
    for (const cid of ["x\n#EXT-X-KEY:METHOD=AES-128,URI=\"https://evil.example/k\"", "https://evil.example/seg.m4s", await fileCid(new Uint8Array(1048577)), 7, null]) {
        assert.notDeepEqual(manifestFaults(withCid(cid)), []);
        assert.throws(() => playlistText(withCid(cid), "https://psitube.example"), /not a manifest/);
    }
    assert.notDeepEqual(manifestFaults({ ...good, version: 2 }), []);
    assert.notDeepEqual(manifestFaults({ version: 1, renditions: [{ ...good.renditions[0], codecs: 'avc1"\n#EXT' }] }), []);
    assert.notDeepEqual(manifestFaults(null), []);
});

test("the playlist's addresses are under an origin and nothing else", async () => {
    const good = await made([{ cid: await id(1), bytes: 10, duration_ms: 2000 }]);
    assert.throws(() => playlistText(good, "https://psitube.example/path"), /not an origin/);
    assert.throws(() => playlistText(good, "https://psitube.example/"), /not an origin/);
    const lines = playlistText(good, "http://127.0.0.1:8000").split("\n").filter((l) => l && !l.startsWith("#EXT") );
    assert.ok(lines.every((l) => /^http:\/\/127\.0\.0\.1:8000\/_block\/b[a-z2-7]{58}$/.test(l)));
});

test("the fixture's cutter reads ffmpeg's playlist", () => {
    const text = '#EXTM3U\n#EXT-X-MAP:URI="init.mp4"\n#EXTINF:2.000000,\nseg000.m4s\n#EXTINF:1.966667,\nseg001.m4s\n#EXT-X-ENDLIST\n';
    assert.deepEqual(piecesOf(text), { init: "init.mp4", pieces: [{ file: "seg000.m4s", duration_ms: 2000 }, { file: "seg001.m4s", duration_ms: 1967 }] });
});
