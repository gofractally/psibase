// THE CUTTER ON REAL FILES AND ON HOSTILE ONES (`src/cut.mjs` with mp4box, the very files the site carries, in node).
//   node test/cut.mjs <folder for the files>          (ffmpeg and ffprobe make and read the files: test/cut-fixtures.mjs;
//                                                      without them this says FAILED TO RUN and ends with 3)
//
// 1. ORDINARY FILES are cut, and what was cut IS THE FILE'S OWN PICTURES AND SOUND: ffprobe reads the same packets
//    (time, size, key frame, the bytes' hash) from the init and segments put end to end as from the file.
// 2. WHAT NEEDS ENCODING IS REFUSED, each with its own code, before anything is handed over.
// 3. A FILE CUT SHORT at any of 120 lengths is refused, before anything is handed over.
// 4. A DAMAGED INDEX (600 files, each the good one with bytes of its index changed, from a fixed seed): refused or
//    cut, never thrown at the caller, never a segment over one block, never more read at once than the bound; in a
//    process of its own, which is ended if it stops answering.
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { mp4boxInNode } from "../libs.mjs";
import { BOUNDS, cut, overhead, Refusal, top } from "../src/cut.mjs";
import { make, need } from "./cut-fixtures.mjs";

const lib = await mp4boxInNode(fs.mkdtempSync(path.join(os.tmpdir(), "psitube-mp4box-")));
const u32 = (b, at) => ((b[at] << 24) | (b[at + 1] << 16) | (b[at + 2] << 8) | b[at + 3]) >>> 0;
const reader = (bytes) => {
    const r = { most: 0, read: async (at, length) => ((r.most = Math.max(r.most, length)), bytes.slice(at, at + length)) };
    return r;
};
/** Cuts `bytes`: what was handed over, what was answered or refused, and the most read at once. */
const run = async (bytes, options) => {
    const r = reader(bytes);
    const out = { init: null, segments: [], most: 0 };
    try {
        out.said = await cut(lib, r.read, bytes.length, { init: async (b) => void (out.init = b), segment: async (b, ms) => void out.segments.push({ bytes: b, ms }) }, options);
    } catch (error) {
        if (error instanceof Refusal) out.refused = error;
        else out.threw = error;
    }
    out.most = r.most;
    return out;
};
/** The boxes at the top of a block: their types in order. */
const boxes = (b) => {
    const types = [];
    for (let at = 0; at < b.length; at += u32(b, at)) {
        if (u32(b, at) < 8 || at + u32(b, at) > b.length) return [...types, "BROKEN"];
        types.push(String.fromCharCode(...b.slice(at + 4, at + 8)));
    }
    return types.join(" ");
};

/** Each fragment of a segment: the bytes that are not its samples' own (its `moof` and `mdat`'s header), and how many samples it holds. */
const fragments = (b) => {
    const found = [];
    for (let at = 0; at < b.length; at += u32(b, at)) {
        if (String.fromCharCode(...b.slice(at + 4, at + 8)) !== "moof") continue;
        const trun = Buffer.from(b.slice(at, at + u32(b, at))).indexOf("trun");
        found.push({ boxes: u32(b, at) + 8, samples: u32(b, at + trun + 8) });
    }
    return found;
};

