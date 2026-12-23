// AN ANSWER OF THE DOCK'S OWN THAT A HOLD KEEPS OFF (src/hold.ts; issue 3037), as a walk reads it and waits for it:
// as a person meets it. Whether the button SAYS it is off (it is disabled: the pointer presses nothing, the keyboard
// does not come to stand on it, a screen reader says it is unavailable), whether it is DRAWN off (pale, and no hand
// over it), and where it stands. THE WAIT FOR A HOLD'S END IS A WAIT ON WHAT A PERSON SEES: the button is on (no
// longer disabled). Never on a class or a mark of the page's.
//
// Used by the walks of the dummy-hooks page (signed-mock.mjs, background-mock.mjs, approvals-mock.mjs).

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
