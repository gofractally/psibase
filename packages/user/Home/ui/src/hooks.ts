// THE ONE CONTRACT between Home's page and whatever answers it for the apps' client plugins.
//
// Everything the dock shows of another app's state (the fuel, the balance, the account's apps, the store's list, the
// keys that changed, the settings file, the roles, a caller's provider) and everything it does there for the person
// (add an app, settle a changed key, write the settings) goes through a `HomeHooks` and through nothing else. There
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

/** The account's fuel: whether the network bills at all, the token it bills in, and two whole numbers of that token's smallest unit, in digits. */
export type Fuel = { enabled: boolean; token: number; balance: string; capacity: string };
/** A balance as its app writes it, with the token's own decimals ("40.0000"), and the token's name ("psi"). */
export type Money = { amount: string; label: string };
/** A page of the store's list, and whether the list goes on. */
export type StoreList = { cards: StoreCard[]; more: boolean };
/** Somebody's key that is no longer the one this device last used: both keys as their fingerprints; `answer`: it is the account's own answer (it may be dismissed). */
export type ChangedKey = { account: string; app: string; was: string; now: string; answer: boolean };
/** `more`: there are more than are listed; `full`: the apps past what one app makes this device remember. */
export type ChangedKeys = { keys: ChangedKey[]; more: boolean; full: string[] };
/** The members of an account changed, as its auth service's plugin said: the block it is of, where it said one. */
export type MembersChange = { block?: number };

// ---- acting in the background: which apps may, the supervisor's own record (Supervisor BACKGROUND-SEND.md, "For Home") ----
/** An app's page asks the person (`dock-background-ask`): the supervisor's number for the question, the app, and the app's reason in its own plain words (160 characters at most). */
export type BackgroundAsked = { kind: "dock-background-ask"; session: number; ask: number; app: string; reason: string };
/** That question is over (`dock-background-over`: the call it was asked in ended): it is taken down. */
export type BackgroundOver = { kind: "dock-background-over"; session: number; ask: number };
/** What the person did with a question. `undecided`: closed, nothing pressed (nothing is kept, and the app may ask again). */
export type BackgroundAnswer = "allow" | "not-now" | "undecided";
/** An app that asked: its switch, its reason when it asked, and when the switch last changed (ms). An app that never asked has no row. */
export type BackgroundRow = { app: string; on: boolean; reason: string; at: number };
/** Why the supervisor refused, in its own word. */
export type BackgroundWhy = "not-the-dock" | "not-signed-in" | "not-an-answer" | "too-soon" | "not-a-page" | "not-an-app" | "not-asked" | "unavailable";
/** The supervisor's word on an answer or on a switch that was turned. Refused: nothing changed. */
export type BackgroundSaid = { ok: true } | { ok: false; why: BackgroundWhy };
/**
 * An app that may submitted a transaction in the background (`dock-background-acted`): the app, when (ms since 1970),
 * the fuel it used (a whole number of the fuel token's smallest unit, in digits, as `Fuel` has them), whether the
 * network applied it, and the app's own plain words for what it did (160 characters at most; none: "").
 * (The supervisor's write-up has no such event yet: this is what Home needs of it.)
 */
export type BackgroundActed = { kind: "dock-background-acted"; app: string; at: number; fuel: string; applied: boolean; words: string };

/**
 * WHAT HOME'S QUESTION AND HOME'S SWITCHES ASK OF THE SUPERVISOR, each member one message of its contract. The dummy
 * hooks answer them (a mock, the tests of the views). THE LIVE HOOKS DO NOT YET: when they do, `HomeHooks` has these
 * five and the views (background.tsx, background-settings.ts) are as they are.
 */
export interface BackgroundHooks {
    /** Each question that comes and each that is over, as the supervisor says them. The function returned stops it. */
    backgroundAsks(onEvent: (event: BackgroundAsked | BackgroundOver) => void): () => void;
    /** `background-answer`, on the channel the question came on: what the person did, and how long the question had been up (ms). */
    backgroundAnswer(of: Pick<BackgroundAsked, "session" | "ask">, answer: BackgroundAnswer, shown_ms: number): Promise<BackgroundSaid>;
    /** `background-list`, live: the apps that asked, of who is signed in, by name; again after every change (stopped: `background-unwatch`). */
    backgroundList: Watch<BackgroundRow[]>;
    /** `background-set`: the switch of an app that asked. */
    backgroundSet(app: string, on: boolean): Promise<BackgroundSaid>;
    /** Each transaction an app submits in the background, of who is signed in, as it is submitted; the function returned stops it. */
    backgroundActs(onEvent: (event: BackgroundActed) => void): () => void;
}

/** The dock's way to the apps' plugins (carry.ts): a question, an event, a channel kept open for events, a live query. */
export type Door = Pick<Carrier, "ask" | "on" | "listen" | "live">;

export interface HomeHooks {
    /** The dock has its one supervisor: the way to the plugins from here on. (The dummy asks nothing of it.) */
    connect(door: Door): void;
    /**
     * WHO IS SIGNED IN NOW (null: nobody). The dock's channels of the account before are closed: every watch that is
     * open is told at once that what it was handed holds no longer, and is opened again for this account; nothing
     * of the one before is handed on.
     */
    began(account: string | null): void;

    // ---- the bar and the account's panel ----
    fuel: Watch<Fuel>;
    /** The account's balance of `token`. Null: not known (the wallet has no such token, or the token has no name). */
    money(token: number): Watch<Money | null>;
    changedKeys: Watch<ChangedKeys>;
    /** The accounts `who` (the person, or the role in use) may act as: the rows reached directly from `who`. */
    rolesOf(who: string): Watch<Role[]>;
    /** Each change of members the plugin of the auth service `service` tells of. Nothing is handed until one is heard. */
    members(service: string): Watch<MembersChange>;

    // ---- the account's apps and the store ----
    myApps: Watch<StoreCard[]>;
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

    // ---- who may reach the account, and where an account is reached ----
    isContact(account: string): Watch<boolean>;
    /** The node `account`'s profile names as where it is reached; "": it names none. */
    provider(account: string): Watch<string>;

    // ---- read at the moment of the action, once ----
    /** The accounts that registered `domain` as a host of theirs. */
    claimants(domain: string): Promise<string[]>;
    /** The hosts the signed-in account lists as its own. */
    myHosts(): Promise<string[]>;
    /** Whether the invitation with this number made the signed-in account. */
    madeMe(invite: number): Promise<boolean>;

    // ---- what the person does ----
    addApp(account: string): Promise<Receipt>;
    /** The app leaves the account's apps (the store's own action, as the account). */
    removeApp(account: string): Promise<Receipt>;
    /** The new key is used from here on. Refused with no words: it is no longer the key that was shown. */
    adoptKey(key: Pick<ChangedKey, "account" | "app" | "now">): Promise<Receipt>;
    /** The key in use stays in use, and this one is not listed again. Refused with no words: as for `adoptKey`. */
    dismissKey(key: Pick<ChangedKey, "account" | "app" | "now">): Promise<Receipt>;
    writeSettings(bytes: Uint8Array): Promise<Receipt>;
}
