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
    /** Fuel really used by the app's transactions in the period under way, on this device. null: nothing counts it yet. */
    spent: Psi | null;
    /** When that period ends (ms since 1970); null: no limit, or nothing sent in it yet. */
    periodEnds: number | null;
    /** Transactions sent in the last minute. */
    lastMinute: number;
};

/** A transaction an app wants sent. What the dock says of it is the dock's own fixed sentences with these facts filled in: never an app's or a schema's prose. */
export type Tx = { app: string; actions: { service: string; method: string; /** Who sends it (the person's account, unless said). */ sender?: string; /** The arguments as the schema reads them (pjson text); null or absent: the schema gives none. */ args?: string | null }[]; /** It also publishes the app's key for this account: one extra action, the first time. */ publishesKey?: boolean };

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
export type SpendAll = { limit: { budget: Psi; per: number }; /** null: nothing counts it yet. */ spent: Psi | null; periodEnds: number | null; askAbove: Psi };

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

    /**
     * WHAT AN ACTION MEANS, IN ITS SERVICE'S OWN WORDS: asked of the plugin of the action's SERVICE (never of the app
     * that asked for the transaction). HTML and CSS only, at most 8 KiB; Home passes it through its allow-list and
     * shows it in a frame that can do nothing. null: the service does not describe this action. Rejects: it could not be asked.
     */
    describe(service: string, method: string, args: string | null): Promise<Described | null>;
    /** THE LOG of what this device signed, newest first: at most `first` (100 at most) entries after `after_id` (null: from the newest), of one app if `app` is given. No arguments of any action come with the list. */
    activity(after_id: string | null, first: number, app?: string): Promise<ActivityRow[]>;
    /** One entry whole, with its arguments, on the person's press. null: it is not kept (any more). */
    activityEntry(id: string): Promise<ActivityEntry | null>;
    /** Forgets the whole log on this device. */
    clearActivity(): Promise<void>;
    /** Told of every entry as it is written or settles. Answers the way to stop listening. */
    onActivity(heard: (row: ActivityRow) => void): () => void;
    /** How long the log is kept (a setting: 90 days or 5,000 entries, whichever comes first), how many it holds, and whether it is this device's alone. */
    activityKeeping(): Promise<ActivityKeeping>;
    setActivityKeeping(days: number, entries: number): Promise<void>;
    /** The setting "Show apps' descriptions before I approve" (off unless the person turns it on): on a sheet, each action's description then stands open. */
    /** The kept arguments of an action (hex) as the service's schema of NOW reads them (pjson text); null: it gives no readable form. Read when the entry is looked at, never stored. */
    readArgs(service: string, method: string, args: string): Promise<string | null>;
    describeFirst(): Promise<boolean>;
    setDescribeFirst(on: boolean): Promise<void>;

    /** STAGED TRANSACTIONS (the system's StagedTx) that name the person among the accounts whose answer counts, newest first; with those lately settled. */
    staged(): Promise<Staged[]>;
    stagedOne(id: number): Promise<Staged | null>;
    /** The person's answer: StagedTx `accept` or `reject`, one transaction of theirs. */
    answerStaged(id: number, how: "accept" | "reject"): Promise<void>;

    /** HOW THINGS LOOK, for every app: the person's choice. Changing it is one of the settings, kept as they are. */
    appearance(): Promise<"dark" | "auto" | "light">;
    setAppearance(appearance: "dark" | "auto" | "light"): Promise<void>;
    /** Where the settings are kept now. true: in the account's files, sealed. false: on this device only (the vault is shut, or the file could not be written). */
    kept(): Promise<boolean>;
    /** Forgets where each app was, for this account on this device. */
    forgetPlaces(): Promise<void>;
    /** Whether anything counts what apps use and holds them to the limits. false: the limits are kept and not yet enforced, and the page says so. */
    limitsEnforced(): Promise<boolean>;
    /** THE USER'S LIST OF HOSTS OUTSIDE THE NETWORK, as the supervisor keeps it (its dock actions `outside-list` and `outside-remove`): which app, through which app's plugin, may contact which host. */
    outsideList(): Promise<OutsideLine[]>;
    outsideRemove(line: Pick<OutsideLine, "app" | "via" | "host">): Promise<void>;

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

