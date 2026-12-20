// THE ONE CONTRACT between the "New account" page and whatever answers it.
//
// Everything the page shows and does goes through a `NewAccountHooks` and
// through nothing else. There are two: `hooks-live.ts` (auth-delg's client
// plugin, packages/system/AuthDelegate/client-plugin) and `hooks-dummy.ts`
// (sample data in memory: the mock and the unit tests). Which one a build
// has is the build's choice (`#hooks`); the page never asks.
//
// WHAT IS READ IS WATCHED, NOT ASKED FOR (as packages/user/Profiles/ui does).
// A `watch…` hands the page an answer now and again whenever it changes; the
// page draws what it is handed. What the person does (`create`) returns
// nothing to draw: an account being made shows because the watched answer
// changed, first marked `pending`, then not. The page never reads again
// after doing something, and keeps nothing of what it was handed but the
// last answer.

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

/** The account in use and the account that owns it. */
export type Ownership = { account: string; owner: string };

/** An account the person owns. `pending`: it is being made, and the network has not confirmed it yet. */
export type Owned = { account: string; pending: boolean };

/**
 * The facts of the rule a new account's name follows: the plugin's own
 * record (auth_delg_client_api `NameRule`), field for field. The page
 * cleans what is typed and enables its button by these facts and by
 * nothing of its own.
 */
export type NameRule = {
    /** The fewest and the most characters. */
    min: number;
    max: number;
    /** Every character a name may have, each once. */
    allowed: string;
    /** It must start with a letter. */
    firstLetter: boolean;
    /** It may end with a hyphen. */
    lastHyphen: boolean;
    /** It must have a digit somewhere. */
    digit: boolean;
    /** What it may not start with. */
    reserved: string[];
    /** It may have two hyphens in a row. */
    doubleHyphen: boolean;
};

export type NewAccountHooks = {
    session(): Session;
    /** The session now and at each change. Returns the stop. */
    onSession(handler: (session: Session) => void): () => void;

    /** The rule of a new account's name: now, and whenever it changes. Returns the stop. */
    watchRule(onItem: (item: Live<NameRule>) => void): () => void;
    /**
     * The accounts the person owns, one being made included (`pending`): now, and whenever that changes.
     * ABSENT where nothing answers it: the page then lists none.
     */
    watchOwned?: (onItem: (item: Live<Owned[]>) => void) => () => void;

    /**
     * THE ACCOUNT'S OWN PAGE (index.html): the signed-in account and who owns it (null: it has no owner), now, and
     * whenever that changes. ABSENT where nothing answers it: that page then shows the account alone.
     */
    watchOwner?: (onItem: (item: Live<Ownership | null>) => void) => () => void;

    /**
     * One press of "Create account": the account `name`, owned by whoever is signed in, as one transaction of
     * theirs. Resolves when the network has it; rejects with words for a person.
     */
    create(name: string): Promise<void>;
    /**
     * Asks the dock to go on as `account`. ABSENT where a page cannot ask
     * that: the page then shows the account and no button.
     */
    switchTo?: (account: string) => Promise<void>;
    /** Whether the dock can be asked that for `account`. ABSENT: for any the page shows. */
    switchable?: (account: string) => boolean;
    signIn(): void;
};

/**
 * A failure's words. What a client plugin answers travels as `kind: words` (rust/psibase_client_plugin `failure`;
 * "chain: " for a refusal of the chain's, "declined: ", ...): the kind is a program's, and a person reads the words.
 * (Only a kind is taken off: words that begin with an account's name and a colon stay whole.)
 */
const KIND = /^(?:declined|chain|unknown-outcome|instance-ended|not-signed-in|host|needs-user|no-place|lost|too-slow|reset|refused|key-replaced|out-of-fuel|not-allowed|vault-locked|vault-apart|other-passkey): /;
export const why = (e: unknown): string => ((e as Error)?.message || String(e)).replace(KIND, "");
