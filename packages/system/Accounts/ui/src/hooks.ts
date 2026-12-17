// THE ONE CONTRACT between the Accounts page and whatever answers it.
//
// Everything the page shows and does goes through an `AccountsHooks` and
// through nothing else. There are two: `hooks-live.ts` (the accounts
// service's client plugin, packages/system/Accounts/client-plugin) and
// `hooks-dummy.ts` (sample data in memory: the mock and the unit tests).
// Which one a build has is the build's choice (`#hooks`); the page never
// asks. The terminal view keeps the same contract in Rust (cli-view/src/model.rs).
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

// ------------------------------------------------- the account itself
//
// WHAT CANNOT BE SAID IS LEFT OUT. Every part below that a set of hooks
// cannot answer is absent (`undefined`, or `null` for a whole tab), and the
// page then shows nothing of it: no empty control, no promise, no way out to
// another app. The dummy answers everything (the design); the live hooks
// answer what the accounts plugin can say today.

/**
 * Why the signed-in person may act as an account.
 * `self`: it is the account they are signed in as. `passkey`: another account their passkey signs in to.
 * `owner-manager` / `owner` / `manager`: they alone are that authority.
 * `owner-team` / `manager-team`: they are one member of it. `none`: they may not.
 */
export type Access = "self" | "passkey" | "owner-manager" | "owner" | "manager" | "owner-team" | "manager-team" | "none";

/** An account that another owns or manages, and how. */
export type Related = { account: string; relation: Exclude<Access, "self" | "passkey" | "none"> };

export type About = { displayName: string; bio: string; /** An address of the picture; "": none (the initial is shown). */ picture: string; canEdit: boolean };

export type Profile = {
    account: string;
    about?: About;
    /** Seconds. */
    created?: number;
    /** The account that created this one, where it was not the account's own doing. */
    createdBy?: string;
    invitedBy?: string;
    /** A person's account, or one that runs a program (an app). */
    kind?: "person" | "program";
    access?: Access;
    /** The accounts this one owns or manages. */
    accounts?: Related[];
};

/** A passkey that signs in to the account, as a device. */
export type Passkey = { id: string; name: string; /** Seconds. */ added: number; thisDevice: boolean };
/** A kind of key the same passkey can make. Only the kinds the network provides are here. */
export type KeyType = { id: string; name: string; words: string; current: boolean };
export type Recovery = {
    /** "": no recovery partner is set. */
    partner: string;
    waitDays: number;
    /** The partner started a recovery: at `ends` (seconds) the account is theirs unless it is cancelled. */
    inProgress?: { by: string; started: number; ends: number };
};
export type Activity = { /** Seconds. */ at: number; what: string };

/** How the signed-in person signs in to an account. */
export type Security = {
    /** False: nobody signs in to this account directly (a team's or an app's); the rest is then absent. */
    direct: boolean;
    passkeys?: Passkey[];
    canAddPasskey?: boolean;
    keyTypes?: KeyType[];
    recovery?: Recovery;
    activity?: Activity[];
};

/** One who may approve: a person (an account) or a key. `weight` is 1 unless the team is in Advanced mode. */
export type Member = { kind: "person" | "key"; name: string; weight: number };
/** "A team": its members, and how much weight must approve (with weights of 1: how many members). */
export type Team = { members: Member[]; threshold: number };
/** A change that waits for other approvers. */
export type Pending = { id: string; words: string; by: string; approved: string[]; needed: number; /** Seconds. */ asked_at: number; canApprove: boolean };
/** Who may act as an account: the manager (day to day) and the owner (control). */
export type Authority = { manager: Team; owner: Team; canEdit: boolean; pending: Pending[] };
/** What became of a change: done, or (false) it waits for other approvers. */
export type Outcome = { applied: boolean };

export type Changed = "requests" | "trusted" | "program" | "profile" | "security" | "authority";

export interface AccountsHooks {
    session(): Session;
    /** Now, and at each change. Returns the stop. */
    onSession(handler: (session: Session) => void): () => void;
    /** The network's name: the first word of the page's path. */
    network(): Promise<string>;

    /** The time, in seconds. */
    now(): number;

    /** Who the account is. Parts that cannot be said are absent. */
    profile(account: string): Promise<Profile>;
    saveAbout(account: string, about: { displayName: string; bio: string }): Promise<void>;

    /** How the person signs in to it; null: nothing of it can be said (the page then has no Security tab). */
    security(account: string): Promise<Security | null>;
    /** The device makes a passkey for the account. */
    addPasskey(account: string): Promise<void>;
    applyKeyType(account: string, keyType: string): Promise<void>;
    /** `partner` "": no recovery partner any more. */
    setRecovery(account: string, partner: string, waitDays: number): Promise<void>;
    cancelRecovery(account: string): Promise<void>;

    /** Who may act as it; null: nothing of it can be said (the page then has no Authority tab). */
    authority(account: string): Promise<Authority | null>;
    /** The two teams as the person staged them, in one sending. */
    saveAuthority(account: string, teams: { manager: Team; owner: Team }): Promise<Outcome>;
    /** `to` alone becomes the manager (`manager`) or the owner (`owner`) of `account`. */
    handOver(account: string, which: "manager" | "owner", to: string): Promise<Outcome>;
    approve(account: string, pending: string): Promise<void>;
    /** Whether there is an account of this name. */
    accountExists(name: string): Promise<boolean>;
    /** A key of this device's passkey, to be a member of a team. */
    newKey(account: string): Promise<Member>;

    program(account: string): Promise<ProgramState>;
    /**
     * Whether the person can be asked for a file here. False: the page offers no replacing, and says in a
     * sentence where it is done. Asked once.
     */
    chooserOffered(): Promise<boolean>;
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

    links: {
        signIn(): string;
    };
}

/** What a failed hook says, for a person. */
export const why = (e: unknown): string => (e as Error)?.message || String(e);
