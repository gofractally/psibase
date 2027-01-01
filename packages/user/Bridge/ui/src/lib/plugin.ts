// The bridge's client plugin (../../client-plugin/api/src/lib.rs), as this
// page calls it. The page is a VIEW of it: every button of the page is one
// of these methods, every refusal shown is the plugin's (or the service's)
// own sentence, and what is listed is read again when the plugin says it
// changed. Nothing else is asked of anything.
import type { ClientPluginState } from "@psibase/common-lib";

export type Page = {
    first: number | null;
    after: string | null;
    last: number | null;
    before: string | null;
};
export type Connection<T> = {
    edges: { node: T; cursor: string }[];
    pageInfo?: { hasNextPage: boolean; endCursor?: string | null };
    block?: number;
};

/** A number a chain counts with: it may cross as digits. */
export type Count = number | string;

/** How far a transfer is (`state::*`). */
export const STATE = {
    notSent: "not-sent",
    sent: "sent",
    waiting: "waiting",
    ready: "ready",
    notReceived: "not-received",
    received: "received",
    voided: "voided",
    expired: "expired",
    lost: "lost",
    canTakeBack: "can-take-back",
    takenBack: "taken-back",
    unknown: "unknown",
} as const;

/** What became of `send`. */
export type SendReceipt = {
    id: string;
    block: number;
    /** None: applied, and its number could not be read yet. */
    seq: Count | null;
    /** `/receive?from=<this chain>&n=<seq>&body=…`; empty without a number. */
    link: string;
    text: string;
    /** The token that was sent, by its own label ("bridge.open-gold"): never the text typed for it. */
    token_name: string;
    /** The chain it was sent to, by its id in hex: with `seq` it names the transfer, as a row of `sent` does. */
    to_chain: string;
};

/**
 * The transfer as it would be sent (`preview`): its body, as a link carries
 * one, and THE TOKEN THE TYPED TEXT WAS READ AS, by its number and its own
 * label. The page shows this label to confirm, and sends by this number.
 */
export type Preview = { body: string; token: number; token_name: string };

/** A transfer the person sent from this chain, from this device. */
export type Progress = {
    to_chain: string;
    seq: Count;
    token: number;
    token_name: string;
    amount: string;
    units: Count;
    receiver: string;
    /** A token of this chain was locked here; false: a wrapped token is on its way home. */
    locked: boolean;
    state: string;
    problem: string;
    link: string;
    /** This device has the transfer's link: it can be taken back from here. */
    has_body: boolean;
    /** Until when it can be received on the other chain, seconds since 1970; 0: not known. */
    expires: Count;
    /** That time has passed by this device's clock. */
    expired: boolean;
    /** The other network's page said it arrived there: its word, kept on this device. */
    arrived: boolean;
    /** The account of the other network that page said delivered it there; empty: not said. */
    arrived_by: string;
};

/** A token the person holds, for the send form. */
/**
 * Where a send is paid from: no trustee, kind 0 and tag 0 is the person's own balance. `tag` is the address's
 * 64-bit number as the plugin gave it (a number, or its decimal digits where a number would not hold it): it is
 * handed back as it came and never computed with.
 */
export type PaidFrom = { trustee: string; kind: number; tag: Count };
export const OWN_BALANCE: PaidFrom = { trustee: "", kind: 0, tag: 0 };
/** Whether two tags are the same number, in either form. */
export const sameTag = (a: Count, b: Count): boolean => String(a) === String(b);
/**
 * A tag as it may cross: a whole number a JS number holds exactly, or the decimal digits of a number of at most 64
 * bits, kept as they are. Undefined: it is neither (text that is not all digits, a fraction, a number past 2^53 that
 * has already lost digits, one that needs more than 64 bits).
 */
export const tagOf = (written: unknown): Count | undefined => {
    if (typeof written === "number") return Number.isSafeInteger(written) && written >= 0 ? written : undefined;
    if (typeof written !== "string" || !/^(0|[1-9][0-9]{0,19})$/.test(written) || BigInt(written) > 0xffffffffffffffffn) return undefined;
    return written;
};
/** One place a token can be paid from. `what`: "balance", "sub-account", "holding", or "bridge" (what the bridge already holds to send). */
export type Source = { what: string; from: PaidFrom; name: string; amount: string; whole_only: boolean };

/** What the bridge says of a token (the plugin's `About`): empty where it is not known here. */
export type About = {
    exists: boolean;
    token: number;
    token_name: string;
    bridged: boolean;
    home: ChainSeen;
    home_token: number;
    home_name: string;
    home_issuer: string;
    /** Another bridge token here has the name this one would have (same name, same network): that token, as shown. Empty: none. */
    same_name: string;
    unrecallable: boolean;
    unfreezable: boolean;
};

