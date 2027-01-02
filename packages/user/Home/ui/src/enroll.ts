// A NEW ACCOUNT, BEGUN BY THE HOST'S SIGN-UP APP FOR A VISITOR: what that app's frame asks of the dock, and what the
// dock answers. Four requests, each with one port for its one answer:
//
//   enroll { name, request, resume }   A passkey, a vault and the keys are to be made for the new name. The dock keeps
//                                      a record of the request in this tab, has its supervisor's frame leave a note
//                                      for the network's sign-in page (the note names the app that asked), and sends
//                                      the tab there; that page has the vault's page make them and sends the tab
//                                      back to the app's place (`resume`).
//                                      ANSWERED ONLY WHERE IT IS REFUSED: where the round begins the tab leaves.
//   enrollment                         What became of it: nothing (`none`); a vault was made, with the new account's
//                                      two public keys (`made`); or the round ended: the cause and its words
//                                      (`cancelled`, said once; in nearly every end no vault was made). AFTER
//                                      `activate` WAS TAKEN FOR THE ROUND (the chain's record of the name is read
//                                      only then): `sent` while it does not hold the two keys, `active` once it
//                                      does; `made` with `words` where the sign-in page says that the first transaction
//                                      was not applied; `cancelled` where that page ended the round (`other-keys`).
//   activate { request, method, data } The new account's FIRST TRANSACTION is to be signed and sent by the network's
//                                      sign-in page, with one action of the asking app's own service in it: `method`,
//                                      and `data`, its packed arguments (Supervisor ui sign-in/activation-tx.ts).
//                                      `request`: the value the app gave `enroll` for the round. The dock marks the
//                                      tab's record (`begun`), has its supervisor's frame leave a note for that
//                                      page, and sends the tab there, to come back to the round's place.
//                                      ANSWERED ONLY WHERE IT IS REFUSED: where it begins the tab leaves.
//   submit-signed { signed }           The app's ONE signed transaction for the new account, sent through the
//                                      supervisor's frame with nobody asked. Only for a visitor: a signed-in frame's
//                                      goes on to the desk of that road as it came (proved-send.ts `proofDesk`).
//
// WHO MAY ASK: the frame of the ONE app the host names as its sign-up app, while it is the app in front, and only
// while nobody is signed in. WHICH APP THAT IS the dock asks its supervisor's frame each time (`dock/sign-up-app`:
// the host's own word, which that frame reads); it is never a frame's word and never written here. That it could not
// be asked is never "the host names none".
//
// NOTHING IS READ BUT WHEN A FRAME ASKS: no clock runs here, and nothing is asked again by itself. What became of a
// round is asked of the supervisor's frame each time (`dock/enrollment`): it alone sees what the sign-in page kept of
// the round, and the chain's record of the name. (But for why a round ended, which that frame says once: where
// the app was not told then, the cause waits with the tab's record, and is said from there: `keepEnded`.)
//
// THE TAB'S RECORD (`ROUND_KEY`) is a record of a request and no permission: the app, the name, the app's own value
// for the round (`request`, as text: the tab's store holds text), the place to come back to, and the round's word,
// which names the supervisor's note and its outcome. NO KEY IS IN IT: the two public keys are asked for each time
// and cross only as bytes on ports.
//
// Nothing here touches the page: what it needs is handed in, so that it is tested without a browser.
import { isAccountName } from "../../../../shared-ui/lib/account-form.ts";
import { actionMethod } from "../../../Supervisor/ui/src/method-number";
import type { HostFrame } from "./carry";
import { address, isApp, isRoute } from "./desk";
import { fromHex, toHex } from "./hex";
import { type Keeper, withoutFragment } from "./kept-fragment";
import { activateAddress, enrollAddress } from "./key-round";
import { NOT_SENT, readProof } from "./proved-send";

/** Why a round ended: the supervisor's frame's words for it (Supervisor ui enroll-note.ts, host/enroll.ts). In nearly every end no vault was made; `other-keys`, and some ends of `not-made`, are of a round that made one (`SAID`). */
const CAUSES = ["taken", "held", "not-read", "no-secret", "not-made", "kept-apart", "other-keys"] as const;
export type Cause = (typeof CAUSES)[number];
const isCause = (cause: unknown): cause is Cause => CAUSES.includes(cause as Cause);

