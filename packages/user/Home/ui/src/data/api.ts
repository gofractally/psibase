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