export type Sendable = {
    token: number;
    /** As it is shown; a wrapped token says so. */
    token_name: string;
    /** The person's own balance, as a person writes it. */
    balance: string;
    can_send: boolean;
    /** Why it cannot be sent, in the service's words; empty where it can. */
    why: string;
    /** A wrapped token goes only to its home chain: that chain's id. Empty for a token of this chain. */
    home_chain: string;
    /** Where it can be paid from, as the wallet says: the person's own balance first. */
    sources: Source[];
};

/** A transfer from another chain to this one. */
export type Waiting = {
    from_chain: string;
    seq: Count;
    state: string;
    problem: string;
    kept: boolean;
    /** The link said what the transfer is. */
    has_body: boolean;
    token: number;
    token_name: string;
    amount: string;
    units: Count;
    receiver: string;
    /** The bridge would refuse it now: why, in the service's words. */
    refused: string;
};

export type Received = { text: string; taken: boolean };
export type Receipt = { id: string; block: number; text: string };
export type Deposit = { token: number; token_name: string; amount: string; units: Count };
/** A provider this device has sent to, and the chain it was for. */
export type UsedProvider = { provider: string; chain: string };
export type WrappedToken = { token: number; token_name: string; home_chain: string; home_token: number };
export type Locked = { token: number; token_name: string; chain: string; amount: string; units: Count };
/** What the page holds of `holdings`: the wrapped tokens read so far, and what is locked. */
export type Holdings = { wrapped: WrappedToken[]; locked: Locked[] };
/** One answer of `holdings`: one page of the wrapped tokens here and, with the first page only, what is locked. */
export type HoldingsPage = { wrapped: Connection<WrappedToken>; locked: Locked[] };

/**
 * ANOTHER CHAIN, AS IT IS SHOWN: never by its id alone. Two things are
 * known of it and both are shown, side by side: the name it has proven,
 * and the provider the person entered for it. Nothing compares the two.
 * (The display rule is `ChainSeen`'s in the plugin's interface, and
 * `components/chain-name.tsx` is the one place that follows it.)
 */
export type ChainSeen = {
    /** The chain's id, hex: for details, not for a label. */
    chain: string;
    /** The name it has proven (at most 10 characters); empty: none yet. */
    name: string;
    /** When, seconds since 1970 by the OTHER chain's clock; 0 with no name. */
    name_time: Count;
    /** Another chain here uses the same name. */
    same_name: boolean;
    /** The provider the person entered: a DNS name; empty: none. */
    provider: string;
    /** The relay app could not say (its sentence); empty otherwise. */
    problem: string;
};

export type Methods = {
    send: {
        args: { token: string; amount: string; to_chain: string; receiver: string; days: number; from: PaidFrom };
        result: SendReceipt;
    };
    /** Proves what another chain calls itself: the relay app's own transaction. */
    prove_name: { args: { chain: string }; result: null };
    sent: { args: { page: Page }; result: Connection<Progress> };
    status: { args: { to_chain: string; seq: number }; result: Progress };
    take_back: { args: { to_chain: string; seq: number }; result: Receipt };
    transfer: { args: { from_chain: string; seq: number; body: string }; result: Waiting };
    add_link: { args: { from_chain: string; seq: number; body: string }; result: Waiting };
    forget_link: { args: { from_chain: string; seq: number }; result: null };
    waiting: { args: { page: Page }; result: Connection<Waiting> };
    receive: { args: { from_chain: string; seq: number; body: string }; result: Received };
    void: { args: { from_chain: string; seq: number }; result: null };
    /** One page of what the bridge holds for the person; read forward only (`first`, `after`). */
    deposits: { args: { page: Page }; result: Connection<Deposit> };
    take: { args: { token: number }; result: Receipt };
    /** One page of the wrapped tokens here (read forward only) and, with the first page, what is locked. */
    holdings: { args: { page: Page }; result: HoldingsPage };
    locked: { args: { token: number; chain: string }; result: Locked };
    provider: { args: { chain: string }; result: string };
    /** The tokens the person can send; fails `not-granted` until the wallet lets the bridge read them. */
    sendable: { args: Record<string, never>; result: Sendable[] };
    /** Asks the person, in the wallet, to let the bridge read their balances: "granted" or "refused". */
    ask_balances: { args: Record<string, never>; result: string };
    /** One other chain, as it is shown. */
    /** This chain's id, hex. */
    this_chain: { args: Record<string, never>; result: string };
    /** Notes on this device that the other network's page reported the transfer arrived. */
    arrived: { args: { to_chain: string; seq: number; by: string }; result: null };
    /** Is there a relay to the network at an address (`chain`: which network its own window said it is)? The relay app answers; where there is none it ends `needs-user` (relay's own page makes one). */
    relay_to: { args: { address: string; chain: string; back: string }; result: { chain: string; name: string; usable: boolean } };
    /** A network's picture, fetched and checked by the relay app's plugin (through the person's allowed outside hosts where it must go there); no bytes: the neutral mark. */
    logo: { args: { chain: string }; result: { image: Carried; content_type: string } };
    /** The other networks relay knows, each with the tokens that crossed: for anybody. */
    networks: { args: Record<string, never>; result: Network[] };
    /** What the bridge says of a token, named by its number or its name (the plugin's one reading of a typed token). Anyone may ask. */
    about: { args: { token: string }; result: About };
    /** The sending chain: the transfer with its whole proof, from where the other chain is (`changes`). */
    export: { args: { to_chain: string; seq: number; changes: number }; result: Carried };
    /** The transfer as it would be sent, and which token the typed text names here. Nothing is signed. */
    preview: { args: { token: string; amount: string; receiver: string }; result: Preview };
    /** The providers this device has sent to, each with its chain; and keeping one. */
    used_providers: { args: Record<string, never>; result: UsedProvider[] };
    use_provider: { args: { provider: string; chain: string }; result: null };
    chain: { args: { chain: string }; result: ChainSeen };
    /** The chains this device sent to or holds a link from; signed out: none. */
    chains: { args: Record<string, never>; result: ChainSeen[] };
    set_provider: { args: { chain: string; root: string }; result: null };
};

