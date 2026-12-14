// Favor's client plugin (../../client-plugin/api/src/lib.rs), as this page
// calls it. The page is a VIEW of it: every action of the page is one of
// these methods, and what is shown is read again when the plugin says it
// changed. Nothing else is asked of anything (packages/user/Favor/README.md,
// "The client plugin: the contract").

export type Page = { first: number | null; after: string | null; last: number | null; before: string | null };

export type Connection<T> = {
    edges: { node: T; cursor: string }[];
    pageInfo: { hasNextPage: boolean; hasPreviousPage?: boolean; startCursor?: string | null; endCursor?: string | null };
    block?: number;
};

/** You and one other person, in one denomination (the plugin's `symbol`). Amounts are decimal text. */
export type Tie = {
    peer: string;
    symbol: string;
    /** "Favors they have shown you". Of this and `shown_by_you` at most one is not zero. */
    shown_to_you: string;
    /** "Favors you have shown them". */
    shown_by_you: string;
    /** "Good will you extend": yours alone to set. */
    you_extend: string;
    /** "Good will they extend": theirs alone to set. */
    they_extend: string;
    can_flow_to_you: string;
    /** What "Can flow back to @peer" shows. */
    can_flow_to_them: string;
    /** What you keep of a favor you pass on to them, in millionths. */
    your_fee_ppm: number;
    their_fee_ppm: number;
    /** Whether favors between others may go by way of you toward them. */
    your_forwarding: boolean;
    their_forwarding: boolean;
};

export type Kind =
    | "SHOWN_TO_YOU"
    | "SHOWN_BY_YOU"
    | "PASSED_ON"
    | "RETURN_RECORDED"
    | "RETURNED"
    | "INVITE_SHOWN_TO_YOU"
    | "INVITE_SHOWN_BY_YOU"
    | "OTHER";

/** Something that was recorded for you. */
export type Entry = {
    id: string;
    kind: Kind | string;
    symbol: string;
    /** The one other person it is about; empty for `PASSED_ON`. */
    peer: string;
    amount: string;
    from: string;
    to: string;
    received: string;
    sent: string;
    /** What you kept of a favor you passed on; "0" otherwise. */
    earned: string;
    memo: string;
    /** Seconds since 1970. */
    time: number;
};

/** A request you made: whoever holds its secret may record a favor you showed them against it, once. */
export type Request = {
    hash: string;
    symbol: string;
    /** "0": any amount. */
    amount: string;
    expires_at: number;
    /** The one account it is for; empty: whoever holds the secret. */
    from: string;
    used: boolean;
    revoked: boolean;
    /** Set only where this device made the request and it can still be used. */
    secret: string;
};

export type Settings = { request_only: boolean; routing_ready: boolean; server_time: number };

/** A way for a favor to be recorded, sealed by the service: handed back to `record_favor` as it was given. */
export type Quote = {
    payee: string;
    symbol: string;
    amount: string;
    /** What those who pass it on keep. */
    fee: string;
    total: string;
    expires_at: number;
    reference: string;
    encoded_route: string;
};

export type Done = { text: string; block: number; transaction: string; reference: string };
export type Made = { done: Done; hash: string; secret: string; expires_at: number };

/** What Profiles says of an account, as Favor's plugin had it from Profiles' plugin. */
export type Person = {
    account: string;
    /** Empty: none given. */
    display_name: string;
    /** A path of the profiles app's site; empty: no picture. */
    avatar: string;
};

export type Methods = {
    people: { args: { page: Page }; result: Connection<Tie> };
    tie: { args: { peer: string; symbol: string }; result: Tie | null };
    settings: { args: Record<string, never>; result: Settings };
    made_by_invite: { args: { id: number }; result: boolean };
    profiles: { args: { accounts: string[] }; result: Person[] };
    history: { args: { page: Page }; result: Connection<Entry> };
    requests: { args: { page: Page }; result: Connection<Request> };
    quote: { args: { payee: string; symbol: string; amount: string; reference: string; request_secret: string }; result: Quote };
    record_favor: { args: { quote: Quote; memo: string }; result: Done };
    extend: { args: { peer: string; symbol: string; amount: string; fee_ppm: number; forwarding: boolean }; result: Done };
    record_return: { args: { peer: string; symbol: string; amount: string; reference: string }; result: Done };
    set_receiving: { args: { request_only: boolean }; result: Done };
    create_request: { args: { symbol: string; amount: string; valid_seconds: number; from: string }; result: Made };
    revoke_request: { args: { hash: string }; result: Done };
};

export type Events = { changed: Record<string, never> };

/** Who the plugin runs as: the account, "" for nobody; `starting` until it is known. */
export type PluginState = { status: string; user?: string | null };

/** What the page has of the plugin: `clientPlugin<Methods, Events>()` of common-lib is one; the tests give another. */
export interface FavorPlugin {
    call<K extends keyof Methods>(method: K, args: Methods[K]["args"]): Promise<Methods[K]["result"]>;
    on<K extends keyof Events>(event: K, handler: (args: Events[K]) => void): () => void;
    state(): PluginState;
    onState(handler: (state: PluginState) => void): () => void;
    onSession(handler: (state: PluginState) => void): () => void;
    proceed?(need: { hop: string }): void;
}

/** Lists are read this many rows at a time (the plugin gives at most 50). */
export const ROWS = 50;

export const pageOf = (first: number, after: string | null = null): Page => ({ first, after, last: null, before: null });
