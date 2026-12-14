// AN ORDINARY MP4 CUT INTO A VIDEO'S BLOCKS, WITHOUT ENCODING ANYTHING (DESIGN.md, 7.4): the pictures and the sound
// are the file's own, copied sample for sample into fragments (`moof`+`mdat`) that each begin at one of the file's
// own key frames and fit one block. What cannot be cut that way is REFUSED IN WORDS (`Refusal`: a code and numbers;
// `words.mjs` says them), before anything is stored.
//
// THE FILE IS NOT TRUSTED. Nothing here believes a length or a count the file states until it is checked against
// what is there: every box against the file's size, every table's count against its own box, every sample against
// the file. The library (mp4box) is handed ONLY the file's index (`ftyp` and `moov`), and only after those checks;
// it never sees the media, and at most `BOUNDS.moov` bytes are ever held of the index, and one segment's of media.
//
// This module touches no page and no host: it reads through `read(offset, length)` and hands what it made to `sink`.

export const BOUNDS = {
    /** The most bytes one block has (`psitube_core::MAX_BLOCK`). */
    block: 1_040_000,
    /** A segment is closed at the key frame after which it would pass this. */
    target_ms: 4_000,
    /** The longest one segment may play (`psitube_core::MAX_SEGMENT_MS`). */
    segment_ms: 60_000,
    /** The most segments: an upload holds 4,096 blocks, and two of them are the init and the manifest. */
    segments: 4_094,
    /** The largest file read. */
    file: 4 * 1024 * 1024 * 1024,
    /** The largest index (`moov`) held in memory. */
    moov: 48 * 1024 * 1024,
    /** The most samples (pictures and pieces of sound) of all tracks together. */
    samples: 1_000_000,
    /** The most boxes looked at, at the file's top or inside its index. */
    boxes: 4_096,
    /** Media is read in runs of at most this. */
    run: 4 * 1024 * 1024,
};

export class Refusal extends Error {
    constructor(code, about = {}) {
        super(code);
        this.code = code;
        this.about = about;
    }
}
const refuse = (code, about) => {
    throw new Refusal(code, about);
};

const u32 = (bytes, at) => ((bytes[at] << 24) | (bytes[at + 1] << 16) | (bytes[at + 2] << 8) | bytes[at + 3]) >>> 0;
const name = (bytes, at) => String.fromCharCode(bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]);

/** One box's header at `at` of `bytes`, which end at `end`: its type, where its inside begins, and where it ends. */
const header = (bytes, at, end) => {
    if (at + 8 > end) refuse("damaged");
    let size = u32(bytes, at);
    let inside = at + 8;
    if (size === 1) {
        if (at + 16 > end) refuse("damaged");
        size = u32(bytes, at + 8) * 2 ** 32 + u32(bytes, at + 12);
        inside = at + 16;
    } else if (size === 0) size = end - at;
    if (size < inside - at || at + size > end) refuse("damaged");
    return { type: name(bytes, at + 4), inside, end: at + size };
};

/**
 * THE FILE'S TOP: where its `ftyp` and its `moov` are, reading only box headers (16 bytes each).
 * Refused: what does not begin as an MP4, a box that runs past the file's end (a file cut short), no index.
 */
export const top = async (read, size) => {
    if (size > BOUNDS.file) refuse("too_big", { bytes: size });
    const found = {};
    let at = 0;
    for (let n = 0; at < size; n++) {
        if (n >= BOUNDS.boxes) refuse("damaged");
        const head = await read(at, Math.min(16, size - at));
        if (head.length < 8) refuse(n === 0 ? "not_mp4" : "cut_short");
        let length = u32(head, 0);
        const type = name(head, 4);
        if (n === 0 && type !== "ftyp") refuse("not_mp4");
        if (length === 1) {
            if (head.length < 16) refuse("cut_short");
            length = u32(head, 8) * 2 ** 32 + u32(head, 12);
            if (length < 16) refuse("damaged");
        } else if (length === 0) length = size - at;
        else if (length < 8) refuse("damaged");
        if (at + length > size) refuse("cut_short", { box: type });
        if (type === "moof") refuse("fragmented");
        if ((type === "ftyp" || type === "moov") && !(type in found)) found[type] = { at, length };
        at += length;
    }
    if (!found.moov) refuse(found.ftyp ? "cut_short" : "not_mp4");
    if (found.ftyp.length > 4096) refuse("damaged");
    if (found.moov.length > BOUNDS.moov) refuse("too_long");
    return found;
};