/**
 * EVERY SENTENCE THE APP IS GIVEN HERE, and through it a person: one table.
 *
 * `refused`: by the refusal's code. (`signed-in` names who is signed in. `bad-name` repeats the name only where it
 * can be shown as it was given: `shown`. `not-sent` is the one sentence of the road a signed transaction takes,
 * proved-send.ts.) `not-read` IS ONE CODE WITH FOUR ROWS: the app is given `not-read` with each (`codeOf`), and the
 * sentence of the row the desk names.
 *   not-read                the network has not said yet who is signed in; or the supervisor's frame, asked which
 *                           app the host names or asked to begin, gave nothing that is an answer (or, for the app,
 *                           what is no app's name). Asking again is the way on. ("Checked" is loose for a begin that
 *                           was not answered: nothing was checked there.)
 *   not-read-no-advice      the supervisor's frame says that the host was not asked which app it names; or what
 *                           became of a round was not said. Asking again mends some ends of these (the host's
 *                           service, or the node, did not answer this time) and not others (a host with no sign-up
 *                           service; this browser's session for the new passkey has run out). The desk cannot tell
 *                           them apart, so no advice is given.
 *   not-read-not-saved      the tab's store did not keep the round's record, or the supervisor's frame says that
 *                           its note was not left. The host was asked which app it names and nothing else of the
 *                           network. The tab has not left, so no passkey was asked for.
 *   not-read-not-kept       `activate`'s row of the same end: the tab's store did not keep the record's mark, or the
 *                           supervisor's frame says that nothing stood against its note but the note's write, which
 *                           failed. The host was asked which app it names and nothing else of the network, and the
 *                           tab has not left. (A passkey was made for the round before: the row says nothing of one.)
 * `no-enrollment`, `bad-method`, `bad-data` are `activate`'s own.
 *   no-enrollment           the tab's record is none, another app's, one whose cause waits to be said, or one of
 *                           another request value than the app hands in; or the supervisor's frame says that it
 *                           leaves no note: it keeps no outcome that says a vault was made for the round's word, its
 *                           name and the app. THAT IS ALSO SO OF A ROUND WHOSE VAULT WAS MADE, in each end that
 *                           `other-keys` or `not-made` is said of such a round in (below): the sentence, which says
 *                           that no account was made for the request, is then said of one a vault was made for.
 *
 * `cancelled`: by why the round ended, for the new name.
 *   taken                   in the dock's own words: the vault's page was told by the chain that the name is an
 *                           account's (Vault ui passkey/page.ts `create`), and what a person can do next is said.
 *   held                    in the words the vault's page has for it (there).
 *   not-read                in the dock's own words, as `taken` is: the vault's page asked the chain whether the name
 *                           is an account's and was not told, before the device was asked for a passkey (there).
 *   no-secret               in the vault's own words too (Vault ui passkey/passkey.ts `createPasskey`). The passkey
 *                           the device made stays on the device and opens nothing: no vault was made with it.
 *   not-made                one sentence for every end it stands for: the person gave the passkey up; the network
 *                           cannot check a new account's key, or did not answer the vault's page that asked it; the
 *                           making failed; the tab came back with no outcome; the new passkey's session could not be
 *                           made, or what came back of it was not whole and this round's (its two keys, the round's
 *                           app), where the passkey and a vault that is not yet an account's are left in this
 *                           browser; or A LATER ROUND TOOK THE PLACE OF THIS ROUND'S OUTCOME (any name's, once it
 *                           has an outcome of its own; this name's, once the sign-in page took its note: Supervisor
 *                           ui enroll-note.ts). In that last end this round's vault WAS made, and its account may
 *                           exist by now: the sentence is then said of a setting up that was completed, and what
 *                           it made stands unless the later round made it anew for the name.
 *   kept-apart              one sentence for the one place it is said (Supervisor ui host/enroll.ts): nobody took the
 *                           frame's note, and the frame's storage has no mark of a page of its origin. Nothing was
 *                           made. NO ADVICE IS GIVEN: the frame cannot tell a browser that keeps a frame's storage
 *                           apart from a sign-in page that never came to take the note, and asking again mends the
 *                           second and not the first.
 *   other-keys              said only of a round that DID make a vault (`not-made` is said of some such too, above):
 *                           the sign-in page ended it at the new account's first transaction, because the chain
 *                           holds a record of the name's keys that is not the passkey's two, each the first of
 *                           its kind (Supervisor ui sign-in/activate-round.ts).
 */
export const SAID = {
    refused: {
        "not-sign-up-app": "Only this network's sign-up app can make a new account here.",
        "no-sign-up-app": "No sign-up app is set up here.",
        "signed-in": (account: string) => `You are signed in as ${account}. Sign out to make a new account.`,
        "not-in-front": "This app is not the one in front.",
        "bad-name": (name: string | undefined) => (name === undefined ? "That is not an account name." : `${name} is not an account name.`),
        "bad-request": "The request value is 16 to 128 bytes.",
        "bad-resume": "That is not a path of this app.",
        busy: "A new account is already being set up in this tab.",
        "not-read": "That could not be checked just now. Try again.",
        "not-read-no-advice": "That could not be checked just now.",
        "not-read-not-saved": "This browser could not save what a new account needs. No passkey was made.",
        "sign-in": "Sign in to send this transaction.",
        "not-made": "No new account is ready in this tab.",
        "bad-transaction": "That is not one signed transaction with one action of this app.",
        "on-its-way": "A transaction of this app is already on its way.",
        "in-a-block": "The network already has this new account's request.",
        "not-sent": NOT_SENT,
        "no-answer": "The outcome is not known. The network may still have taken it.",
        "not-read-not-kept": "This browser could not save what a new account needs.",
        "no-enrollment": "No new account was made for that request in this tab.",
        "bad-method": "That is not the name of an action.",
        "bad-data": "The action's arguments are at most 1024 bytes.",
    },
    cancelled: {
        taken: (name: string) => `${name} is already taken. Choose another name.`,
        held: (name: string) => `This browser already has a vault for ${name}.`,
        "not-read": (name: string) => `${name} could not be checked with the network. No passkey was made. Try again.`,
        "no-secret": () => "This device made a passkey, but it can't produce the secret this network derives your keys from.",
        "not-made": (name: string) => `Setting up a passkey for ${name} was not completed.`,
        "kept-apart": (name: string) => `${name} was not set up in this browser.`,
        "other-keys": (name: string) => `${name} is held by other keys and cannot be finished in this browser.`,
    } satisfies Record<Cause, (name: string) => string>,
} as const;

