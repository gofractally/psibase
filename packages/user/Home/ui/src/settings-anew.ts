// HOME · STARTING WITH NEW SETTINGS, where what the account's file holds is no settings record (an older form of
// the file, or bytes that are none): the person reads why nothing is shown, and has ONE press that leads on.
//
//   the press       "Start with new settings", under the reason in Settings, General (settings-rows.ts `anewRow`).
//                   Only where the file is no record and cannot be a later version's (settings-kept.ts
//                   `anewOffered`): what a later version wrote is not Home's to write over, and has no such press.
//   the question    Home's own, before anything is written (settings-rows.ts `anewQuestion`): what goes, what
//                   stays, "Cancel" and the one press. Escape and "Cancel" answer no, and Escape is heard by
//                   nothing under the question. ONE question a press.
//   the write       ONE, for that press: the settings with nothing set, written only over the file as it was read.
//                   Nothing is sent before the person said yes, and nothing by itself.
//   somebody wrote  meanwhile: nothing is written. What is there now is read and shown, and one line says so. No
//                   second question, and nothing is tried again.
//   not done        (the vault is locked, the network did not take it): one line says why; the press is there again.
//
// While the write is on its way the press says so and takes no second press.
import type { HomeKept } from "./settings-kept";
import { ANEW_NO, ANEW_WORDS, ANEW_YES, anewQuestion } from "./settings-rows";

type El = Parameters<typeof anewQuestion>[0];

/** What the press goes by, of the page it is on. */
export interface AnewAt {
    /** The account's settings now (undefined: none are open). */
    settings(): Pick<HomeKept, "anew" | "anewOffered"> | undefined;
    /** Home's question, put to the person: true only for their yes. */
    ask(): Promise<boolean>;
    /** A line in the dock's own corner (undefined: none). */
    say(words: string | undefined): void;
    /** Settings is drawn again. */
    draw(): void;
}

/** The press "Start with new settings" of one page. */
export const anewPress = (at: AnewAt) => {
    let busy = false;
    let asking = false;
    return {
        /** Whether a write the person asked for is on its way. */
        get busy() {
            return busy;
        },
        /** The person pressed it. Resolves when all that follows from the press is over. */
        async press(): Promise<void> {
            const mine = at.settings();
            if (!mine?.anewOffered || busy || asking) return;
            asking = true;
            let yes = false;
            try {
                yes = await at.ask();
            } finally {
                asking = false;
            }
            // (Looked at again once the person answered: the file may have been read anew while the question stood, or another account's settings be open.)
            if (!yes || at.settings() !== mine || !mine.anewOffered) return;
            busy = true;
            at.draw();
            try {
                const did = await mine.anew();
                if (at.settings() === mine) at.say(did === "changed" ? ANEW_WORDS.changed : undefined);
            } catch (e) {
                if (at.settings() === mine) at.say(ANEW_WORDS.failed(e instanceof Error ? e.message : String(e)));
            } finally {
                busy = false;
                at.draw();
            }
        },
    };
};

/**
 * HOME'S QUESTION AS A DIALOG OF THE PAGE'S OWN, over everything: nothing under it takes a press or a key while it
 * stands (the platform's modal dialog). True only for a press of its "Start with new settings"; "Cancel", Escape and
 * whatever else closes it are no. It is taken out of the page when it is answered.
 */
export const askAnew = (el: El, doc: Pick<Document, "body">): Promise<boolean> =>
    new Promise((answer) => {
        const question = anewQuestion(el);
        let yes = false;
        question.addEventListener("click", (event) => {
            const pressed = (event.target as Element | null)?.closest?.("[data-do]")?.getAttribute("data-do");
            if (pressed !== ANEW_YES && pressed !== ANEW_NO) return;
            yes = pressed === ANEW_YES;
            question.close();
        });
        // (Escape is the question's own while it stands: it closes it, and nothing of the page under it hears the key.)
        question.addEventListener("keydown", (event) => {
            if ((event as KeyboardEvent).key === "Escape") event.stopPropagation();
        });
        question.addEventListener("close", () => {
            question.remove();
            answer(yes);
        });
        doc.body.append(question);
        question.showModal();
    });
