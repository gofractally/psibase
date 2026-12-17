// THE ONE CONTRACT between the Accounts page and whatever answers it.
//
// Everything the page shows and does goes through an `AccountsHooks` and
// through nothing else. There are two: `hooks-live.ts` (the accounts
// service's client plugin, packages/system/Accounts/client-plugin) and
// `hooks-dummy.ts` (sample data in memory: the mock and the unit tests).
// Which one a build has is the build's choice (`#hooks`); the page never
// asks. The terminal view is to keep the same contract in Rust.
//
// The records are the plugin's own (accounts_client_api), field for field.
// A program's bytes are never here: the person chooses a file in the host's
// chooser and the plugin reads it; the page gets what to show of it.

/** Who the page is for. */
export type Session = {
    /** False until it is known who is signed in. */
    ready: boolean;
    /** The signed-in account; "": nobody. */
    user: string;
    /** Something the person should know about what is shown (it may be behind); "": nothing. */
    notice: string;
};

/**
 * Whether an account runs a program. `known: false`: this cannot be said
 * (the page then says nothing of it). `since`: seconds, where known.
 */
export type ProgramState = { known: false } | { known: true; runs: boolean; since?: number };

/** The file the person chose, read and checked on the device (the plugin's `Chosen`). */
export type Chosen = {
    /** The host's number for the file; given back as it came. */
    handle: number | string;
    name: string;
    /** Bytes. */
    size: number;
    /** The SHA-256 of the file, in hex; "": it was not read. */
    code_hash: string;
    /** Why it is not a program to send, in the plugin's words; "": it is. */
    problem: string;
};

/** Another app asks to replace an account's program (the plugin's `Asking`). */
export type Asking = {
    id: string;
    app: string;
    account: string;
    code_hash: string;
    size: number;
    /** "Allow <app> to replace the program of <account>?": the plugin's words, shown as they are. */
    question: string;
    /** "Always trust <app> for this": the plugin's words. */
    always: string;
    /** Seconds. */
    asked_at: number;
};

/** An app that is always trusted for an account (the plugin's `TrustedApp`). */
export type TrustedApp = { account: string; app: string; since: number };

export type Changed = "requests" | "trusted" | "program";

export interface AccountsHooks {
    session(): Session;
    /** Now, and at each change. Returns the stop. */
    onSession(handler: (session: Session) => void): () => void;
    /** The network's name: the first word of the page's path. */
    network(): Promise<string>;

    program(account: string): Promise<ProgramState>;
    /** The person chooses a file; it is read and checked, and nothing is sent. Null: nothing was chosen. */
    chooseProgram(): Promise<Chosen | null>;
    /** The person confirmed: `chosen` becomes the program of `account`. Rejects with the reason in words. */
    replaceProgram(account: string, chosen: Chosen): Promise<void>;

    /** The requests of other apps that wait for the person's decision. */
    requests(): Promise<Asking[]>;
    pendingRequest(id: string): Promise<Asking | null>;
    answerRequest(id: string, allow: boolean, always: boolean): Promise<void>;
    trusted(): Promise<TrustedApp[]>;
    distrust(account: string, app: string): Promise<void>;

    /** What was read may have changed: read it again. Returns the stop. */
    onChange(handler: (what: Changed) => void): () => void;
    /** Another app's request is to be shown now (its id). Returns the stop. */
    onPresent(handler: (request: string) => void): () => void;

    /** Where the person goes for what this page does not do. */
    links: {
        signIn(): string;
        /** The app that manages sign-in and security today. */
        security(): string;
        /** The app that manages who acts for an account today. */
        authority(): string;
    };
}

/** What a failed hook says, for a person. */
export const why = (e: unknown): string => (e as Error)?.message || String(e);
