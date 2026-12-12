// THE FIRST FRAME IS ALREADY THE PERSON'S (src/preferences.ts, as a page's first script runs it): a style sheet that
// is a FILE is answered before the first frame it counts in, not when its link says `load`. A page made here, with
// the three things a browser gives a script for it: the observer of what is added, the frame's callbacks, the
// link's events. (This file is its own process: the other tests of preferences.ts run with no page.)
import assert from "node:assert/strict";
import { test } from "node:test";

const observers = [];
globalThis.MutationObserver = class {
    constructor(callback) {
        this.callback = callback;
        observers.push(this);
    }
    observe(target, options) {
        this.options = options;
    }
};
const frames = [];
/** Runs what the page asked to run before the next frame's styles; says how many callbacks that was. */
const frame = () => {
    const run = frames.splice(0);
    for (const one of run) one();
    return run.length;
};
const classes = new Set();
const links = [];
const kept = { now: "alice", of: { alice: { appearance: "dark" } } };
globalThis.document = {
    cookie: `psibase-preferences=${encodeURIComponent(JSON.stringify(kept))}`,
    visibilityState: "visible",
    documentElement: { dataset: {}, style: {}, classList: { contains: (c) => classes.has(c), add: (c) => classes.add(c), remove: (c) => classes.delete(c) } },
    styleSheets: [],
    adoptedStyleSheets: [],
    querySelectorAll: () => links,
    addEventListener: () => undefined,
};
globalThis.window = {
    // (The device prefers LIGHT: the person chose the other.)
    matchMedia: () => ({ matches: false, addEventListener: () => undefined }),
    requestAnimationFrame: (run) => frames.push(run),
    addEventListener: () => undefined,
};

/** A sheet as a build makes it: the dark palette, and the light one under a question of the device. */
const sheetOf = () => {
    const media = { mediaText: "(prefers-color-scheme: light)", length: 1 };
    return { media, cssRules: [{ media, cssRules: [] }] };
};
const linkOf = (sheet) => {
    const listeners = {};
    return {
        tagName: "LINK",
        relList: { contains: (name) => name === "stylesheet" },
        getAttribute: (name) => (name === "href" ? "/assets/style.css" : null),
        disabled: false,
        media: "",
        sheet,
        addEventListener: (type, listener) => (listeners[type] = listener),
        say: (type) => listeners[type]?.(),
    };
};
/** What the parser does: the node is in the page, and the observers are told before the task ends. */
const add = (node) => {
    for (const observer of observers) if (observer.options?.childList) observer.callback([{ type: "childList", target: { tagName: "HEAD" }, addedNodes: [node] }]);
};
const NEVER = "(max-width: 0px) and (min-width: 1px)";

const { preferences } = await import("../src/preferences.ts");

test("the page's first script has said the scheme on the root before anything else is read", () => {
    assert.equal(preferences.scheme, "dark");
    assert.equal(document.documentElement.dataset.scheme, "dark");
    assert.equal(document.documentElement.style.colorScheme, "dark");
    assert.ok(classes.has("dark"));
});

test("a file the browser still holds is applied as its link is added: it is answered in that same task, with no frame and no load event", () => {
    const sheet = sheetOf();
    const link = linkOf(sheet);
    add(link);
    assert.equal(sheet.media.mediaText, NEVER, "the light palette's rule no longer holds, though the device prefers light");
    // (Its load event comes a task later and finds nothing left to do.)
    link.say("load");
    assert.equal(sheet.media.mediaText, NEVER);
});

test("a file that arrives later is answered in the first frame after it arrived, before its load event; then no frame is asked for", () => {
    const link = linkOf(null);
    add(link);
    assert.ok(frames.length >= 1, "the frames are watched while the sheet is on its way");
    frame();
    frame();
    // THE FILE ARRIVES: the browser applies it now. The next frame's callbacks run before that frame's styles.
    const sheet = sheetOf();
    link.sheet = sheet;
    assert.equal(sheet.media.mediaText, "(prefers-color-scheme: light)");
    frame();
    assert.equal(sheet.media.mediaText, NEVER, "answered before the frame is drawn");
    link.say("load");
    frame();
    frame();
    assert.equal(frame(), 0, "nothing runs per frame once every sheet has said load");
});

test("a link that fails is not watched for ever either", () => {
    const link = linkOf(null);
    add(link);
    assert.ok(frame() >= 1);
    link.say("error");
    frame();
    assert.equal(frame(), 0);
});
