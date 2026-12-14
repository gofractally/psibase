// THE CUTTER'S OWN CHECKS (`src/cut.mjs`), with no library and no file: boxes written here by hand, samples made up.
// Each test says the fault it catches.
import assert from "node:assert/strict";
import test from "node:test";
import { BOUNDS, index, overhead, plan, Refusal, shown, top } from "../src/cut.mjs";

const be = (n) => [(n >>> 24) & 255, (n >>> 16) & 255, (n >>> 8) & 255, n & 255];
const box = (type, ...inside) => {
    const body = inside.flatMap((part) => (typeof part === "number" ? [part] : [...part]));
    return new Uint8Array([...be(8 + body.length), ...[...type].map((c) => c.charCodeAt(0)), ...body]);
};
const join = (...parts) => new Uint8Array(parts.flatMap((part) => [...part]));
/** A file of `bytes`, said to be `size` long (past the bytes there is nothing), and what was read of it. */
const file = (bytes, size = bytes.length) => {
    const reads = [];
    return { size, reads, read: async (at, length) => (reads.push(length), bytes.slice(at, at + length)) };
};
const refused = async (code, work) => {
    try {
        await work();
    } catch (error) {
        assert.ok(error instanceof Refusal, String(error?.stack ?? error));
        return assert.equal(error.code, code);
    }
    assert.fail(`not refused (${code})`);
};
const FTYP = box("ftyp", [...be(0x69736f6d), ...be(0)]);

// THE FAULTS: a box believed past the file's end; the media read to find the index; a file that is no MP4 taken for
// one; no bound on the boxes walked; an index larger than the bound read into memory.
test("the file's top: the index is found by headers alone, and a file cut short or not an MP4 is refused", async () => {
    const moov = box("moov", box("mvhd", new Uint8Array(20)));
    const media = box("mdat", new Uint8Array(5000));
    for (const whole of [join(FTYP, box("free"), media, moov), join(FTYP, moov, media)]) {
        const f = file(whole);
        const found = await top(f.read, f.size);
        assert.deepEqual(whole.slice(found.moov.at, found.moov.at + found.moov.length), moov);
        assert.deepEqual(found.ftyp, { at: 0, length: FTYP.length });
        assert.ok(f.reads.every((length) => length <= 16) && f.reads.length <= 4, `read ${f.reads}`);
    }
    // A box that says 64-bit length.
    const wide = join(FTYP, new Uint8Array([...be(1), 109, 100, 97, 116, ...be(0), ...be(16 + 300)]), new Uint8Array(300), moov);
    assert.equal((await top(file(wide).read, wide.length)).moov.at, FTYP.length + 316);

    const whole = join(FTYP, moov, media);
    // CUT SHORT: in the media (the index is whole and says more than is there), in the index, in a header, before the index.
    for (const kept of [whole.length - 1, whole.length - 4000, FTYP.length + moov.length + 4, FTYP.length + 12, FTYP.length + 3]) await refused("cut_short", () => top(file(whole.slice(0, kept)).read, kept));
    await refused("cut_short", () => top(file(join(FTYP, media)).read, FTYP.length + media.length));
    // NOT AN MP4: other bytes; nothing; an index with no `ftyp` before it.
    await refused("not_mp4", () => top(file(new Uint8Array(4000).fill(0x47)).read, 4000));
    await refused("not_mp4", () => top(file(new Uint8Array(0)).read, 0));
    await refused("not_mp4", () => top(file(join(moov, media)).read, moov.length + media.length));
    // DAMAGED: a length smaller than a header.
    await refused("damaged", () => top(file(join(FTYP, new Uint8Array([...be(4), 102, 114, 101, 101]), moov)).read, FTYP.length + 8 + moov.length));
    // ALREADY IN FRAGMENTS.
    await refused("fragmented", () => top(file(join(FTYP, moov, box("moof"), media)).read, whole.length + 8));
    // More boxes than the bound: refused at the bound, not walked to the end.
    const many = file(join(FTYP, ...Array.from({ length: BOUNDS.boxes + 50 }, () => box("free"))));
    await refused("damaged", () => top(many.read, many.size));
    assert.equal(many.reads.length, BOUNDS.boxes);
    // Larger than the bounds: the file (nothing is read), the index (its header is read, the index is not).
    const huge = file(new Uint8Array(0), BOUNDS.file + 1);
    await refused("too_big", () => top(huge.read, huge.size));
    assert.equal(huge.reads.length, 0);
    const size = FTYP.length + BOUNDS.moov + 1;
    const fat = { reads: [], read: async (at, length) => (fat.reads.push(length), at === 0 ? FTYP.slice(0, length) : new Uint8Array([...be(BOUNDS.moov + 1), 109, 111, 111, 118, 0, 0, 0, 0, 0, 0, 0, 0])) };
    await refused("too_long", () => top(fat.read, size));
    assert.ok(fat.reads.every((length) => length <= 16));
});