// ---- 4, in its own process: `--damaged <file> <from> <count>` prints one line a file.
if (process.argv[2] === "--damaged") {
    const good = new Uint8Array(fs.readFileSync(process.argv[3]));
    const where = await top(reader(good).read, good.length);
    for (let n = Number(process.argv[4]); n < Number(process.argv[4]) + Number(process.argv[5]); n++) {
        // (A fixed sequence from the file's number: the same files every run.)
        let seed = (n + 1) * 0x9e3779b1;
        const next = (below) => ((seed = (Math.imul(seed ^ (seed >>> 15), seed | 1) + 0x6d2b79f5) | 0), ((seed ^ (seed >>> 14)) >>> 0) % below);
        const bytes = good.slice();
        const inside = () => where.moov.at + 8 + next(where.moov.length - 12);
        const kind = n % 3;
        if (kind === 0) for (let i = 1 + next(6); i > 0; i--) bytes[inside()] = next(256);
        else if (kind === 1) bytes.set([[255, 255, 255, 255], [127, 255, 255, 255], [0, 0, 0, 0], [0, 0, 0, 1]][next(4)], inside() & ~3);
        else bytes.set(bytes.slice(inside(), inside() + 64).slice(0, 64), inside());
        process.stdout.write(`${n} `);
        const out = await run(bytes);
        const over = out.segments.filter((s) => s.bytes.length > BOUNDS.block).length + (out.init && out.init.length > BOUNDS.block ? 1 : 0);
        console.log(JSON.stringify({ did: out.threw ? "threw" : out.refused ? (out.init ? "refused late" : `refused ${out.refused.code}`) : "cut", over, most: out.most, why: out.threw ? String(out.threw.stack).split("\n").slice(0, 3).join(" | ") : undefined }));
    }
    process.exit(0);
}

const folder = process.argv[2];
if (!folder) {
    console.error("usage: node test/cut.mjs <folder for the files>");
    process.exit(2);
}
need("ffprobe");
make(folder);
let bad = 0;
const check = (ok, what) => (ok || bad++, console.log(`${ok ? "ok  " : "FAIL"} ${what}`), ok);
const bytesOf = (name) => new Uint8Array(fs.readFileSync(path.join(folder, name)));
/** What ffprobe reads of a file: every packet's stream, times, size, flags and the hash of its bytes; and what it says of the streams. */
const probe = (file) => {
    const ask = (args) => spawnSync("ffprobe", ["-v", "error", ...args, file], { encoding: "utf8", maxBuffer: 1 << 28 });
    const packets = ask(["-show_entries", "packet=stream_index,pts_time,dts_time,size,flags,data_hash", "-show_data_hash", "md5", "-of", "csv=p=0"]);
    const streams = ask(["-show_entries", "stream=codec_name,profile,width,height,sample_rate:stream_side_data=rotation", "-of", "csv=p=0"]);
    // (All of a packet but ffprobe's own "discard" mark, the D of its flags: it puts that on the sound's first,
    // priming packet from the file's edit list, and reads an edit list differently when the file is in fragments.)
    return { packets: packets.stdout.trim().split("\n").map((line) => line.replace(/,K?D_,/, (flags) => flags.replace("D", "_"))).sort().join("\n"), count: packets.stdout.trim().split("\n").length, streams: streams.stdout.trim().replace(/\n/g, " "), errors: packets.stderr.trim() };
};

