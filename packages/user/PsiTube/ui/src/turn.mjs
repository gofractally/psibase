// A VIDEO HELD SIDEWAYS OR UPSIDE DOWN (DESIGN.md, 3.5). A phone writes the pictures as its sensor lies and says in
// the file how far to turn them (the track's matrix); the cutter carries that into the video's init block unchanged.
// SOME BROWSERS TURN THE PICTURES THEMSELVES WHEN GIVEN THAT INIT, AND SOME DO NOT. Where the browser does not, the
// page does. No browser is asked its name:
//
//   - WHAT THE VIDEO SAYS is read from its own init block (`turnOf`): the one place it is written, named by the
//     manifest and checked against its id like every block. Nothing else carries a copy that could disagree.
//   - WHAT THIS BROWSER DOES is found by showing it a clip of the page's own (`PROBE`: 64 by 32, one picture, an
//     init that says "a quarter turn") and reading the size it then states: 32 by 64, it turns; 64 by 32, it does
//     not (`browserTurns`). This also answers for a half turn and for a square video, where the video's own size
//     would tell nothing.
//
// Where the page turns the picture, the browser's own controls would be turned with it, so the page draws its own
// (`turnHere`), and "full screen" is asked of the BOX, not of the video (a video made full screen by the browser is
// shown as the browser has it: unturned). Picture-in-picture is switched off there for the same reason.

/**
 * The clip the browser is shown, as base64: an init and one fragment, 2,571 bytes. NOBODY'S VIDEO: ffmpeg's test
 * pattern (`testsrc2=size=64x32:rate=5`, one second, x264 baseline), marked "a quarter turn" (`-display_rotation 90`)
 * and cut by this page's own cutter (cut.mjs). `test/turn.test.mjs` reads what it says of itself.
 */
export const PROBE = {
    type: 'video/mp4; codecs="avc1.42c00a"',
    wide: 64,
    high: 32,
    bytes: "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",
};

const text = (bytes, at) => String.fromCharCode(bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]);
const number = (bytes, at) => ((bytes[at] << 24) | (bytes[at + 1] << 16) | (bytes[at + 2] << 8) | bytes[at + 3]) >>> 0;
/** The boxes lying in `bytes[from, to)`: `[{ type, from, to }]` (their contents). One that does not fit ends the list. At most 64. */
const boxes = (bytes, from, to) => {
    const found = [];
    for (let at = from; at + 8 <= to && found.length < 64; ) {
        const size = number(bytes, at);
        if (size < 8 || at + size > to) break;
        found.push({ type: text(bytes, at + 4), from: at + 8, to: at + size });
        at += size;
    }
    return found;
};

/**
 * HOW FAR THE INIT SAYS TO TURN THE PICTURES, clockwise: 0, 90, 180 or 270. (0 also for whatever is none of those
 * four: a mirrored picture, a slant. The page turns nothing it does not know how to say.)
 */
export const turnOf = (init) => {
    const moov = boxes(init, 0, init.length).find((box) => box.type === "moov");
    if (!moov) return 0;
    for (const trak of boxes(init, moov.from, moov.to).filter((box) => box.type === "trak")) {
        const tkhd = boxes(init, trak.from, trak.to).find((box) => box.type === "tkhd");
        if (!tkhd) continue;
        // (Version 1 keeps its times and length in 8 bytes each: 12 more.)
        const matrix = tkhd.from + (init[tkhd.from] === 1 ? 52 : 40);
        if (matrix + 44 > tkhd.to) continue;
        // (A track with no size is the sound.)
        if (number(init, matrix + 36) === 0 || number(init, matrix + 40) === 0) continue;
        const [a, b, , c, d] = [0, 4, 8, 12, 16].map((n) => number(init, matrix + n) | 0);
        const one = 65536;
        if (a === 0 && b === one && c === -one && d === 0) return 90;
        if (a === -one && b === 0 && c === 0 && d === -one) return 180;
        if (a === 0 && b === -one && c === one && d === 0) return 270;
        return 0;
    }
    return 0;
};

