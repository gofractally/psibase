// THE DOCK AND "ERASE WHAT THIS BROWSER KEPT" (gofractally/psibase#3342).
//
// What the person and their apps saved on this device (storage-keys.ts
// `eraseHostKept`: the plugins' tables, the person's list of outside hosts and
// background switches, the log of what this browser sent) is erased BY THIS
// FRAME, IN ITS OWN STORAGE, at the word of the dock's top page, where the
// press is (Home's settings). This document's storage is the storage every
// app under the dock reads through this frame.
//
// (The press stood on the sign-in page's accounts screen. A browser may give
// a page of its own a storage of its own, apart from the frames': erased
// there, a copy went, and "Erased" was said of what the apps still read. So
// it was offered only where that page is framed by the dock, and a browser
// that keeps frames apart shows no such frame: nobody could reach it.)
//
//   erase-kept   { id }   on the dock's own channel `dock`
//                → { id, ok: true }: all of it is gone.
//                → { id, ok: false, why: "not-erased", left }: the parts that
//                  could not be emptied (`rows`, `outside`, `signed`:
//                  storage-keys.ts `ERASED_PARTS`); the others are gone.
//                → { id, ok: false, why: "not-the-dock" }: not taken, and
//                  nothing was erased.
//
// WHO IT IS TAKEN FROM (`not-the-dock`): the browser's word for the origin
// (the dock's, in this frame's own scheme and port) AND for the window (this
// frame's parent, and that parent is the TOP window): background-dock.ts
// `isDockTop`, the test the dock's other actions are taken by. And the
// channel is the dock's own, `dock`, which no page's channel is named.
// Nothing in the message is believed. Who is signed in is not looked at: the
// erasing is of every account, and reads and writes no record of anybody.
//
// ONLY THE ONE FRAME THE DOCK HOLDS AS ITS HOST RUNS IT. Nothing in this
// document tells that frame from another page of this origin that the dock
// frames (an app's slot that loaded one). What holds it:
//   - THE DOCK POSTS THE WORD ONLY TO THE WINDOW OF THE ONE FRAME IT MADE AS
//     ITS HOST, addressed to this origin (Home carry.ts `startHostFrame`), as
//     its `keys-open` goes only to the frame it opened as "Account & keys"
//     (../sign-in/in-dock.ts); and it takes the answer only from that window.
//   - ONLY `/host.html` LISTENS FOR IT (../host-entry.ts). The sign-in page,
//     which is what a slot of the dock loads from this origin, has no
//     listener for it and does not import the erasing.
//   - A `/host.html` THAT AN APP'S PAGE FRAMES has that page as its parent,
//     at that app's origin: `not-the-dock`.
//
// THE PRESS IS THE DOCK'S WORD, as for its other actions and for the same
// reason (outside-dock.ts says it in full): this frame cannot see a press
// made in the page above it. The dock asks first and sends this on the
// second press.
//
// NO CLOCK. The answer is posted when the erasing has ended, and an erasing
// always ends (storage-keys.ts). So that a dock never waits on a frame that
// does not know the word, this frame NAMES it in its hello (`helloAnswers`),
// and the dock sends it only to a frame that did.
import { CLIENT_HOST_ANSWERS, CLIENT_PLUGIN_MESSAGE, CLIENT_PLUGIN_REQUEST } from "@psibase/common-lib/messaging";

import { DOCK_CHANNEL, isDockTop } from "./background-dock";
import { ERASED_PARTS, type ErasedPart } from "./storage-keys";

/** The word, and its name in the frame's hello. */
export const ERASE_KEPT = "erase-kept";

/**
 * WHAT THE FRAME'S HELLO NAMES (its `answers`): what a page may ask of it (the page library's list), then what ONLY
 * THE DOCK asks. The dock's own word is not in the page library's list: no page asks it.
 */
export const helloAnswers = (): string[] => [...CLIENT_HOST_ANSWERS, ERASE_KEPT];

export type DockEraseRequest = { type: typeof CLIENT_PLUGIN_REQUEST; channel: string; action: typeof ERASE_KEPT; id: number };

export type DockEraseAnswer = { id: number; ok: true } | { id: number; ok: false; why: "not-the-dock" } | { id: number; ok: false; why: "not-erased"; left: ErasedPart[] };

/** The word, with an id to answer by. (It is no request of the page library's, and none of the dock's other actions.) */
export const isDockEraseRequest = (data: unknown): data is DockEraseRequest => {
    const m = data as { type?: unknown; channel?: unknown; action?: unknown; id?: unknown } | null;
    return !!m && m.type === CLIENT_PLUGIN_REQUEST && typeof m.channel === "string" && typeof m.id === "number" && m.action === ERASE_KEPT;
};

/** The answer as it is posted: the envelope the dock's other actions are answered in (background-dock.ts `dockBackgroundMessage`). */
export const dockEraseMessage = (channel: string, answer: DockEraseAnswer) => ({
    type: CLIENT_PLUGIN_MESSAGE,
    channel,
    action: "reply" as const,
    ...answer,
    payload: { kind: "reply" as const, ...answer },
});

export type DockEraseDeps = {
    /** This frame's own origin. */
    mine: string;
    /** This frame's parent and the top window, as the browser has them. */
    frame: { parent: unknown; top: unknown };
    /** Erases what this document's storage kept, and answers the parts it could not empty (storage-keys.ts `eraseHostKept`). */
    erase(): Promise<ErasedPart[]>;
};

/**
 * The word, for one frame. `answer` answers a message: who sent it, then the erasing. ONE ERASING AT A TIME: a word
 * that comes while one runs starts no second and is answered, with its own id, what that one did.
 */
export const dockErasing = (deps: DockEraseDeps) => {
    let running: Promise<ErasedPart[]> | undefined;
    const erased = () =>
        (running ??= deps
            .erase()
            // (It never rejects. If it did, nothing says what went: every part is named as left.)
            .catch((): ErasedPart[] => [...ERASED_PARTS])
            .finally(() => void (running = undefined)));
    const answer = async (event: { origin: string; source: unknown; data: DockEraseRequest }): Promise<DockEraseAnswer> => {
        const id = event.data.id;
        if (!isDockTop(deps, event.origin, event.source) || event.data.channel !== DOCK_CHANNEL) return { id, ok: false, why: "not-the-dock" };
        const left = await erased();
        return left.length ? { id, ok: false, why: "not-erased", left } : { id, ok: true };
    };
    return { answer };
};
