// Walks Chat's HUDDLE ON MADE-UP DATA (mock-dist/index.html, built by `yarn mock`), headless, as a person would.
//
//   node e2e/chat-huddle-mock.mjs <chromium|webkit> [the page's file] [a folder for pictures | none] [all | state,state…]
//
// ONE ENGINE A RUN. EVERY STATE OF A HUDDLE the mock has a name for (src/mock.tsx `SHOWS`) is opened BY ITS ADDRESS
// (…/index.html?show=<name>) in a frame of 1280x800, of 390x844 and of 320x568, light and dark: six persons, each in
// a browser of their own. The page is loaded from file:// (no server, no port); anything else it asks for, of
// anywhere, is a fault. NOTHING REAL: no camera, no microphone, no screen, no connection. The walk's own script
// stands where the browser would be asked for any of them, and one question is a fault.
//
// AT EVERY STATE, at rest (`rest`):
//   - nothing is wider than the frame; the huddle's parts do not lie over one another, each is in the window and
//     inside its bar, and no word of them is cut; the thread and the field to write in keep their place under it;
//   - ONE filled button at most (the list's requests have their own "Accept": they are not counted here);
//   - a control that is held back NAMES ITS REASON, and the reason is drawn, in the window, with words;
//   - NONE OF THE WORDS OF HOW A CONNECTION IS MADE is drawn, or is a title or a label, outside the "Details" fold;
//   - the scheme asked for is the one drawn, and every word of the huddle can be read on what is behind it;
//   - on a phone, what is pressed is 44 px at least.
// AND WHAT THE STATE IS: who is in it and how each is drawn (the ring of who speaks is read from what is DRAWN, not
// from the page's own notes), the pictures and their places, the words, which controls are held.
// IN THE LIGHT FRAMES the person also presses (`act`): starts, joins, declines, mutes, turns the camera on, shares a
// screen, leaves, opens "Details", goes by the small bar back to the huddle. WHAT OTHERS DO (they ring, answer, join,
// speak, drop out) is said to the made-up plugin from here (`window.chatMock.huddle`): the person presses nothing
// for it.
//
// THE RULES OF A PRESS are the walks' library's (packages/system/MultiAuth/ui/e2e/press.mjs): a thing is pressed
// where it is drawn, in the window, at rest, with nothing over it; a press that is not is a RED, and a RED fails the
// walk. A control that is only looked at is held to the same: in the window, with nothing over it. Every press is
// counted, and the count is checked. A check that fails is counted and the walk GOES ON to the next state.
// PLAYWRIGHT_CORE: a folder that holds node_modules/playwright-core (nothing is installed or downloaded).
//
// WHAT THIS CANNOT SHOW: a call. Nothing here is heard or seen by anybody: the pictures are drawn, the plugin is the
// unit tests' own, in memory. Not a node, the dock, Home's setting, a key; not a real finger; not real Safari
// (Playwright's WebKit is not Safari); not the person's Dark / Auto / Light as the node's own script applies it (a
// page on disk has the browser's setting, or the address's `scheme`).
import { existsSync, mkdirSync } from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

import { inView, press, reds } from "../../../../system/MultiAuth/ui/e2e/press.mjs";
import { hashedName, kindOf, readableName } from "../../../Tokens/ui/e2e/names.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const [engine, file = path.join(here, "..", "mock-dist", "index.html"), shotsArg = "none", only = "all"] = process.argv.slice(2);
if (engine !== "chromium" && engine !== "webkit") {
    console.error("usage: node e2e/chat-huddle-mock.mjs <chromium|webkit> [the page's file] [a folder for pictures | none] [all | state,state…]");
    process.exit(2);
}
if (!existsSync(file)) {
    console.error(`no ${file}: run  yarn mock  first`);
    process.exit(2);
}
const shots = shotsArg === "none" ? null : path.resolve(shotsArg);
if (shots) mkdirSync(shots, { recursive: true });
const pw = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core");
const address = pathToFileURL(path.resolve(file)).href;
/** How long a thing the page is to draw is waited for. */
const T = 8000;

let bad = 0;
let where = "";
const check = (ok, what) => {
    if (!ok) bad++;
    console.log(`${ok ? "ok  " : "FAIL"} ${where}: ${what}`);
    return ok;
};
/** Two things that are to be the same, said in full where they are not. */
const is = (got, want, what) => {
    const same = JSON.stringify(got) === JSON.stringify(want);
    return check(same, same ? what : `${what}: it is ${JSON.stringify(got)}, not ${JSON.stringify(want)}`);
};
/** A state that could not go on: what failed is already said and counted. */
class Stopped extends Error {}

/** The sample, as the walk expects it: written here on its own (src/mock.tsx makes it). */
const conv = (n) => n.toString(16).padStart(32, "0");
const BOB = conv(1), CAROL = conv(2), GROUP = conv(3); // prettier-ignore
const id = (name) => `[data-testid="${name}"]`;
const row = (c) => `[data-testid="conv-row"][data-conv="${c}"]`;
const PANEL = id("huddle"), ON = id("huddle-on"), MINI = id("huddle-mini"); // prettier-ignore
/** The words of how a connection is made: never drawn, and never a title or a label, outside the "Details" fold. */
const PLUMBING = /\b(webrtc|peers?|mesh|relay(ed|s|ing)?|ice|sdp|fingerprints?|plug-?ins?|nodes?)\b/i;

// ------------------------------------------------------------------ in the page
/**
 * Stands where the browser would be asked for a device, a permission or a connection: each asking is written down,
 * and none is answered. (Put on the PROTOTYPES: what is put on the browser's own objects themselves does not stay
 * in every engine, and a stand-in that is gone would see nothing. `__stands` says that it is still there.)
 */
const NOTHING_REAL = () => {
    const asked = (window.__asked = []);
    const refused = (what) => () => (asked.push(what), Promise.reject(new DOMException("the walk has nothing real", "NotAllowedError")));
    const devices = { getUserMedia: refused("getUserMedia"), getDisplayMedia: refused("getDisplayMedia"), enumerateDevices: refused("enumerateDevices"), addEventListener() {}, removeEventListener() {} };
    Object.defineProperty(Navigator.prototype, "mediaDevices", { configurable: true, get: () => devices });
    for (const name of ["RTCPeerConnection", "webkitRTCPeerConnection"]) {
        const Real = window[name];
        if (Real) window[name] = new Proxy(Real, { construct: (target, args) => (asked.push(name), new target(...args)) });
    }
    const query = window.Permissions?.prototype.query;
    if (query)
        window.Permissions.prototype.query = function (of) {
            asked.push(`permissions.query ${of?.name}`);
            return query.call(this, of);
        };
    window.__stands = () => navigator.mediaDevices === devices;
};