/** The codes `enroll` and `enrollment` are refused with, those `activate` is, and those a visitor's `submit-signed` is. */
export type EnrollWhy = "not-sign-up-app" | "no-sign-up-app" | "signed-in" | "not-in-front" | "bad-name" | "bad-request" | "bad-resume" | "busy" | "not-read";
export type ActivateWhy = "not-sign-up-app" | "no-sign-up-app" | "signed-in" | "not-in-front" | "bad-request" | "bad-method" | "bad-data" | "busy" | "not-read" | "no-enrollment";
export type SendWhy = "not-in-front" | "sign-in" | "not-read" | "not-made" | "bad-transaction" | "on-its-way" | "in-a-block" | "not-sent" | "no-answer";
/** `not-read`'s three further rows of the table. A ROW'S NAME IS NO CODE: the app is given `not-read` with each of them. */
type NotReadRow = "not-read-no-advice" | "not-read-not-saved" | "not-read-not-kept";
/** The code the app is given with a row's sentence. */
const codeOf = <Why extends string>(row: Why | NotReadRow): Why | "not-read" => (row === "not-read-no-advice" || row === "not-read-not-saved" || row === "not-read-not-kept" ? "not-read" : row);

export type Refused = { ok: false; why: EnrollWhy | ActivateWhy; words: string };
/**
 * What `enrollment` is answered. `cause`: why the round ended (in nearly every end no vault was made; where one was:
 * `SAID`, the rows `not-made` and `other-keys`), for the app; `words`: its sentence, for the person. A CAUSE IS NOT A
 * REFUSAL'S `why`: `not-read` and `not-made` name refusals too, and stand for other things there. `made` WITH `words`:
 * the new account's first transaction was begun and not applied, in the sign-in page's words for it; said with one
 * answer (with a later one too only where the tab did not keep the write that lets them go: `enrollment`).
 */
export type Enrollment =
    | { state: "none" }
    | { state: "made"; name: string; request: Uint8Array; owner: Uint8Array; active: Uint8Array; words?: string }
    | { state: "sent" | "active"; name: string; request: Uint8Array; owner: Uint8Array; active: Uint8Array }
    | { state: "cancelled"; name: string; request: Uint8Array; cause: Cause; words: string };
/** What a visitor's `submit-signed` is answered: the node's answer as the supervisor's frame gave it, or a refusal with its code. */
export type Sent = { status: number; applied?: boolean; error?: string } | { status: 0; applied: false; why: SendWhy; error: string };

/** The app's own value for a round: 16 to 128 bytes. */
const REQUEST_MIN = 16;
const REQUEST_MAX = 128;
/** The most of the place to come back to. */
const RESUME_MAX = 512;
/** A round's word: 16 random bytes, written as text (the supervisor's frame takes a word of 32 small hex letters). */
const WORD_BYTES = 16;
/** A name that was refused, where it can be repeated as it was given: a short text of plain letters. Anything else a frame handed in is not said back. */
const shown = (name: unknown): string | undefined => (typeof name === "string" && /^[!-~]{1,32}$/.test(name) ? name : undefined);

/** Where the tab keeps the round's record. Filed by network (by-network.ts): the keeper handed in is the dock's door for this tab. */
export const ROUND_KEY = "psibase-home-enroll";
/**
 * THE RECORD. `request`: the app's value, as text (hex.ts). `resume`: the app's place, WITHOUT ITS FRAGMENT (a place's
 * fragment has one keeper, kept-fragment.ts). `inBlock`: one was applied for this round's new account, so no further
 * signed transaction goes: this round's was answered "in a block", or the supervisor's frame said that the chain's
 * record of the name holds the two keys as one was asked to be sent. It is not said to the app. `ended`: the
 * supervisor's frame said that the round ended and why, and the app was not told then (a signed transaction
 * was asked for, or the app was not in front as the frame's word came); the frame says that once, so the cause waits
 * here for the app's `enrollment`. `begun`: THE MARK that `activate` was taken for the round, written before the
 * frame is asked to leave its note and before the tab leaves. While it stands the frame is asked what became of the
 * round WITH it (`dock/enrollment`, `begun`), and only then reads the chain. It goes where the frame says that the
 * first transaction was not applied (`made` with words), in the write that takes those words in; or with the record.
 * `words`: those words, which the frame says once, waiting here for the app's `enrollment` as a cause does.
 */
