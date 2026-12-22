// Favor's client plugin (../../client-plugin/api/src/lib.rs), as this page
// calls it. The page is a VIEW of it: every action of the page is one of
// these methods, and what is shown is read again when the plugin says it
// changed. Nothing else is asked of anything (packages/user/Favor/README.md,
// "The client plugin: the contract").

// THE TYPES AND THE TWO MAPS BELOW ARE THE PLUGIN'S INTERFACE AS A PAGE'S
// JSON HAS IT (the broker reads a call's arguments and writes its result by
// the plugin's own schema). They are written here by hand, in the shape
// `psibase_broker::reflect::typescript` gives, until they are generated
// from that schema (gofractally/psibase#3150); then this block is the
// generated file's, and the page's own parts (below it) stay.
//
// - A unit is its code, a number (`u16`). A kind is a number (`u8`).
// - An amount is a whole number of the unit's smallest steps (`u64`). In
//   JSON a `u64` is a bare number up to 2^53 - 1 and its digits as text
//   beyond; either is read. So: number | `${bigint}`.
// - Bytes (`[u8; N]`, `Vec<u8>`) are hex text: upper case as written,
//   either case as read.
// - An absent optional is `null`, and is written.
// - A record's members and a method's parameters are spelled as in Rust; a
//   connection's own members in camel case.

export type Page = { first: number | null; after: string | null; last: number | null; before: string | null };

export type PageInfo = { hasNextPage: boolean; hasPreviousPage: boolean; startCursor: string; endCursor: string };

export type Connection<T> = {
    edges: { node: T; cursor: string }[];
    pageInfo: PageInfo;
    /** The block the page was read at; 0 where it does not come from the chain. */
    block: number;
};

/** One of the built-in units: what a tie is counted in. */
export type Unit = {
    /** Its number: what every record and every call names it by. */
    code: number;
    /** What it is written with after an amount: `USD`, `XAU`, `HOUR`. */
    letters: string;
    name: string;
    /** How many decimal places its smallest step is of it: 2 for `USD`, 0 for `JPY`, 8 for `BTC`. */
    places: number;
};

/** You and one other person, in one unit. Every amount is a whole number of the unit's smallest steps. */
export type Tie = {
    peer: string;
    unit: number;
    /** "Favors they have shown you". Of this and `shown_by_you` at most one is not zero. */
    shown_to_you: number | `${bigint}`;
    /** "Favors you have shown them". */
    shown_by_you: number | `${bigint}`;
    /** "Good will you extend": yours alone to set. */
    you_extend: number | `${bigint}`;
    /** "Good will they extend": theirs alone to set. */
    they_extend: number | `${bigint}`;
    can_flow_to_you: number | `${bigint}`;
    /** What "Can flow back to @peer" shows. */
    can_flow_to_them: number | `${bigint}`;
    /** What you keep of a favor you pass on to them, in millionths. */
    your_fee_ppm: number;
    their_fee_ppm: number;
    /** Whether favors between others may go by way of you toward them. */
    your_forwarding: boolean;
    their_forwarding: boolean;
};

/** Something that was recorded for you. */
export type Entry = {
    /** Its number among your own entries: 1, 2, 3 in the order they were recorded. */
    id: number | `${bigint}`;
    /** One of seven numbers (words.ts, `KIND`). */
    kind: number;
    unit: number;
    /** The one other person it is about; empty for a favor passed on. */
    peer: string;
    amount: number | `${bigint}`;
    from: string;
    to: string;
    received: number | `${bigint}`;
    sent: number | `${bigint}`;
    /** What you kept of a favor you passed on; 0 otherwise. */
    earned: number | `${bigint}`;
    memo: string;
    /** Seconds since 1970. */
    time: number;
};

/**
 * A request you made: whoever holds its secret may record a favor you showed them against it, once. It is listed
 * while it can be used, and after it ran out until you withdraw it; one that was used or withdrawn is on no list.
 */
export type Request = {
    /** Its name: 32 bytes. */
    hash: string /* hex */;
    unit: number;
    /** 0: any amount. */
    amount: number | `${bigint}`;
    expires_at: number;
    /** The one account it is for; empty: whoever holds the secret. */
    from: string;
    /** Its 32 bytes, only where this device made the request and it can still be used. */
    secret: string /* hex */ | null;
};

export type Settings = { request_only: boolean; routing_ready: boolean; server_time: number };

/** A way for a favor to be recorded, sealed by the service: handed back to `record_favor` as it was given. */
export type Quote = {
    payee: string;
    unit: number;
    amount: number | `${bigint}`;
    /** What those who pass it on keep. */
    fee: number | `${bigint}`;
    total: number | `${bigint}`;
    expires_at: number;
    /** 16 bytes the plugin made when the quote was asked for. */
    reference: string /* hex */;
    encoded_route: string /* hex */;
};

export type Done = { text: string; block: number; transaction: string; reference: string /* hex */ | null };
export type Made = { done: Done; hash: string /* hex */; secret: string /* hex */; expires_at: number };

/** What Profiles says of an account, as Favor's plugin had it from Profiles' plugin. */
export type Person = {
    account: string;
    /** Empty: none given. */
    display_name: string;
    /** A path of the profiles app's site; empty: no picture. */
    avatar: string;
};

export type FavorMethods = {
    login: { args: { user: string; service: string; chain: string }; result: null };
    made_by_invite: { args: { id: number }; result: boolean };
    units: { args: {}; result: Unit[] };
    people: { args: { page: Page }; result: Connection<Tie> };
    tie: { args: { peer: string; unit: number }; result: Tie | null };
    settings: { args: {}; result: Settings };
    profiles: { args: { accounts: string[] }; result: Person[] };
    history: { args: { page: Page }; result: Connection<Entry> };
    requests: { args: { page: Page }; result: Connection<Request> };
    quote: { args: { payee: string; unit: number; amount: number | `${bigint}`; request_secret: string /* hex */ | null }; result: Quote };
    record_favor: { args: { quote: Quote; memo: string }; result: Done };
    extend: { args: { peer: string; unit: number; amount: number | `${bigint}`; fee_ppm: number; forwarding: boolean }; result: Done };
    reference: { args: {}; result: string /* hex */ };
    record_return: { args: { peer: string; unit: number; amount: number | `${bigint}`; reference: string /* hex */ }; result: Done };
    set_receiving: { args: { request_only: boolean }; result: Done };
    create_request: { args: { unit: number; amount: number | `${bigint}`; valid_seconds: number; from: string }; result: Made };
    revoke_request: { args: { hash: string /* hex */ }; result: Done };
};

export type FavorEvents = {
    changed: {};
};

// ---- the page's own ----

/** Who the plugin runs as: the account, "" for nobody; `starting` until it is known. */
export type PluginState = { status: string; user?: string | null };

/** What the page has of the plugin: `clientPlugin<FavorMethods, FavorEvents>()` of common-lib is one; the tests give another. */
export interface FavorPlugin {
    call<K extends keyof FavorMethods>(method: K, args: FavorMethods[K]["args"]): Promise<FavorMethods[K]["result"]>;
    on<K extends keyof FavorEvents>(event: K, handler: (args: FavorEvents[K]) => void): () => void;
    state(): PluginState;
    onState(handler: (state: PluginState) => void): () => void;
    onSession(handler: (state: PluginState) => void): () => void;
    proceed?(need: { hop: string }): void;
}

/** Lists are read this many rows at a time (the plugin gives at most 50). */
export const ROWS = 50;

export const pageOf = (first: number, after: string | null = null): Page => ({ first, after, last: null, before: null });
