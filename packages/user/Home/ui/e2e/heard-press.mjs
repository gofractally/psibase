// A PRESS OF THE WALK'S, AND THE PROOF THAT THE PAGE HEARD IT WHERE IT WAS AIMED.
//
// A walk presses with the browser's own mouse at a point. That the point was the thing aimed at is looked at before
// the press (launcher-steps.mjs `seen`: in sight, at rest, nothing over its middle). That the PRESS then came to the
// document at that point is not the walk's to assume: an engine driven with no display awake has been seen to hand
// a press to the page a thousand pixels from where it was aimed, and a step that holds that "nothing happened"
// passes there whatever the page does.
//
// So the page's own document notes every press it hears (`hearPresses`: a listener for the mouse button going
// down, set before any script of the page's runs): where it came, and what it came to. After each press the walk
// reads that note. `pressOn` holds that exactly one press was heard since, at the aimed point, on the thing aimed
// at; `pressAt` the same for a point that is no control's (the dimmed ground of a sheet), and says what it came to.
// A press that was not heard so is a FAIL of the walk, said with what was heard instead.
import { seen } from "./launcher-steps.mjs";

/** The page notes every press it hears, from before its own scripts run: for every page of `context`. */
export const hearPresses = (context) =>
    context.addInitScript(() => {
        window.walkHeard = [];
        /** What the next press is aimed at (a selector), set by the walk before it presses. */
        window.walkAim = null;
        const named = (node) => (node ? `${node.tagName.toLowerCase()}${node.id ? `#${node.id}` : ""}${typeof node.className === "string" && node.className ? `.${node.className.trim().split(/\s+/).join(".")}` : ""}` : "nothing");
        window.addEventListener(
            "mousedown",
            (event) => {
                const on = event.target instanceof Element ? event.target : null;
                const aim = window.walkAim ? document.querySelector(window.walkAim) : null;
                window.walkHeard.push({ x: event.clientX, y: event.clientY, on: named(on), aimed: Boolean(aim && on && (aim === on || aim.contains(on))), itself: Boolean(aim && aim === on) });
            },
            true,
        );
    });

/** One press of the mouse at `at`, aimed at `aim` (a selector), and what the page heard of it: every press since, in order. */
const pressed = async (page, at, aim) => {
    const before = await page.evaluate((aim) => {
        window.walkAim = aim;
        return window.walkHeard.length;
    }, aim);
    await page.mouse.click(at.x, at.y);
    return page.evaluate((before) => {
        window.walkAim = null;
        return window.walkHeard.slice(before);
    }, before);
};
const near = (heard, at) => Math.abs(heard.x - at.x) <= 1 && Math.abs(heard.y - at.y) <= 1;
const told = (heard) => (heard.length ? heard.map((one) => `at ${Math.round(one.x)},${Math.round(one.y)} on ${one.on}`).join("; ") : "nothing");

/**
 * A press with the mouse on something that is in sight, HEARD BY THE PAGE ON THAT THING, at the point aimed at.
 * False: it was not in sight (said by `seen`), or the press was not heard there (said here).
 */
export const pressOn = async (t, selector, what) => {
    const at = await seen(t, selector, what);
    if (!at) return false;
    const heard = await pressed(t.page, at, selector);
    if (heard.length === 1 && near(heard[0], at) && heard[0].aimed) return true;
    t.check(false, `${what}: the press aimed at ${Math.round(at.x)},${Math.round(at.y)} was not heard there on it (the page heard ${told(heard)})`);
    return false;
};

/**
 * A press with the mouse at a point that is no control's, aimed at `ground` (a selector: what the point is of).
 * Answers what the page heard: `there` (one press, at the point), `on` (what it came to, as the page names it) and
 * `onGround` (it came to `ground` itself, not to something inside it or under it). The walk's own check says what
 * it holds of them.
 */
export const pressAt = async (t, at, ground) => {
    const heard = await pressed(t.page, at, ground);
    return { there: heard.length === 1 && near(heard[0], at), on: told(heard), onGround: heard.length === 1 && heard[0].itself };
};
