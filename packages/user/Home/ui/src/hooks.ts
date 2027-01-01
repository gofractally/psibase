// THE ONE CONTRACT between Home's page and whatever answers it for the apps' client plugins.
//
// Everything the dock shows of another app's state (the store's list, the keys that
// changed, the settings file, the roles, a caller's provider, the person's own profile) and everything it does there for the person
// (settle a changed key, write the settings) goes through a `HomeHooks` and through nothing else. There
// are two: `hooks-live.ts` (the plugins, through the dock's one supervisor) and `hooks-dummy.ts` (sample data in
// memory: a mock and the unit tests of a view). Which one a build has is the build's choice (`#hooks`); the page never
// asks which.
//
// WHAT IS READ IS WATCHED, NOT ASKED FOR. A `Watch` hands its answer when it has one and again whenever it changes;
// whoever opened it draws what it is handed and stops it when it no longer shows it. What the person does returns a
// `Receipt` and nothing to draw: the change shows because the watched answer changed.
//
// TYPES ONLY: nothing in this file runs.
import type { Carrier } from "./carry";
import type { Role } from "./roles-hooks";
import type { StoreCard } from "./store";

/** Why a watch has no answer, in words, and the person's way to ask again ("Try again"). Nothing asks again by itself. */
export interface Failure {
    reason: string;
    /** Opens the watch again: its next answer (or failure) is handed to the same `onItem`. */
    retry(): void;
}

/** One answer of something watched. */
export interface Live<T> {
    /** It includes what the person did and the network has not confirmed yet. */
    pending: boolean;
    /** Changes made elsewhere arrive by themselves. False: it is as of when it was opened (or of the last change heard here). */
    followed: boolean;
    /**
     * What is watched. Undefined with an `error`: it could not be read. UNDEFINED WITH NO `error`: what was handed
     * before holds no longer, and the answer now is on its way (nothing is concluded meanwhile).
     */
    data?: T;
    error?: Failure;
}

/** What became of something the person did. `refused`: the app's own words for why, where it gave some. */
export interface Receipt {
    state: "applied" | "needs-user" | "refused";
    refused?: string;
}

/** Something watched: `onItem` is handed each answer; the function returned stops it (nothing is handed after). */
export type Watch<T> = (onItem: (now: Live<T>) => void) => () => void;

/** A page of the store's list, and whether the list goes on. */
export type StoreList = { cards: StoreCard[]; more: boolean };
/** Somebody's key that is no longer the one this device last used: both keys as their fingerprints; `answer`: it is the account's own answer (it may be dismissed). */
export type ChangedKey = { account: string; app: string; was: string; now: string; answer: boolean };
/** `more`: there are more than are listed; `full`: the apps past what one app makes this device remember. */
export type ChangedKeys = { keys: ChangedKey[]; more: boolean; full: string[] };
/** The members of an account changed, as its auth service's plugin said: the block it is of, where it said one. */
export type MembersChange = { block?: number };
/**
 * What an account shows of itself in Profile, as much as the dock draws: the name it shows ("": it has given none),
 * the path of its picture on the Profiles app's site ("": it has no picture), and the block the picture was last seen
 * to change in (0: not seen to change; the path stays when the picture changes).
 */
export type Profile = { displayName: string; picture: string; pictureBlock: number };

// ---- acting in the background: which apps may, the supervisor's own record (Supervisor BACKGROUND-SEND.md, "For Home") ----
/** An app's page asks the person (`dock-background-ask`): the supervisor's number for the question, the app, and the app's reason in its own plain words (160 characters at most). */
export type BackgroundAsked = { kind: "dock-background-ask"; session: number; ask: number; app: string; reason: string };
/** That question is over (`dock-background-over`: the call it was asked in ended, or the page it was asked on is gone): it is taken down. */
export type BackgroundOver = { kind: "dock-background-over"; session: number; ask: number };
/** What the person did with a question. `undecided`: closed, nothing pressed (nothing is kept, and the app may ask again). */
export type BackgroundAnswer = "allow" | "not-now" | "undecided";
/** An app that asked: its switch, its reason when it asked, and when the switch last changed (ms). An app that never asked has no row. */
export type BackgroundRow = { app: string; on: boolean; reason: string; at: number };
/**
 * Why nothing changed. The supervisor's own words, and two of Home's: `no-answer` (no word came in time, or what came
 * was none) and `refused` (refused in a word Home does not know). NONE OF THEM IS SHOWN: Home says each in its own
 * plain words (background-core.ts `BACKGROUND_WORDS.why`).
 */