/** WHAT IS DRAWN OF A HUDDLE, read in one go. */
const FACTS = () => {
    const id = (name) => `[data-testid="${name}"]`;
    const one = (sel, root = document) => root.querySelector(sel);
    const all = (sel, root = document) => [...root.querySelectorAll(sel)];
    const said = (el) => (el?.textContent ?? "").replace(/\s+/g, " ").trim();
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 1;
    const ink = canvas.getContext("2d", { willReadFrequently: true });
    const solid = (css) => {
        ink.clearRect(0, 0, 1, 1);
        ink.fillStyle = "#000";
        ink.fillStyle = css;
        ink.fillRect(0, 0, 1, 1);
        return ink.getImageData(0, 0, 1, 1).data[3] > 127;
    };
    /** A ring is DRAWN round it: an outline with a width and a colour that is not see-through. */
    const ring = (el) => {
        if (!el) return false;
        const style = getComputedStyle(el);
        return style.outlineStyle !== "none" && parseFloat(style.outlineWidth) >= 1 && solid(style.outlineColor);
    };
    const dim = (el) => !!el && Number(getComputedStyle(el).opacity) < 1;
    const box = (el) => {
        const r = el.getBoundingClientRect();
        return { x: r.left, y: r.top, w: r.width, h: r.height };
    };
    const ctl = (el) => (el ? { held: el.disabled, on: el.getAttribute("aria-pressed") === "true", why: el.getAttribute("aria-describedby") ?? "" } : null);
    const picture = (el) => {
        const svg = one("[data-made-up]", el);
        return svg && svg.getBoundingClientRect().width > 20 && svg.getBoundingClientRect().height > 20 ? svg.getAttribute("data-made-up") : "";
    };
    const person = (li) => ({
        account: li.dataset.account,
        name: said(one(".huddle-name", li)),
        state: li.dataset.state,
        ring: ring(one(".face-box", li)),
        dim: dim(one(".face-box", li)),
        muted: !!one(id("seat-muted"), li),
        unverified: !!one(id("seat-unverified"), li),
        lost: said(one(id("seat-lost"), li)),
    });
    const tile = (el) => ({
        account: el.dataset.account,
        name: said(one(".tile-who", el)),
        state: el.dataset.state,
        picture: picture(el),
        face: !!one(".face-box", el),
        ring: ring(el),
        muted: !!one(id("seat-muted"), el),
        unverified: !!one(id("seat-unverified"), el),
        lost: !!one(id("seat-lost"), el),
        box: box(el),
    });
    const panelEl = one(id("huddle"));
    const stageEl = panelEl && one(id("huddle-stage"), panelEl);
    const sharedEl = stageEl && one(id("huddle-shared"), stageEl);
    const detailsEl = panelEl && one(id("huddle-details"), panelEl);
    const panel = panelEl && {
        call: panelEl.dataset.call,
        state: panelEl.dataset.state,
        offline: panelEl.dataset.offline === "1",
        head: said(one(".huddle-head", panelEl)),
        said: said(one(id("huddle-said"), panelEl)),
        mark: said(one(id("huddle-verified"), panelEl)) || said(one(id("huddle-unverified"), panelEl)),
        people: all(id("huddle-person"), panelEl).map(person),
        stage: stageEl && { layout: stageEl.dataset.layout, tiles: all(id("huddle-tile"), stageEl).map(tile), shared: sharedEl && tile(sharedEl) },
        controls: Object.fromEntries(["mute", "camera", "screen", "leave"].map((c) => [c, ctl(one(id(`huddle-${c}`), panelEl))])),
        why: all(id("huddle-why"), panelEl).map((li) => ({ words: said(one("span", li)), settings: !!one(id("huddle-settings"), li) })),
        details: detailsEl && {
            open: detailsEl.open,
            lines: all("li", detailsEl).map((li) => ({ name: said(li.firstElementChild), verified: said(one(id("details-verified"), li)), route: said(one(id("details-route"), li)) })),
        },
        join: !!one(id("huddle-join"), panelEl),
        decline: !!one(id("huddle-decline"), panelEl),
        error: said(one(id("huddle-error"), panelEl)),
    };
    const onEl = one(id("huddle-on"));
    const on = onEl && { full: onEl.dataset.full === "1", count: said(one(id("huddle-count"), onEl)), faces: all("[data-face]", onEl).length, badge: said(one(id("huddle-full"), onEl)), join: ctl(one(id("huddle-join"), onEl)) };
    const miniEl = one(id("huddle-mini"));
    const mini = miniEl && {
        id: miniEl.id,
        state: miniEl.dataset.state,
        words: said(one(".huddle-mini-words", miniEl)),
        said: said(one(id("huddle-mini-said"), miniEl)),
        faces: all("[data-face]", miniEl).length,
        join: !!one(id("huddle-join"), miniEl),
        decline: !!one(id("huddle-decline"), miniEl),
        mute: ctl(one(id("huddle-mute"), miniEl)),
        camera: !!one(id("huddle-camera"), miniEl),
        leave: !!one(id("huddle-leave"), miniEl),
    };
    const rows = Object.fromEntries(all(id("conv-row")).map((row) => [row.dataset.conv, one(id("row-huddle"), row) ? { count: said(one(id("row-huddle-count"), row)), faces: all("[data-face]", row).length } : null]));
    const last = all(`${id("message")}, ${id("system-line")}`).at(-1);
    return {
        at: one(id("conversation"))?.dataset.conv ?? "",
        start: ctl(one(id("huddle-start"))),
        panel,
        on,
        mini,
        rows,
        // (A line ends with its time of day.)
        last: last ? { kind: last.dataset.kind ?? "", words: said(last).replace(/ \d\d:\d\d$/, "") } : null,
        asked: window.__stands?.() ? window.__asked : ["(the walk's own script does not stand where the browser would be asked)"],
    };
};

