// THE RULES OF A PRESS, which ./walk-lib.mjs hands on to the walks: where a thing is drawn, when it is at rest, when
// a menu whose rows its page draws anew is drawn for good, and what is said of a thing that is pressed out of the
// window or under something else (a RED). In a file of its own so that the rules can be checked without a chain
// (./press.selftest.mjs): ./walk-lib.mjs needs one up. A walk that has a browser of its own takes them from here.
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
 * ONE LOOK AT AN ELEMENT, MADE IN ITS OWN PAGE IN ONE GO, so that all of it is of that one element at one moment:
 *
 * - WHERE IT IS DRAWN (`box`, in its own document), or nothing at all for an element that is IN ITS PAGE NO LONGER,
 *   or is not drawn there. A page that draws its rows anew (Home's menus, whenever what they say changes) takes the
 *   row that was just found out of the page: such an element has no place. Asked for one all the same it says the
 *   window's corner, and what is drawn there, the bar, was called "over it" (gofractally/psibase#2758).
 * - WHETHER IT IS STILL TO MOVE (`moving`), by what its page says: an animation or a transition of it, or of
 *   anything it is drawn inside, is running and has an end. One that has NOT BEGUN counts: a panel told to open is
 *   drawn at its closed place for its first frames, and for as long as its transition's delay, and two looks that
 *   find it at the same place say nothing there. One that never ends (an icon that wiggles), one that has ended and
 *   is kept, and a paused one do not count: nothing is waited for that would not come.
 * - WHAT IS ON TOP AT ITS CENTRE (`over`), said by its tag, id and class; "" where that is the thing itself.
 */
const inItsPage = (el) => {
    if (!el.getClientRects().length) return undefined;
    let moving = false;
    for (let at = el; at && !moving; at = at.parentElement) moving = at.getAnimations().some((one) => one.playState === "running" && one.effect.getComputedTiming().endTime !== Infinity);
    const r = el.getBoundingClientRect();
    const at = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2);
    const named = at?.closest("[id]") ?? at;
    const over = at && (el === at || el.contains(at) || at.contains(el)) ? "" : at ? `${at.tagName.toLowerCase()}${at.id ? `#${at.id}` : ""}${typeof at.className === "string" && at.className ? `.${at.className.trim().split(/\s+/).join(".")}` : ""}${named && named !== at ? ` in #${named.id}` : ""}` : "nothing of the page";
    return { box: { x: r.x, y: r.y, width: r.width, height: r.height }, moving, over };
};
/**
 * ONE LOOK AT A THING: its element is found ONCE, and everything is asked of that one (`inItsPage`). The box is the
 * window's: the element's own in the window's page; in a frame Playwright's, of the same element. The frame
 * elements its document is shown in are asked whether they are still to move as well, before the thing itself (the
 * place it is found at is one it has with nothing left to move its frame). Nothing (`undefined`): nothing is found,
 * or what was found is in its page no longer or not drawn. Such a look says nothing of the thing.
 */
const look = async (page, loc) => {
    const [el] = await loc.elementHandles();
    if (!el) return undefined;
    try {
        const frame = await el.ownerFrame();
        let moving = false;
        for (let at = frame; at?.parentFrame() && !moving; at = at.parentFrame()) moving = (await (await at.frameElement()).evaluate(inItsPage))?.moving ?? false;
        const own = await el.evaluate(inItsPage);
        const box = !own || frame === page.mainFrame() ? own?.box : await el.boundingBox();
        return box ? { box, over: own.over, moving: moving || own.moving } : undefined;
    } finally {
        await el.dispose().catch(() => {});
    }
};
/**
 * A THING AT REST, AS ITS LAST LOOK FOUND IT (where it is drawn, what is over it there): two looks, two drawn
 * frames apart, find it at the same place, and nothing is still to move it. A LOOK THAT SAYS NOTHING IS "NOT AT
 * REST YET": the thing is looked at again, and what a page drew anew is found where it is now. Waited for by what
 * the page shows, and no longer than REST_MS; nothing, where its last look said nothing.
 */