// THE LOG OF WHAT WAS SIGNED (a mock). The record is the one the supervisor is to write, field for field; the three
// marked "proposed" are what the page needs besides (the owner: Home can say "sender, fee payer, CPU charged, time,
// block proof, account that got the message"), for the supervisor's builder to take or refuse.
export type Described = { /** The account whose plugin described it: the action's service. */ by: string; html: string };
export type ActionRecord = {
    sender: string;
    /** The account that got the message. */
    service: string;
    method: string;
    /** The packed arguments (hex); null: above 1 KiB, not kept. */
    args: string | null;
    args_sha256: string;
    args_len: number;
    /**
     * Whose plugin describes it, as it was loaded when this was signed. `plugin_plain`: the content id of the wasm the
     * supervisor compiled (always there). `plugin`: Files' handle of the stored bytes; null: the site is not in Files.
     */
    described_by: { service: string; plugin: string | null; plugin_plain: string };
    /** What that version of the plugin says of it, as stored (made once, at signing or later from the same version; never made again by a newer one); null: see `described_state`. */
    described: { html: string } | null;
    /** Proposed, to tell the three ways `described` is null apart: "none" (the service does not describe it), "pending" (not asked yet: at idle, or on first view), "gone" (that version of the plugin is no longer to be had). */
    described_state: "described" | "none" | "pending" | "gone";
    /** True only where the description was open before the press: the row opened, the setting on, or a staged transaction's review. */
    shown_before: boolean;
};
export type Outcome = "refused-local" | "refused-person" | "pushed" | "applied" | "chain-refused" | "expired";
export type LetThrough = "own" | "standing" | "budget" | "sheet" | "allow-once" | "first-approval";
type EntryHead = {
    id: string;
    at_ms: number;
    account: string;
    /** The app whose page asked. */
    app: string;
    /** The app whose plugin acted, where the page's app went through another's; else the same. */
    via: string;
    /** The device's label. */
    device: string;
    tx_id: string | null;
    expires_s: number;
    let_through: LetThrough;
    estimate: Psi | null;
    used: Psi | null;
    block: number | null;
    outcome: Outcome;
    /** Home's own rule that stopped or let it, with the dock's sentence. */
    why: { rule: string; words: string } | null;
    /** The node's refusal, in the node's words. */
    refusal: { cause: string; text: string } | null;
    /** Proposed: who paid the fuel, and the processor time charged (microseconds). */
    payer: string;
    cpu_us: number | null;
};
export type ActivityRow = EntryHead & { actions: { sender: string; service: string; method: string }[]; appended: { sender: string; service: string; method: string }[] };
export type ActivityEntry = EntryHead & { actions: ActionRecord[]; /** What Home added of its own: a fuel refill, a key's publication. */ appended: ActionRecord[]; /** Proposed with the entry: the block's id. */ block_id: string | null; /** The proof that it is in that block; null: none is kept, and nothing is claimed. */ proof: string | null };
export type ActivityKeeping = { days: number; entries: number; /** How many entries are kept; null: no log is kept yet. */ held: number | null; /** false: this device's alone. true: the later log, shared between the person's devices. */ shared: boolean };

/**
 * A STAGED TRANSACTION, as packages/system/StagedTx holds it: the row of StagedTxTable (id, txid, propose_block,
 * propose_date, proposer, action_list, auto_exec) and its rows of ResponseTable (account, accepted). StagedTx keeps
 * no time for a response (the time is the history event `updated`'s), no list of whose answer is needed and no
 * count of how many (each sender's auth service decides, when asked), and no expiry; a transaction that was
 * executed, rejected or removed is deleted, and only its events say what became of it. `needed`, `accepted`,
 * `rejected`, `enough` and `state` are what its query is to answer besides, under these names.
 */
export type Staged = {
    id: number;
    txid: string;
    propose_block: number;
    propose_date_ms: number;
    proposer: string;
    auto_exec: boolean;
    actions: { sender: string; service: string; method: string; args: string | null }[];
    /** As StagedTx's query is to give them: the accounts whose acceptance can count; who accepted; who rejected; whether the acceptances are enough; and what became of it. */
    needed: string[];
    accepted: string[];
    rejected: string[];
    enough: boolean;
    /** ("expired" is in the query's names; nothing expires yet, and no screen draws it.) */
    state: "open" | "executed" | "rejected" | "expired";
};

/** One line of the supervisor's list of outside hosts (Supervisor host/outside-dock.ts, `outside-list`): `app`, through `via`'s plugin, may contact `host`; `at`: when the person allowed it (ms). */
export type OutsideLine = { app: string; via: string; host: string; at: number };