const same = (a, b) => a.init && b.init && Buffer.compare(a.init, b.init) === 0 && a.segments.length === b.segments.length && a.segments.every((s, n) => Buffer.compare(s.bytes, b.segments[n].bytes) === 0);
// ---- 1. ORDINARY FILES.
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "psitube-cut-"));
const cuts = {};
for (const [name, want] of Object.entries({
    "ok.mp4": { codecs: "avc1.4d401e,mp4a.40.2", width: 640, height: 360, lengths: [4000, 4000, 3000, 1033] },
    "ok-front.mp4": { codecs: "avc1.4d401e,mp4a.40.2", width: 640, height: 360, lengths: [4000, 4000, 3000, 1033] },
    "silent.mp4": { codecs: "avc1.4d401e", width: 640, height: 360, lengths: [4000, 2000] },
    "rotated.mp4": { codecs: "avc1.4d401e,mp4a.40.2", width: 360, height: 640, lengths: [4000, 4000, 3000, 1033] },
    "uneven.mp4": { codecs: "avc1.4d401e,mp4a.40.2", width: 640, height: 360, lengths: null },
    "phone.mov": { codecs: "avc1.4d401e,mp4a.40.2", width: 640, height: 360, lengths: [4000, 4000, 3000, 1033] },
    "two-sounds.mp4": { codecs: "avc1.4d401e,mp4a.40.2", width: 640, height: 360, lengths: [4000, 4000, 3000, 1033], dropped: ["audio"] },
})) {
    const source = bytesOf(name);
    const out = (cuts[name] = await run(source));
    if (!check(!out.refused && !out.threw, `${name} is cut${out.refused ? `: REFUSED ${out.refused.code}` : out.threw ? `: ${out.threw.stack}` : ""}`)) continue;
    const { said, init, segments } = out;
    check(said.codecs === want.codecs && said.width === want.width && said.height === want.height && said.segments === segments.length, `   it says what it is: ${JSON.stringify(said)}`);
    if (want.lengths) check(JSON.stringify(segments.map((s) => s.ms)) === JSON.stringify(want.lengths), `   its segments play ${segments.map((s) => s.ms).join(", ")} ms`);
    const pair = said.codecs.includes(",") ? "moof mdat moof mdat" : "moof mdat";
    check(boxes(init) === "ftyp moov" && segments.every((s) => boxes(s.bytes) === pair && s.bytes.length <= BOUNDS.block), `   an init (ftyp moov, ${init.length} bytes) and ${segments.length} segments, each "${pair}" and at most one block (the largest ${Math.max(...segments.map((s) => s.bytes.length))})`);
    check(out.most <= BOUNDS.run, `   the most read of the file at once: ${out.most} bytes`);
    const counted = segments.flatMap((s) => fragments(s.bytes));
    check(counted.every((f) => f.boxes <= overhead(f.samples) && overhead(f.samples) - f.boxes <= 16), `   what a fragment takes over its samples' own bytes is what the plan counts for it, within 16 bytes (${counted.slice(0, 2).map((f) => `${f.boxes} of ${overhead(f.samples)} for ${f.samples} samples`).join(", ")})`);
    const made = path.join(tmp, name);
    fs.writeFileSync(made, Buffer.concat([init, ...segments.map((s) => s.bytes)]));
    check(JSON.stringify(said.dropped) === JSON.stringify(want.dropped ?? []), `   left out of it: ${said.dropped.join(", ") || "nothing"}`);
    if (want.dropped) {
        check(same({ ...out, init: cuts["ok.mp4"].init }, cuts["ok.mp4"]), "   and its segments are those of the file with one sound track");
        continue;
    }
    const [was, is] = [probe(path.join(folder, name)), probe(made)];
    check(was.count > 100 && was.packets === is.packets && is.errors === "", `   ffprobe reads the same ${was.count} packets from the cut as from the file: times, sizes, key frames and the bytes' hashes ${is.errors}`);
    check(was.streams === is.streams, `   and the same streams: ${is.streams}`);
    const total = segments.reduce((sum, s) => sum + s.ms, 0);
    const seconds = Number(spawnSync("ffprobe", ["-v", "error", "-select_streams", "v", "-show_entries", "stream=duration", "-of", "csv=p=0", path.join(folder, name)], { encoding: "utf8" }).stdout.split(/[,\n]/)[0]);
    check(Math.abs(total - seconds * 1000) <= 40, `   the segments' lengths add up to the pictures' (${total} ms of ${seconds} s)`);
}
check(same(cuts["ok.mp4"], cuts["ok-front.mp4"]), "the index at the file's end or at its front: the same blocks");

// ---- 2. WHAT NEEDS ENCODING.
for (const [name, code, about] of [
    ["hevc.mp4", "video_codec", (a) => a.codec.startsWith("hvc1")],
    ["vp9.mp4", "video_codec", (a) => a.codec.startsWith("vp09")],
    ["high10.mp4", "video_codec", (a) => a.codec === "avc1.6e001e"],
    ["opus.mp4", "audio_codec", (a) => /opus/i.test(a.codec)],
    ["mp3.mp4", "audio_codec", (a) => a.codec === "mp4a.6b"],
    ["sound-only.mp4", "no_video", () => true],
    ["two-pictures.mp4", "many_videos", (a) => a.count === 2],
    ["fragmented.mp4", "fragmented", () => true],
    ["long-gop.mp4", "key_frames_far", (a) => a.seconds === 70 && a.most === 60],
    ["big-gop.mp4", "key_frames_heavy", (a) => a.bytes > 2_000_000 && a.most === BOUNDS.block && a.seconds < 1.1],
]) {
    const out = await run(bytesOf(name));
    check(out.refused?.code === code && about(out.refused.about) && out.init === null, `${name} is refused: ${out.refused?.code ?? out.threw?.stack ?? "CUT"} ${JSON.stringify(out.refused?.about ?? {})}, nothing handed over`);
}