export type Events = {
    /** Something the person sent, was given, or holds changed. */
    transfers_changed: Record<string, never>;
};

/**
 * What the page has of the plugin: `clientPlugin<Methods, Events>()` of
 * common-lib is one; the tests give another.
 */
export interface BridgePlugin {
    call<K extends keyof Methods>(
        method: K,
        args: Methods[K]["args"],
    ): Promise<Methods[K]["result"]>;
    on<K extends keyof Events>(
        event: K,
        handler: (args: Events[K]) => void,
    ): () => void;
    state(): ClientPluginState;
    onState(handler: (state: ClientPluginState) => void): () => void;
    onSession(handler: (state: ClientPluginState) => void): () => void;
    /** The person pressed the one button of a `needsUser` refusal: the library goes to that app's page (DOCK-APPS.md section 5). */
    proceed(need: { hop: string }): void;
}

/**
 * BYTES AT THE PLUGIN'S DOOR. The plugin's interface takes and gives
 * bytes (`list<u8>`: a proof, a claim), and the pages keep them as bytes
 * (`Uint8Array`). ONE STEP IN BETWEEN IS TEXT TODAY, and it is not the
 * bridge's: a page's call is carried to its plugin as JSON text
 * (common-lib `client-plugin.ts`: `args: JSON.stringify(args)`), and in
 * that form a byte sequence is one hex string (psio's `ijson`; upper case
 * on the way back). These two functions are that step and nothing else
 * uses hex; when the host carries bytes, they go.
 */
export type Carried = string;
export const toPlugin = (bytes: Uint8Array): Carried => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
export const fromPlugin = (carried: Carried | ArrayLike<number>): Uint8Array =>
    typeof carried === "string" ? Uint8Array.from(carried.match(/[0-9a-fA-F]{2}/g) ?? [], (pair) => parseInt(pair, 16)) : Uint8Array.from(carried);

/** One token that crossed between this network and another (the plugin's `NetworkToken`). */
export type NetworkToken = {
    token: number;
    token_name: string;
    received_here: boolean;
    home_name: string;
    home_issuer: string;
    standing: string;
    sent: string;
    sent_amount: string;
    received: string;
    received_amount: string;
    returned: string;
    returned_amount: string;
    sent_today: string;
    sent_amount_today: string;
    received_today: string;
    received_amount_today: string;
};
/** Another network relay knows (the plugin's `Network`). `status`: connected, one-producer; proposed: relay says it is not usable yet. */
export type Network = {
    chain: string;
    name: string;
    name_time: number;
    same_name: boolean;
    provider: string;
    status: string;
    /** It has a profile document, which names its picture (non-empty); what names it is relay's matter. */
    logo: string;
    /** The name its profile gives it, where this network holds the profile; empty: the confirmed name is shown. */
    display_name: string;
    changes: number;
    /** When this network last took in something new from it (seconds since 1970, this network's clock); 0: nothing held. */
    last_update: number;
    tokens: NetworkToken[];
    sent: string;
    received: string;
};

/** The first page of a list, as the page asks for it: the most rows one page holds. (Of the two lists the chain gives by pages, the next page is asked for on "Show more".) */
export const PAGE: Page = { first: 100, after: null, last: null, before: null };

export const nodesOf = <T>(connection: Connection<T>): T[] =>
    connection.edges.map((edge) => edge.node);

/** Where a list goes on after an answer: the cursor its next page is asked after. Null: the answer was the last page. */
export const nextOf = <T>(connection: Connection<T>): string | null =>
    connection.pageInfo?.hasNextPage && connection.pageInfo.endCursor ? connection.pageInfo.endCursor : null;

/** The page after a cursor an answer gave. */
export const pageAfter = (cursor: string): Page => ({ ...PAGE, after: cursor });
