// THE ONE CONTRACT between the "New account" page and whatever answers it.
//
// Everything the page shows and does goes through a `NewAccountHooks` and
// through nothing else. There are two: `hooks-live.ts` (auth-delg's client
// plugin, packages/system/AuthDelegate/client-plugin) and `hooks-dummy.ts`
// (sample data in memory: the mock and the unit tests). Which one a build
// has is the build's choice (`#hooks`); the page never asks.

/** Who the page is for. */
export type Session = {
    /** False until it is known who is signed in. */
    ready: boolean;
    /** The signed-in account; "": nobody. */
    user: string;
};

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

/** What `create` made (the plugin's `Created`). */
export type Created = { account: string };

export type NewAccountHooks = {
    session(): Session;
    /** The session now and at each change. Returns the stop. */
    onSession(handler: (session: Session) => void): () => void;
    nameRule(): Promise<NameRule>;
    /**
     * Makes the account `name`, owned by whoever is signed in: one
     * transaction of theirs. Rejects with words for a person.
     */
    create(name: string): Promise<Created>;
    /**
     * Asks the dock to go on as `account`. ABSENT where a page cannot ask
     * that: the page then shows the account and no button.
     */
    switchTo?: (account: string) => Promise<void>;
    signIn(): void;
};

/** A failure's words. */
export const why = (e: unknown): string => (e as Error)?.message || String(e);