const CONTAINERS = new Set(["trak", "mdia", "minf", "stbl", "edts"]);
/** A table box: where its count is (after version and flags), and the least bytes one of its entries takes. */
const TABLES = { stts: [4, 8], ctts: [4, 8], stsc: [4, 12], stco: [4, 4], co64: [4, 8], stss: [4, 4], stsz: [8, 0], stz2: [8, 0], elst: [4, 12], stsd: [4, 8] };

/**
 * THE INDEX, BEFORE THE LIBRARY READS IT: every box inside its parent, every table's stated count no more than its
 * own box can hold, and no more samples in all than the bound. (A table that states four thousand million entries
 * in a box of a hundred bytes is what a hostile file is.) Answers the count of samples.
 */
export const index = (moov) => {
    let boxes = 0;
    let samples = 0;
    const walk = (from, end, depth) => {
        for (let at = from; at < end; ) {
            if (++boxes > BOUNDS.boxes) refuse("damaged");
            const box = header(moov, at, end);
            if (box.type === "mvex") refuse("fragmented");
            if (CONTAINERS.has(box.type) && depth < 6) walk(box.inside, box.end, depth + 1);
            else if (box.type in TABLES) {
                const [where, each] = TABLES[box.type];
                const entries = box.inside + where + 4;
                if (entries > box.end) refuse("damaged");
                const count = u32(moov, box.inside + where);
                if (box.type === "stsz") {
                    // (One size for all: no table follows, and the count is the file's word alone.)
                    const fixed = u32(moov, box.inside + 4) !== 0;
                    if (!fixed && count * 4 > box.end - entries) refuse("damaged");
                    samples += count;
                } else if (box.type === "stz2") {
                    const bits = moov[box.inside + 7];
                    if (![4, 8, 16].includes(bits) || Math.ceil((count * bits) / 8) > box.end - entries) refuse("damaged");
                    samples += count;
                } else if (count * each > box.end - entries) refuse("damaged");
                if (samples > BOUNDS.samples) refuse("too_long");
            }
            at = box.end;
        }
    };
    const whole = header(moov, 0, moov.length);
    if (whole.type !== "moov" || whole.end !== moov.length) refuse("damaged");
    walk(whole.inside, whole.end, 0);
    return samples;
};

/** The fewest bytes over its samples' own that one track's fragment takes (`moof`, its boxes, `mdat`'s header). */
export const overhead = (samples) => 100 + 16 * samples;

/** The picture's size as it is shown: turned where the file says the pictures lie on their side. */
export const shown = (width, height, matrix) => {
    // (The matrix's first row is (a, b): a quarter turn has a = 0.)
    const sideways = matrix && matrix[0] === 0 && matrix[1] !== 0;
    return sideways ? { width: height, height: width } : { width, height };
};

/**
 * WHERE THE SEGMENTS ARE CUT. `video` and `audio` (or null) are a track's samples in decoding order, each
 * `{ size, dts, duration, is_sync }` in the track's own `timescale`. Each segment begins at a key frame, takes the
 * sound that begins within its time, and is closed before the key frame at which it would pass the target length or
 * one block. Answers `[{ video: [from, to), audio: [from, to), duration_ms, bytes }]`.
 *
 * `span` (THE APP'S SETTING, off: DESIGN.md 7.5): where the pictures between two key frames do not fit one block,
 * they are not refused but laid in several segments, each as full as a block takes; all but the first of those do
 * NOT begin with a key frame. One picture that fits no block alone is still refused.
 */
