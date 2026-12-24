// AN ANSWER OF THE DOCK'S OWN THAT A HOLD KEEPS OFF (src/hold.ts; issue 3037), as a walk reads it and waits for it:
// as a person meets it. Whether the button SAYS it is off (it is disabled: the pointer presses nothing, the keyboard
// does not come to stand on it, a screen reader says it is unavailable), whether it is DRAWN off (pale, and no hand
// over it), and where it stands. THE WAIT FOR A HOLD'S END IS A WAIT ON WHAT A PERSON SEES: the button is on (no
// longer disabled). Never on a class or a mark of the page's.
//
// AND A PAGE OF AN APP'S OWN IN A FRAME THAT A HOLD KEEPS (src/hold.ts `holdFrame`): the dock cannot turn the page's
// answers off; its frame is inert meanwhile, and drawn pale. THE ONE WAIT FOR THE END OF SUCH A HOLD, for every walk,
// is `pageOn`: the page's frame is in sight and no longer inert.
//
// Used by the walks of the dummy-hooks page (signed-mock.mjs, background-mock.mjs, approvals-mock.mjs) and, for a
// page in a frame, by the walks of a chain (home.mjs, invite-card.mjs, safari-walk.mjs, arrive.mjs).

/** Each of `selectors` as it is now: `off` (null: it is not in the page), `pale`, `hand`, and its box to a hundredth of a pixel. */
export const answersAre = (page, selectors) =>
    page.evaluate(
        (selectors) =>
            selectors.map((selector) => {
                const one = document.querySelector(selector);
                if (!one) return { selector, off: null };
                const style = getComputedStyle(one);
                const box = one.getBoundingClientRect();
                return { selector, off: one.disabled === true && one.matches(":disabled"), pale: Number(style.opacity) < 0.9, hand: style.cursor === "pointer", box: [box.left, box.top, box.width, box.height].map((n) => Math.round(n * 100) / 100) };
            }),
        selectors,
    );
/** Every one of them is off, and drawn so. */
export const allOff = (answers) => answers.length > 0 && answers.every((one) => one.off === true && one.pale && !one.hand);
/** Every one of them is on, and drawn so. */
export const allOn = (answers) => answers.length > 0 && answers.every((one) => one.off === false && !one.pale && one.hand);
/** Where each stands, and how big. */
export const boxesOf = (answers) => answers.map((one) => one.box ?? null);
/** They can be pressed: every one of `selectors` is in the page and on. Waited for; false: they did not come on. */
export const answersOn = (page, selectors, timeout = 5000) =>
    page
        .waitForFunction(
            (selectors) =>
                selectors.every((selector) => {
                    const one = document.querySelector(selector);
                    return Boolean(one) && !one.disabled;
                }),
            selectors,
            { timeout },
        )
        .then(
            () => true,
            () => false,
        );
/** The middle of `selector`, where a pointer presses it. */
export const middleOf = (page, selector) =>
    page.evaluate((selector) => {
        const box = document.querySelector(selector)?.getBoundingClientRect();
        return box ? { x: box.left + box.width / 2, y: box.top + box.height / 2 } : null;
    }, selector);

/**
 * The frame `selector` as it is now: whether it says it is held (it is `inert`, and carries the mark), whether it
 * is drawn pale, and whether a pointer at its middle reaches its page. null: no such frame.
 */
export const frameIs = (page, selector) =>
    page.evaluate((selector) => {
        const frame = document.querySelector(selector);
        if (!frame) return null;
        const box = frame.getBoundingClientRect();
        return {
            inert: frame.inert === true,
            marked: frame.hasAttribute("data-held"),
            pale: Number(getComputedStyle(frame).opacity) < 0.9,
            pointer: document.elementFromPoint(box.left + box.width / 2, box.top + Math.min(box.height / 2, 40)) === frame,
        };
    }, selector);
/** Held, and seen to be: inert, marked and pale, and the pointer does not reach its page. */
export const frameHeld = (frame) => !!frame && frame.inert && frame.marked && frame.pale && !frame.pointer;
/** Not held, and seen not to be: not inert, not marked, drawn whole, and the pointer reaches its page. */
export const frameFree = (frame) => !!frame && !frame.inert && !frame.marked && !frame.pale && frame.pointer;

/** The page in the window of an approval, once it can be pressed: the window is up, and the page's frame is in sight and not inert (its page has come, and no hold keeps it). */
const PAGE_ON = "#ask:not([hidden]) #ask-body iframe:not([inert])";
/** THE PAGE IN THE WINDOW OF AN APPROVAL CAN BE PRESSED. Waited for (it throws where that never came). */
export const pageOn = (page, timeout = 5000) => page.waitForSelector(PAGE_ON, { state: "visible", timeout });
/** The same, as it is now: nothing is waited for. */
export const pageIsOn = (page) =>
    page
        .locator(PAGE_ON)
        .isVisible()
        .catch(() => false);

// ------------------------------------------------------------------ the keyboard and a page of ANOTHER HOST in a held frame (a chain's walks)
// (Another app's own host: another ORIGIN, whose page the dock cannot reach into. Under a real name the hosts of one
// network are ONE SITE to a browser: nothing here shows a frame of another site, which a browser may run apart.)
/**
 * WHERE THE KEYBOARD STANDS, in the dock's tab: "page:" and the thing of the framed page it stands on (`framed`: the
 * page's frame as the walk's browser has it, `selector`: its frame in the dock's page; "page:body": on no thing of
 * the page), or the thing of the dock's ("the window's title bar", an id, "nothing").
 */
