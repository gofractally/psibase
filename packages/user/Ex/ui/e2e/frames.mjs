// THE ORDER FORM (Margin's, or Spot's), READ AT EVERY FRAME THE BROWSER DRAWS (ex-margin.mjs, ex-walk-moving.mjs): what
// the button says, whether it is on, and where it stands; every line of what the order does (the form's own list, the
// margin form's `#mlines` and the spot form's `#lines`: a line's place by its id; the empty room of a line that is not
// said is no line); the best asking price in the book and the
// worst price in the fold; where the press of what a refusal offers stands, and the box of the button and the room
// under it; and, of every press of the pointer, what it reached and how the form stood at that instant. Nothing of the page is changed: it is only looked at. A walk that says "in no frame" has read every frame
// of the stretch it speaks of, not a sample of them: `reader` runs in the page, once a frame, for as long as the
// page lives, and `taken` hands over what it has read since it was asked last.

/** In the page (the exchange's own document). `late`: read at every frame and press, how many answers to the page are on their way (null: not known). */
export const reader = () => {
    if (window.__frames) return;
    const F = (window.__frames = { frames: [], presses: [], drawn: 0, last: "" });
    const now = () => Math.round((performance.timeOrigin + performance.now()) * 10) / 10;
    const words = (e) => (e ? e.textContent.replace(/\s+/g, " ").trim() : null);
    const named = (t) => {
        if (!(t instanceof Element)) return "nothing";
        const within = t.id ? "" : t.closest("[id]") ? ` in #${t.closest("[id]").id}` : "";
        return `${t.tagName.toLowerCase()}${t.id ? `#${t.id}` : ""}${within}`;
    };
    const late = () => {
        if (window.__late) return window.__late.held;
        const l = window.exMock?.late;
        return l ? Object.keys(l.given).reduce((n, k) => n + l.given[k] - l.said[k], 0) : null;
    };
    /** A line's place: its id; of a line that has none (a page before the lines had their places), the id of its figure, as a place's. */
    const placeOf = (line) => line.id || (line.querySelector(":scope > b[id]") ? `r-${line.querySelector(":scope > b[id]").id}` : "");
    /** An element's box: its top edge, its left edge, how wide and how high (null: it is not there). */
    const boxOf = (e) => (e ? [e.getBoundingClientRect()].map((b) => [b.top, b.left, b.width, b.height].map((v) => Math.round(v * 10) / 10))[0] : null);
    const form = () => {
        const go = document.querySelector("#go"), box = go?.getBoundingClientRect(); // prettier-ignore
        return {
            most: boxOf(document.querySelector("#o-most")), foot: boxOf(document.querySelector("#gobox")),
            off: go ? go.disabled : null, says: words(go), top: box ? Math.round(box.top * 10) / 10 : null, high: box ? Math.round(box.height * 10) / 10 : null,
            left: box ? Math.round(box.left * 10) / 10 : null, wide: box ? Math.round(box.width * 10) / 10 : null,
            lines: [...document.querySelectorAll("#form > .sum > div:not(.note):not(.blank)")].map((line) => [placeOf(line), words(line)]),
            ask: words(document.querySelector("#asks > :last-child")), worst: document.querySelector("#worst")?.value ?? null, amount: document.querySelector("#amount")?.value ?? null,
            offers: words(document.querySelector("#offers")), msg: words(document.querySelector("#msg")) || null, toast: words(document.querySelector("#toast")), late: late(), scrolled: Math.round(window.scrollY),
        }; // prettier-ignore
    };
    const frame = () => {
        F.drawn += 1;
        const s = form(), key = JSON.stringify(s), t = now(); // prettier-ignore
        // (every frame is read; frames that read as the one before them are kept as a count on it)
        if (key === F.last) Object.assign(F.frames[F.frames.length - 1], { to: t, n: F.frames[F.frames.length - 1].n + 1 });
        else F.frames.push({ t, to: t, n: 1, ...s });
        F.last = key;
        requestAnimationFrame(frame);
    };
    requestAnimationFrame(frame);
    document.addEventListener(
        "mousedown",
        (e) => {
            const go = document.querySelector("#go");
            F.presses.push({ t: now(), x: Math.round(e.clientX), y: Math.round(e.clientY), reached: named(e.target), onButton: !!(go && e.target instanceof Node && go.contains(e.target)), ...form() });
        },
        true,
    );
};

/** What the reader has read since it was asked last: the frames (those that read alike, as one with a count), the presses, and how many frames were drawn. */
export const taken = (scope) =>
    scope.evaluate(() => {
        const F = window.__frames;
        const out = { frames: F.frames.splice(0), presses: F.presses.splice(0), drawn: F.drawn };
        F.drawn = 0;
        // (the next reading begins a count of its own)
        F.last = "";
        return out;
    });

/** The lines of a frame as one text, for a failure's words. */
export const said = (frame) => frame.lines.map(([id, text]) => `${id.replace(/^r-/, "")}: ${text}`).join(" | ");

/**
 * THE LIST IS NOT AS IT STOOD: the frames (of those given) in which the lines are not the places named, in their
 * order, or in which a line that had its figure (`figured`: the places that say one while the order stands) says a
 * dash. A list drawn empty, or with a figure gone, between two answers is one of these.
 */
export const notAsItStood = (frames, places, figured) => frames.filter((f) => f.lines.map(([id]) => id).join(",") !== places.join(",") || f.lines.some(([id, text]) => figured.includes(id) && /—$/.test(text)));

/** Where the button stood over the frames given: each top edge it had, and for how many frames. */
export const stood = (frames) => {
    const at = new Map();
    for (const f of frames) at.set(f.top, (at.get(f.top) ?? 0) + f.n);
    return [...at].map(([top, n]) => ({ top, frames: n }));
};
