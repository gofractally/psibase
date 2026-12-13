// EVERYTHING THE SCREENS UNDER REVIEW ASK OF THE WORLD OUTSIDE THE DOCK (packages/user/UI-LOOP.md):
//   - Settings > Connections: the servers that help two devices connect (the host's, and the person's own);
//   - arriving by a link to an app that is not installed, and what is open to somebody who is not signed in.
// `dummy.ts` answers with made-up servers and apps; `live.ts` is the network. A method `live.ts` cannot answer yet
// is a request to the back end: its signature here is what is asked for.
//
// (The dock that is live today, src/main.ts, is not changed by this.)

/** What a server does. `stun`: tells a device its own internet address. `turn`: passes everything between two devices that cannot reach each other (a relay). */
export type ServerKind = "stun" | "turn";

export type RelayServer = {
    id: string;
    kind: ServerKind;
    /** "turn.psiber.psinet.example:3478". */
    address: string;
    /** `host`: offered by one of the person's hosts (its `/v1/ice`). `mine`: the person added it. */
    source: "host" | "mine";
    /** For `host`: the host's name. */
    hostName: string;
    on: boolean;
    /** A server of the person's own that asks for a name and password (kept sealed in the account's settings). */
    hasLogin: boolean;
    /** For a host's relay: what it bills, in plain words; "": nothing is billed. */
    price: string;
};

export type Connections = {
    /** Every server, in the order they are tried. */
    servers: RelayServer[];
    /** Connect only through a relay, so that the other side never learns this device's address. */
    relayOnly: boolean;
    /** The person's first host and whether it offers a relay; null: no host chosen. */
    host: { name: string; domain: string; offersRelay: boolean } | null;
};

export type NewServer = { kind: ServerKind; address: string; username: string; password: string };

/** What a test from this device found. `sawAddress`: the address the server saw the device at; null: it did not say. */
export type TestResult = { ok: boolean; ms: number | null; sawAddress: string | null; words: string };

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

    connections(): Promise<Connections>;
    /** Keeps the order, which servers are on, and relay-only (the account's settings, sealed, in its files). */
    saveConnections(next: { order: string[]; on: Record<string, boolean>; relayOnly: boolean }): Promise<void>;
    addServer(server: NewServer): Promise<RelayServer>;
    removeServer(id: string): Promise<void>;
    /** The last test of each server that this device remembers, by the server's id. */
    tests(): Promise<Record<string, TestResult>>;
    /** Contacts the one server from this device, on a press. */
    testServer(id: string): Promise<TestResult>;
}
