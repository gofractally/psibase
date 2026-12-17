// THE ONE CONTRACT between the "New shared account" page and whatever
// answers it.
//
// Everything the page shows and does goes through a `SharedHooks` and
// through nothing else. There are two: `hooks-live.ts` (auth-multi's client
// plugin, packages/system/MultiAuth/client-plugin) and `hooks-dummy.ts`
// (sample data in memory: the mock and the unit tests). Which one a build
// has is the build's choice (`#hooks`); the page never asks.
//
// WHAT IS READ IS WATCHED, NOT ASKED FOR (as packages/user/Profiles/ui does).
// A `watch…` hands the page an answer now and again whenever it changes; the
// page draws what it is handed. What the person does (`create`, `approve`)
// returns nothing to draw: the change shows because the watched answer
// changed, first marked `pending`, then not. The page never reads again
// after doing something.
//
// WHAT THE HOOKS CANNOT SAY IS NOT ON THE PAGE: without `making` the page
// has no form; without `watchShared` it lists no shared account.

/** Who the page is for. */
export type Session = {
    /** False until it is known who is signed in. */
    ready: boolean;
    /** The signed-in account; "": nobody. */
    user: string;
};

/** One answer of something watched. */
export type Live<T> = {
    /** It includes what the person did and the network has not confirmed yet. */
    pending: boolean;
    /** Changes made elsewhere arrive by themselves. False: it is as of when it was opened. */
    followed: boolean;
    /** What is watched; undefined: it could not be read (`error` says why, in words). */
    data?: T;
    error?: string;
};

/** The facts of the rule a new account's name follows (as auth-delg's page reads them: AuthDelegate/ui/src/hooks.ts). */
export type NameRule = {
    min: number;
    max: number;
    /** Every character a name may have, each once. */
    allowed: string;
    firstLetter: boolean;
    /** It may end with a hyphen. */
    lastHyphen: boolean;
    digit: boolean;
    /** What it may not start with. */
    reserved: string[];
    /** It may have two hyphens in a row. */
    doubleHyphen: boolean;
};

/** A shared account to make: its name, the people who approve, and how many of them must. */
export type Draft = { name: string; people: string[]; needed: number };

/** Something that waits for approval in a shared account (the plugin's `Proposal`, as much as the page shows). */
export type Waiting = {
    id: number;
    proposer: string;
    /** The proposer's own words; "": none. */
    reason: string;
    approvals: number;
    needed: number;
    /** The person can still approve it. */
    yours: boolean;
    /** The person's approval is on its way: the network has not confirmed it yet. */
    pending: boolean;
    /** What it would send, for Details. */
    actions: { service: string; method: string }[];
};

/** A shared account the person is in. */
export type Group = {
    account: string;
    /** It is being made: the network has not confirmed it yet. */
    pending: boolean;
    /** Who approves, by account. Empty: its people are not shown to the person. */
    people: string[];
    /** N of M. */
    needed: number;
    approvers: number;
    waiting: Waiting[];
};

export type SharedHooks = {
    session(): Session;
    /** The session now and at each change. Returns the stop. */
    onSession(handler: (session: Session) => void): () => void;
    signIn(): void;

    /** MAKING A SHARED ACCOUNT. ABSENT where one cannot be made: the page then has no form. */
    making?: {
        /** The rule of a new shared account's name: now, and whenever it changes. Returns the stop. */
        watchRule(onItem: (item: Live<NameRule>) => void): () => void;
        /**
         * One press of "Create shared account": one transaction of the person's. Resolves when the network has
         * it; rejects with words for a person (a name that is taken, somebody who is not an account).
         */
        create(draft: Draft): Promise<void>;
    };
    /** Asks the dock to go on as `account`. ABSENT where a page cannot ask that. */
    switchTo?: (account: string) => Promise<void>;

    /**
     * The shared accounts the person is in, each with its people, its N of M and what waits in it: now, and
     * whenever any of that changes. ABSENT where nothing answers it: the page then lists none.
     */
    watchShared?: (onItem: (item: Live<Group[]>) => void) => () => void;
    /** One press of "Approve": the person approves `id`, as one transaction of theirs. */
    approve(id: number): Promise<void>;
};

/** A failure's words. */
export const why = (e: unknown): string => (e as Error)?.message || String(e);
