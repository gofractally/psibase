// THE RULES OF A PRESS, which ./walk-lib.mjs hands on to the walks: where a thing is drawn, when it is at rest, and
// what is said of one that is pressed out of the window or under something else (a RED). In a file of its own so
// that the rules can be checked without a chain (./press.selftest.mjs): ./walk-lib.mjs needs one up.
export const T = 60000;
export const words = (text) => (text ?? "").replace(/\s+/g, " ").trim();
export const reds = [];
export const check = (ok, what) => {
    if (!ok) throw new Error(what);
};
export const red = (tag, what) => {
    reds.push(`${tag} ${what}`);
    console.log(`     RED  ${tag} ${what}`);
};

// ------------------------------------------------------------------ looking, then pressing where it is drawn
const inWindow = (box, vp) => !!box && box.y >= 0 && box.y + box.height <= vp.height + 0.5 && box.x >= 0 && box.x + box.width <= vp.width + 0.5;
/** No longer than this is waited for a thing to come to rest: one that has not by then is judged where it is drawn. */
export const REST_MS = 3000;
/**
 * WHETHER A THING IS STILL TO MOVE, by what its page says: an animation or a transition of it, or of anything it is
 * drawn inside (its ancestors in its own document, and the frame elements its document is shown in), is running
 * and has an end. One that has NOT BEGUN counts: a panel told to open is drawn at its closed place for its first
 * frames, and for as long as its transition's delay, and two looks that find it at the same place say nothing
 * there. One that never ends (an icon that wiggles), one that has ended and is kept, and a paused one do not count:
 * nothing is waited for that would not come.
 */
const toFinish = (el) => {
    for (let at = el; at; at = at.parentElement) if (at.getAnimations().some((one) => one.playState === "running" && one.effect.getComputedTiming().endTime !== Infinity)) return true;
    return false;
};
const stillToMove = async (loc) => {
    if (await loc.evaluate(toFinish)) return true;
    for (let frame = await (await loc.elementHandle()).ownerFrame(); frame?.parentFrame(); frame = frame.parentFrame()) if (await (await frame.frameElement()).evaluate(toFinish)) return true;
    return false;
};
/**
 * WHERE A THING IS DRAWN ONCE IT IS AT REST: two looks, two drawn frames apart, find it at the same place, and
 * nothing is still to move it. Waited for by what the page shows, and no longer than REST_MS.
 */
export const atRest = async (page, loc) => {
    let box = await loc.boundingBox();
    for (const end = Date.now() + REST_MS; Date.now() < end; ) {
        await page.evaluate(() => new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn))));
        // (Asked before the second look: the place that look finds is one it has with nothing left to move it.)
        const moving = await stillToMove(loc);
        const next = await loc.boundingBox();
        const still = !moving && !!box && !!next && box.x === next.x && box.y === next.y && box.width === next.width && box.height === next.height;
        box = next;
        if (still) break;
    }
    return box;
};
/**
 * A press. `scope`: the window's page, or an app's frame under the dock (the box is then the window's all the same).
 * `page`: the window. What is pressed must be on top at its centre in its own document, and, in a frame, the frame
 * must be what the window shows there (nothing of the dock over it).
 */
export const press = async (p, page, scope, selector, what) => {
    const loc = typeof selector === "string" ? scope.locator(selector).first() : selector;
    await loc.waitFor({ state: "visible", timeout: T });
    check(await loc.isEnabled(), `${what} cannot be pressed: it is drawn disabled`);
    const label = words(await loc.innerText().catch(() => "")) || (await loc.getAttribute("aria-label").catch(() => "")) || "(no words)";
    let box = await atRest(page, loc);
    if (!inWindow(box, page.viewportSize())) {
        red(p.tag, `NOT IN THE WINDOW without scrolling: ${what}: "${label}" at y ${Math.round(box?.y ?? -1)} to ${Math.round((box?.y ?? 0) + (box?.height ?? 0))} of ${page.viewportSize().height}`);
        await loc.scrollIntoViewIfNeeded().catch(() => {});
        box = await atRest(page, loc);
    }
    check(box, `${what}: "${label}" is not drawn`);
    const x = box.x + box.width / 2, y = box.y + box.height / 2; // prettier-ignore
    // (What is on top at its centre, said by its tag, id and class where it is not the thing itself.)
    const over = await loc
        .evaluate((el) => {
            const r = el.getBoundingClientRect();
            const at = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2);
            if (at && (el === at || el.contains(at) || at.contains(el))) return "";
            const named = at?.closest("[id]") ?? at;
            return at ? `${at.tagName.toLowerCase()}${at.id ? `#${at.id}` : ""}${typeof at.className === "string" && at.className ? `.${at.className.trim().split(/\s+/).join(".")}` : ""}${named && named !== at ? ` in #${named.id}` : ""}` : "nothing of the page";
        })
        .catch(() => "not known");
    const framed = scope !== page;
    const frameThere = !framed || (await page.evaluate(([x, y]) => document.elementFromPoint(x, y)?.tagName === "IFRAME", [x, y]));
    if (over || !frameThere) red(p.tag, `SOMETHING ELSE IS DRAWN OVER IT: ${what}: "${label}" (on top: ${over || "not the app's frame"})`);
    await page.mouse.click(x, y);
    p.presses += 1;
    return label;
};
/** Typed where the field is drawn: a press on it, then the keys. */
export const type = async (p, page, scope, selector, text, what) => {
    await press(p, page, scope, selector, what);
    await page.keyboard.type(text, { delay: 10 });
};
/** A thing that is only looked at: drawn, with a size, inside the window. */
export const inView = async (page, loc, what) => {
    check(await loc.isVisible().catch(() => false), `${what} is not drawn`);
    const box = await atRest(page, loc);
    check(box && box.width > 0 && box.height > 0, `${what} has no size`);
    check(inWindow(box, page.viewportSize()), `${what} is not in the window: at x ${Math.round(box.x)}, y ${Math.round(box.y)}, ${Math.round(box.width)}x${Math.round(box.height)}`);
    return box;
};
