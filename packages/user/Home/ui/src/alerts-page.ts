// THE BELL AND ITS LIST IN A PAGE: the two things about them that need the page itself (what is drawn: alerts-panel.ts).
//
// THE BELL STAYS THE ELEMENT IT IS (`bellAs`). The number by it changes whenever an app says something, which may be
// while a press is on its way to it: a button that was taken out and put in again between the down and the up of a
// press is clicked by nobody (press-hold.ts says how that is). So the bell that is in the bar is made to say what a
// newly drawn one says, and is never replaced.
//
// THE LIST NEVER HIDES A NEW NOTICE OF HOME'S OWN (`whenPosted`). Home's notices under the bar (signed.tsx
// `mountNotices`: what an app submitted in the background, a transaction this browser did not send) are things a
// person must see at once, and the list of alerts drops down over the place they are posted in. So whoever holds the
// list is told whenever those notices say something they did not say before, and closes it. Told by the document's
// own record of what changed in it: no timer, and nothing is asked.

/** `bell` (the one in the bar) says what `now` (one newly drawn, not in the page) says: its words for who does not see it, whether its list is open, and what is drawn in it. */
export const bellAs = (bell: Element, now: Element): void => {
    for (const name of ["aria-label", "aria-expanded"]) {
        const value = now.getAttribute(name);
        if (value === null) bell.removeAttribute(name);
        else if (bell.getAttribute(name) !== value) bell.setAttribute(name, value);
    }
    if (bell.innerHTML !== now.innerHTML) bell.replaceChildren(...now.childNodes);
};

/** Where each of Home's notices under the bar says what it is of (background.tsx, signed.tsx). */
export const NOTICE_SAYS = ".bg-notice .bg-notice-what";

/** Whether what the notices say `now` has a line they did not say `before`: one more notice, or one that says more. One that left is no news. */
export const saysMore = (before: readonly string[], now: readonly string[]): boolean => now.some((line) => !before.includes(line));

/**
 * `posted` is called whenever Home's notices under `root` say something they did not say before. The function
 * returned stops it.
 */
export const whenPosted = (root: Element, posted: () => void): (() => void) => {
    const read = () => [...root.querySelectorAll(NOTICE_SAYS)].map((line) => line.textContent ?? "");
    let said = read();
    const watcher = new MutationObserver(() => {
        const now = read();
        const more = saysMore(said, now);
        said = now;
        if (more) posted();
    });
    watcher.observe(root, { childList: true, subtree: true, characterData: true });
    return () => watcher.disconnect();
};