export type BackgroundWhy = "not-the-dock" | "not-signed-in" | "not-an-answer" | "too-soon" | "not-a-page" | "not-an-app" | "not-asked" | "unavailable" | "no-answer" | "refused";
/** The supervisor's word on an answer or on a switch that was turned. Refused: nothing changed. */
export type BackgroundSaid = { ok: true } | { ok: false; why: BackgroundWhy };
/**
 * An app submitted a transaction in the background (`dock-background-acted`): the supervisor's number for its host,
 * the app, when the network's answer was known (ms since 1970), the fuel it used (a whole number of the fuel token's
 * smallest unit, in digits; "": THE ANSWER DOES NOT SAY, and nothing is shown of fuel), whether
 * the network applied it, and the app's own plain words for what it did (120 characters at most; none to show: "").
 */
export type BackgroundActed = { kind: "dock-background-acted"; session: number; app: string; at: number; fuel: string; applied: boolean; words: string };

/**
 * WHAT HOME'S QUESTION, HOME'S SWITCHES AND HOME'S NOTICES ASK OF THE SUPERVISOR, each member one message of its
 * contract. Both sets of hooks answer them: the live ones through the frame of the supervisor's host that Home holds
 * (carry.ts), the dummy from its sample.
 */
export interface BackgroundHooks {
    /** Each question that comes and each that is over, as the supervisor says them. The function returned stops it. */
    backgroundAsks(onEvent: (event: BackgroundAsked | BackgroundOver) => void): () => void;
    /** `background-answer`, on the channel the question came on: what the person did, and how long the question had been in view (ms). */
    backgroundAnswer(of: Pick<BackgroundAsked, "session" | "ask">, answer: BackgroundAnswer, shown_ms: number): Promise<BackgroundSaid>;
    /**
     * `background-list`, live: the apps that asked, of who is signed in, in the supervisor's order; again after every
     * change (stopped: `background-unwatch`). Refused: a failure whose `reason` is the `BackgroundWhy`.
     */
    backgroundList: Watch<BackgroundRow[]>;
    /** `background-set`: the switch of an app that asked. */
    backgroundSet(app: string, on: boolean): Promise<BackgroundSaid>;
    /** Each transaction an app submits in the background, of who is signed in, as it is submitted; the function returned stops it. */
    backgroundActs(onEvent: (event: BackgroundActed) => void): () => void;
}

// ---- the record of what this browser sent: which apps may read it, the supervisor's own record (Supervisor SIGNED-LOG.md, "For Home") ----
/**
 * A page of an app that Home carries read the record, and the app has no line yet (`dock-signed-ask`): the number of
 * the supervisor's frame, its number for the question, and the app. NO TEXT OF THE APP'S COMES WITH IT: the question is
 * Home's own, whole.
 */
export type SignedAsked = { kind: "dock-signed-ask"; session: number; ask: number; app: string };
/** That question is over (`dock-signed-over`: its line was written, by whoever; or nobody answered it in time): it is taken down. */
export type SignedOver = { kind: "dock-signed-over"; session: number; ask: number };
/** What the person did with a question: `allow` (`signed-allow`), or `deny` (`signed-deny`: "Not now", and closed with nothing pressed). */
export type SignedAnswer = "allow" | "deny";
/** An app that asked: whether it may read the record, and when its line was written (ms). An app that never asked has no line. */
export type SignedLine = { app: string; allowed: boolean; at: number };
/**
 * Why nothing changed. The supervisor's own words, and three of Home's: `not-a-page` (the question is up no longer:
 * over, or the page it came on is gone), `no-answer` (no word came in time, or what came was none) and `refused`
 * (refused in a word Home does not know). NONE OF THEM IS SHOWN: Home says each in its own plain words
 * (signed-core.ts `SIGNED_WORDS.why`).
 */
export type SignedWhy = "not-the-dock" | "not-signed-in" | "not-this-app" | "not-a-line" | "too-soon" | "not-asked" | "unavailable" | "not-a-page" | "no-answer" | "refused";
/** The supervisor's word on an answer or on a switch that was turned. Refused: nothing changed. */
export type SignedSaid = { ok: true } | { ok: false; why: SignedWhy };
/**
 * A transaction applied as the account that this browser did not send, as the supervisor's record has it: the
 * transaction's id (64 hex digits, in small letters), the block the node named, and THE ROW'S PLACE in the record: when
 * this browser heard of it (`at`, ms) and the row's name (`name`, hex digits).
 */
export type SignedRow = { id: string; block: number; at: number; name: string };
/**
 * A transaction was applied as `account` that this browser did not send (`dock-signed-elsewhere`): the number of the
 * host that found it, the account, and the transaction with its row's place. One transaction a notice.
 */
