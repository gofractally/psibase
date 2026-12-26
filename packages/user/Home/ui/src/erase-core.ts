// HOME · "ERASE WHAT THIS BROWSER KEPT", THE RULES (no element is touched here; the rows: erase-settings.ts;
// gofractally/psibase#3342).
//
// What the person and their apps saved on this device (contacts, approvals, an app's own tables, the hosts an app may
// contact, the background switches, the record of what this browser sent) is kept by the supervisor, in the storage
// of the one frame of its host that Home holds, and stays when the person signs out. Erasing it is the person's own
// act, in Home's settings. THE FRAME DOES IT, in its own storage, at Home's word (carry.ts `eraseKept`; Supervisor
// host/erase-dock.ts): that storage is the one every app under Home reads through. Home erases nothing itself.
//
//   THE FIRST PRESS ERASES NOTHING: it asks. "Cancel" puts the question away. "Erase" sends the word, once.
//   WHILE IT RUNS the press says so on itself, and neither it nor "Cancel" is taken: an erasing under way is not
//   taken back. NOTHING ENDS IT BUT THE FRAME: its answer, or its saying hello again, which means its document was
//   loaded anew and the one that was asked is gone (carry.ts `frameUp`: `interrupted`). No clock runs here.
//   "ERASED" IS SAID ONLY ON THE FRAME'S ANSWER THAT ALL OF IT IS GONE. Any other answer is said as a failure, in
//   Home's own words (`ERASE_WORDS.why`); the frame's word is never shown.
//   WHERE THE WORD WOULD NOT BE TAKEN THE PRESS IS DISABLED, WITH THE REASON UNDER IT (`ERASE_WORDS.off`): the frame
//   has not come up yet; or it came up and its hello does not name the word, which is a supervisor older than this
//   Home (both ship in one set, so a person should never meet it).
//   WHAT WAS ASKED OR SAID STAYS ONLY WHILE ITS SECTION IS IN VIEW (`seen`): a question left up is put away when the
//   person goes elsewhere, so that "Erase" is never the first thing pressed on coming back; what was said of the last
//   erasing is said no longer. An erasing under way goes on, and its end is said when the section is next in view.
//
// EVERY SENTENCE OF HOME'S IS HERE (`ERASE_WORDS`): a word is changed in this one place. Who is signed in is not looked
// at and nothing of anybody is kept: the erasing is of every account's.
import type { EraseHooks, ErasedSaid, ErasedWhy } from "./hooks";

/** Home's own words: the press and what it erases, the question and its two presses, and what is said after. */
export const ERASE_WORDS = {
    name: "Erase what this browser kept",
    about: "Contacts, approvals and other things apps saved on this device. This cannot be undone.",
    ask: "Erase it for every account in this browser?",
    yes: "Erase",
    no: "Cancel",
    /** What the bar that moves in the press is called to a screen reader, while the erasing runs. */
    running: "Erasing",
    erased: "Erased. Nothing the apps saved is left in this browser.",
    /** Why "Erased" is not said: one sentence for each word. The word itself is never shown. */
    why: {
        "not-erased": "Not everything could be erased. Close other tabs of this network and try again.",
        "not-the-dock": "Nothing was erased. This works only where Home is open in a tab or window of its own.",
        "not-taken": "Nothing was erased.",
        refused: "Nothing was erased.",
        // (The frame's document was loaded anew while it erased. What is gone is not known: neither "Erased" nor "Nothing was erased" is said.)
        interrupted: "The erasing was interrupted. Try again.",
    } satisfies Record<ErasedWhy, string>,
    /** Why the press is not taken. `not-taken`: ONLY for a frame whose hello does not name the word (a supervisor older than this Home). */
    off: {
        "not-up": "Home has not finished starting.",
        "not-taken": "This network cannot erase from here yet.",
    },
} as const;

/** Why the press is disabled: the frame has not come up (`not-up`), or its hello does not name the word (`not-taken`). */
export type EraseOff = keyof typeof ERASE_WORDS.off;
/** What the rows show. */
export type EraseShown = { is: "ready" } | { is: "asked" } | { is: "running" } | { is: "erased" } | { is: "failed"; why: ErasedWhy } | { is: "disabled"; why: EraseOff };

/**
 * The frame's answer to the word, as Home holds it (Supervisor host/erase-dock.ts `DockEraseAnswer`). ALL OF IT IS GONE
 * only at the frame's own yes, `ok: true`, with no word for a failure beside it. Its two words for a failure are kept;
 * which parts were left is the frame's to write down, and nothing here reads it. Whatever else came is `refused`.
 */
export const erasedOf = (payload: unknown): ErasedSaid => {
    const said = payload as { ok?: unknown; why?: unknown } | null | undefined;
    if (said && typeof said === "object" && said.ok === true && said.why === undefined) return { ok: true };
    const why = said && typeof said === "object" && said.ok === false ? said.why : undefined;
    return { ok: false, why: why === "not-erased" || why === "not-the-dock" ? why : "refused" };
};

/**
 * The rules, for the page. `changed` is called whenever what is to be shown is another (not for what the frame had
 * said of the word by the time this was called: that is shown by whoever draws next). `erased` is called once for each
 * answer of the frame's that all of it is gone, before `changed`: what Home last read of the supervisor's records
 * holds no longer.
 */
export const erasing = (hooks: Pick<EraseHooks, "eraseTaken" | "eraseKept">, changed: () => void, erased: () => void = () => undefined) => {
    /** Whether the frame takes the word; undefined: it has not said (it has not come up). */
    let taken: boolean | undefined;
    /** Where the person is with it. */
    let at: Exclude<EraseShown, { is: "disabled" }> = { is: "ready" };
    let inView = false;
    let opening = true;
    const stop = hooks.eraseTaken((now) => {
        if (taken === now) return;
        taken = now;
        if (!opening) changed();
    });
    opening = false;
    return {
        shown(): EraseShown {
            // (An erasing under way is under way, whatever is said of the frame since.)
            if (at.is === "running" || taken === true) return at;
            return { is: "disabled", why: taken === undefined ? "not-up" : "not-taken" };
        },
        /** THE FIRST PRESS: the question is put. Nothing is erased. */
        ask() {
            if (taken !== true || at.is === "running" || at.is === "asked") return;
            at = { is: "asked" };
            changed();
        },
        /** "Cancel": the question is put away. Not while an erasing runs. */
        cancel() {
            if (at.is !== "asked") return;
            at = { is: "ready" };
            changed();
        },
        /**
         * "Erase", THE SECOND PRESS: taken only with the question up. The word is sent once, and it runs until the frame
         * answers. Resolves when it has; undefined: the press was not taken, and nothing was sent.
         */
        yes(): Promise<void> | undefined {
            if (taken !== true || at.is !== "asked") return undefined;
            at = { is: "running" };
            changed();
            return hooks
                .eraseKept()
                .catch((): ErasedSaid => ({ ok: false, why: "refused" }))
                .then((said) => {
                    at = said.ok ? { is: "erased" } : { is: "failed", why: said.why };
                    if (said.ok) erased();
                    changed();
                });
        },
        /**
         * Whether the section these rows are in is in view now: said whenever that may have changed. WHEN IT GOES OUT
         * OF VIEW a question that was up is put away, and what was said of the last erasing is said no longer. (Nobody
         * is told to draw: it is not in view.)
         */
        seen(now: boolean) {
            if (inView && !now && at.is !== "running") at = { is: "ready" };
            inView = now;
        },
        stop,
    };
};
export type Erasing = ReturnType<typeof erasing>;
