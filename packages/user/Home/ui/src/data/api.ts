// EVERYTHING THE SCREENS UNDER REVIEW ASK OF THE WORLD OUTSIDE THE DOCK (packages/user/UI-LOOP.md):
//   - Settings > Connections, a section of the account's panel: the servers that help two devices connect;
//   - arriving by a link to an app that is not installed, and what is open to somebody who is not signed in.
// `dummy.ts` answers with made-up servers and apps; `live.ts` is the network. A method `live.ts` cannot answer yet
// is a request to the back end: its signature here is what is asked for.
//
// (The dock that is live today, src/main.ts, is not changed by this.)

// CONNECTIONS, in the shapes the dock has on claude/chat (Home ui src/relays.ts): the person's own list is one of
// the account's settings, kept sealed in its files; the host's relay is what its `/v1/ice` door answers.

/** One server the person added. */
export type RelayServer = {
    /** `stun:host[:port]`, `turn:host[:port][?transport=udp|tcp]` or `turns:…`. */
    url: string;
    /** A relay's (TURN's) username and password, as the person was given them. Both "" for STUN. */
    username: string;
    credential: string;
    /** The person's switch: an entry that is off is kept and handed to nobody. */
    on: boolean;
};

export type Relays = {
    /** At most 8. */
    servers: RelayServer[];
    /** Which is tried first where both the host and the person's own list have servers. There is no finer order. */
    first: "host" | "own";
    /** The person's address is never shown to the other side; a connection goes through a relay or is not made. */
    relayOnly: boolean;
};

/**
 * What the first of the person's hosts that offers a relay answered. `offered` false with no failure: no host of
 * the list offers one. `failure` "no-allowance": that host refuses relay credentials while more is used there than
 * is paid ahead plus what it lets run up (429 `over-allowance`); "host-unreachable": it did not answer.
 */
export type HostRelay = { name: string | null; offered: boolean; failure: "no-allowance" | "host-unreachable" | null };

/** A test's result in plain words (relays.ts `testVerdict`). `ok` null: the browser said nothing either way. */
export type TestVerdict = { ok: boolean | null; words: string };

// WHAT AN APP MAY SPEND OF THE PERSON'S FUEL. ALL OF THIS IS A PROPOSAL (owner, issue 2531), drawn before it is built.
// The limits are one of Home's settings:
//     spend: { all: { budget, per }, ask_above, default: { budget, per, rate? }, apps: Record<app, { budget, per, rate?, ask? }> }
// AN APP THAT HAS NOT BEEN APPROVED YET IS ASKED ABOUT (its first transaction). After that, an app with no entry
// has the default (1 PSI each 24 h). A single transaction estimated above `ask_above` asks whatever the budget;
// all apps together are held to `all`. "Spent" is counted per (account, app) from the fuel each transaction
// REALLY USED; the estimate only gates, and estimating costs the person nothing. A transaction several apps take
// part in counts for the app whose page started it. For now it is counted PER DEVICE.

/** PSI as decimal text, in the token's own precision. */
export type Psi = string;

export type SpendLimit = {
    /** The most fuel the app may use in one period without asking. */
    budget: Psi;
    /** The period, in seconds (3600, 86400, 604800 are offered). */
    per: number;
    /** At most this many transactions a minute. Left out: no rate limit. There is no per-transaction maximum. */
    rate?: number;
    /** "Always ask": every transaction of the app is shown to the person first, whatever the budget. Only in an app's entry. */
    ask?: boolean;
};

/** One app's limit and what it has used on this device. */
export type Spend = {
    app: string;
    /** The listing's name. Shown after the account, never instead of it. */
    name: string;
    /** The person has answered this app's first transaction. false: its next transaction is asked about. */
    approved: boolean;
    /** Its entry, or the default where it has none. null: not approved yet. */
    limit: SpendLimit | null;
    /** Fuel really used by the app's transactions in the period under way, on this device. */
    spent: Psi;
    /** When that period ends (ms since 1970); null: no limit, or nothing sent in it yet. */
    periodEnds: number | null;
    /** Transactions sent in the last minute. */
    lastMinute: number;
};

/** A transaction an app wants sent. What the dock says of it is the dock's own fixed sentences with these facts filled in: never an app's or a schema's prose. */
export type Tx = { app: string; actions: { service: string; method: string }[]; /** It also publishes the app's key for this account: one extra action, the first time. */ publishesKey?: boolean };

/** The server's estimate of what a test run of the transaction used. null: it could not estimate (the run failed, or the node does not offer it). */
export type Estimate = { fuel: Psi | null };

/**
 * A transaction that waits for the person. Why: "first" (the app has no limit yet), "budget" (its budget for the
 * period is used), "rate" (it reached its transactions a minute), "over-left" (this one's estimate is more than
 * is left of its budget), "ask-above" (this one's estimate is above `ask_above`: it asks whatever the budget), "all"
 * (all apps together reached their limit).
 */
export type Pending = { id: string; app: string; name: string; tx: Tx; reason: "first" | "budget" | "rate" | "over-left" | "ask-above" | "all" };