const rested = async (page, loc) => {
    let seen = await look(page, loc);
    for (const end = Date.now() + REST_MS; Date.now() < end; ) {
        await page.evaluate(() => new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn))));
        const next = await look(page, loc);
        const still = !!seen && !!next && !next.moving && seen.box.x === next.box.x && seen.box.y === next.box.y && seen.box.width === next.box.width && seen.box.height === next.box.height;
        seen = next;
        if (still) break;
    }
    return seen;
};
/** WHERE A THING IS DRAWN ONCE IT IS AT REST (`rested`): its box in the window, or null for one that is not drawn. */
export const atRest = async (page, loc) => (await rested(page, loc))?.box ?? null;
/**
 * WHETHER A THING THAT IS DRAWN COMES TO TAKE A PRESS. A page may draw a button that takes none for a moment: a
 * question's answering buttons until they have stood still (gofractally/psibase#2945), a form's while its fields
 * are read. A person waits for it, and so does a press: the thing is asked again at each drawn frame of the window,
 * and no longer than `ms`. A CONDITION, not a pause: it ends in the frame in which the thing takes a press. False: it
 * was drawn disabled for all of that time.
 */
const takesAPress = async (page, loc, ms) => {
    for (const end = Date.now() + ms; ; ) {
        if (await loc.isEnabled()) return true;
        if (Date.now() >= end) return false;
        await page.evaluate(() => new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn))));
    }
};
/**
 * A press. `scope`: the window's page, or an app's frame under the dock (the box is then the window's all the same).
 * `page`: the window. What is pressed must be on top at its centre in its own document, and, in a frame, the frame
 * must be what the window shows there (nothing of the dock over it). Where it is and what is on top there are of ONE
 * look (`inItsPage`): never the place of one drawing and the element of the next. A thing that is not drawn when
 * its wait runs out is said so, and nothing else is said of it. A THING DRAWN DISABLED IS WAITED FOR (`takesAPress`,
 * no longer than `ms`: the walk's usual wait, unless the caller says another): one that takes no press by then is
 * said so, with how long it was waited for, and nothing is pressed.
 */
export const press = async (p, page, scope, selector, what, ms = T) => {
    const loc = typeof selector === "string" ? scope.locator(selector).first() : selector;
    await loc.waitFor({ state: "visible", timeout: T });
    check(await takesAPress(page, loc, ms), `${what} cannot be pressed: it is drawn disabled, and was for all of the ${ms / 1000} s it was waited for`);
    const label = words(await loc.innerText().catch(() => "")) || (await loc.getAttribute("aria-label").catch(() => "")) || "(no words)";
    let seen = await rested(page, loc);
    check(seen, `${what}: "${label}" is not drawn`);
    if (!inWindow(seen.box, page.viewportSize())) {
        red(p.tag, `NOT IN THE WINDOW without scrolling: ${what}: "${label}" at y ${Math.round(seen.box.y)} to ${Math.round(seen.box.y + seen.box.height)} of ${page.viewportSize().height}`);
        await loc.scrollIntoViewIfNeeded().catch(() => {});
        seen = await rested(page, loc);
        check(seen, `${what}: "${label}" is not drawn`);
    }
    const { box, over } = seen;
    const x = box.x + box.width / 2, y = box.y + box.height / 2; // prettier-ignore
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

// ------------------------------------------------------------------ a menu whose rows its page draws anew
/**
 * A MENU DRAWN FOR GOOD, which is what a person waits for before pressing a row of it. Home draws the rows of its
 * account menu again whenever what they say changes (a new person's fuel and roles arrive just after sign-up): a row
 * that is looked at between two such drawings may be another one, or lower, at the press. So a row is looked for
 * once the menu (`selector`, a CSS one: the panel, open) has been the same, by its `innerHTML`, for twelve drawn
 * frames in a row. A CONDITION, counted in the page by its own frames, not a pause; no longer than `ms`, and a menu
 * that is not the same for so long by then (or is not open) fails the step.
 */
export const menuDrawnForGood = async (page, selector, what, ms = T) => {
    const stood = await page.evaluate(
        ([selector, ms]) =>
            new Promise((done) => {
                const end = performance.now() + ms;
                let was, same = 0; // prettier-ignore
                const frame = () => {
                    const now = document.querySelector(selector)?.innerHTML;
                    same = now !== undefined && now === was ? same + 1 : 0;
                    was = now;
                    if (same >= 12) done(true);
                    else if (performance.now() >= end) done(false);
                    else requestAnimationFrame(frame);
                };
                requestAnimationFrame(frame);
            }),
        [selector, ms],
    );
    check(stood, `${what} is not drawn for good: not the same for twelve drawn frames in ${ms / 1000} s (drawn anew all the time, or not open)`);
};