export const keyboardAt = async (page, framed, selector) => {
    const at = await page.evaluate((selector) => {
        const a = document.activeElement;
        if (a && a === document.querySelector(selector)) return "page";
        if (a?.tagName === "IFRAME") return `frame:${a.dataset.app ?? a.id ?? ""}`;
        if (a && a === document.querySelector("#ask > header")) return "the window's title bar";
        return !a || a === document.body ? "nothing" : a.id || a.tagName.toLowerCase();
    }, selector);
    if (at !== "page") return at;
    const on = await framed
        .evaluate(() => {
            const a = document.activeElement;
            return !a || a === document.body || a === document.documentElement ? "body" : a.dataset?.testid || a.id || a.tagName.toLowerCase();
        })
        .catch(() => "gone");
    return `page:${on}`;
};
/** Every key the framed page is given from now on is written down (a listener of the walk's in the page: the page's own code is not touched). */
export const earsOn = (framed) =>
    framed.evaluate(() => {
        if (window.__walkKeys) return;
        window.__walkKeys = [];
        window.addEventListener("keydown", (e) => window.__walkKeys.push(e.key === " " ? "Space" : e.key), true);
    });
/** The keys the framed page was given since `earsOn`. null: the page is gone, or was never listened to. */
export const heard = (framed) => framed.evaluate(() => window.__walkKeys ?? null).catch(() => null);
/**
 * A PERSON'S KEYS IN THE MOMENT AN APPROVAL'S WINDOW HAS JUST COME UP, where its page is a real one of another
 * host's. Looked at when the page HAS LOADED (the hold runs on from then, main.ts `ask`: a frame that is held only
 * until its page is there would be free here):
 *   `own`     what the page put the keyboard on by itself as it loaded ("": nothing)
 *   `first`   what the frame says (`frameIs`)
 *   `stood`   where the keyboard stood; ENTER AND SPACE ARE PRESSED THERE where that is the window's title bar
 *   `walked`  then Tab (`tab`: the engine's key for "the next thing"), up to three, as a person walks to the page's
 *             answers; it stops where the keyboard is the page's, and ENTER AND SPACE ARE PRESSED THERE. (On a thing
 *             of the dock's they are not pressed: they would be the person's own press of that thing.)
 *   `keys`    every key the page was given meanwhile (null: the page is gone)
 *   `still`   what the frame says after the keys: where it is no longer held, they showed nothing
 * NOTHING IS CHECKED HERE: the walk that asks says what it holds of it.
 */
export const keysAsItComesUp = async (page, framed, selector, tab = "Tab") => {
    await framed.waitForLoadState("load");
    const first = await frameIs(page, selector);
    const own = await framed.evaluate(() => {
        const a = document.activeElement;
        return !a || a === document.body || a === document.documentElement ? "" : a.dataset?.testid || a.id || a.tagName.toLowerCase();
    });
    await earsOn(framed);
    const stood = await keyboardAt(page, framed, selector);
    if (stood === "the window's title bar") {
        await page.keyboard.press("Enter");
        await page.keyboard.press("Space");
    }
    const walked = [];
    for (let i = 0; i < 3 && !walked.at(-1)?.startsWith("page:"); i++) {
        await page.keyboard.press(tab);
        walked.push(await keyboardAt(page, framed, selector));
    }
    if (walked.at(-1)?.startsWith("page:")) {
        await page.keyboard.press("Enter");
        await page.keyboard.press("Space");
    }
    const keys = await heard(framed);
    const still = await frameIs(page, selector);
    return { own, first, stood, walked, keys, still };
};
/**
 * THE OPEN INSTANT OF A FRAME'S HOLD, MEASURED (a walk SAYS it; it is never checked, a time is no fact of the page).
 * A held frame's page can still take the keyboard by its OWN script (`inert` stops a person's pointer and Tab, not
 * the page's own `focus()`), and the dock takes it back one task later (hold.ts). The walk has the page do so here
 * (`thing`: the id of a thing of the page's), up to `rounds` times while the frame is held, and reads by the dock's
 * own clock how long its window was without the keyboard each time: from the window's `blur` to the title bar's
 * `focus`. `took`: how often the page was given the keyboard at all; `ms`: the instants.
 */
export const openInstants = async (page, framed, selector, thing, rounds = 5) => {
    await page.evaluate(() => {
        window.__gap = { lost: [], back: [] };
        window.addEventListener("blur", (e) => e.target === window && window.__gap.lost.push(performance.now()));
        document.querySelector("#ask > header")?.addEventListener("focus", () => window.__gap.back.push(performance.now()));
    });
    let asked = 0;
    for (; asked < rounds; asked++) {
        if (!(await frameIs(page, selector))?.inert) break;
        const before = await page.evaluate(() => window.__gap.back.length);
        await framed.evaluate((thing) => document.getElementById(thing)?.focus(), thing);
        await page.waitForFunction((n) => window.__gap.back.length > n, before, { timeout: 300 }).catch(() => undefined);
    }
    return page.evaluate((asked) => {
        const { lost, back } = window.__gap;
        const ms = [];
        for (const from of lost) {
            const to = back.find((t) => t >= from);
            if (to !== undefined) ms.push(Math.round((to - from) * 100) / 100);
        }
        return { asked, took: lost.length, ms };
    }, asked);
};