const table = (type, count, entries = []) => box(type, be(0), be(count), entries);
const sizes = (count, { fixed = 0, entries = count } = {}) => box("stsz", be(0), be(fixed), be(count), new Uint8Array(fixed ? 0 : entries * 4));
const track = (...tables) => box("trak", box("tkhd", new Uint8Array(84)), box("mdia", box("mdhd", new Uint8Array(24)), box("minf", box("stbl", ...tables))));
const movie = (...inside) => box("moov", box("mvhd", new Uint8Array(100)), ...inside);

// THE FAULTS: a table's count believed over its own box (the library would loop over it); the samples of all tracks
// not counted together; a box believed past its parent; no bound on depth or on boxes.
test("the index: no count is believed beyond its own box, and the samples are counted before the library reads them", () => {
    const fine = movie(track(table("stts", 1, new Uint8Array(8)), table("stsc", 1, new Uint8Array(12)), sizes(300), table("stco", 2, new Uint8Array(8)), table("stss", 3, new Uint8Array(12))), track(sizes(500, { fixed: 1024 }), table("co64", 1, new Uint8Array(8))));
    assert.equal(index(fine), 800);
    const says = (code, moov) => assert.throws(() => index(moov), (error) => error instanceof Refusal && error.code === code, code);
    // FOUR THOUSAND MILLION SAMPLES OF ONE SIZE, in a box of twenty bytes: counted, and over the bound.
    says("too_long", movie(track(sizes(0xffffffff, { fixed: 512 }))));
    says("too_long", movie(track(sizes(BOUNDS.samples - 10, { fixed: 512 })), track(sizes(11, { fixed: 512 }))));
    assert.equal(index(movie(track(sizes(BOUNDS.samples - 10, { fixed: 512 })), track(sizes(10, { fixed: 512 })))), BOUNDS.samples);
    // A count its box cannot hold, in each table.
    says("damaged", movie(track(sizes(301, { entries: 300 }))));
    for (const [type, each] of [["stts", 8], ["ctts", 8], ["stsc", 12], ["stco", 4], ["co64", 8], ["stss", 4], ["elst", 12], ["stsd", 8]]) {
        says("damaged", movie(track(table(type, 3, new Uint8Array(3 * each - 1)))));
        says("damaged", movie(track(table(type, 0xffffffff, new Uint8Array(64)))));
        index(movie(track(table(type, 3, new Uint8Array(3 * each)))));
    }
    says("damaged", movie(track(box("stz2", be(0), be(8), be(100), new Uint8Array(99)))));
    says("damaged", movie(track(box("stts", be(0)))));
    // A box that says it is longer than what holds it; a header cut off.
    const long = track(sizes(10));
    long.set(be(long.length + 1), 0);
    says("damaged", movie(long));
    says("damaged", join(movie(track(sizes(10))), new Uint8Array(3)));
    // A TABLE THAT SAYS IT IS LONGER THAN ITS PARENT, with a count that its own word would hold and the bytes do not.
    const lying = sizes(300, { entries: 10 });
    lying.set(be(20 + 1200), 0);
    says("damaged", movie(track(lying)));
    says("damaged", box("free", new Uint8Array(40)));
    // Already in fragments.
    says("fragmented", movie(track(sizes(10)), box("mvex", new Uint8Array(8))));
    // More boxes than the bound.
    says("damaged", movie(...Array.from({ length: BOUNDS.boxes }, () => box("free"))));
});

/** A track of `count` samples of `size` bytes, `per` to a second, a key frame every `every` (0: every one). */
const samples = (count, size, per, every) => ({
    timescale: per * 100,
    samples: Array.from({ length: count }, (_, n) => ({ size: typeof size === "function" ? size(n) : size, dts: n * 100, duration: 100, is_sync: every === 0 || n % every === 0 })),
});