type Round = { app: string; name: string; request: string; resume: string; word: string; inBlock?: true; ended?: Cause; begun?: true; words?: string };

const roundOf = (tab: Keeper): Round | undefined => {
    try {
        const kept = JSON.parse(tab.getItem(ROUND_KEY) ?? "null") as Partial<Round> | null;
        if (!kept || typeof kept.app !== "string" || typeof kept.name !== "string" || typeof kept.request !== "string" || typeof kept.resume !== "string" || typeof kept.word !== "string") return undefined;
        // (The value is read as the bytes it was: a text that is not such bytes is no record.)
        const request = fromHex(kept.request);
        if (request.length < REQUEST_MIN || request.length > REQUEST_MAX) return undefined;
        return {
            app: kept.app,
            name: kept.name,
            request: kept.request,
            resume: kept.resume,
            word: kept.word,
            ...(kept.inBlock === true ? { inBlock: true } : {}),
            ...(isCause(kept.ended) ? { ended: kept.ended } : {}),
            ...(kept.begun === true ? { begun: true } : {}),
            ...(typeof kept.words === "string" ? { words: kept.words } : {}),
        };
    } catch {
        return undefined;
    }
};

/** Keeps `round` as the tab's record, in the room of whatever was there. False: THE TAB DID NOT KEEP IT (read back: a store may take nothing and say nothing). */
const keepRound = (tab: Keeper, round: Round): boolean => {
    try {
        tab.setItem(ROUND_KEY, JSON.stringify(round));
        return roundOf(tab)?.word === round.word;
    } catch {
        return false;
    }
};

const dropRound = (tab: Keeper): void => {
    try {
        tab.removeItem(ROUND_KEY);
    } catch {
        // No such store: nothing was kept.
    }
};

/**
 * What became of a round, as the supervisor's frame says it. `not-read`: it could not be asked, or what it said is
 * none of the others. `none`: a frame's word that there is no such round. (The supervisor's frame has no such answer
 * of its own: Supervisor ui host/enroll.ts. The desk takes it where a frame gives it, and the record goes.)
 * `made` with `words`: the new account's first transaction was not applied, and what that was said in. `sent`: it
 * was begun, and the chain's record of the name does not hold the two keys.
 */
type Became =
    | { is: "none" }
    | { is: "not-read" }
    | { is: "cancelled"; cause: Cause }
    | { is: "made"; owner: Uint8Array; active: Uint8Array; words?: string }
    | { is: "sent" | "active"; owner: Uint8Array; active: Uint8Array };

/** The most of an action's packed arguments that `activate` takes. */
const DATA_MAX = 1024;
/**
 * Whether `method` names an action, BY THE RULE THE FIRST TRANSACTION'S SENDER NUMBERS ONE WITH (Supervisor ui
 * method-number.ts `actionMethod`, over the format library's; sign-in/activation-tx.ts calls it for the app's
 * action): what that sender would refuse after the tab has left is refused here, before it leaves.
 */
const isMethod = (method: unknown): method is string => {
    if (typeof method !== "string") return false;
    try {
        actionMethod(method);
        return true;
    } catch {
        return false;
    }
};

/**
 * THE DESK, with what it needs handed in. `receive`: a message of an app's frame, which the page has matched to the
 * frame's own window and the app's own origin (main.ts); true where it is taken here. `shown`: the page is shown
 * again as it was while it was leaving (Back, in a browser that kept the page).
 */