/** WHAT HOLDS AT EVERY STATE, measured in one go: each fault as a line of words. */
const SURVEY = ({ plumbing, narrow, dark }) => {
    const vw = window.innerWidth, vh = window.innerHeight; // prettier-ignore
    const id = (name) => `[data-testid="${name}"]`;
    const all = (sel, root = document) => [...root.querySelectorAll(sel)];
    const said = (el) => (el?.textContent ?? "").replace(/\s+/g, " ").trim();
    /** Drawn: it has a place, is not hidden, and is not what a closed fold holds. */
    const drawn = (el) => !!el && el.getClientRects().length > 0 && getComputedStyle(el).visibility !== "hidden" && !el.closest("[hidden]") && !(el.closest("details:not([open])") && !el.closest("summary"));
    const rect = (el) => {
        const r = el.getBoundingClientRect();
        return { x: r.left, y: r.top, r: r.right, b: r.bottom, w: r.width, h: r.height };
    };
    const name = (el) => `${el.dataset.testid ?? el.getAttribute("class") ?? el.tagName}${el.dataset.account ? ` of ${el.dataset.account}` : ""}${said(el) ? ` "${said(el).slice(0, 30)}"` : ""}`;
    const at = (b) => `x ${Math.round(b.x)} to ${Math.round(b.r)}, y ${Math.round(b.y)} to ${Math.round(b.b)}`;
    const inside = (a, b, by = 1) => a.x >= b.x - by && a.r <= b.r + by && a.y >= b.y - by && a.b <= b.b + by;
    const faults = { wide: [], over: [], out: [], cut: [], thread: [], filled: [], reasons: [], words: [], labels: [], scheme: [], unread: [], small: [] };

    // ---- colours, as they are drawn
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 1;
    const ink = canvas.getContext("2d", { willReadFrequently: true });
    const rgba = (css) => {
        ink.clearRect(0, 0, 1, 1);
        ink.fillStyle = "#000";
        ink.fillStyle = css;
        ink.fillRect(0, 0, 1, 1);
        const d = ink.getImageData(0, 0, 1, 1).data;
        return [d[0], d[1], d[2], d[3] / 255];
    };
    /** What is behind an element's own ink: the backgrounds under it, one over the other, on the browser's white. */
    const behind = (el) => {
        const layers = [];
        for (let e = el; e; e = e.parentElement) {
            const c = rgba(getComputedStyle(e).backgroundColor);
            if (c[3] > 0) layers.push(c);
            if (c[3] > 0.995) break;
        }
        let base = [255, 255, 255];
        for (const [r, g, b, a] of layers.reverse()) base = [r * a + base[0] * (1 - a), g * a + base[1] * (1 - a), b * a + base[2] * (1 - a)];
        return base;
    };
    const light = ([r, g, b]) => {
        const lin = (v) => ((v /= 255) <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
        return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
    };
    const contrast = (a, b) => (Math.max(light(a), light(b)) + 0.05) / (Math.min(light(a), light(b)) + 0.05);

    // ---- nothing is wider than the frame
    if (document.documentElement.scrollWidth > vw + 0.5) faults.wide.push(`the page is ${document.documentElement.scrollWidth} px wide in a frame of ${vw}`);
    const bars = all(`${id("huddle")}, ${id("huddle-on")}, ${id("huddle-mini")}, .conv-head`).filter(drawn);
    for (const bar of bars) {
        if (bar.scrollWidth > bar.clientWidth + 1) faults.wide.push(`${name(bar)} holds ${bar.scrollWidth} px in ${bar.clientWidth}`);
        const b = rect(bar);
        if (!inside(b, { x: 0, y: 0, r: vw, b: vh }, 0.5)) faults.out.push(`${name(bar)} is not in the window (${at(b)} of ${vw}x${vh})`);
    }

    // ---- the parts: apart, in the window, inside their bar
    const PARTS = [
        `${id("huddle")} .huddle-head`, id("huddle-said"), `${id("huddle")} .badge`, `${id("huddle-on")} .badge`, id("huddle-person"), id("huddle-tile"), id("huddle-shared"), id("huddle-why"),
        `${id("huddle-details")} > summary`, `${id("huddle-details")} li`, id("huddle-count"), `${id("huddle-on")} ${id("huddle-faces")}`, id("huddle-back"), id("huddle-mini-said"), id("huddle-error"),
        `${id("huddle")} button`, `${id("huddle-on")} button`, `${id("huddle-mini")} button`, ".conv-head > *",
    ]; // prettier-ignore
    const parts = [...new Set([...all(PARTS.join(", ")), ...all(id("row-huddle")).flatMap((mark) => [...mark.parentElement.children])])].filter((el) => drawn(el) && rect(el).w > 0.5 && rect(el).h > 0.5);
    for (const part of parts) {
        const b = rect(part);
        if (b.x < -0.5 || b.r > vw + 0.5 || b.y < -0.5 || b.b > vh + 0.5) faults.out.push(`${name(part)} is not in the window (${at(b)} of ${vw}x${vh})`);
        const bar = part.closest(`${id("huddle")}, ${id("huddle-on")}, ${id("huddle-mini")}, .conv-head, ${id("conv-row")}`);
        if (bar && bar !== part && !inside(b, rect(bar))) faults.out.push(`${name(part)} (${at(b)}) is not inside its bar (${at(rect(bar))})`);
    }
    for (let i = 0; i < parts.length; i++)
        for (let j = i + 1; j < parts.length; j++) {
            const [a, b] = [parts[i], parts[j]];
            if (a.contains(b) || b.contains(a)) continue;
            const [p, q] = [rect(a), rect(b)];
            if (Math.min(p.r, q.r) - Math.max(p.x, q.x) > 1 && Math.min(p.b, q.b) - Math.max(p.y, q.y) > 1) faults.over.push(`${name(a)} (${at(p)}) and ${name(b)} (${at(q)})`);
        }

    // ---- no word of it is cut
    const WHOLE = [".ctl-word", id("huddle-said"), `${id("huddle")} .badge`, `${id("huddle-on")} .badge`, id("huddle-count"), `${id("huddle-why")} > span`, id("huddle-mini-said"), ".huddle-head", id("huddle-join"), id("huddle-decline"), id("huddle-leave"), id("huddle-settings"), id("row-huddle-count"), `${id("huddle-details")} > summary`, ".huddle-mini-title"]; // prettier-ignore
    for (const el of all(WHOLE.join(", ")).filter(drawn)) {
        const b = rect(el);
        // (Wider than its own box: cut where the box hides what is over, and lying over its neighbour where it does not.)
        if (el.scrollWidth > el.clientWidth + 1) faults.cut.push(`${name(el)} holds more than its box shows (${el.scrollWidth} px in ${el.clientWidth})`);
        for (let e = el.parentElement; e && e !== document.body; e = e.parentElement) {
            const style = getComputedStyle(e);
            if ((style.overflowX !== "visible" || style.overflowY !== "visible") && !inside(b, rect(e))) {
                faults.cut.push(`${name(el)} (${at(b)}) is cut by ${name(e)} (${at(rect(e))})`);
                break;
            }
        }
    }

    for (const el of all(".huddle-head b, .huddle-mini-words b").filter(drawn)) if (el.getClientRects().length > 1) faults.cut.push(`${name(el)} is broken over ${el.getClientRects().length} lines`);

    // ---- the thread and the field to write in keep their place
    const log = document.querySelector(id("log"));
    const field = document.querySelector(id("composer-text"));
    if (log && drawn(log)) {
        const l = rect(log);
        if (l.h < 48) faults.thread.push(`the thread is ${Math.round(l.h)} px high`);
        for (const bar of bars) if (rect(bar).b > l.y + 1 && rect(bar).y < l.b - 1) faults.thread.push(`${name(bar)} (${at(rect(bar))}) lies over the thread (${at(l)})`);
        if (field && drawn(field)) {
            const f = rect(field);
            if (!inside(f, { x: 0, y: 0, r: vw, b: vh }, 0.5)) faults.thread.push(`the field to write in is not in the window (${at(f)})`);
            if (l.b > f.y + 1) faults.thread.push(`the thread (${at(l)}) lies over the field to write in (${at(f)})`);
        }
    }

    // ---- one filled button at most: a button whose own colour stands out from what it lies on
    for (const button of all("button, a.btn").filter(drawn)) {
        if (button.closest(id("requests"))) continue;
        const own = rgba(getComputedStyle(button).backgroundColor);
        if (own[3] > 0.5 && contrast(own, behind(button.parentElement)) >= 2) faults.filled.push(name(button));
    }

    // ---- a control that is held back names its reason, and the reason is drawn
    for (const button of all(`${id("huddle")} button:disabled, ${id("huddle-on")} button:disabled, ${id("huddle-mini")} button:disabled, ${id("huddle-start")}:disabled`).filter(drawn)) {
        const named = (button.getAttribute("aria-describedby") ?? "").split(/\s+/).filter(Boolean);
        if (!named.length) faults.reasons.push(`${name(button)} is held back and names no reason`);
        for (const ref of named) {
            const reason = document.getElementById(ref);
            if (!reason || !drawn(reason)) faults.reasons.push(`${name(button)} is held back, and its reason is not drawn`);
            else if (!said(reason)) faults.reasons.push(`${name(button)} is held back, and its reason has no words`);
            else if (!inside(rect(reason), { x: 0, y: 0, r: vw, b: vh }, 0.5)) faults.reasons.push(`${name(button)} is held back, and its reason "${said(reason)}" is not in the window`);
        }
    }

    // ---- the words: what is drawn outside the fold, and the titles and labels of what is drawn
    const fold = (el) => !!el.closest(id("huddle-details")) && !el.closest("summary");
    const texts = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    for (let node = texts.nextNode(); node; node = texts.nextNode()) {
        const el = node.parentElement;
        if (!node.nodeValue.trim() || !el || !drawn(el) || fold(el)) continue;
        const hit = node.nodeValue.match(plumbing);
        if (hit) faults.words.push(`"${hit[0]}" in "${node.nodeValue.trim().slice(0, 60)}"`);
    }
    for (const el of all("[title], [aria-label], [alt], [placeholder]").filter((el) => drawn(el) && !fold(el)))
        for (const attribute of ["title", "aria-label", "alt", "placeholder"]) {
            const hit = (el.getAttribute(attribute) ?? "").match(plumbing);
            if (hit) faults.labels.push(`"${hit[0]}" in the ${attribute} "${el.getAttribute(attribute)}"`);
        }

    // ---- the scheme, and that the huddle's words can be read on what is behind them
    const ground = light(behind(document.querySelector(id("shell")) ?? document.body));
    if (document.documentElement.classList.contains("dark") !== dark) faults.scheme.push(`the page is ${document.documentElement.classList.contains("dark") ? "dark" : "light"}`);
    if (dark ? ground > 0.1 : ground < 0.8) faults.scheme.push(`the page's ground is ${ground.toFixed(2)} bright`);
    for (const el of all(`${id("huddle")} *, ${id("huddle-on")} *, ${id("huddle-mini")} *, ${id("row-huddle")} *, ${id("huddle-start")}`).filter(drawn)) {
        if (![...el.childNodes].some((node) => node.nodeType === 3 && node.nodeValue.trim()) || el.closest("button:disabled") || el.closest("svg")) continue;
        const style = getComputedStyle(el);
        const ratio = contrast(rgba(style.color), behind(el));
        if (ratio < 4.5) faults.unread.push(`${name(el)}: ${ratio.toFixed(2)} to 1`);
    }

    // ---- a phone: what is pressed is 44 px at least
    if (narrow)
        for (const el of all(`${id("huddle")} button, ${id("huddle-on")} button, ${id("huddle-mini")} button, ${id("huddle-back")}, ${id("huddle-details")} > summary, ${id("huddle-start")}`).filter(drawn)) {
            const b = rect(el);
            if (b.h < 43.5 || (el.tagName === "BUTTON" && b.w < 43.5)) faults.small.push(`${name(el)} is ${Math.round(b.w)}x${Math.round(b.h)}`);
        }
    return faults;
};

/** Where a thing that is looked at is: in the window, and what is on top at its middle. */
const PLACE = (selector) => {
    const el = document.querySelector(selector);
    if (!el || !el.getClientRects().length) return null;
    const r = el.getBoundingClientRect();
    const top = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
    return { inWindow: r.left >= 0 && r.top >= 0 && r.right <= window.innerWidth + 0.5 && r.bottom <= window.innerHeight + 0.5, over: !top || el.contains(top) ? "" : (top.dataset?.testid ?? top.getAttribute("class") ?? top.tagName) };
};

// ------------------------------------------------------------------ how what is drawn is said
const seat = (s) => `${s.name}: ${s.state}${s.dim ? " (dimmed)" : ""}${s.ring ? ", speaks" : ""}${s.muted ? ", muted" : ""}${s.unverified ? ", not verified" : ""}${s.lost ? `, "${s.lost}"` : ""}`;
const people = (f) => f.panel?.people.map(seat) ?? [];
const tiles = (f) => f.panel?.stage?.tiles.map((t) => `${t.name}: ${t.picture || (t.face ? "face" : "nothing")}${t.ring ? ", speaks" : ""}${t.muted ? ", muted" : ""}${t.unverified ? ", not verified" : ""}${t.lost ? ", lost" : ""}`) ?? [];
const controls = (f) => Object.entries(f.panel?.controls ?? {}).map(([name, c]) => (c ? `${name}${c.held ? " held" : ""}${c.on ? " on" : ""}` : `no ${name}`));
const ALL_FREE = ["mute", "camera", "screen", "leave"];
const apart = (a, b) => a.x + a.w <= b.x + 1 || b.x + b.w <= a.x + 1 || a.y + a.h <= b.y + 1 || b.y + b.h <= a.y + 1;

// ------------------------------------------------------------------ the states
/**
 * EACH STATE: `ready` says when it is drawn (waited for after its address is opened), `look` what it is, and `act`
 * what the person does there and what others do meanwhile (in the light frames). `v`: the person's own tools.
 */
const STATES = {
    // 1. No huddle: the one control in the conversation's head.
    none: {
        ready: (f) => f.at === BOB && !!f.start && !f.panel,
        look: async (v, f) => {
            is([f.start.held, !!f.on, !!f.mini, Object.values(f.rows).filter(Boolean).length], [false, false, false, 0], "no huddle: one control in the head, free; no bar, and no row of the list has the mark");
            await v.seen(id("huddle-start"), "the control that starts a huddle");
            check((await v.label(id("huddle-start"))) === "Huddle", `it is called "Huddle"`);
        },
        act: async (v) => {
            await v.press(id("huddle-start"), `"Huddle" in the conversation's head`);
            let f = await v.got("it rings Bob: he is drawn as not here yet, and the person as here", (f) => f.panel?.state === "ringing-out");
            is([f.panel.head, f.panel.said, people(f), !!f.start], ["Huddle", "Ringing…", ["Bob Marsh: ringing (dimmed)", "You: on"], false], `"Huddle", "Ringing…", the two of them, and the control in the head is gone`);
            is(await v.mock("said", "call_start"), 1, "the plugin was told once that a call starts");
            await v.rest("1-ringing");
            await v.huddle("answers");
            f = await v.got("Bob answers: the huddle is on, and it is verified", (f) => f.panel?.state === "active" && f.panel.mark === "Verified");
            is(people(f), ["Bob Marsh: on", "You: on"], "both are here");
            await v.press(`${PANEL} ${id("huddle-mute")}`, `"Mute"`);
            f = await v.got("muted: the control is drawn pressed, and the person's own seat has the mark", (f) => f.panel?.controls.mute?.on === true);
            is(people(f), ["Bob Marsh: on", "You: on, muted"], "the mark is on the person's own seat, and on no other");
            await v.press(`${PANEL} ${id("huddle-camera")}`, `"Camera"`);
            f = await v.got("the camera is on: the pictures are drawn", (f) => !!f.panel?.stage);
            is([f.panel.stage.layout, tiles(f), f.panel.people.length], ["grid", ["Bob Marsh: face", "You: camera, muted"], 0], "a tile each: Bob's face (his camera is off), the person's own picture; the list of names gives way to the tiles");
            await v.rest("2-camera");
            await v.press(`${PANEL} ${id("huddle-screen")}`, `"Share screen"`);
            f = await v.got("the screen is shared: it is drawn large", (f) => f.panel?.stage?.layout === "screen");
            is([f.panel.stage.shared?.name, f.panel.stage.shared?.picture], ["Your screen", "screen"], `it says "Your screen"`);
            v.large(f);
            await v.rest("3-screen");
            is(await v.pressed(), ["muted true", "camera true", "screen true"], "what was pressed went to the carriers' module, and nothing else did");
            await v.press(`${PANEL} ${id("huddle-leave")}`, `"Leave"`);
            f = await v.got("left: nothing is said of an end; Bob is still in it, and the head says so", (f) => !f.panel && !!f.on && !f.mini);
            is([f.on.count, f.on.faces, f.on.join.held, await v.mock("said", "call_hangup")], ["1 in a huddle", 1, false, 1], "one in it, with Join; the plugin was told once that the person left");
            await v.huddle("leaves", "bob");
            await v.got("Bob leaves too: the huddle is over, and the control in the head is back", (f) => !f.on && !!f.start);
        },
        presses: () => 5,
    },
    // 2. The person started one: it rings the other of a conversation of two; in a group it is on, with nobody else yet.
    ringing: {
        ready: (f) => f.panel?.state === "ringing-out",
        look: async (v, f) => {
            is([f.at, f.panel.head, f.panel.said, people(f), f.panel.mark, controls(f)], [BOB, "Huddle", "Ringing…", ["Bob Marsh: ringing (dimmed)", "You: on"], "", ALL_FREE], "it rings Bob: he is dimmed, nothing is said of verified, every control is free");
            is([!!f.start, !!f.panel.details, f.panel.join], [false, false, false], `no second "Huddle" in the head, no "Details" and no "Join" while it rings`);
            await v.free(PANEL);
        },
    },
    started: {
        ready: (f) => f.panel?.state === "active",
        look: async (v, f) => {
            is([f.at, f.panel.head, f.panel.said, people(f), f.panel.mark, controls(f)], [GROUP, "Huddle", "Waiting for others…", ["You: on"], "", ALL_FREE], "in the group it is on at once: the person alone, waiting");
            if (!v.narrow) is(f.rows[GROUP], { count: "1", faces: 1 }, "the group's row of the list says a huddle is on, with one in it");
            await v.free(PANEL);
        },
        act: async (v) => {
            await v.press(`${PANEL} ${id("huddle-leave")}`, `"Leave"`);
            const f = await v.got("the last one left: the huddle is over", (f) => !f.panel && !!f.start);
            is([!!f.on, v.narrow ? null : f.rows[GROUP]], [false, null], "nothing says a huddle is on any more");
        },
        presses: () => 1,
    },
    // 3. Somebody rings the person; and nobody answered in 30 s.
    incoming: {
        ready: (f) => f.panel?.state === "ringing-in",
        look: async (v, f) => {
            is([f.at, f.panel.head, people(f), f.panel.join, f.panel.decline, controls(f)], [BOB, "Incoming huddle", ["Bob Marsh: on"], true, true, ["no mute", "no camera", "no screen", "no leave"]], `Bob rings: "Incoming huddle", his face, Join and Decline, and no control of a call the person is not in`);
            await v.top(`${PANEL} ${id("huddle-join")}`, `"Join"`);
            await v.top(`${PANEL} ${id("huddle-decline")}`, `"Decline"`);
        },
        act: async (v) => {
            await v.press(`${PANEL} ${id("huddle-join")}`, `"Join"`);
            let f = await v.got("joined: the connection is made, and the huddle is on", (f) => f.panel?.state === "active");
            is([people(f), controls(f), f.panel.join], [["Bob Marsh: on", "You: on"], ALL_FREE, false], "both are here, with the controls, and Join is gone");
            is(await v.mock("said", "call_accept"), 1, "the plugin was told once that the person joined");
            await v.press(`${PANEL} ${id("huddle-leave")}`, `"Leave"`);
            await v.got("left", (f) => !f.panel && !!f.on);
            await v.huddle("leaves", "bob");
            await v.got("Bob leaves too: the huddle is over", (f) => !f.on && !!f.start);
            // Rung again, and declined.
            await v.huddle("rings");
            await v.got("Bob rings again", (f) => f.panel?.state === "ringing-in");
            await v.press(`${PANEL} ${id("huddle-decline")}`, `"Decline"`);
            f = await v.got("declined: nothing of it is left", (f) => !f.panel && !!f.start && !f.mini);
            is([await v.mock("said", "call_decline"), f.last?.kind === "missed"], [1, false], "the plugin was told once, and the thread has no missed line for a huddle the person declined");
            // Rung while the person reads another conversation: the bar at the top has it.
            if (v.narrow) await v.back();
            await v.press(row(CAROL), "Carol's row of the list");
            await v.got("Carol's conversation is open", (f) => f.at === CAROL);
            await v.huddle("rings");
            f = await v.got("Bob rings: the bar at the top says so", (f) => f.mini?.state === "ringing-in");
            is([f.mini.words, f.mini.faces, f.mini.join, f.mini.decline, !!f.mini.mute, !!f.panel], ["Incoming huddle Bob Marsh", 1, true, true, false, false], `"Incoming huddle", whose it is, Join and Decline; it is not drawn in Carol's conversation`);
            await v.top(`${MINI} ${id("huddle-join")}`, `"Join" in the bar`);
            await v.rest("4-rung-elsewhere");
            await v.press(`${MINI} ${id("huddle-decline")}`, `"Decline" in the bar`);
            await v.got("declined: the bar is gone", (f) => !f.mini && f.at === CAROL);
        },
        presses: (v) => (v.narrow ? 6 : 5),
    },
    missed: {
        ready: (f) => f.last?.kind === "missed" && !f.panel,
        look: async (v, f) => {
            is([f.at, f.last.words, !!f.start, !!f.mini], [BOB, "Missed huddle from @bob", true, false], "nobody answered in 30 s: the thread's last line says so (the line the app already has), and nothing else is left of it");
            await v.seen(`${id("system-line")}[data-kind="missed"]`, "the missed line");
        },
    },
    // 4. Two people, sound only: verified, and not.
    two: {
        ready: (f) => f.panel?.state === "active",
        look: async (v, f) => {
            is([f.at, f.panel.head, f.panel.said, f.panel.mark, people(f), controls(f), !!f.panel.stage], [BOB, "Huddle", "", "Verified", ["Bob Marsh: on, speaks", "You: on"], ALL_FREE, false], "the two of them, sound only: Bob speaks (the ring is round his face and no other), it is verified");
            is(f.panel.details, { open: false, lines: [{ name: "Bob Marsh", verified: "Verified", route: "Direct" }] }, `"Details" is closed`);
            await v.seen(`${PANEL} ${id("huddle-verified")}`, `"Verified"`);
            await v.free(PANEL);
        },
        act: async (v) => {
            await v.huddle("speaks", "bob", false);
            await v.huddle("speaking", true);
            let f = await v.got("the person speaks and Bob stops: the ring moves", (f) => f.panel?.people[1]?.ring === true);
            is(people(f), ["Bob Marsh: on", "You: on, speaks"], "the ring is round the person's own face, and no other");
            await v.huddle("mutes", "bob");
            f = await v.got("Bob mutes: his seat has the mark", (f) => f.panel?.people[0]?.muted === true);
            is(people(f), ["Bob Marsh: on, muted", "You: on, speaks"], "the mark is on Bob's seat, and on no other");
            await v.press(`${PANEL} ${id("huddle-details")} > summary`, `"Details"`);
            await v.got("the fold is open", (f) => f.panel?.details?.open === true);
            await v.seen(`${PANEL} ${id("details-route")}`, "how the connection to Bob travels, inside the fold");
            await v.rest("1-details");
        },
        presses: () => 1,
    },
    "not-verified": {
        ready: (f) => f.panel?.state === "active",
        look: async (v, f) => {
            is([f.panel.mark, people(f)], ["Not verified", ["Bob Marsh: on, not verified", "You: on"]], `"Not verified", and the mark on Bob's seat`);
            await v.seen(`${PANEL} ${id("huddle-unverified")}`, `"Not verified"`);
        },
        act: async (v) => {
            await v.press(`${PANEL} ${id("huddle-details")} > summary`, `"Details"`);
            let f = await v.got("the fold is open", (f) => f.panel?.details?.open === true);
            is(f.panel.details.lines, [{ name: "Bob Marsh", verified: "Not verified", route: "Direct" }], `it says "Not verified" of Bob`);
            await v.rest("1-details");
            await v.huddle("verified", "bob", true);
            f = await v.got("Bob's part of the call checks: it is verified", (f) => f.panel?.mark === "Verified");
            is([people(f), f.panel.details.lines[0].verified], [["Bob Marsh: on", "You: on"], "Verified"], "and the mark on his seat is gone");
        },
        presses: () => 1,
    },
    // 5. Three and four people with their cameras: one muted, one with the camera off; one sharing a screen.
    three: {
        ready: (f) => f.panel?.stage?.tiles.length === 3,
        look: async (v, f) => {
            is([f.at, f.panel.stage.layout, tiles(f), f.panel.people.length], [GROUP, "grid", ["Bob Marsh: camera, speaks", "Carol: camera, muted", "You: camera"], 0], "three tiles, the person's own last: Bob speaks, Carol is muted");
            is(controls(f), ["mute", "camera on", "screen", "leave"], "the person's camera is on: its control is drawn pressed");
            v.grid(f, 3);
            await v.free(PANEL);
        },
        act: async (v) => {
            await v.press(`${PANEL} ${id("huddle-camera")}`, `"Camera"`);
            let f = await v.got("the person's camera is off: their tile has their face", (f) => f.panel?.stage?.tiles[2]?.picture === "");
            is(tiles(f), ["Bob Marsh: camera, speaks", "Carol: camera, muted", "You: face"], "the others' pictures stay");
            await v.huddle("camera", "bob", false);
            await v.huddle("camera", "carol", false);
            f = await v.got("the others turn theirs off: no picture is left, and the names are drawn", (f) => !!f.panel && !f.panel.stage && f.panel.people.length === 3);
            is(people(f), ["Bob Marsh: on, speaks", "Carol: on, muted", "You: on"], "the three of them, as they were");
            await v.press(`${PANEL} ${id("huddle-details")} > summary`, `"Details"`);
            f = await v.got("the fold is open", (f) => f.panel?.details?.open === true);
            is(f.panel.details.lines, [{ name: "Bob Marsh", verified: "Verified", route: "Relayed" }, { name: "Carol", verified: "Verified", route: "Direct" }], "each one's connection is said inside the fold"); // prettier-ignore
            await v.rest("1-details");
        },
        presses: () => 2,
    },
    four: {
        ready: (f) => f.panel?.stage?.tiles.length === 4,
        look: async (v, f) => {
            is([f.panel.stage.layout, tiles(f)], ["grid", ["Bob Marsh: camera", "Carol: camera, muted", "Alexandra: face, speaks", "You: camera"]], "four tiles: Alexandra's camera is off (her face), and she speaks");
            v.grid(f, 4);
            await v.free(PANEL);
        },
        act: async (v) => {
            await v.huddle("shares", "carol");
            const f = await v.got("Carol shares her screen: it is drawn large, over all four", (f) => f.panel?.stage?.layout === "screen");
            is([f.panel.stage.shared?.name, f.panel.stage.tiles.length], ["Carol’s screen", 4], "whose screen it is");
            v.large(f);
            await v.rest("1-screen-of-four");
        },
    },
    screen: {
        ready: (f) => f.panel?.stage?.layout === "screen",
        look: async (v, f) => {
            is([f.panel.stage.shared?.name, f.panel.stage.shared?.picture, tiles(f)], ["Bob Marsh’s screen", "screen", ["Bob Marsh: face, speaks", "Carol: camera", "You: camera"]], "Bob shares his screen: it has its picture and says whose it is; the people are drawn too");
            v.large(f);
            await v.free(PANEL);
        },
        act: async (v) => {
            await v.huddle("shares", "bob", false);
            const f = await v.got("Bob stops sharing: the tiles are a grid again", (f) => f.panel?.stage?.layout === "grid");
            is([!!f.panel.stage.shared, f.panel.stage.tiles.length], [false, 3], "the screen is gone, the three stay");
            v.grid(f, 3);
        },
    },
    // 6, 7. The group's huddle is on and the person is not in it; and it is full.
    on: {
        ready: (f) => !!f.on,
        look: async (v, f) => {
            is([f.at, f.on, !!f.panel, !!f.start], [GROUP, { full: false, count: "2 in a huddle", faces: 2, badge: "", join: { held: false, on: false, why: "" } }, false, false], "a huddle is on in the group: two faces, how many, Join; no second control in the head");
            await v.top(`${ON} ${id("huddle-join")}`, `"Join"`);
            if (!v.narrow) {
                is(f.rows[GROUP], { count: "2", faces: 2 }, "the group's row of the list says so too: two faces, and 2");
                await v.seen(`${row(GROUP)} ${id("row-huddle")}`, "the mark in the row");
            }
        },
        act: async (v) => {
            if (v.narrow) {
                await v.back();
                const f = await v.got("the list: the group's row says a huddle is on", (f) => !!f.rows[GROUP]);
                is(f.rows[GROUP], { count: "2", faces: 2 }, "two faces, and 2");
                await v.seen(`${row(GROUP)} ${id("row-huddle")}`, "the mark in the row");
                await v.rest("1-list");
                await v.press(row(GROUP), "the group's row");
                await v.got("the group is open again", (f) => f.at === GROUP && !!f.on);
            }
            await v.press(`${ON} ${id("huddle-join")}`, `"Join"`);
            let f = await v.got("joined: the huddle is drawn with the three in it", (f) => f.panel?.state === "active");
            is([people(f), !!f.on, await v.mock("said", "call_accept")], [["Bob Marsh: on", "Carol: on", "You: on"], false, 1], "Bob, Carol and the person; the line that offered Join is gone; the plugin was told once");
            await v.huddle("joins", "dave");
            f = await v.got("Dave joins: a fourth seat", (f) => f.panel?.people.length === 4);
            is([people(f), f.panel.mark], [["Bob Marsh: on", "Carol: on", "Dave Lin: on, not verified", "You: on"], "Not verified"], "he is not verified yet, so the huddle is not");
            await v.rest("2-four-names");
            await v.huddle("leaves", "dave");
            await v.got("Dave leaves: three again, verified", (f) => f.panel?.people.length === 3 && f.panel.mark === "Verified");
            await v.press(`${PANEL} ${id("huddle-leave")}`, `"Leave"`);
            f = await v.got("left: the huddle goes on without the person", (f) => !f.panel && !!f.on);
            is([f.on.count, f.on.faces, f.on.join.held], ["2 in a huddle", 2, false], "two in it again, and Join is offered");
        },
        presses: (v) => (v.narrow ? 4 : 2),
    },
    full: {
        ready: (f) => !!f.on,
        look: async (v, f) => {
            is([f.on.full, f.on.count, f.on.faces, f.on.badge, f.on.join.held], [true, "4 in a huddle", 4, "Full", true], `four are in it: "Full", and Join is held back`);
            check(!!f.on.join.why, "Join names its reason");
            await v.seen(`${ON} ${id("huddle-full")}`, `"Full"`);
            await v.top(`${ON} ${id("huddle-join")}`, `"Join" (held back)`);
            if (!v.narrow) is(f.rows[GROUP], { count: "4", faces: 4 }, "the group's row: four faces, and 4");
        },
        act: async (v) => {
            await v.huddle("leaves", "dave");
            const f = await v.got("Dave leaves: there is a seat", (f) => f.on?.full === false);
            is([f.on.count, f.on.faces, f.on.badge, f.on.join], ["3 in a huddle", 3, "", { held: false, on: false, why: "" }], `three in it, no "Full", and Join is free`);
        },
    },
    // 8. The camera or the microphone cannot be used.
    "devices-off": {
        ready: (f) => f.panel?.state === "active" && f.panel.why.length > 0,
        look: async (v, f) => {
            is([controls(f), f.panel.why], [["mute held on", "camera held", "screen", "leave"], [{ words: "Microphone and camera are off for Chat", settings: true }]], "Home's setting holds both back: Mute (drawn as muted) and Camera are held, the reason is said once, with the way to the setting");
            is([f.panel.controls.mute.why, !!f.panel.controls.mute.why], [f.panel.controls.camera.why, true], "both name that one reason");
            await v.seen(`${PANEL} ${id("huddle-why")}`, "the reason");
            await v.top(`${PANEL} ${id("huddle-settings")}`, `"Settings"`);
        },
        act: async (v) => {
            await v.press(`${PANEL} ${id("huddle-settings")}`, `"Settings"`);
            is([await v.huddle("settingsOpened"), await v.pressed()], [1, []], "the way to Home's setting was taken once, and nothing was asked of the carriers' module");
            await v.huddle("devices", { microphone: "ok", camera: "ok" });
            const f = await v.got("the setting allows them: the controls are free", (f) => f.panel?.why.length === 0);
            is(controls(f), ALL_FREE, "and no reason is left");
        },
        presses: () => 1,
    },
    "microphone-blocked": {
        ready: (f) => f.panel?.state === "active" && f.panel.why.length > 0,
        look: async (v, f) => {
            is([controls(f), f.panel.why], [["mute held on", "camera", "screen", "leave"], [{ words: "This browser blocked the microphone", settings: false }]], "the browser refused the microphone: Mute alone is held, and no way to a setting is offered that would not help");
            await v.seen(`${PANEL} ${id("huddle-why")}`, "the reason");
        },
        act: async (v) => {
            await v.press(`${PANEL} ${id("huddle-camera")}`, `"Camera"`);
            const f = await v.got("the camera is still the person's to turn on", (f) => !!f.panel?.stage);
            is([tiles(f), controls(f), f.panel.why.length], [["Bob Marsh: face", "You: camera, muted"], ["mute held on", "camera on", "screen", "leave"], 1], "their picture is drawn; the reason stays");
            await v.rest("1-camera");
        },
        presses: () => 1,
    },
    "camera-blocked": {
        ready: (f) => f.panel?.state === "active" && f.panel.why.length > 0,
        look: async (v, f) => {
            is([controls(f), f.panel.why], [["mute", "camera held", "screen", "leave"], [{ words: "This browser blocked the camera", settings: false }]], "the browser refused the camera: Camera alone is held");
        },
        act: async (v) => {
            await v.press(`${PANEL} ${id("huddle-mute")}`, `"Mute"`);
            const f = await v.got("Mute is still the person's to press", (f) => f.panel?.controls.mute?.on === true);
            is(controls(f), ["mute on", "camera held", "screen", "leave"], "and Camera stays held");
        },
        presses: () => 1,
    },
    "no-screen": {
        ready: (f) => f.panel?.state === "active" && f.panel.why.length > 0,
        look: async (v, f) => {
            is([controls(f), f.panel.why], [["mute", "camera", "screen held", "leave"], [{ words: "This browser has no screen sharing", settings: false }]], "a browser that shares no screen: Share screen alone is held");
        },
    },
    // 9. The connection: being made; one person lost for now; the person's own network gone.
    connecting: {
        ready: (f) => f.panel?.state === "connecting",
        look: async (v, f) => {
            is([f.panel.head, f.panel.said, people(f), f.panel.mark, !!f.panel.details], ["Huddle", "Connecting…", ["Bob Marsh: connecting (dimmed)", "You: on"], "", false], `"Connecting…": Bob is dimmed, and nothing is said of verified yet`);
            await v.free(PANEL);
        },
        act: async (v) => {
            await v.press(`${PANEL} ${id("huddle-leave")}`, `"Leave"`);
            const f = await v.got("left before it was made: the huddle is drawn no more", (f) => !f.panel);
            is([f.on?.count, !!f.start], ["1 in a huddle", false], "Bob, who answered, is in it");
        },
        presses: () => 1,
    },
    dropped: {
        ready: (f) => f.panel?.people.some((s) => s.state === "lost"),
        look: async (v, f) => {
            is([f.panel.said, people(f), f.panel.offline], ["", ["Bob Marsh: on, speaks", `Carol: lost (dimmed), "Reconnecting…"`, "You: on"], false], `Carol's connection is lost for now: she is dimmed, "Reconnecting…"; the others go on`);
            await v.seen(`${PANEL} ${id("seat-lost")}`, `"Reconnecting…"`);
        },
        act: async (v) => {
            await v.huddle("returns", "carol");
            let f = await v.got("Carol is back", (f) => f.panel?.people[1]?.state === "on");
            is(people(f), ["Bob Marsh: on, speaks", "Carol: on", "You: on"], "as before");
            await v.huddle("drops", "bob");
            f = await v.got("Bob is lost: he is not drawn as speaking", (f) => f.panel?.people[0]?.state === "lost");
            is(people(f), [`Bob Marsh: lost (dimmed), "Reconnecting…"`, "Carol: on", "You: on"], "nothing arrives of him");
        },
    },
    offline: {
        ready: (f) => f.panel?.offline === true,
        look: async (v, f) => {
            is([f.panel.said, people(f), controls(f)], ["No connection", [`Bob Marsh: lost (dimmed), "Reconnecting…"`, "You: lost (dimmed)"], ALL_FREE], `the person's own network is gone: "No connection", nobody is reached, and Leave is still theirs`);
            await v.seen(`${PANEL} ${id("huddle-said")}`, `"No connection"`);
            await v.top(`${PANEL} ${id("huddle-leave")}`, `"Leave"`);
        },
        act: async (v) => {
            await v.huddle("offline", false);
            const f = await v.got("the network is back", (f) => f.panel?.offline === false);
            is([f.panel.said, people(f)], ["", ["Bob Marsh: on", "You: on"]], "both are here again");
        },
    },
    // 10. In the group's huddle, looking at another conversation: the small bar.
    elsewhere: {
        ready: (f) => f.mini?.state === "active",
        look: async (v, f) => {
            is([f.at, f.mini.words, f.mini.faces, f.mini.mute, f.mini.leave, f.mini.camera, !!f.panel], [BOB, "Garden club", 2, { held: false, on: false, why: "" }, true, false, false], "Bob's conversation is open and the group's huddle goes on: the small bar says whose it is, with two faces, Mute and Leave");
            is([f.start?.held, f.start?.why], [true, f.mini.id], "no second huddle is started meanwhile: the control in the head is held back, and names the bar as its reason");
            await v.seen(MINI, "the small bar");
            await v.top(`${MINI} ${id("huddle-mute")}`, `"Mute" in the bar`);
            await v.top(`${MINI} ${id("huddle-leave")}`, `"Leave" in the bar`);
            await v.top(id("huddle-start"), `"Huddle" in the head (held back)`);
            if (!v.narrow) is(f.rows[GROUP], { count: "3", faces: 3 }, "the group's row: three in it, the person too");
        },
        act: async (v) => {
            await v.press(`${MINI} ${id("huddle-mute")}`, `"Mute" in the bar`);
            await v.got("muted from the bar", (f) => f.mini?.mute?.on === true);
            if (v.narrow) {
                await v.back();
                const f = await v.got("the list: the bar stays at the top", (f) => !f.at && !!f.mini);
                is(f.rows[GROUP], { count: "3", faces: 3 }, "the group's row: three in it, the person too");
                await v.seen(MINI, "the small bar");
                await v.rest("1-list");
            }
            await v.press(`${MINI} ${id("huddle-back")}`, "the bar itself");
            let f = await v.got("it leads back to the huddle: drawn in full in the group, and the bar is gone", (f) => f.at === GROUP && !!f.panel && !f.mini);
            is([people(f), controls(f)], [["Bob Marsh: on", "Carol: on, speaks", "You: on, muted"], ["mute on", "camera", "screen", "leave"]], "the three of them: Carol speaks, the person is still muted");
            await v.rest("2-back");
            await v.press(`${PANEL} ${id("huddle-leave")}`, `"Leave"`);
            f = await v.got("left: the huddle goes on without the person", (f) => !f.panel && !!f.on);
            is(f.on.count, "2 in a huddle", "two in it");
        },
        presses: (v) => (v.narrow ? 4 : 3),
    },
};

const asked = only === "all" ? Object.keys(STATES) : only.split(",");
for (const name of asked)
    if (!STATES[name]) {
        console.error(`there is no state "${name}": ${Object.keys(STATES).join(", ")}`);
        process.exit(2);
    }

// ------------------------------------------------------------------ a person
const walk = async (browser, size, scheme, as) => {
    const narrow = size.width <= 700;
    const p = { tag: `${engine} ${size.width}x${size.height} ${scheme}`, presses: 0 };
    where = p.tag;
    const redsBefore = reds.length;
    const context = await browser.newContext({ viewport: size, colorScheme: "light", deviceScaleFactor: 2 });
    await context.addInitScript(NOTHING_REAL);
    const page = await context.newPage();
    page.setDefaultTimeout(T);
    const errors = [];
    let prompts = 0;
    page.on("pageerror", (error) => errors.push(String(error)));
    page.on("console", (message) => message.type() === "error" && errors.push(message.text()));
    // (The page is one file: anything else asked for, of anywhere, is a fault.)
    page.on("request", (request) => {
        if (request.url().split(/[?#]/)[0] !== address && !request.url().startsWith("data:")) errors.push(`a request went out: ${request.url()}`);
    });
    page.on("dialog", (dialog) => (prompts++, void dialog.dismiss().catch(() => {})));

    let state = "";
    const facts = () => page.evaluate(FACTS);
    const v = {
        narrow,
        /** Waited for by what the page draws; said as a check. What is drawn then. */
        got: async (what, holds) => {
            const end = Date.now() + T;
            for (;;) {
                const f = await facts();
                if (holds(f)) return check(true, what), f;
                if (Date.now() > end) {
                    check(false, `${what} (not within ${T} ms)`);
                    throw new Stopped();
                }
                await page.waitForTimeout(40);
            }
        },
        /** A thing that is only looked at: drawn, with a size, in the window (the library's `inView`). */
        seen: async (selector, what) => {
            try {
                await inView(page, page.locator(selector).first(), what);
                return check(true, `${what}: in the window`);
            } catch (error) {
                return check(false, String(error?.message ?? error));
            }
        },
        /** A control that is looked at, pressed or not: in the window, and nothing over it. */
        top: async (selector, what) => {
            const place = await page.evaluate(PLACE, selector);
            return check(!!place && place.inWindow && !place.over, !place ? `${what} is not drawn` : !place.inWindow ? `${what} is not in the window` : place.over ? `${what} has something over it (${place.over})` : `${what}: in the window, with nothing over it`);
        },
        /** The four controls of a huddle the person is in. */
        free: async (root) => {
            for (const [c, word] of [["mute", "Mute"], ["camera", "Camera"], ["screen", "Share screen"], ["leave", "Leave"]]) {
                await v.top(`${root} ${id(`huddle-${c}`)}`, `"${word}"`);
                is(await v.label(`${root} ${id(`huddle-${c}`)}`), word, `it is called "${word}"`);
            }
        }, // prettier-ignore
        label: (selector) => page.locator(selector).first().getAttribute("aria-label"),
        /** A press by the library's rules, on a thing that is drawn (one that is not within `T` ends this state). */
        press: async (selector, what) => {
            try {
                await page.locator(selector).first().waitFor({ state: "visible", timeout: T });
                return await press(p, page, page, selector, what);
            } catch (error) {
                check(false, `${what} could not be pressed: ${String(error?.message ?? error).split("\n")[0]}`);
                throw new Stopped();
            }
        },
        back: async () => {
            await v.press(id("back"), "the way back to the list");
            await v.got("the list is drawn, and nothing else", (f) => !f.at);
        },
        /** What the made-up plugin was told, and what others do in the huddle (src/mock.tsx). */
        mock: (what, ...args) => page.evaluate(([what, args]) => window.chatMock[what](...args), [what, args]),
        huddle: (what, ...args) => page.evaluate(([what, args]) => window.chatMock.huddle[what](...args), [what, args]),
        /** What the person pressed of the media (the handing over of pictures and sound is the page's own, not a press). */
        pressed: async () => (await v.huddle("pressed")).filter((line) => !/^(attach|detach|start|accept|decline|hangup) /.test(line)),
        /** The pictures in a grid: each in the window's width, none over another, the person's own last. */
        grid: (f, n) => {
            const boxes = f.panel.stage.tiles.map((t) => t.box);
            const pairs = boxes.flatMap((a, i) => boxes.slice(i + 1).map((b) => [a, b]));
            check(boxes.length === n && pairs.every(([a, b]) => apart(a, b)) && boxes.every((b) => b.w >= 60 && b.h >= 45), `the ${n} tiles lie apart, each large enough to see a face in (${boxes.map((b) => `${Math.round(b.w)}x${Math.round(b.h)}`).join(", ")})`);
            if (n === 4) check(Math.abs(boxes[0].y - boxes[1].y) < 1 && Math.abs(boxes[2].y - boxes[3].y) < 1 && boxes[2].y > boxes[0].y + boxes[0].h - 1, "two rows of two");
        },
        /** A shared screen: large, over the people, who are small under it in one row. */
        large: (f) => {
            const { shared, tiles: small } = f.panel.stage;
            if (!check(!!shared, "the shared screen is drawn")) return;
            const area = (b) => b.w * b.h;
            check(small.every((t) => area(shared.box) >= 3 * area(t.box)), `the screen is large and the faces small (${Math.round(shared.box.w)}x${Math.round(shared.box.h)} to ${small.map((t) => `${Math.round(t.box.w)}x${Math.round(t.box.h)}`).join(", ")})`);
            check(small.every((t) => t.box.y >= shared.box.y + shared.box.h - 1 && Math.abs(t.box.y - small[0].box.y) < 1), "the people are in one row under it");
            check(small.every((t, i) => small.slice(i + 1).every((u) => apart(t.box, u.box)) && t.box.w >= 40), "and lie apart");
        },
        /** WHAT HOLDS AT EVERY STATE, checked where the page is at rest; and its picture. */
        rest: async (shot) => {
            const faults = await page.evaluate(SURVEY, { plumbing: PLUMBING, narrow, dark: scheme === "dark" });
            const said = (list, what) => check(list.length === 0, list.length ? `${what}: ${list.slice(0, 3).join(" | ")}${list.length > 3 ? ` | and ${list.length - 3} more` : ""}` : what);
            said(faults.wide, "nothing is wider than the frame");
            said(faults.over, "the huddle's parts lie apart");
            said(faults.out, "each is in the window, and inside its bar");
            said(faults.cut, "no word of it is cut");
            said(faults.thread, "the thread and the field to write in keep their place");
            check(faults.filled.length <= 1, `one filled button at most${faults.filled.length ? ` (${faults.filled.join(" | ")})` : ""}`);
            said(faults.reasons, "what is held back names its reason, and the reason is drawn");
            said(faults.words, "no word of how a connection is made is drawn outside the fold");
            said(faults.labels, "nor is one a title or a label");
            said(faults.scheme, `the page is ${scheme}`);
            said(faults.unread, "every word of the huddle can be read on what is behind it (4.5 to 1)");
            if (narrow) said(faults.small, "what is pressed is 44 px at least");
            if (shots) await page.screenshot({ path: path.join(shots, `${engine}-${size.width}-${scheme}-${state}-${shot}.png`) });
        },
    };

    let presses = 0;
    try {
        for (state of asked) {
            where = `${p.tag} ${state}`;
            const before = [errors.length, prompts];
            try {
                // BY ITS ADDRESS: the state's own conversation is opened, and the state is put there.
                await page.goto(`${address}?show=${state}&scheme=${scheme}${as ? `&as=${as}` : ""}`);
                const f = await v.got("its address draws it", STATES[state].ready);
                await STATES[state].look(v, f);
                await v.rest("0");
                if (scheme === "light" && STATES[state].act) {
                    await STATES[state].act(v);
                    await v.rest("9-after");
                    presses += STATES[state].presses?.(v) ?? 0;
                }
                is((await facts()).asked, [], "the browser was asked for no device, no permission and no connection");
            } catch (error) {
                if (!(error instanceof Stopped)) check(false, `the walk of this state stopped: ${String(error?.message ?? error).split("\n")[0]}`);
                // (What a state that stopped did not press is not counted against the others.)
                presses = p.presses;
            }
            check(prompts === before[1], `no prompt (${prompts - before[1]})`);
            check(errors.length === before[0], `no error in the page, and nothing asked of anywhere ${errors.slice(before[0]).join(" | ")}`);
        }
        where = p.tag;
        // THE BROWSER'S OWN SETTING, where the address says no scheme; and the address over it.
        if (scheme === "dark" && asked.includes("two")) {
            state = "two";
            for (const [browsers, says, drawn] of [["dark", "", "dark"], ["light", "", "light"], ["dark", "&scheme=light", "light"]]) {
                await page.emulateMedia({ colorScheme: browsers });
                await page.goto(`${address}?show=two${says}${as ? `&as=${as}` : ""}`);
                const dark = await page.waitForFunction(() => !!document.querySelector('[data-testid="huddle"]')).then(() => page.evaluate(() => document.documentElement.classList.contains("dark")));
                is(dark ? "dark" : "light", drawn, `the browser is set to ${browsers}${says ? `, the address says light` : ", the address says nothing"}: the page is ${drawn}`);
            }
        } // prettier-ignore
        check(p.presses === presses, `${p.presses} presses in all (${presses}: what the states say they press)`);
        if (only === "all") is(p.presses, scheme === "dark" ? 0 : narrow ? 28 : 24, `that is ${scheme === "dark" ? "none: a dark frame is looked at" : narrow ? "28 on a phone (four more than on a wide frame: the way back to the list three times, and one row of it)" : "24 on a wide frame"}`);
        check(reds.length === redsBefore, "every press was on a thing in the window, with nothing over it");
    } finally {
        await context.close();
    }
};

const persons = [];
for (const [size, as] of [[{ width: 1280, height: 800 }, ""], [{ width: 390, height: 844 }, readableName("w")], [{ width: 320, height: 568 }, hashedName("w")]]) persons.push([size, "light", as], [size, "dark", as]); // prettier-ignore

let browser;
const tooLong = setTimeout(async () => {
    console.log("\nFAIL the walk took more than ten minutes: stopped");
    await browser?.close().catch(() => {});
    process.exit(1);
}, 600_000);
try {
    browser = await pw[engine].launch({ headless: true });
    console.log(`${engine} ${browser.version()}${engine === "webkit" ? " (Playwright's WebKit: not Safari)" : ""}; the page: ${path.basename(path.dirname(file))}/${path.basename(file)}; states: ${asked.join(", ")}`);
    for (const [size, scheme, as] of persons) {
        console.log(`\n---- ${size.width}x${size.height}, ${scheme}, signed in as ${as ? kindOf(as) : "the sample's own account"}`);
        try {
            await walk(browser, size, scheme, as);
        } catch (error) {
            check(false, `this person's walk stopped: ${String(error?.message ?? error).split("\n")[0]}`);
        }
    }
} finally {
    clearTimeout(tooLong);
    await browser?.close().catch(() => {});
}
console.log(`\n${bad === 0 && reds.length === 0 ? "PASS" : "FAIL"} ${engine}: ${bad} failed, ${reds.length} RED${reds.length ? `: ${reds.join(" | ")}` : ""}`);
process.exit(bad === 0 && reds.length === 0 ? 0 : 1);