// THE FAULTS: a segment begun where there is no key frame; a segment over one block; sound left out, played twice or
// in the wrong segment; lengths that do not add up to the video's; a file that needs encoding cut all the same.
test("the plan: every segment begins at a key frame, fits a block, and takes the sound of its own time", () => {
    // 30 pictures a second, a key frame each second, 20 s; sound 50 a second.
    const video = samples(600, 2000, 30, 30);
    const audio = samples(1000, 300, 50, 0);
    const made = plan(video, audio);
    assert.equal(made.length, 5);
    let picture = 0;
    let sound = 0;
    for (const segment of made) {
        assert.deepEqual([segment.video[0], segment.audio[0]], [picture, sound], "each begins where the last ended: nothing left out, nothing twice");
        assert.ok(video.samples[segment.video[0]].is_sync, "at a key frame");
        assert.equal(segment.duration_ms, 4000);
        // The sound of its own time: 4 s of pictures, 4 s of sound.
        assert.equal(segment.audio[1] - segment.audio[0], 200);
        assert.equal(segment.bytes, 120 * 2000 + 200 * 300 + overhead(120) + overhead(200));
        [picture, sound] = [segment.video[1], segment.audio[1]];
    }
    assert.deepEqual([picture, sound], [600, 1000]);

    // THE BLOCK BOUND closes a segment before the target length: 300,000 bytes a second, so three seconds each.
    const heavy = plan(samples(300, 10_000, 30, 30), null);
    assert.deepEqual(heavy.map((s) => s.duration_ms), [3000, 3000, 3000, 1000]);
    assert.ok(heavy.every((s) => s.bytes <= BOUNDS.block && s.audio[0] === s.audio[1]));
    // Key frames 2.5 s apart: one group each (two would pass the target).
    assert.deepEqual(plan(samples(300, 1000, 30, 75), null).map((s) => s.duration_ms), [2500, 2500, 2500, 2500]);
    // SOUND THAT RUNS ON after the last picture goes in the last segment; sound that ends early is not invented.
    const tail = plan(samples(60, 1000, 30, 30), samples(150, 100, 50, 0));
    assert.deepEqual(tail.map((s) => s.audio), [[0, 150]]);
    assert.deepEqual(plan(samples(240, 1000, 30, 30), samples(100, 100, 50, 0)).map((s) => s.audio), [[0, 100], [100, 100]]);
    // Lengths that are no whole milliseconds add up to the whole: 29.97 pictures a second.
    const ntsc = { timescale: 30000, samples: Array.from({ length: 900 }, (_, n) => ({ size: 500, dts: n * 1001, duration: 1001, is_sync: n % 30 === 0 })) };
    assert.equal(plan(ntsc, null).reduce((sum, s) => sum + s.duration_ms, 0), Math.round((900 * 1001) / 30));

    const says = (code, work) => assert.throws(work, (error) => error instanceof Refusal && error.code === code, code);
    // ONE GROUP OF PICTURES OVER A BLOCK (with its sound and the fragment's own boxes): refused with the numbers.
    const over = Math.floor((BOUNDS.block - overhead(30)) / 30) + 1;
    assert.throws(() => plan(samples(90, over, 30, 30), null), (error) => error.code === "key_frames_heavy" && error.about.bytes === 30 * over + overhead(30) && error.about.most === BOUNDS.block && error.about.seconds === 1);
    plan(samples(90, over - 1, 30, 30), null);
    says("key_frames_heavy", () => plan(samples(90, over - 1, 30, 30), samples(150, 100, 50, 0)));
    // KEY FRAMES TOO FAR APART for one segment: 61 s.
    says("key_frames_far", () => plan(samples(1830, 100, 30, 1830), null));
    assert.equal(plan(samples(1800, 100, 30, 1800), null)[0].duration_ms, 60_000);
    // No key frame to begin at; no pictures; more segments than an upload holds.
    const late = samples(90, 1000, 30, 30);
    late.samples[0].is_sync = false;
    says("no_key_frame", () => plan(late, null));
    says("no_video", () => plan(samples(0, 1, 30, 30), null));
    says("too_long", () => plan(samples((BOUNDS.segments + 1) * 5, 10, 1, 5), null));
    assert.equal(plan(samples(BOUNDS.segments * 5, 10, 1, 5), null).length, BOUNDS.segments);
});

