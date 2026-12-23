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
