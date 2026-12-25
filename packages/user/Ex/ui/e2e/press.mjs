// THE RULES OF A PRESS, and the walk's own count and waits (the exchange's node walk, walk-lib.mjs and ex-walk.mjs).
// Nothing here knows a chain: it is given a browser's pages, and press-check.mjs runs it against pages of its own.
//
// A PRESS IS MADE WHERE A PERSON WOULD MAKE IT, at the thing's own centre, and only where a person could:
//
//   - IN THE WINDOW. One that is not is a RED (said, counted, and the walk fails at its end), and the walk goes on by
//     scrolling to it, as a person does, so that one run says every such place. (`scroll`: a long page, which a
//     person scrolls: not a red there, and said once at the end.)
//   - ON TOP. Something else drawn over the thing is waited for, a few seconds (`PATIENCE`: a menu that is closing,
//     a page that is drawn again), and then THE STEP FAILS AND NOTHING IS PRESSED: a press there is taken by what is
//     on top, which a person sees and the walk would not. What is on top is said.
//   - IN THE APP'S OWN FRAME. For a thing in a frame, what the window shows at that point must be THAT frame: another
//     app's page over it (the wallet's, which Home shows over the app that asked) is something else on top.
//   - NOT CUT OFF. An ancestor on top is the thing only where the point pressed is inside the thing's own box as the
//     window shows it: a row whose centre a scrolling pane cuts off is not drawn there. (`scroll`: scrolled to.)
//   - NOT OFF. A button that is disabled is not pressed: waited for like a cover, then the step fails, "is disabled".
//
// WHAT FOLLOWS A PRESS LEANS ON IT (`type`, `choose`): keys are typed, and a list is chosen from, only once the press
// was TAKEN BY THE THING ITSELF: the pointer's own event reached it, and a field has the keys.
//
// WHAT THE DOCK'S PAGE HAS DRAWN, AND WHERE A TAB IN IT COMES TO REST (`homeDrawn`, `restInHome`, at the end): looked
// at in the page as a person sees it, and never taken from Home's own word, which it has before it draws.
export const T = 60000;
/** How long a press waits for the thing to be on top, in its own frame, and on. */
export const PATIENCE = 5000;
export const words = (text) => (text ?? "").replace(/\s+/g, " ").trim();

// ------------------------------------------------------------------ the walk's own count
export const counts = { ok: 0, fail: 0 };
export const reds = [];
export const check = (ok, what) => {
    if (!ok) throw new Error(what);
};
export const red = (tag, what) => {
    reds.push(`${tag} ${what}`);
    console.log(`     RED  ${tag} ${what}`);
};
/** A finding that is said and does not fail the walk (it is in the report). */
export const notes = [];
export const note = (tag, what) => {
    notes.push(`${tag} ${what}`);
    console.log(`     NOTE ${tag} ${what}`);
};
/**
 * Waited for: `fn` answers something. What it threw last (a press that was not made says why) is in the failure's
 * words when the wait runs out.
 */
export const until = async (what, fn, ms = T) => {
    const end = Date.now() + ms;
    let last;
    for (;;) {
        const got = await fn().catch((e) => void (last = e?.message));
        if (got) return got;
        check(Date.now() < end, `${what}: not in ${ms / 1000} s${last ? ` (${String(last).slice(0, 400)})` : ""}`);
        await new Promise((next) => setTimeout(next, 100));
    }
};

// ------------------------------------------------------------------ looking, then pressing where it is drawn
/** A box lies whole inside the window. (Handed on: ex-page.mjs holds the wallet's answers to it, `answersInSight`.) */
export const inWindow = (box, vp) => !!box && box.y >= 0 && box.y + box.height <= vp.height + 0.5 && box.x >= 0 && box.x + box.width <= vp.width + 0.5;
const atRest = async (page, loc) => {
    let box = await loc.boundingBox();
    for (const end = Date.now() + 3000; Date.now() < end; ) {
        await page.evaluate(() => new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn))));
        const next = await loc.boundingBox();
        const still = !!box && !!next && box.x === next.x && box.y === next.y && box.width === next.width && box.height === next.height;
        box = next;
        if (still) break;
    }
    return box;
};
/**
 * WHY THE THING CANNOT BE PRESSED NOW, in its own document: it is off; something else is on top at its centre; or an
 * ancestor is, and the centre is outside the thing's own box as the window shows it (`cut`: a pane cuts it off).
 * Nothing: it can.
 */
