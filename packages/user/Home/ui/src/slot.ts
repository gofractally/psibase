/**
 * WHAT A SLOT OF THE DOCK MAY SHOW. A slot is an app's frame on the stage, drawn under that app's name. The dock
 * sets the frame's address once, as it makes it; after that the document in the frame can take itself anywhere a
 * framed page may go, another origin too (the sign-in page lets the dock frame it), and the dock cannot read where.
 * What the dock does know: each `load` of the frame, and each hello, which the browser hands over with the origin
 * of the document that said it. So:
 *
 *   - NOTHING OF A FRAME IS SHOWN, AND NO PRESS OR KEY REACHES IT, UNTIL A DOCUMENT OF THE APP'S OWN ORIGIN HAS SAID
 *     HELLO IN IT. From the moment the frame is made (`wait`: the stage's own ground, nothing said, so that a slow
 *     page is not flashed over), and still when the wait has run out (`silent`: the dock's note).
 *   - A `load` AFTER THE FIRST HELLO THAT NO HELLO CAME WITH IS A DOCUMENT THE DOCK KNOWS NOTHING OF: the slot is
 *     covered AT ONCE (`left`), with no wait, and stays so until a hello from the app's origin.
 *   - A hello from any other origin changes nothing.
 *
 * WHICH HELLO IS WHICH LOAD'S. A page says hello as its script starts, which is before its `load`; a slow one says
 * it after. So a hello with no load owed is held as the NEXT load's (`ahead`), and a load with no hello ahead owes
 * one (`owing`), which the next hello pays.
 *
 * WHAT THIS DOES NOT STOP, said plainly: a document of the app's own origin that says a second hello and then
 * leaves. The dock hears that hello before the next `load` and cannot tell it from the next document's own; the
 * load is taken as greeted. Closing that needs the page's library to answer a word the dock sends at each load
 * (only a document of the app's origin receives it), which is not in this file.
 */
export type Cover = "wait" | "left" | "silent";

export type Slot = {
    /** A document of the app's origin has said hello in this frame, ever. */
    ever: boolean;
    /** A hello was heard that no load has been counted against yet. */
    ahead: boolean;
    /** A load was seen that no hello has come for yet. */
    owing: boolean;
    /** Why nothing of the frame is shown; undefined: the frame is shown. */
    cover: Cover | undefined;
};

/** A frame as it is made: covered, nothing said. */
export const slotMade = (): Slot => ({ ever: false, ahead: false, owing: false, cover: "wait" });

/** The frame's `load`. */
export const slotLoaded = (slot: Slot): Slot => {
    // (The hello that came ahead of it was this document's.)
    if (slot.ahead) return { ...slot, ahead: false };
    // (No hello: after the first one, covered now; before it, the wait goes on, or what it came to stays.)
    return { ...slot, owing: true, cover: slot.ever ? "left" : (slot.cover ?? "wait") };
};

/** A hello from the frame's window, said by a document of `origin`; `own` is the app's origin. */
export const slotHello = (slot: Slot, origin: string, own: string): Slot => {
    if (origin !== own) return slot;
    return slot.owing ? { ...slot, ever: true, owing: false, ahead: false, cover: undefined } : { ...slot, ever: true, ahead: true, cover: undefined };
};

/** The wait after a load ran out. Only a frame still waiting for its first hello is changed by it. */
export const slotWaited = (slot: Slot): Slot => (slot.cover === "wait" && slot.owing ? { ...slot, cover: "silent" } : slot);

/** What the dock says over a slot whose page went elsewhere, and the one press. */
export const leftWords = (name: string): { said: string; press: string } => ({ said: `${name}'s page left for another page.`, press: `Reload ${name}` });