// THE APP'S SETTING `span` (off): the pictures between two key frames, where they do not fit one block, laid in
// several segments. THE FAULTS: taken with the setting off; a piece over one block; a picture left out or twice; a
// piece not as full as a block takes; sound in the wrong piece; light groups cut otherwise than without it; one
// picture over a block taken.
test("the plan with `span`: a heavy group of pictures lies in several segments, each as full as a block takes", () => {
    const over = Math.floor((BOUNDS.block - overhead(30)) / 30) + 1;
    // 3 s, a key frame each second, each second a little over one block; sound 50 a second.
    const video = samples(90, over, 30, 30);
    const audio = samples(150, 100, 50, 0);
    assert.throws(() => plan(video, audio, BOUNDS, false), (error) => error.code === "key_frames_heavy");
    const made = plan(video, audio, BOUNDS, true);
    // Each second: the 29 pictures that fit, then the one left (with the sound of their own times).
    assert.deepEqual(made.map((s) => s.video), [[0, 29], [29, 30], [30, 59], [59, 60], [60, 89], [89, 90]]);
    assert.deepEqual(made.map((s) => video.samples[s.video[0]].is_sync), [true, false, true, false, true, false]);
    assert.deepEqual(made.map((s) => s.audio), [[0, 49], [49, 50], [50, 99], [99, 100], [100, 149], [149, 150]]);
    assert.deepEqual(made.map((s) => s.duration_ms), [967, 33, 967, 33, 967, 33]);
    for (const s of made) {
        assert.equal(s.bytes, (s.video[1] - s.video[0]) * over + (s.audio[1] - s.audio[0]) * 100 + overhead(s.video[1] - s.video[0]) + overhead(s.audio[1] - s.audio[0]));
        assert.ok(s.bytes <= BOUNDS.block);
    }
    // AS FULL AS A BLOCK TAKES: one more picture would not have fitted the first piece.
    assert.ok(made[0].bytes + over + 16 > BOUNDS.block);
    // SOUND THAT RUNS ON after the last picture is in the last piece.
    assert.deepEqual(plan(video, samples(170, 100, 50, 0), BOUNDS, true).at(-1).audio, [149, 170]);
    // A LIGHT GROUP BEFORE AND AFTER A HEAVY ONE: the light ones as without the setting, the heavy one alone in its pieces.
    const mixed = samples(120, (n) => (n >= 30 && n < 60 ? over : 2000), 30, 30);
    assert.deepEqual(plan(mixed, null, BOUNDS, true).map((s) => s.video), [[0, 30], [30, 59], [59, 60], [60, 120]]);
    // A FILE WITH NO HEAVY GROUP is cut the same with the setting as without.
    const light = [samples(600, 2000, 30, 30), samples(1000, 300, 50, 0)];
    assert.deepEqual(plan(...light, BOUNDS, true), plan(...light, BOUNDS, false));
    // ONE PICTURE that fits no block (with its sound and the fragment's boxes) is refused, with the numbers.
    const giant = samples(60, (n) => (n === 31 ? BOUNDS.block : 1000), 30, 30);
    assert.throws(() => plan(giant, null, BOUNDS, true), (error) => error instanceof Refusal && error.code === "picture_heavy" && error.about.bytes === BOUNDS.block + overhead(1) && error.about.most === BOUNDS.block);
    plan(samples(60, (n) => (n === 31 ? BOUNDS.block - overhead(1) : 1000), 30, 30), null, BOUNDS, true);
    // The bounds on a segment's length and on their number hold for the pieces too.
    assert.throws(() => plan(samples(BOUNDS.segments + 2, BOUNDS.block - overhead(1), 1, 0), null, BOUNDS, true), (error) => error.code === "too_long");
});

// THE FAULT: a file refused with a code the page has no sentence for (the person would read a general failure).
test("every refusal the cutter can make has its sentence", async () => {
    const fs = await import("node:fs");
    const { CUT } = await import("../src/words.mjs");
    const source = fs.readFileSync(new URL("../src/cut.mjs", import.meta.url), "utf8") + fs.readFileSync(new URL("../src/cutting.mjs", import.meta.url), "utf8");
    const codes = [...new Set([...source.matchAll(/(?:refuse|new Refusal)\("([a-z_]+)"/g)].map((m) => m[1]))];
    assert.ok(codes.length >= 14 && codes.includes("picture_heavy") && codes.includes("stopped"), codes.join());
    for (const code of codes) assert.equal(typeof CUT[code], "function", `no words for ${code}`);
    assert.match(CUT.picture_heavy({ bytes: 1_200_000, most: 1_040_000 }), /^One picture of this video is 1\.2 MB, .* Export it at a lower quality/);
});

// THE FAULT: the setting on in the app before it is shown to hold (DESIGN.md 7.5).
test("the app's setting for heavy files is off", async () => {
    assert.equal((await import("../src/cutting.mjs")).SPAN, false);
});

// THE FAULT: a video held sideways said to be wide.
test("the size shown is the size after the file's own turn", () => {
    const one = 65536;
    assert.deepEqual(shown(1920, 1080, [one, 0, 0, 0, one, 0, 0, 0, 0x40000000]), { width: 1920, height: 1080 });
    assert.deepEqual(shown(1920, 1080, [0, one, 0, -one, 0, 0, 0, 0, 0x40000000]), { width: 1080, height: 1920 });
    assert.deepEqual(shown(1920, 1080, [-one, 0, 0, 0, -one, 0, 0, 0, 0x40000000]), { width: 1920, height: 1080 });
    assert.deepEqual(shown(1920, 1080, undefined), { width: 1920, height: 1080 });
});
