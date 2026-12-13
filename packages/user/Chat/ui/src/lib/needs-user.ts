// ANOTHER APP NEEDS THE PERSON'S WORD (common-lib `needsUser`): what a
// refusal of that kind says, read by its shape. Contacts asks once before
// it resolves a nickname for Chat (../components/people-picker.tsx).

/**
 * The other app's sentence, and what one button hands back (`hop`). IN THE DOCK there is no hop (""): the dock
 * itself showed the question over this page and the call waited; the refusal comes when the person put the
 * question off ("Not now"), and asking again shows it again.
 */
export type Grant = { sentence: string; hop: string };

type Failure = { message?: unknown; code?: unknown; needs?: { app?: unknown; hop?: unknown } };

const NEEDS_USER = "needs-user: ";
export const grantOf = (error: unknown): Grant | undefined => {
    const e = error as Failure | null;
    if (!e || typeof e.message !== "string") return undefined;
    const hop = e.needs && typeof e.needs.hop === "string" ? e.needs.hop : "";
    // (In the dock the refusal names no hop: the person was asked on the spot and did not answer.)
    if (!hop && !e.message.startsWith(NEEDS_USER)) return undefined;
    // `needs-user: <app> <id>: <the app's sentence>`: only the sentence is shown.
    const at = e.message.indexOf(": ", NEEDS_USER.length);
    return { sentence: at < 0 ? e.message : e.message.slice(at + 2), hop };
};