export const plan = (video, audio, bounds = BOUNDS, span = false) => {
    if (video.samples.length === 0) refuse("no_video");
    if (!video.samples[0].is_sync) refuse("no_key_frame");
    const seconds = (track, n) => (n < track.samples.length ? track.samples[n].dts : track.samples[n - 1].dts + track.samples[n - 1].duration) / track.timescale;
    // The groups of pictures: from each key frame to the next.
    const starts = [];
    video.samples.forEach((sample, n) => sample.is_sync && starts.push(n));
    const segments = [];
    let sound = 0;
    let open = null;
    const close = () => {
        const from = Math.round(seconds(video, open.video[0]) * 1000);
        const to = Math.round(seconds(video, open.video[1]) * 1000);
        if (to - from > bounds.segment_ms) refuse("key_frames_far", { seconds: (to - from) / 1000, most: bounds.segment_ms / 1000 });
        if (to <= from) refuse("damaged");
        segments.push({ video: open.video, audio: open.audio, duration_ms: to - from, bytes: open.bytes });
        if (segments.length > bounds.segments) refuse("too_long");
        open = null;
    };
    for (let g = 0; g < starts.length; g++) {
        const from = starts[g];
        const to = g + 1 < starts.length ? starts[g + 1] : video.samples.length;
        const last = g + 1 === starts.length;
        let bytes = 0;
        for (let n = from; n < to; n++) bytes += video.samples[n].size;
        const until = seconds(video, to);
        const first = sound;
        if (audio) while (sound < audio.samples.length && (last || audio.samples[sound].dts / audio.timescale < until)) bytes += audio.samples[sound++].size;
        const alone = bytes + overhead(to - from) + (sound > first ? overhead(sound - first) : 0);
        if (alone > bounds.block) {
            if (!span) refuse("key_frames_heavy", { bytes: alone, most: bounds.block, seconds: until - seconds(video, from) });
            // THE GROUP IN PIECES: pictures in decoding order, each with the sound that begins before the next one.
            if (open) close();
            sound = first;
            for (let n = from; n < to; n++) {
                const start = sound;
                let more = video.samples[n].size;
                const ends = seconds(video, n + 1);
                if (audio) while (sound < audio.samples.length && ((last && n + 1 === to) || audio.samples[sound].dts / audio.timescale < ends)) more += audio.samples[sound++].size;
                const single = more + overhead(1) + (sound > start ? overhead(sound - start) : 0);
                if (single > bounds.block) refuse("picture_heavy", { bytes: single, most: bounds.block });
                if (open) {
                    const sounds = sound - open.audio[0];
                    const together = open.payload + more + overhead(n + 1 - open.video[0]) + (sounds > 0 ? overhead(sounds) : 0);
                    if (together > bounds.block) close();
                    else Object.assign(open, { video: [open.video[0], n + 1], audio: [open.audio[0], sound], payload: open.payload + more, bytes: together });
                }
                open ??= { video: [n, n + 1], audio: [start, sound], payload: more, bytes: single };
            }
            close();
            continue;
        }
        if (open) {
            const pictures = to - open.video[0];
            const sounds = sound - open.audio[0];
            const together = open.payload + bytes + overhead(pictures) + (sounds > 0 ? overhead(sounds) : 0);
            if (together > bounds.block || (until - seconds(video, open.video[0])) * 1000 > bounds.target_ms) close();
            else Object.assign(open, { video: [open.video[0], to], audio: [open.audio[0], sound], payload: open.payload + bytes, bytes: together });
        }
        open ??= { video: [from, to], audio: [first, sound], payload: bytes, bytes: alone };
    }
    // (Nothing is open when the last group was laid in pieces.)
    if (open) close();
    return segments;
};

const VIDEO = /^avc[13]\.(42|4d|58|64)[0-9a-f]{4}$/i;
const AUDIO = /^mp4a\.40\.2$/;

/**
 * CUTS THE FILE. `lib`: mp4box. `read(offset, length)` answers that many bytes of the file (fewer only at its end).
 * `sink.init(bytes)`, then `sink.segment(bytes, duration_ms, n, of)` for each in order (each awaited: the next is
 * not made until the last was taken), answer nothing. Answers `{ codecs, width, height, segments, dropped }`
 * (`dropped`: tracks of the file that are not in the video: a second sound track, a camera's own notes).
 * Throws a `Refusal`, BEFORE `sink.init`, for every file it will not cut. `span`: see `plan`.
 */