// ---- 2a. THE APP'S SETTING `span` (off in the app): the heavy file is then cut, its groups of pictures in several
//          segments; the pictures and the sound are still the file's own.
{
    const out = await run(bytesOf("big-gop.mp4"), { span: true });
    if (check(!out.refused && !out.threw, `big-gop.mp4 with span is cut${out.refused ? `: REFUSED ${out.refused.code}` : out.threw ? `: ${out.threw.stack}` : ""}`)) {
        const { init, segments } = out;
        check(segments.length > 3 && segments.every((s) => boxes(s.bytes) === "moof mdat moof mdat" && s.bytes.length <= BOUNDS.block), `   ${segments.length} segments for its 3 groups of pictures, each at most one block (the largest ${Math.max(...segments.map((s) => s.bytes.length))})`);
        const made = path.join(tmp, "big-gop-span.mp4");
        fs.writeFileSync(made, Buffer.concat([init, ...segments.map((s) => s.bytes)]));
        const [was, is] = [probe(path.join(folder, "big-gop.mp4")), probe(made)];
        check(was.count > 100 && was.packets === is.packets && is.errors === "" && was.streams === is.streams, `   ffprobe reads the same ${was.count} packets and streams from the cut as from the file ${is.errors}`);
        check(segments.reduce((sum, s) => sum + s.ms, 0) === 3000, `   the segments' lengths add up to the pictures' (${segments.map((s) => s.ms).join(", ")} ms)`);
        const counted = segments.flatMap((s) => fragments(s.bytes));
        check(counted.every((f) => f.boxes <= overhead(f.samples)), "   and what a fragment takes over its samples' bytes is within what the plan counts for it");
    }
}

// ---- 2b. AN INDEX DAMAGED BY HAND, one field each (the good file with four bytes changed).
{
    const good = bytesOf("ok-front.mp4");
    const text = Buffer.from(good).toString("latin1");
    /** The good file with the 32 bits at `skip` bytes after the first `type` at or after `from` set to `value`. */
    const patched = (type, skip, value, from = 0) => {
        const at = text.indexOf(type, from) + 4 + skip;
        const bytes = good.slice();
        bytes.set([(value >>> 24) & 255, (value >>> 16) & 255, (value >>> 8) & 255, value & 255], at);
        return bytes;
    };
    for (const [what, bytes] of [
        // (stsc: version and flags, the count, then entries of first chunk, samples a chunk, description.)
        ["a track that changes its description of the pictures part way", patched("stsc", 4 + 4 + 8, 2)],
        // (stsz: version and flags, the one size, the count, then each sample's size.)
        ["a picture of no bytes", patched("stsz", 4 + 4 + 4, 0)],
        // (mdhd, version 0: version and flags, made, changed, then the track's own clock.)
        ["a track whose clock has no ticks", patched("mdhd", 4 + 4 + 4, 0)],
        // (avc1: six bytes kept, the description's number, sixteen kept, then the width and the height, 16 bits each.)
        ["pictures of no width", patched("avc1", 6 + 2 + 16, 360, text.indexOf("stsd"))],
        // (stts: version and flags, the count, then entries of how many samples and how long each.)
        ["a table of lengths that ends before the pictures do", patched("stts", 4 + 4, 1)],
        // (stco: version and flags, the count, then where each chunk lies in the file.)
        ["a chunk that lies past the file's end", patched("stco", 4 + 4, good.length - 10)],
    ]) {
        const out = await run(bytes);
        check(["damaged", "cut_short"].includes(out.refused?.code) && out.init === null, `${what}: refused (${out.refused?.code ?? out.threw?.stack ?? "CUT"}), nothing handed over`);
    }
}