export const enrollDesk = (hands: {
    /** Who is signed in. null: nobody; undefined: the network has not said yet (arrive.ts `knownWho`). */
    who(): string | null | undefined;
    /** This tab's store, by network (kept.ts `kept.tab`). */
    tab: Keeper;
    /** Whether `name` can be an account's name at all, by the chain's own rule (arrive.ts `mayBeAccount`). */
    mayBeAccount(name: string): boolean;
    /** The supervisor's origin: the sign-in page is its. */
    origin: string;
    /** The page's one frame of the supervisor's host (carry.ts `oneHostFrame`): for a visitor it is made when this first asks for it. */
    frame(): Pick<HostFrame, "ask">;
    /** Random bytes, as many as asked for. */
    random(bytes: number): Uint8Array;
    /** The place to give the sign-in page for the way back to `there` of the dock: `there` without its fragment, the fragment kept in the tab for the way back (kept-fragment.ts `placeForRound`). */
    place(there: string): string;
    /** The tab's address now: its path, its query and its fragment. */
    here(): string;
    /** The tab is taken to `address`. */
    go(address: string): void;
    /** The signed bytes are handed to the supervisor's frame for `app` (proved-send.ts `forwardProof`, which says when `alive` is asked). NO PERSON IS NAMED WITH THEM HERE: there is none. */
    send(app: string, bytes: Uint8Array, alive: (at: "send" | "answer") => boolean, signal: AbortSignal, person?: string): Promise<{ status: number; applied?: boolean; error?: string }>;
    /** This page is not loaded anew by itself while `signal` lives (worker-updates.ts `deferAutomaticReload`). */
    hold(signal: AbortSignal): void;
}): { receive(event: MessageEvent, app: string, inFront: () => boolean): boolean; shown(): void } => {
    /** An `enroll` or an `activate` was taken and the tab has not left yet. */
    let leaving = false;
    /** This tab's signed transaction is on its way. */
    let sending = false;

    /** One question of the supervisor's frame. Undefined: it could not be put, or the frame answered nothing that is an answer. */
    const ask = async (message: object): Promise<Record<string, unknown> | undefined> => {
        try {
            const said = await hands.frame().ask(message);
            return typeof said === "object" && said !== null ? (said as Record<string, unknown>) : undefined;
        } catch {
            return undefined;
        }
    };

    /** WHAT STANDS AGAINST A FRAME'S ASKING, by what the dock knows itself: who is signed in, and which app is in front. */
    const standing = (inFront: () => boolean): "not-read" | "signed-in" | "not-in-front" | undefined => {
        const who = hands.who();
        return who === undefined ? "not-read" : who !== null ? "signed-in" : inFront() ? undefined : "not-in-front";
    };

    /**
     * WHO MAY ASK (the head of this file), for the four requests alike. Undefined: this frame may. The supervisor's
     * frame is asked ONLY FOR A FRAME IN FRONT WITH NOBODY SIGNED IN (a visitor's dock makes that frame for the first
     * such asking); and since its answer is waited for, who is signed in and what is in front are looked at again.
     */
    const gate = async (app: string, inFront: () => boolean): Promise<"not-read" | "not-read-no-advice" | "signed-in" | "not-in-front" | "no-sign-up-app" | "not-sign-up-app" | undefined> => {
        const before = standing(inFront);
        if (before) return before;
        const said = await ask({ type: "dock/sign-up-app" });
        const after = standing(inFront);
        if (after) return after;
        // (`asked` is the frame's plain word that the host was asked. Anything else is "could not be asked": the
        // frame's plain word that it was NOT (`false`) in the row without advice, whatever else in the row with it.)
        if (said?.asked === false) return "not-read-no-advice";
        if (said?.asked !== true) return "not-read";
        if (said.app === null) return "no-sign-up-app";
        if (!isApp(said.app)) return "not-read";
        return said.app === app ? undefined : "not-sign-up-app";
    };

    /** A refusal, by its row of the table: the row's code and its sentence. */
    const refused = (row: Exclude<EnrollWhy | ActivateWhy, "bad-name"> | NotReadRow): Refused => ({ ok: false, why: codeOf(row), words: row === "signed-in" ? SAID.refused[row](hands.who() ?? "") : SAID.refused[row] });
    const unsent = (row: SendWhy | "not-read-no-advice"): Sent => ({ status: 0, applied: false, why: codeOf(row), error: SAID.refused[row] });

    /**
     * What became of `round`, asked of the supervisor's frame. THE RECORD'S MARK IS SAID WITH THE QUESTION (`begun`):
     * the frame reads the chain's record of the name only for a round it is told was begun, and answers `sent` or
     * `active` only then. A `made` whose `words` are there and are no text is no answer.
     */
    const became = async (round: Round): Promise<Became> => {
        const said = await ask({ type: "dock/enrollment", word: round.word, name: round.name, ...(round.begun ? { begun: true } : {}) });
        if (said?.is === "none") return { is: "none" };
        if (said?.is === "cancelled" && isCause(said.cause)) return { is: "cancelled", cause: said.cause };
        if (!(said?.owner instanceof Uint8Array) || !(said.active instanceof Uint8Array)) return { is: "not-read" };
        const keys = { owner: said.owner, active: said.active };
        if (said.is === "made" && said.words === undefined) return { is: "made", ...keys };
        if (said.is === "made" && typeof said.words === "string") return { is: "made", ...keys, words: said.words };
        if (said.is === "sent" || said.is === "active") return { is: said.is, ...keys };
        return { is: "not-read" };
    };

    /**
     * THE FRAME SAYS ONCE WHY A ROUND ENDED: it ends the outcome as it answers, and a later asking is told
     * only `not-made`. So the cause is kept with the round's record AS THE FRAME'S WORD COMES, before who is
     * signed in and what is in front are looked at again: an app that is not in front by then is refused, and its
     * next `enrollment` is told the cause from the record. Only on the record of this round (another's by now, or
     * none: nothing is touched).
     */
    const keepEnded = (round: Round, said: Became): void => {
        if (said.is !== "cancelled") return;
        const kept = roundOf(hands.tab);
        if (kept?.word === round.word) keepRound(hands.tab, { ...kept, ended: said.cause });
    };

    /**
     * THE FRAME SAYS ONCE, TOO, IN WHAT WORDS THE FIRST TRANSACTION WAS NOT APPLIED (`made` with words: it takes them
     * off its outcome as it answers). So they are kept with the round's record as the frame's word comes, as a cause
     * is, AND THE RECORD'S MARK GOES IN THAT SAME WRITE: the round is as it was before `activate`, and the frame is
     * asked about it without the mark from now on. Only on the record of this round. WHERE THE TAB DOES NOT KEEP THAT
     * WRITE the mark stands and no words wait: the frame is asked with the mark again, and reads the chain.
     */
    const keepWords = (round: Round, said: Became): void => {
        if (said.is !== "made" || said.words === undefined) return;
        const kept = roundOf(hands.tab);
        if (kept?.word !== round.word) return;
        const { begun: _mark, ...rest } = kept;
        keepRound(hands.tab, { ...rest, words: said.words });
    };

    const enroll = async (app: string, asked: { name?: unknown; request?: unknown; resume?: unknown }, inFront: () => boolean): Promise<Refused | undefined> => {
        const no = await gate(app, inFront);
        if (no) return refused(no);
        const { name, request, resume } = asked;
        // THE NEW NAME IS AN ACCOUNT'S, NOT AN APP'S: the tree's one rule for an account's name (`isAccountName`: it
        // may begin with a digit, which an app's name may not), and the chain's own rule for its number.
        if (typeof name !== "string" || !isAccountName(name) || !hands.mayBeAccount(name)) return { ok: false, why: "bad-name", words: SAID.refused["bad-name"](shown(name)) };
        if (!(request instanceof Uint8Array) || request.length < REQUEST_MIN || request.length > REQUEST_MAX) return refused("bad-request");
        if (!isRoute(resume) || resume.length > RESUME_MAX) return refused("bad-resume");
        // ONE ROUND AT A TIME IN THIS TAB: not while an `enroll` taken here has not left, and not while this tab's
        // signed transaction is on its way (the round it belongs to is not replaced under it).
        // A SECOND TAB IS NOT HELD BY THIS: its record and its desk are its own, so it can begin a round for the same
        // name meanwhile, and the vault's page then makes the name's unfinished vault anew, with another passkey and
        // other keys than the ones the first tab's transaction names.
        if (leaving || sending) return refused("busy");
        leaving = true;
        const word = toHex(hands.random(WORD_BYTES));
        if (!keepRound(hands.tab, { app, name, request: toHex(request), resume: withoutFragment(resume).place, word })) {
            leaving = false;
            return refused("not-read-not-saved");
        }
        // THE PLACE TO COME BACK TO, the app's at `resume`, is given WITHOUT ITS FRAGMENT to the frame and in the
        // sign-in page's address (an address is sent to the host); the fragment is kept in the tab and put back when
        // the tab is there again (kept-fragment.ts).
        const place = hands.place(address(app, resume));
        // (And the app that asks, which the gate found to be the host's sign-up app, in front: the frame's note names
        // the app the round is begun for.)
        const began = await ask({ type: "dock/enroll-begin", word, name, path: place, app });
        const now = standing(inFront);
        if (began?.ok !== true || now) {
            dropRound(hands.tab);
            leaving = false;
            // (The frame's plain word that its note was NOT left, `false`: nothing was saved there. Anything else is
            // no answer to the begin.)
            return refused(now ?? (began?.ok === false ? "not-read-not-saved" : "not-read"));
        }
        hands.go(enrollAddress(hands.origin, place, word, name));
        return undefined;
    };

    /**
     * `activate`: THE NEW ACCOUNT'S FIRST TRANSACTION IS BEGUN, only where ALL of this holds, looked at in this order;
     * else refused in words, and the tab stays.
     *   who may ask (`gate`);
     *   `request` is bytes, 16 to 128; `method` names an action (`isMethod`); `data` is bytes, at most 1024;
     *   no `enroll` and no `activate` taken here is still leaving, and none of this tab's signed transactions is on
     *   its way (`busy`);
     *   the tab's record is a round of this app for that very `request`, with no cause waiting to be said.
     * THE SUPERVISOR'S FRAME BOUNDS NEITHER `method` NOR `data` (Supervisor ui host/enroll.ts `activateBegin` takes
     * any text and any bytes, and this desk is its one asker): what is refused above is the bound.
     * A ROUND WHOSE RECORD HAS THE MARK ALREADY IS TAKEN AGAIN: the sign-in page reads the chain's record of the name
     * before it has anything signed, and has nothing signed where that record holds the two keys.
     */
    const activate = async (app: string, asked: { request?: unknown; method?: unknown; data?: unknown }, inFront: () => boolean): Promise<Refused | undefined> => {
        const no = await gate(app, inFront);
        if (no) return refused(no);
        const { request, method, data } = asked;
        if (!(request instanceof Uint8Array) || request.length < REQUEST_MIN || request.length > REQUEST_MAX) return refused("bad-request");
        if (!isMethod(method)) return refused("bad-method");
        if (!(data instanceof Uint8Array) || data.length > DATA_MAX) return refused("bad-data");
        if (leaving || sending) return refused("busy");
        const round = roundOf(hands.tab);
        if (!round || round.app !== app || round.ended || round.request !== toHex(request)) return refused("no-enrollment");
        leaving = true;
        // THE MARK IS WRITTEN BEFORE THE FRAME IS ASKED AND BEFORE THE TAB LEAVES, AND READ BACK (a store may take
        // nothing and say nothing): from the moment a note can be taken, what became of the round is asked with the
        // mark. (Words of an earlier try that still wait here are of that try: they go with this write.)
        const { words: _earlier, ...rest } = round;
        keepRound(hands.tab, { ...rest, begun: true });
        if (roundOf(hands.tab)?.begun !== true) {
            leaving = false;
            return refused("not-read-not-kept");
        }
        // THE PLACE TO COME BACK TO IS THE ROUND'S (`resume`, which the record keeps without a fragment). WHERE THE
        // TAB IS AT THAT PLACE NOW, the fragment its address has now is kept for the way back, as at `enroll`
        // (kept-fragment.ts): an app that keeps what it needs in its fragment finds it there again. Anywhere else
        // the place is kept with none. THE FRAGMENT GOES TO THAT KEEPER ALONE: the frame's question and the sign-in
        // page's address have the place without it.
        const there = address(app, round.resume);
        const here = hands.here();
        const place = hands.place(withoutFragment(here).place === there ? here : there);
        const began = await ask({ type: "dock/activate-begin", word: round.word, name: round.name, path: place, app, method, data });
        const now = standing(inFront);
        if (began?.ok !== true || now) {
            // (THE TAB DOES NOT LEAVE: the record is put back as it was read, on the record of this round only. A mark
            // that stood before stands.)
            if (roundOf(hands.tab)?.word === round.word) keepRound(hands.tab, round);
            leaving = false;
            // (The frame's plain word that it left no note, `false`: with its word that the note's write alone
            // failed, `unsaved`, the browser kept nothing; without it, the frame keeps no outcome that says a vault
            // was made for this round and this app. Anything else is no answer to the begin.)
            return refused(now ?? (began?.ok === false ? (began.unsaved === true ? "not-read-not-kept" : "no-enrollment") : "not-read"));
        }
        hands.go(activateAddress(hands.origin, place, round.word, round.name, app, method, data));
        return undefined;
    };

    const enrollment = async (app: string, inFront: () => boolean): Promise<Enrollment | Refused> => {
        const no = await gate(app, inFront);
        // (Somebody is signed in: no round is open for them here.)
        if (no === "signed-in") return { state: "none" };
        if (no) return refused(no);
        // (AN `enroll` TAKEN HERE HAS NOT LEFT YET: the frame is not asked what became of a round the sign-in page
        // has not seen. It would find its note untaken, and take it back. The same answer while an `activate` taken
        // here has not left.)
        if (leaving) return refused("busy");
        const round = roundOf(hands.tab);
        if (!round || round.app !== app) return { state: "none" };
        const request = fromHex(round.request);
        const cancelled = (cause: Cause): Enrollment => {
            // (SAID ONCE: the record goes with it, and the next asking is answered `none`.)
            dropRound(hands.tab);
            return { state: "cancelled", name: round.name, request, cause, words: SAID.cancelled[cause](round.name) };
        };
        if (round.ended) return cancelled(round.ended);
        const said = await became(round);
        keepEnded(round, said);
        keepWords(round, said);
        const now = standing(inFront);
        if (now === "signed-in") return { state: "none" };
        if (now) return refused(now);
        if (leaving) return refused("busy");
        // (The record is another round's by now, or gone: nothing is said of this one, and nothing of the record is touched.)
        const kept = roundOf(hands.tab);
        if (kept?.word !== round.word) return { state: "none" };
        if (said.is === "not-read") return refused("not-read-no-advice");
        if (said.is === "none") {
            // (The frame's word that there is no such round.)
            dropRound(hands.tab);
            return { state: "none" };
        }
        if (said.is === "cancelled") return cancelled(said.cause);
        const keys = { name: round.name, request, owner: said.owner, active: said.active };
        // (`sent`, `active`: what the chain's record of the name says now. Nothing else is done for either here: the state is said as often as it is asked.)
        if (said.is !== "made") return { state: said.is, ...keys };
        // THE WORDS OF A FIRST TRANSACTION THAT WAS NOT APPLIED ARE SAID ONCE: those the frame says now, or those
        // that waited with the record (the app was not told when the frame said them). They go from the record
        // with the answer. (Where the tab did not keep them, the frame's are said from here all the same. WHERE THE
        // TAB DOES NOT KEEP THE WRITE THAT LETS THEM GO, they wait with the record still, and are said with the next
        // answer too.)
        const words = said.words ?? kept.words;
        if (words === undefined) return { state: "made", ...keys };
        const { words: _said, ...rest } = kept;
        keepRound(hands.tab, rest);
        return { state: "made", ...keys, words };
    };

    /**
     * A VISITOR'S `submit-signed`: sent only where ALL of this holds, looked at in this order; else refused in words.
     *   the network has said that nobody is signed in (while it has not said who is: `not-read`);
     *   the frame is in front;
     *   it is the host's sign-up app's (another app's, or where the host names none: `sign-in`, as any guest's);
     *   this tab holds that app's round, and a vault was made for it;
     *   FOR A ROUND WHOSE RECORD HAS THE MARK (`activate`; the frame reads the chain's record of the name for such a
     *   round alone): that record does not hold the new account's two keys (where it does: `in-a-block`, as for one
     *   that was answered so), and the first transaction is said to have failed (while the frame says `sent`:
     *   `not-made`. Where it says that it was not applied, `made` with words, the mark goes, the words wait for the
     *   app's `enrollment`, and this one is looked at further);
     *   the bytes are ONE signed transaction, of at most 16,384 bytes, with exactly ONE action, whose service is the
     *   asking app's own account (sender, method, arguments, claim and proof are the app's);
     *   none of this tab's is on its way;
     *   none was answered "in a block" for this round. (One the node refused, or one whose answer never came, may be
     *   sent again.)
     * NOBODY IS ASKED AND NO TRUST IS KEPT: there is no person; the host's naming of the app stands in their place.
     */
    const submit = async (app: string, signed: unknown, inFront: () => boolean): Promise<Sent> => {
        const of = (no: NonNullable<Awaited<ReturnType<typeof gate>>>): Sent => unsent(no === "signed-in" ? "not-in-front" : no === "not-sign-up-app" || no === "no-sign-up-app" ? "sign-in" : no);
        const no = await gate(app, inFront);
        if (no) return of(no);
        const round = leaving ? undefined : roundOf(hands.tab);
        if (!round || round.app !== app || round.ended) return unsent("not-made");
        const said = await became(round);
        // (Why the round ended is kept with the record, for the app's `enrollment`: `keepEnded`. So are the words
        // of a first transaction that was not applied: `keepWords`.)
        keepEnded(round, said);
        keepWords(round, said);
        const now = standing(inFront);
        if (now) return of(now);
        const kept = leaving ? undefined : roundOf(hands.tab);
        if (kept?.word !== round.word) return unsent("not-made");
        if (said.is === "not-read") return unsent("not-read-no-advice");
        if (said.is === "none") dropRound(hands.tab);
        if (said.is === "active") {
            // THE CHAIN'S RECORD OF THE NAME HOLDS THE NEW ACCOUNT'S TWO KEYS: one was applied for this new account,
            // and no further one goes. The app is told that, and not that no account is being made. It is what the
            // round's mark says where it is read (below), so the mark is written here too: should the frame say
            // `made` of this round again (a key of the account has changed since), a further one is refused still.
            keepRound(hands.tab, { ...kept, inBlock: true });
            return unsent("in-a-block");
        }
        if (said.is !== "made") return unsent("not-made");
        const actions = readProof(signed);
        if (!actions || actions.length !== 1 || actions[0].to !== app) return unsent("bad-transaction");
        if (sending) return unsent("on-its-way");
        if (kept.inBlock) return unsent("in-a-block");
        sending = true;
        const lifetime = new AbortController();
        hands.hold(lifetime.signal);
        try {
            // THE BYTES LEAVE THIS PAGE ONLY WHILE NOBODY IS SIGNED IN AND THE APP IS IN FRONT. WHAT THE FRAME THEN
            // ANSWERS IS TAKEN HOWEVER THINGS STAND BY THEN (the tab hidden, a panel or a question of the dock open,
            // somebody signed in): the transaction has left, the answer is about that one transaction, the round's
            // mark is written by it, and the app has no other place to learn what became of it.
            const result = await hands.send(app, signed as Uint8Array, (at) => at === "answer" || (hands.who() === null && inFront()), lifetime.signal);
            if (!result.status) return unsent(result.error === NOT_SENT ? "not-sent" : "no-answer");
            if (result.applied === true) {
                // (THE ROUND'S ONE MARK: its transaction is in a block. Only on the record of this round.)
                const still = roundOf(hands.tab);
                if (still?.word === round.word) keepRound(hands.tab, { ...still, inBlock: true });
            }
            return result;
        } finally {
            lifetime.abort();
            sending = false;
        }
    };

    return {
        receive(event, app, inFront) {
            const data = event.data as { dock?: unknown; type?: unknown; name?: unknown; request?: unknown; resume?: unknown; signed?: unknown; method?: unknown; data?: unknown } | null;
            if (data?.dock !== 1 || event.ports.length !== 1) return false;
            const [port] = event.ports;
            /** The one answer, on the one port. (`enroll` and `activate`, where one begins: none. The tab leaves.) */
            const answer = (work: Promise<Refused | Enrollment | Sent | undefined>): true => {
                void work.then((said) => (said === undefined ? undefined : port.postMessage(said))).finally(() => port.close());
                return true;
            };
            if (data.type === "enroll") return answer(enroll(app, data, inFront));
            if (data.type === "enrollment") return answer(enrollment(app, inFront));
            if (data.type === "activate") return answer(activate(app, data, inFront));
            // (NOT WHERE SOMEBODY IS SIGNED IN: that frame's message is not taken here. WHILE THE NETWORK HAS NOT SAID
            // WHO IS, nobody's transaction is sent, whoever they turn out to be: it is refused here as not read, with
            // that code, and the supervisor's frame is not asked.)
            if (data.type === "submit-signed" && typeof hands.who() !== "string") return answer(submit(app, data.signed, inFront));
            return false;
        },
        shown() {
            leaving = false;
        },
    };
};