export type SignedElsewhere = { kind: "dock-signed-elsewhere"; session: number; account: string } & SignedRow;
/**
 * What the supervisor answers when it is asked what the person was not told of (`signed-missed`): the transactions
 * applied as who is signed in, not sent from this browser, that Home has not said the person was shown; the newest
 * first, 50 at the most, and whether there are others (`more`). Or its refusal.
 */
export type SignedMissed = { ok: true; missed: SignedRow[]; more: boolean } | { ok: false; why: SignedWhy };

/**
 * WHAT HOME'S QUESTION, HOME'S SWITCHES AND HOME'S NOTICE ASK OF THE SUPERVISOR ABOUT THE RECORD OF WHAT THIS BROWSER
 * SENT, each member one message of its contract. Both sets of hooks answer them: the live ones through the frame of the
 * supervisor's host that Home holds (carry.ts), the dummy from its sample.
 */
export interface SignedHooks {
    /** Each question that comes and each that is over, as the supervisor says them. The function returned stops it. */
    signedAsks(onEvent: (event: SignedAsked | SignedOver) => void): () => void;
    /** `signed-allow` or `signed-deny`, on the channel the question came on: what the person did, and how long the question had been in view (ms). */
    signedAnswer(of: Pick<SignedAsked, "session" | "ask">, answer: SignedAnswer, shown_ms: number): Promise<SignedSaid>;
    /**
     * `signed-list`, live: the apps that have a line, of who is signed in, in the supervisor's order; again after every
     * change (stopped: `signed-unwatch`). Refused: a failure whose `reason` is the `SignedWhy`. A SUPERVISOR THAT KEEPS
     * NO SUCH LINES (its frame's hello names no `signed`) lists no app: no switch is shown for what it does not have.
     */
    signedList: Watch<SignedLine[]>;
    /** The switch of an app that has a line: `signed-allow` (on; `shown_ms`: how long its row had been in view) or `signed-deny` (off). */
    signedSet(app: string, allowed: boolean, shown_ms: number): Promise<SignedSaid>;
    /** Each transaction applied as who is signed in that this browser did not send, as the supervisor finds it; the function returned stops it. */
    signedElsewhere(onEvent: (event: SignedElsewhere) => void): () => void;
    /**
     * `signed-missed`: what was applied as who is signed in, not sent from this browser, that the person was not told
     * of (found while Home was closed, or posted to a page that was loaded again before they looked). ASKED ONCE for
     * an account that is entered, by whoever shows the notice; never again by itself. Never rejects. A supervisor that
     * has no such record lists nothing.
     */
    signedMissed(): Promise<SignedMissed>;
    /**
     * `signed-told`: THE PERSON HAS BEEN SHOWN these transactions (their ids; 64 at the most a call). The supervisor
     * lists them no more when it is asked what was missed. Never rejects; no word in time: `no-answer`.
     */
    signedTold(ids: readonly string[]): Promise<SignedSaid>;
}

// ---- erasing what this browser kept: the supervisor's frame does it, in its own storage (Supervisor host/erase-dock.ts) ----
/**
 * Why "Erased" is not said. The frame's own two words: `not-erased` (a part could not be emptied; the others are gone)
 * and `not-the-dock` (the word was not taken: nothing was erased). And three of Home's: `not-taken` (the frame has not
 * come up, or does not know the word: nothing was sent), `refused` (an answer that is none of these), and `interrupted`
 * (the frame said hello again while the erasing waited: its document was loaded anew, the one that was asked is gone,
 * and nobody knows what it erased). NONE OF THEM IS SHOWN: Home says each in its own plain words (erase-core.ts
 * `ERASE_WORDS.why`).
 */
export type ErasedWhy = "not-erased" | "not-the-dock" | "not-taken" | "refused" | "interrupted";
/** The frame's answer to the word. `ok`: all of it is gone. */
export type ErasedSaid = { ok: true } | { ok: false; why: ErasedWhy };

/**
 * WHAT HOME'S SETTINGS ASK OF THE SUPERVISOR TO ERASE WHAT THIS BROWSER KEPT (what the person and their apps saved on
 * this device, for every account): one word and its answer. Both sets of hooks answer: the live ones through the frame
 * of the supervisor's host that Home holds (carry.ts), the dummy from its sample.
 */