const asked = new WeakMap();
/**
 * WHETHER THIS BROWSER TURNS THE PICTURES ITSELF when an init says so: asked once a page, of the browser itself.
 * (A browser that cannot show the clip at all never answers, and nothing is then turned by the page.)
 */
export const browserTurns = (win) => {
    if (!asked.has(win)) {
        asked.set(
            win,
            new Promise((answer) => {
                const video = win.document.createElement("video");
                const source = new win.MediaSource();
                const address = win.URL.createObjectURL(source);
                // (The size is stated when the browser has it: with the init in some, with the first picture in others.)
                video.addEventListener("resize", () => {
                    if (video.videoWidth === 0) return;
                    answer(video.videoWidth === PROBE.high && video.videoHeight === PROBE.wide);
                    video.removeAttribute("src");
                    video.load();
                    win.URL.revokeObjectURL(address);
                });
                source.addEventListener("sourceopen", () => source.addSourceBuffer(PROBE.type).appendBuffer(Uint8Array.from(win.atob(PROBE.bytes), (c) => c.charCodeAt(0))), { once: true });
                video.src = address;
            }),
        );
    }
    return asked.get(win);
};

const clock = (seconds) => `${Math.floor(seconds / 60)}:${String(Math.floor(seconds % 60)).padStart(2, "0")}`;

/**
 * THE PAGE TURNS THE PICTURE: `screen` (the box the video stands in) is told the turn, the browser's own controls
 * are taken off the video and the page's are put under it. `words`: what the buttons are called (`words.mjs`).
 */
export const turnHere = (win, screen, video, turn, words) => {
    const h = (tag, set, ...children) => {
        const element = Object.assign(win.document.createElement(tag), set);
        element.append(...children);
        return element;
    };
    screen.dataset.turn = String(turn);
    video.controls = false;
    video.disablePictureInPicture = true;
    const play = h("button", { type: "button" });
    const sound = h("button", { type: "button" });
    const full = h("button", { type: "button" });
    const place = h("input", { type: "range", min: "0", max: "0", step: "any", value: "0" });
    place.setAttribute("aria-label", words.place);
    const time = h("span", {});
    const show = () => {
        play.textContent = video.paused ? words.play : words.pause;
        sound.textContent = video.muted ? words.sound_on : words.sound_off;
        full.textContent = win.document.fullscreenElement === screen ? words.leave_full : words.full;
        const length = Number.isFinite(video.duration) ? video.duration : 0;
        place.max = String(length);
        place.value = String(video.currentTime);
        time.textContent = `${clock(video.currentTime)} / ${clock(length)}`;
    };
    play.addEventListener("click", () => (video.paused ? void video.play() : video.pause()));
    sound.addEventListener("click", () => (video.muted = !video.muted));
    full.addEventListener("click", () => (win.document.fullscreenElement === screen ? win.document.exitFullscreen() : screen.requestFullscreen()));
    place.addEventListener("input", () => (video.currentTime = Number(place.value)));
    for (const name of ["play", "pause", "timeupdate", "durationchange", "volumechange", "seeked"]) video.addEventListener(name, show);
    win.document.addEventListener("fullscreenchange", show);
    show();
    screen.append(h("div", { className: "controls" }, play, place, time, sound, full));
};

/**
 * WHAT THE PLAYER DOES WHEN THE VIDEO'S INIT BLOCK IS HAD: where it says to turn the pictures and this browser does
 * not, the page turns them. `still()`: whether the player is still wanted when the browser has answered.
 */
export const turnIfNeeded = async (win, screen, video, init, words, still = () => true) => {
    const turn = turnOf(init);
    if (turn !== 0 && !(await browserTurns(win)) && still() && !screen.dataset.turn) turnHere(win, screen, video, turn, words);
};