const inItsDocument = (loc) =>
    loc.evaluate((el) => {
        const named = (n) => `${n.tagName.toLowerCase()}${n.id ? `#${n.id}` : ""}${typeof n.className === "string" && n.className.trim() ? `.${n.className.trim().split(/\s+/).join(".")}` : ""}`;
        if (el.matches(":disabled") || el.closest('[aria-disabled="true"]')) return { why: "it is disabled" };
        const r = el.getBoundingClientRect();
        const x = r.x + r.width / 2, y = r.y + r.height / 2; // prettier-ignore
        const at = document.elementFromPoint(x, y);
        if (!at) return { why: "nothing of its page is drawn at its centre" };
        if (el === at || el.contains(at)) return { why: "" };
        if (!at.contains(el)) {
            const within = at.closest("[id]");
            return { why: `on top of it: ${named(at)}${within && within !== at ? ` in #${within.id}` : ""}` };
        }
        // AN ANCESTOR IS ON TOP. The thing's own box as the window shows it: its box, less what each pane it lies in
        // cuts off. (The window itself is `inWindow`'s; the page's own scrolling is not a pane's.)
        let left = r.left, top = r.top, right = r.right, bottom = r.bottom; // prettier-ignore
        for (let pane = el.parentElement; pane && pane !== document.body && pane !== document.documentElement; pane = pane.parentElement) {
            const style = getComputedStyle(pane);
            if (style.overflowX === "visible" && style.overflowY === "visible") continue;
            const box = pane.getBoundingClientRect();
            if (style.overflowX !== "visible") [left, right] = [Math.max(left, box.left + pane.clientLeft), Math.min(right, box.left + pane.clientLeft + pane.clientWidth)];
            if (style.overflowY !== "visible") [top, bottom] = [Math.max(top, box.top + pane.clientTop), Math.min(bottom, box.top + pane.clientTop + pane.clientHeight)];
            if (x < left || x > right || y < top || y > bottom) return { why: `it is cut off there by ${named(pane)}, and what is drawn at its centre is ${named(at)}`, cut: true };
        }
        return { why: "" };
    });
/**
 * WHAT THE WINDOW SHOWS AT THE POINT, for a thing in a frame: nothing said where it is that frame (the frame's own
 * element in the window's page; for a frame in a frame, the outermost one, and no further is looked). Else what is.
 */
const inItsFrame = async (page, scope, x, y) => {
    if (scope === page || scope === page.mainFrame()) return "";
    let outer = scope;
    while (outer.parentFrame() && outer.parentFrame() !== page.mainFrame()) outer = outer.parentFrame();
    const own = await outer.frameElement();
    try {
        return await page.evaluate(
            ([x, y, own]) => {
                const at = document.elementFromPoint(x, y);
                if (at === own) return "";
                if (!at) return "in the window, nothing is drawn there";
                let of = "";
                try {
                    if (at.tagName === "IFRAME") of = ` (the frame of ${new URL(at.src, location.href).host.split(".")[0]}${new URL(at.src, location.href).pathname})`;
                } catch {
                    /* a frame with no address */
                }
                return `in the window, on top of its frame: ${at.tagName.toLowerCase()}${at.id ? `#${at.id}` : ""}${typeof at.className === "string" && at.className.trim() ? `.${at.className.trim().split(/\s+/).join(".")}` : ""}${of}`;
            },
            [x, y, own],
        );
    } finally {
        await own.dispose().catch(() => {});
    }
};
/**
 * A press. `scope`: the window's page, or an app's frame under the dock (the box is then the window's all the same).
 * `page`: the window. Answers the thing's own words.
 */
export const scrolled = new Set();
export const press = async (p, page, scope, selector, what, { scroll = false, patience = PATIENCE } = {}) => {
    const loc = typeof selector === "string" ? scope.locator(selector).first() : selector;
    await loc.waitFor({ state: "visible", timeout: T });
    const label = words(await loc.innerText().catch(() => "")) || (await loc.getAttribute("aria-label").catch(() => "")) || "(no words)";
    let box = await atRest(page, loc);
    // (`scroll`: a long page, which a person scrolls. Where it was needed is kept, and said once at the end.)
    if (scroll && !inWindow(box, page.viewportSize())) {
        scrolled.add(`${p.view}: ${what}`);
        await loc.scrollIntoViewIfNeeded().catch(() => {});
        box = await atRest(page, loc);
    }
    if (!inWindow(box, page.viewportSize())) {
        red(p.tag, `NOT IN THE WINDOW without scrolling: ${what}: "${label}" at y ${Math.round(box?.y ?? -1)} to ${Math.round((box?.y ?? 0) + (box?.height ?? 0))} of ${page.viewportSize().height}`);
        await loc.scrollIntoViewIfNeeded().catch(() => {});
        box = await atRest(page, loc);
    }
    // ON TOP, IN ITS OWN FRAME, AND ON: looked at until it is, for no longer than `patience`. Then it is pressed, or
    // the step fails with what is in the way and NOTHING IS PRESSED.
    let why = "", pane = false; // prettier-ignore
    for (const end = Date.now() + patience; ; ) {
        check(box, `${what}: "${label}" is not drawn`);
        const there = await inItsDocument(loc).catch((e) => ({ why: `it could not be looked at (${String(e?.message ?? e).split("\n")[0].slice(0, 120)})` }));
        why = there.why || (await inItsFrame(page, scope, box.x + box.width / 2, box.y + box.height / 2).catch((e) => `its frame could not be looked at (${String(e?.message ?? e).split("\n")[0].slice(0, 120)})`));
        if (!why) break;
        // (A pane cuts it off, on a page a person scrolls: scrolled to, once, and said at the end with the others.)
        if (there.cut && scroll && !pane) {
            pane = true;
            scrolled.add(`${p.view}: ${what}`);
            await loc.scrollIntoViewIfNeeded().catch(() => {});
        } else if (Date.now() >= end) break;
        else await new Promise((next) => setTimeout(next, 100));
        box = await atRest(page, loc);
    }
    check(!why, `${what}: "${label}" WAS NOT PRESSED: ${why} (looked at for ${patience / 1000} s)`);
    await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
    return label;
};
/**
 * A PRESS THAT WHAT FOLLOWS LEANS ON: it must have been TAKEN BY THE THING ITSELF. The page is asked: the pointer's
 * own event (the browser's, not a script's) reached the thing or something inside it. Answers the thing.
 */
const pressTaken = async (p, page, scope, selector, what, options) => {
    const loc = typeof selector === "string" ? scope.locator(selector).first() : selector;
    await loc.waitFor({ state: "visible", timeout: T });
    const key = await loc.evaluate((el) => {
        const key = `walk-press-${Date.now()}-${Math.random()}`;
        const heard = (e) => void (e.isTrusted && e.composedPath().includes(el) && (window[key] = true));
        window.addEventListener("mousedown", heard, { capture: true, once: true });
        return key;
    });
    const label = await press(p, page, scope, loc, what, options);
    const taken = await loc.evaluate((el, key) => window[key] === true, key).catch(() => false);
    check(taken, `${what}: "${label}" DID NOT TAKE THE PRESS (the pointer's own event did not reach it): nothing is typed or chosen there`);
    return loc;
};
/** A field pressed, which then HAS THE KEYS: what is typed next is typed into it and into nothing else. */
export const keysInto = async (p, page, scope, selector, what, options) => {
    const loc = await pressTaken(p, page, scope, selector, what, options);
    await until(`${what}: the field has the keys after the press`, () => loc.evaluate((el) => el.ownerDocument.activeElement === el), 3000);
    return loc;
};
/** Typed where the field is drawn: a press on it that it took, then the keys. (What stood in it is taken out first.) */
export const type = async (p, page, scope, selector, text, what, options) => {
    const loc = await keysInto(p, page, scope, selector, what, options);
    await loc.fill("");
    await page.keyboard.type(text, { delay: 10 });
};
/** Chosen from a list: a press on the list that it took, then the choice (by its value: the option's words are not read here). */
export const choose = async (p, page, scope, selector, value, what, options) => {
    const loc = await pressTaken(p, page, scope, selector, what, options);
    await loc.selectOption(value);
};
/** A thing that is only looked at: drawn, with a size, inside the window. */
export const inView = async (page, loc, what) => {
    check(await loc.isVisible().catch(() => false), `${what} is not drawn`);
    const box = await atRest(page, loc);
    check(box && box.width > 0 && box.height > 0, `${what} has no size`);
    check(inWindow(box, page.viewportSize()), `${what} is not in the window: at x ${Math.round(box.x)}, y ${Math.round(box.y)}, ${Math.round(box.width)}x${Math.round(box.height)}`);
    return box;
};

// ------------------------------------------------------------------ what the dock's page has drawn
/**
 * WHAT HOME HAS DRAWN in `page`, in words, AND NOT WHAT IT SAYS OF ITSELF (its own word, `window.__home`, it has
 * some tens of ms before it draws anything; and every screen of its is in its page from the first byte, hidden): its
 * signed-out screen; its home screen; the store's list; its own note over an app's place; an app's frame in front.
 * Nothing: none of them is drawn (yet).
 */
export const homeDrawn = (page) =>
    page
        .evaluate(() => {
            const drawn = (el) => !!el && el.getClientRects().length > 0 && getComputedStyle(el).visibility !== "hidden";
            if (drawn(document.querySelector('#welcome:not([hidden]) [data-do="sign-in"]'))) return "its signed-out screen";
            const track = document.querySelector("#launcher-root:not([hidden]) #track");
            if (drawn(track) && track.querySelector(".slot")) return "its home screen";
            if (drawn(document.querySelector("#store-screen:not([hidden]) #store"))) return "the store's list";
            const note = document.querySelector("#note:not([hidden])");
            if (drawn(note) && note.innerText.trim()) return `its note over an app's place ("${note.innerText.replace(/\s+/g, " ").trim().slice(0, 120)}")`;
            const frame = [...document.querySelectorAll("iframe")].find((f) => drawn(f) && f.getBoundingClientRect().height > 100);
            if (!frame) return undefined;
            let app = "";
            try {
                app = new URL(frame.src).host.split(".")[0];
            } catch {
                /* a frame of no address */
            }
            return app ? `the app ${app} in front` : "an app in front";
        })
        .catch(() => undefined);
/**
 * WHERE A TAB THAT REACHED HOME COMES TO REST. Home's own word (`window.__home`) is no rest: Home has it before it
 * draws a screen, before it frames the app its address names, and before it takes a visitor at an app's place into
 * the sign-in round; a tab looked at then has no frame and no figure, whatever comes. At rest: the network's sign-in
 * page, with words; or Home with a screen DRAWN (`homeDrawn`), the tab and every frame in it at the same address for
 * four seconds. `hosts`: Home's and the sign-in page's, `{ home, signIn }`. Answers `{ at, screen }`, `at` being
 * "Home" or "the network's sign-in page".
 */
export const restInHome = (page, hosts, ms = T) => {
    let rest = { is: "", since: Date.now() };
    const hostNow = () => {
        try {
            return new URL(page.url()).host;
        } catch {
            return "";
        }
    };
    return until(
        "the tab comes to rest: Home with a screen drawn, or the network's sign-in page",
        async () => {
            const host = hostNow();
            if (host === hosts.signIn) return words(await page.locator("body").innerText().catch(() => "")) ? { at: "the network's sign-in page", screen: "" } : undefined;
            const screen = host === hosts.home ? await homeDrawn(page) : undefined;
            const is = `${screen ?? ""} ${page.frames().map((f) => f.url()).join(" ")}`;
            if (is !== rest.is) rest = { is, since: Date.now() };
            check(screen, `nothing of Home's is drawn at ${page.url().slice(0, 140)}`);
            return Date.now() - rest.since > 4000 ? { at: "Home", screen } : undefined;
        },
        ms,
    );
};