/** The two limits that are not one app's: all apps together, and the size of one transaction that always asks. */
export type SpendAll = { limit: { budget: Psi; per: number }; spent: Psi; periodEnds: number | null; askAbove: Psi };

/** The account's fuel, for the bar's line. */
export type Fuel = { held: Psi; capacity: Psi; low: boolean };

/** A transaction that went through Home. `large`: it really used more than `ask_above` (the proposed threshold for a notice: the same figure that makes a transaction ask). */
export type Sent = { app: string; name: string; fuel: Psi; at: number; large: boolean };

// THE GRANTS AND THE PUBLISHED KEYS, as Home's Settings holds them today (claude/chat main.ts `reachRows`, `ringRows`,
// `mediaRows`; main.ts `hostRows`; claude/app-keys main.ts `keyRowsList`). In the dock they are read from Home's own
// settings and the key service; here they are hooks so that the Settings frame can be drawn.

export type GrantRow = { app: string; name: string; on: boolean };
export type Grants = {
    /** May reach the person while it is closed; may ring; may use the camera and microphone. */
    reach: GrantRow[];
    ring: GrantRow[];
    media: GrantRow[];
    /** The hosts outside the network an app may contact. */
    hosts: { app: string; name: string; domain: string }[];
};
/** A key the account has published in an app. "removed": the person removed it and the app may not publish it again from this device; "other": the published key is not one this device made. */
export type KeyRow = { app: string; state: "published" | "removed" | "other" };

export type Session = {
    /** The signed-in account; null: nobody. */
    account: string | null;
    /** The network's name as people read it. */
    network: string;
};

/** An app as the App Store lists it. */
export type StoreApp = {
    account: string;
    name: string;
    summary: string;
    category: string;
    /** Its icon's address; null: a letter is drawn. */
    icon: string | null;
    publisher: string;
    stars: number;
    reviews: number;
    about: string;
    /** In the signed-in account's dock already. */
    installed: boolean;
};

export interface Data {
    session(): Promise<Session>;
    /** Opens the sign-in (the Vault's). Resolves when somebody is signed in. */
    signIn(): Promise<Session>;
    /** One listing; null: the store has no app of that account. Open to somebody who is not signed in. */
    storeApp(account: string): Promise<StoreApp | null>;
    /** The store's first page. Open to somebody who is not signed in. */
    storeApps(): Promise<StoreApp[]>;
    /** Adds the app to the signed-in account's dock. */
    install(account: string): Promise<void>;

    grants(): Promise<Grants>;
    setGrant(kind: "reach" | "ring" | "media", app: string, on: boolean): Promise<void>;
    removeHost(app: string, domain: string): Promise<void>;
    publishedKeys(): Promise<KeyRow[]>;
    /** Removes the account's key in the app: one transaction. */
    removeKey(app: string): Promise<void>;
    /** Lets the app publish the key again from this device; nothing is sent now. */
    publishAgain(app: string): Promise<void>;

    // FUEL LIMITS (all proposed).
    fuel(): Promise<Fuel>;
    /** One app's limit and use. */
    spend(app: string): Promise<Spend>;
    /** Every app of the person's that has a limit or has sent a transaction. */
    spends(): Promise<Spend[]>;
    /** Sets an app's entry in Home's settings; null removes it: the app has the default again. */
    setSpend(app: string, limit: SpendLimit | null): Promise<void>;
    /** All apps together, and the size of one transaction that always asks. */
    spendAll(): Promise<SpendAll>;
    setSpendAll(limit: { budget: Psi; per: number }, askAbove: Psi): Promise<void>;
    /** `spend.default`: what an app has where it has no entry (1 PSI each 24 h until changed). */
    spendDefault(): Promise<SpendLimit>;
    setSpendDefault(limit: SpendLimit): Promise<void>;
    /** Asks the server what a test run of this transaction uses. Nothing is sent or charged. */
    estimate(tx: Tx): Promise<Estimate>;
    /** The transaction that waits for the person now; null: none. */
    pending(): Promise<Pending | null>;
    /** The person's answer. "allow": send it, under the limit just set. "once": send this one, the limit as it was. "refuse": not sent, and the app is told so. */
    answer(pending: string, how: "allow" | "once" | "refuse"): Promise<void>;
    /** Told of every transaction that goes through Home, as it is sent. Answers the way to stop listening. */
    onTransaction(heard: (sent: Sent) => void): () => void;

    /** The person's own servers and choices, what the host offers, and whether the list is written to the account's files. */
    relays(): Promise<{ relays: Relays; host: HostRelay; synced: boolean }>;
    /** Keeps the whole setting (switches, removals, which is first, relay only): written to the account's sealed file at once. */
    setRelays(relays: Relays): Promise<void>;
    /** One more server, switched on, if what was typed is a server's address (relays.ts `addRelay`); or why not. Nothing is sent to it. */
    addRelay(typed: { url: string; username: string; credential: string }): Promise<{ ok: true } | { ok: false; why: string }>;
    /** The tests made since the panel was opened, by the server's url. */
    tests(): Promise<Record<string, TestVerdict>>;
    /** Contacts the one server from this device, on a press. */
    testRelay(url: string): Promise<TestVerdict>;
}