export const cut = async (lib, read, size, sink, { span = false } = {}) => {
    const where = await top(read, size);
    const moov = await read(where.moov.at, where.moov.length);
    index(moov);
    // THE LIBRARY READS THE INDEX ALONE: `ftyp` and `moov` put end to end. (Where each sample lies in the FILE is in
    // the index's own tables; the library is never asked to find one.)
    const ftyp = await read(where.ftyp.at, where.ftyp.length);
    const head = new lib.MP4BoxBuffer(ftyp.length + moov.length);
    new Uint8Array(head).set(ftyp, 0);
    new Uint8Array(head).set(moov, ftyp.length);
    head.fileStart = 0;
    const file = lib.createFile(false);
    let info;
    try {
        file.onReady = (ready) => (info = ready);
        file.appendBuffer(head, true);
    } catch {
        refuse("damaged");
    }
    if (!info || !file.moov) refuse("damaged");

    const pictures = info.tracks.filter((track) => track.type === "video");
    const sounds = info.tracks.filter((track) => track.type === "audio");
    if (pictures.length === 0) refuse("no_video");
    if (pictures.length > 1) refuse("many_videos", { count: pictures.length });
    const [picture] = pictures;
    if (!VIDEO.test(picture.codec)) refuse("video_codec", { codec: picture.codec });
    const sound = sounds[0] ?? null;
    if (sound && !AUDIO.test(sound.codec)) refuse("audio_codec", { codec: sound.codec });
    const kept = [picture, ...(sound ? [sound] : [])];
    const dropped = info.tracks.filter((track) => !kept.includes(track)).map((track) => track.type);
    const lists = kept.map((track) => ({ id: track.id, timescale: track.timescale, samples: file.getTrackSamplesInfo(track.id) }));
    for (const list of lists) {
        for (const sample of list.samples) {
            // (One description of the pictures or the sound for the whole track: a file that changes it part way is not cut.)
            // And every number a number: a table that ends before its samples do leaves them with none.
            if (!(sample.size > 0) || sample.description_index !== 0 || !(sample.offset >= 0) || !(sample.dts >= 0) || !(sample.duration >= 0)) refuse("damaged");
            // A SAMPLE THE FILE DOES NOT HOLD: the file was cut short (its index is whole, its media is not).
            if (sample.offset + sample.size > size) refuse("cut_short");
        }
    }
    const [video, audio = null] = lists;
    const segments = plan(video, audio, BOUNDS, span);
    const { width, height } = shown(picture.video.width, picture.video.height, picture.matrix);
    if (!(width > 0 && height > 0)) refuse("damaged");

    let init;
    try {
        for (const list of lists) file.setSegmentOptions(list.id, null, { nbSamples: BOUNDS.samples });
        init = new Uint8Array(file.initializeSegmentation().buffer);
    } catch {
        refuse("damaged");
    }
    await sink.init(init);

    for (let n = 0; n < segments.length; n++) {
        const segment = segments[n];
        // THE SEGMENT'S SAMPLES, in the order they lie in the file, read in runs.
        const wanted = [];
        for (const [list, [from, to]] of [[video, segment.video], [audio, segment.audio]]) if (list) for (let i = from; i < to; i++) wanted.push(list.samples[i]);
        wanted.sort((a, b) => a.offset - b.offset);
        for (let i = 0; i < wanted.length; ) {
            const from = wanted[i].offset;
            let to = from + wanted[i].size;
            let j = i + 1;
            while (j < wanted.length && wanted[j].offset >= to && wanted[j].offset - to <= 65536 && wanted[j].offset + wanted[j].size - from <= BOUNDS.run) to = wanted[j].offset + wanted[j++].size;
            const run = await read(from, to - from);
            for (; i < j; i++) {
                // (Its own copy: the library writes a sample from its whole buffer.)
                wanted[i].data = run.slice(wanted[i].offset - from, wanted[i].offset - from + wanted[i].size);
                wanted[i].alreadyRead = wanted[i].size;
            }
        }
        let stream = file.createFragment(video.id, segment.video[0], segment.video[1] - 1, undefined);
        if (audio && segment.audio[1] > segment.audio[0]) stream = file.createFragment(audio.id, segment.audio[0], segment.audio[1] - 1, stream);
        const bytes = new Uint8Array(stream.buffer);
        for (const sample of wanted) sample.data = undefined;
        await sink.segment(bytes, segment.duration_ms, n, segments.length);
    }
    return { codecs: kept.map((track) => track.codec).join(","), width, height, segments: segments.length, dropped };
};