export interface EraseHooks {
    /**
     * WHETHER THE SUPERVISOR'S FRAME TAKES THE WORD, as its hello says. `onSaid` is handed it when it is known (at
     * once, where it is by now) and NOTHING UNTIL THEN: a frame that has not come up has not said. The function
     * returned stops it.
     */
    eraseTaken(onSaid: (taken: boolean) => void): () => void;
    /**
     * `erase-kept`: the frame erases, in its own storage, and answers when that has ended. Never rejects. NOTHING ENDS
     * THE WAIT BUT THE FRAME: its answer, or its saying hello again (`interrupted`). No clock does. Where the word
     * would not be taken (`eraseTaken` said no, or nothing yet) it is not sent, and this is answered `not-taken` at once.
     */
    eraseKept(): Promise<ErasedSaid>;
}

/**
 * The dock's way to the apps' plugins (carry.ts): a question, which only reads (`ask`); what the person does in the
 * dock's own UI (`intent`: the one call a plugin may have a transaction signed for); an event, a channel kept open
 * for events, a live query. And its way to the supervisor's own records: of background transactions, of which apps
 * may read what this browser sent, and the word that erases what this browser kept.
 */
export type Door = Pick<
    Carrier,
    "ask" | "intent" | "on" | "listen" | "live" | "backgroundHeard" | "backgroundAnswer" | "backgroundList" | "backgroundSet" | "signedHeard" | "signedAnswer" | "signedList" | "signedSet" | "signedMissed" | "signedTold" | "eraseTaken" | "eraseKept"
>;

export interface HomeHooks extends BackgroundHooks, SignedHooks, EraseHooks {
    /** The dock has its one supervisor: the way to the plugins from here on. (The dummy asks nothing of it.) */
    connect(door: Door): void;
    /**
     * WHO IS SIGNED IN NOW (null: nobody). The dock's channels of the account before are closed: every watch that is
     * open is told at once that what it was handed holds no longer, and is opened again for this account; nothing
     * of the one before is handed on.
     */
    began(account: string | null): void;

    // ---- the account's panel ----
    changedKeys: Watch<ChangedKeys>;
    /** The accounts `who` (the person, or the role in use) may act as: the rows reached directly from `who`. */
    rolesOf(who: string): Watch<Role[]>;
    /** Each change of members the plugin of the auth service `service` tells of. Nothing is handed until one is heard. */
    members(service: string): Watch<MembersChange>;

    // ---- the store (which apps are the account's is one of its own settings: `settingsFile`, grid.ts) ----
    /** The store's list for a category ("": all) and the start of a name ("": any), its first page. */
    apps(category: string, search: string): Watch<StoreList>;
    featured: Watch<StoreCard[]>;
    /** One app's card. Null: the store does not list it. */
    app(account: string): Watch<StoreCard | null>;
    /** The store's categories: the same for everybody, read once. */
    categories(): Promise<string[]>;

    // ---- the settings ----
    /** The account's settings file as its bytes (sealed: nothing readable). Null: there is none. */
    settingsFile: Watch<Uint8Array | null>;

    // ---- where an account is reached ----
    /** The node `account`'s profile names as where it is reached; "": it names none. */
    provider(account: string): Watch<string>;

    // ---- who is signed in, as they show themselves ----
    /**
     * What `account` shows of itself in Profile. Null: it has made no profile. THE DOCK OPENS IT FOR THE ACCOUNT THAT
     * IS SIGNED IN AND FOR NO OTHER (own-picture.ts `ownProfile`).
     */
    profile(account: string): Watch<Profile | null>;

    // ---- whom an account's signing is done by ----
    /**
     * The auth service of each of `accounts`, in the order given, at most 64: its name as it is registered; null: no
     * account has the name. As the chain said it when the watch was opened: it is not followed.
     */
    authServices(accounts: readonly string[]): Watch<readonly (string | null)[]>;

    // ---- what an account given by its number is called ----
    /**
     * What each of `accounts` (account numbers) is called, in the order given, at most 64: the name; null: no name
     * is registered for the number. As the supervisor's host said it when the watch was opened: it is not followed.
     */
    accountNames(accounts: readonly bigint[]): Watch<readonly (string | null)[]>;

    // ---- read at the moment of the action, once ----
    /** The accounts that registered `domain` as a host of theirs. */
    claimants(domain: string): Promise<string[]>;
    /** The hosts the signed-in account lists as its own. */
    myHosts(): Promise<string[]>;

    // ---- what the person does ----
    /** The new key is used from here on. Refused with no words: it is no longer the key that was shown. */
    adoptKey(key: Pick<ChangedKey, "account" | "app" | "now">): Promise<Receipt>;
    /** The key in use stays in use, and this one is not listed again. Refused with no words: as for `adoptKey`. */
    dismissKey(key: Pick<ChangedKey, "account" | "app" | "now">): Promise<Receipt>;
    writeSettings(bytes: Uint8Array): Promise<Receipt>;
}