// ---- 2c. PICTURES SCATTERED THROUGH A LARGE FILE (every chunk of the pictures said to lie 60,000 bytes after the
//          last, in a file filled out to hold them): cut or refused, and never more read at once than the bound.
{
    const good = bytesOf("ok-front.mp4");
    const at = Buffer.from(good).indexOf("stco") + 4 + 4;
    const chunks = u32(good, at);
    const bytes = new Uint8Array(Math.max(good.length, 1_000_000 + chunks * 60_000 + 200_000));
    bytes.set(good);
    // (What is added to the file is one `free` box after its last.)
    const scattered = bytes.slice();
    for (let n = 0; n < chunks; n++) scattered.set([0, 0, 0, 0].map((_, i) => ((1_000_000 + n * 60_000) >>> (24 - 8 * i)) & 255), at + 4 + 4 * n);
    const free = bytes.length - good.length;
    if (free >= 8) scattered.set([(free >>> 24) & 255, (free >>> 16) & 255, (free >>> 8) & 255, free & 255, 102, 114, 101, 101], good.length);
    const out = await run(scattered);
    check(chunks > 50 && !out.threw && (out.refused || out.segments.length > 0) && out.most <= BOUNDS.run, `${chunks} chunks of pictures scattered over ${bytes.length} bytes: ${out.refused ? `refused (${out.refused.code})` : `cut into ${out.segments.length}`}, the most read at once ${out.most} bytes (the bound: ${BOUNDS.run})${out.threw ? ` THREW ${out.threw.stack}` : ""}`);
}

// ---- 3. CUT SHORT.
for (const name of ["ok.mp4", "ok-front.mp4"]) {
    const whole = bytesOf(name);
    const seen = {};
    let wrong = 0;
    const lengths = [0, 1, 7, 8, 20, 31, 32, 40, whole.length - 1, whole.length - 9, ...Array.from({ length: 110 }, (_, n) => Math.floor(((n + 1) * whole.length) / 111))];
    for (const length of lengths) {
        const out = await run(whole.slice(0, length));
        const code = out.refused?.code;
        seen[code] = (seen[code] ?? 0) + 1;
        if (!["cut_short", "not_mp4"].includes(code) || out.init !== null || out.most > Math.max(BOUNDS.run, 16)) wrong++;
    }
    check(wrong === 0, `${name} cut short at ${lengths.length} lengths: every one refused before anything was handed over (${JSON.stringify(seen)})`);
}

// ---- 4. A DAMAGED INDEX, in a process that is ended if it stops answering.
{
    const count = 600;
    const started = Date.now();
    const child = spawnSync(process.execPath, [fileURLToPath(import.meta.url), "--damaged", path.join(folder, "ok-front.mp4"), "0", String(count)], { encoding: "utf8", timeout: 240_000, maxBuffer: 1 << 26 });
    const lines = child.stdout.trim().split("\n");
    const done = lines.filter((line) => line.includes("{")).map((line) => ({ n: Number(line.split(" ")[0]), ...JSON.parse(line.slice(line.indexOf("{"))) }));
    const tally = {};
    for (const one of done) tally[one.did] = (tally[one.did] ?? 0) + 1;
    check(child.status === 0 && done.length === count, `${count} files with a damaged index were each answered (${Math.round((Date.now() - started) / 1000)} s)${done.length === count ? "" : `: STOPPED ANSWERING at file ${lines.at(-1)}`}`);
    const threw = done.filter((one) => one.did === "threw");
    check(threw.length === 0, `   none was thrown at the caller${threw.length ? `: ${threw.length}, the first ${threw[0].n}: ${threw[0].why}` : ""}`);
    check(!done.some((one) => one.did === "refused late"), `   none was refused after its init was handed over`);
    check(done.every((one) => one.over === 0 && one.most <= Math.max(BOUNDS.run, BOUNDS.block)), `   no block over the bound, and never more read at once than ${Math.max(...done.map((one) => one.most))} bytes`);
    check((tally.cut ?? 0) > 20 && count - (tally.cut ?? 0) > 100, `   what became of them: ${JSON.stringify(tally)}`);
}
console.log(bad ? `\n${bad} failed` : "\nall passed");
process.exit(bad ? 1 : 0);
