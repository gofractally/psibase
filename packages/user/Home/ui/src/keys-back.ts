// THE KEYBOARD COMES BACK TO THE DOCK WHEN IT STOPS SHOWING AN APP'S FRAME (gofractally/psibase#3025).
//
// An app's page is in a frame of another origin. While a field of it has the caret, the dock's document says the
// FRAME has the keyboard, and the browser draws what belongs to that field (the caret; its own list of saved
// sign-ins). When the dock stops showing the frame it only stops drawing it: the browser is not told that the person
// left the field. On the dock's page before this rule the keyboard was still in the frame when the dock had stopped
// drawing it, in both engines walked. Each took it out of the frame by itself once the page was drawn again (in
// Chromium a key typed before that went to the page that was not shown), and Playwright's WebKit LEFT THE CARET IN THE
// FIELD of that page for as long as was looked (e2e/keys-back.mjs says what each engine does, part by part).
//
// THE RULE: a frame that stops being shown does not keep the keyboard. If the dock's document says the keyboard is
// in that frame, the dock takes it to its own page and leaves it WITH NOTHING THERE: its GROUND, something of the
// dock's page that can take the focus, is given it and lets it go at once. That is where a browser leaves the
// keyboard at a press on something that takes none: no control is armed, a key does what it does on the dock's page
// when nothing has the keyboard, and the app that comes to the front is handed it as before (main.ts `keyboardTo`).
// If the keyboard is anywhere else (a control of the dock's that the person pressed, a field of the dock's own,
// another frame) NOTHING IS MOVED: it is where the person put it.
//
// (Why the ground is given it first: a frame gives the keyboard up when something of the dock's own document takes
// it. Asking the frame's element to let go, `blur()`, is not enough in every engine: in a page made for the question,
// a frame of another origin so asked gave the keyboard up in Chromium 159, and in Playwright's WebKit 27.2 its field
// lost the caret and THE FRAME KEPT THE KEYBOARD: the next key went to its page.)
//
// THE PAGE IS TOLD NOTHING BY THIS. No message is sent to it. What its browser tells it is that its window and its
// field lost the focus: what it is told whenever the person presses something of the dock's, or another window. And
// the dock had told it already that it is not shown (main.ts `tellShown`).
//
// THE GROUND IS THE STAGE, AND IT CAN BE GIVEN THE KEYBOARD ONLY WHILE THE RULE MOVES IT (`groundOf`). Not for good:
// what can be given the keyboard also takes it at a press on anything inside it that takes none. (With the stage so
// made for good, e2e/launcher-mock.mjs and e2e/signed-mock.mjs were red in Playwright's WebKit: the home screen's
// Escape and arrow keys did nothing, and after a sheet the keyboard was at the stage.)
//
// This file imports nothing and names no browser object: the dock's page (main.ts) and Home's mock page
// (launcher-mock.tsx) give it their document's word and their stage, and the tests give it what a fault would.

/** A frame of the stage, as far as the rule looks at it: whether what has the keyboard is the frame, or is in it. */
export interface StageFrame<N> {
    contains(node: N | null): boolean;
}

/** Something of the dock's own page that can be given the keyboard, and can let it go. */
export interface Ground {
    focus(options?: { preventScroll?: boolean }): void;
    blur(): void;
}

/** Something of the dock's own page that is no control and takes no keyboard by itself: the stage. */
export interface Plain {
    setAttribute(name: string, value: string): void;
    removeAttribute(name: string): void;
    focus(options?: { preventScroll?: boolean }): void;
    blur(): void;
}

/**
 * A GROUND MADE OF SOMETHING THAT IS NO CONTROL. It is made able to take the keyboard as it is given it (and no stop
 * of the Tab key: `tabindex="-1"`), and is as it was again once it has let go: no press on it gives it the keyboard.
 */
export const groundOf = (plain: Plain): Ground => ({
    focus(options) {
        plain.setAttribute("tabindex", "-1");
        plain.focus(options);
    },
    blur() {
        plain.blur();
        plain.removeAttribute("tabindex");
    },
});

export interface KeysDeps<N> {
    /** What the dock's document says has the keyboard now (`document.activeElement`); null: nothing. */
    at(): N | null;
    /** The dock's ground. */
    ground: Ground;
}

/**
 * THE ONE THING THAT IS DONE WHEN A FRAME STOPS BEING SHOWN, whichever way it does (it is no longer the one in
 * front; it is taken out of the page): `back(frame)`, before the frame is hidden or removed. The view is not
 * scrolled by it.
 */
export const keysBack =
    <N>(deps: KeysDeps<N>) =>
    (frame: StageFrame<N>): void => {
        if (!frame.contains(deps.at())) return;
        deps.ground.focus({ preventScroll: true });
        deps.ground.blur();
    };
