// Chat's client plugin, as this page calls it, and NOTHING ELSE this page
// talks to. The page is a view of it: every command is one of these
// methods. What the page SHOWS (the lists, one conversation and its
// thread, the account's standing, who knocked) is a live query
// (./reads.ts): none of it is read by a method here.
//
// THIS IS THE ONE FILE that knows the plugin's signatures: they are those
// of the plugin's own `../../client-plugin/api/src/lib.rs` (and of
// ../../DESIGN.md, "The client plugin's API", which that file follows). A
// changed method, record or event is a change here, and where the compiler
// then points. The carriers' half of the API (`rtc_*`, `intro_state`,
// `presence`, `call_sdp`) is in ./rtc/types.ts: the components never call it.
//
// How a value is spelled in JSON: a record's members as the Rust names them
// (snake case), a connection's own members in camel case (`pageInfo`),
// bytes as hex text (a conversation, a message, a call: 16 bytes, 32 hex
// digits), a 64-bit integer that does not fit a number as text, an absent
// optional as `null`. Arguments are an object by parameter name.
import type { ClientPluginState } from "@psibase/common-lib";

import type { CallMethods, RtcEvents, RtcMethods } from "@/rtc/types";

// ------------------------------------------------------------- connections

/** Which page: `first` (+ `after`) or `last` (+ `before`). Cursors are the plugin's. */
export type Page = {
    first: number | null;
    after: string | null;
    last: number | null;
    before: string | null;
};

export type PageInfo = {
    hasNextPage: boolean;
    hasPreviousPage: boolean;
    /** Empty for a page with no rows. */
    startCursor: string;
    endCursor: string;
};

export type Edge<T> = { node: T; cursor: string };

export type Connection<T> = {
    edges: Edge<T>[];
    pageInfo: PageInfo;
};

export const first = (n: number, after: string | null = null): Page => ({ first: n, after, last: null, before: null });
export const last = (n: number, before: string | null = null): Page => ({ first: null, after: null, last: n, before });

// ----------------------------------------------------------------- records

/** Hex text of 16 bytes: a conversation, a message, a call. */
export type Hex = string;
/** Milliseconds since 1970: a number, or text where the plugin's u64 did not fit one. */
export type Ms = number | string;

export type Status = {
    /** Who is signed in; "": nobody. */
    user: string;
    /** The plugin has the account's chat seed (`unlock`). */
    unlocked: boolean;
    /** The chain's key row for the account holds exactly the keys of that seed. */
    published: boolean;
    /** The chain has a key row for the account with OTHER keys than this seed's. Nothing is published over it except by `publish_keys`, which the person asks for. */
    mismatch: boolean;
    /** The version of the chain's key row for the account; 0: it has none. */
    key_version: number;
    /** This device's id; "" before the first `unlock`. */
    device: Hex | "";
    introducer: "provider" | "chain" | "none";
    /** Work that waits for a transaction (mails to acknowledge, receipts and messages to send): not 0 means `sync` has something to do. */
    pending: number;
};

/**
 * A HUDDLE THAT IS ON IN A CONVERSATION, whether or not the person is in it: which call it is (what `call_accept`
 * is given to join it), who is in it now (the person's own account among them while they are), and whether nobody
 * more is taken (../../DESIGN.md, "Calls": at most 4).
 * THE PLUGIN DOES NOT SAY THIS TODAY (its declared `call` event tells a device of the calls it is rung for or
 * in, and an event is not told again to a page that came later): the page's lists and a conversation's facts take
 * it where it is said, and draw no huddle where it is not.
 */
export type HuddleOn = { call: Hex; people: string[]; full: boolean };

export type ConvLine = {
    conv: Hex;
    group: boolean;
    /** The other account of a conversation of two; null for a group. MY OWN ACCOUNT: the conversation with myself, whose title is "Notes to self". */
    peer: string | null;
    title: string;
    last_text: string;
    last_at_ms: Ms;
    last_from: string | null;
    unread: number;
    /** From somebody who is neither a contact nor accepted: shown under Requests. */
    request: boolean;
    safety_changed: boolean;
    online: boolean;
    /** Something of mine is "waiting": for the other account's first chat key (it never opened Chat), or for a direct channel. */
    waiting: boolean;
    /** A group's picture, where it has one and its bytes are on this device: their SHA-256 (64 hex digits; `group_picture` gives the bytes). null: the generated one is drawn. Always null for a request. */
    picture: string | null;
    /** A huddle is on here (`HuddleOn`: not said by the plugin today). */
    huddle?: HuddleOn | null;
};

export type Member = {
    account: string;
    /** The name the account gave itself in Profiles; "" where none. */
    name: string;
    /** My own name for the account in Contacts; "" where none. */
    nickname: string;
    avatar: string;
    online: boolean;
};

export type ConvInfo = {
    conv: Hex;
    group: boolean;
    title: string;
    /** A group's admin; null for a conversation of two. */
    admin: string | null;
    members: Member[];
    request: boolean;
    safety_changed: boolean;
    draft: string;
    /** A group the user is no longer a member of: nothing can be sent. */
    left: boolean;
    /** As `ConvLine.picture`. */
    picture: string | null;
    /** EVERY other member has a verified direct channel to this device now: what is written goes over it, with no transaction. */
    direct: boolean;
    /** A huddle is on here (`HuddleOn`: not said by the plugin today). */
    huddle?: HuddleOn | null;
};

/** A connection to another device, for a view that tells of them. */
export type Channel = {
    /** 16 hex digits. */
    cid: string;
    account: string;
    device: Hex;
    /** Another device of my own account. */
    own: boolean;
    /** The far side proved it is that account's device, on this very connection. */
    verified: boolean;
    via: "provider" | "chain";
    /** Bytes of introductions this device sent and received for it. */
    intro_out: number;
    intro_in: number;
    /** When it was verified; 0: not yet. */
    verified_ms: Ms;
};

export type MessageKind = "text" | "missed" | "group" | "safety";
export type MessageState = "sending" | "waiting" | "sent" | "delivered" | "read" | "failed";

export type Reaction = { emoji: string; by: string[] };
export type AttachmentLine = { index: number; name: string; mime: string; size: number };

export type MessageLine = {
    id: Hex;
    from: string;
    mine: boolean;
    sent_ms: Ms;
    kind: MessageKind;
    text: string;
    reply_to: Hex | null;
    reply_preview: string | null;
    reactions: Reaction[];
    attachments: AttachmentLine[];
    state: MessageState;
    /**
     * A word about the line (the plugin's api, `kind`, `group_note`, `state`):
     *   kind "group":  what was done: "created" | "added" | "removed" | "left" | "renamed" | "picture"; `from` did it,
     *                  and `text` is what it was done to (the group's name, or the accounts, separated by spaces; for
     *                  "picture" the new picture's hash, or "" where the picture was taken away);
     *   kind "missed": "video" or "voice";
     *   kind "safety": the keys of `from` changed;
     *   state "failed" or "waiting": why, in the plugin's (or the host's) words. "waiting": the recipient has no chat
     *                  key yet (sent the first time it opens Chat; fails after 30 days), or it is too large for the mailbox.
     *   A message where there is nobody else (a group of me alone) is "sent" with no transaction; a note to myself "read".
     * A message of somebody else's is always "sent".
     */
    note: string;
};

/**
 * What the chain says of an account (the plugin's api, `person`):
 *   "ready":      it has chat keys; a message is sealed to it and sent at once;
 *   "no-key":     the account EXISTS and never opened Chat (a service's account never will). It can be written to:
 *                 the message waits on this device ("waiting") and is sent the first time it opens Chat. It cannot
 *                 be put in a group before that;
 *   "no-account": the network has no account of this name. Only the name that was typed is ever answered so.
 */
export type PersonState = "ready" | "no-key" | "no-account";

export type Person = {
    account: string;
    nickname: string;
    name: string;
    avatar: string;
    state: PersonState;
    /** My own account: the conversation with it is "Notes to self". Listed first. */
    me: boolean;
};

export type OutAttachment = { name: string; mime: string; bytes: Hex };
/** A group's picture as the page gives it: made small first (lib/group-picture.ts). */
export type OutPicture = { mime: string; bytes: Hex };
/** A group's picture as the plugin has it: `hash` is the SHA-256 of `bytes`, which it checked against the group's signed log. */
export type GroupPicture = { hash: string; mime: string; bytes: Hex };

export type CallState = "ringing-out" | "ringing-in" | "connecting" | "active" | "ended";
export type CallLine = {
    call: Hex;
    conv: Hex;
    from: string;
    video: boolean;
    state: CallState;
    reason: string;
    /** Every peer's binding of the call to its chat key verified: the only thing "verified" is ever said from. */
    verified: boolean;
    peers: { account: string; cid: string; verified: boolean }[];
};

// ----------------------------------------------------------------- methods

type In<A extends object, R> = { args: A; result: R };
type OnConv = { conv: Hex };

export type Methods = {
    /** Whether the account has NO chat keys on the chain: a view that finds no seed file then makes a seed. (A key row and no seed file: the seed is on another device, or lost.) */
    make_seed_needed: In<Record<string, never>, boolean>;
    /** The account's 32-byte chat seed, which the view opened with the vault. Kept by the plugin in memory only. */
    unlock: In<{ seed: Hex }, Status>;
    /** `setKeys`: one transaction. Where the row holds other keys (`mismatch`) this is the person's "use this device's key". Refused if another device set the row meanwhile. */
    publish_keys: In<Record<string, never>, Status>;
    /**
     * THE ACCOUNT'S FILE `apps/chat/identity` (the chat seed, as the vault sealed it), read and written through
     * the Files app's plugin by this app's own (packages/user/Supervisor/DOCK-APPS.md, section 11): a page has no
     * other way to an account's files. A write is one transaction; Files asks the person once whether Chat may
     * keep files for the account.
     */
    settings_read: In<Record<string, never>, Hex | null>;
    settings_write: In<{ bytes: Hex }, null>;
    /**
     * Does the work that waits for a transaction (`Status.pending`), in one: a view calls it when it hears
     * `sync_wanted` (a plugin acting on an event cannot submit; a page's call can). How many transactions it made.
     */
    sync: In<Record<string, never>, number>;

    /** Newest first. (Only ./rtc asks it, for whom to ask the dock about: the page's lists are live queries, ./reads.ts.) */
    conversations: In<{ page: Page }, Connection<ConvLine>>;
    /**
     * THE VIEW OPENED A CONVERSATION (a query starts nothing, so the view says it): what is held in it for the other
     * account's first chat key is looked at again, a direct channel to the people in it is wanted, and names that
     * are not fresh are asked for. No transaction. What it brings is said by the open queries. While the node sends
     * the plugin no events it then also does what `refresh` does, and is answered when that is done.
     */
    opened: In<OnConv, null>;
    /**
     * THE PERSON OPENED CHAT, OR CAME BACK TO THE LIST. While the node sends the plugin its service's events this
     * does nothing: they say all that changes. While it sends none, this is when the plugin reads, once, what the
     * chain holds for the account that it has not heard of; what that brings is said by the open queries. Fails
     * where no seed is open, and with the reason where the node did not answer the read: nothing tries again until
     * the person acts again.
     */
    refresh: In<Record<string, never>, null>;
    attachment: In<OnConv & { id: Hex; index: number }, Hex>;
    /** The message's id. It is stored at once ("sending"); the call returns when its transaction was applied or refused (the line's `state` says which). */
    send_text: In<OnConv & { text: string; reply_to: Hex | null; attachments: OutAttachment[] }, Hex>;
    /** Tries a "failed" message again. */
    retry: In<OnConv & { id: Hex }, null>;
    react: In<OnConv & { target: Hex; emoji: string; on: boolean }, null>;
    delete_for_me: In<OnConv & { id: Hex }, null>;
    /** Read, on this device: nothing is signed or sent. The receipts go with the next message the person sends in that conversation. */
    mark_read: In<OnConv, null>;
    /** When that message was first read on any of my devices; 0: not read. */
    seen_at: In<OnConv & { id: Hex }, Ms>;
    /** The connections to other devices as they are now. */
    channels: In<Record<string, never>, Channel[]>;
    set_draft: In<OnConv & { text: string }, null>;
    typing: In<OnConv & { on: boolean }, null>;

    /** Any account that exists (one with no chat key yet: what is written waits), and my own (Notes to self). Refused for a name that is no account. */
    open_dm: In<{ account: string }, Hex>;
    /** `members`: the others, NONE to 31. With none the group is me alone (no transaction) and people are added later. Each must have a chat key. */
    create_group: In<{ name: string; members: string[]; picture: OutPicture | null }, Hex>;
    /** The added get the group's log and what is written from then on, nothing from before. Each must have a chat key. */
    add_members: In<OnConv & { members: string[] }, null>;
    remove_members: In<OnConv & { members: string[] }, null>;
    rename_group: In<OnConv & { name: string }, null>;
    /** Any member, as with the name: at most 8192 bytes of image/webp, image/jpeg or image/png. Recorded in the group's signed log; the bytes go sealed to the members. */
    set_group_picture: In<OnConv & { bytes: Hex; mime: string }, null>;
    /** Any member: the group has its generated picture again. */
    remove_group_picture: In<OnConv, null>;
    /** The picture `ConvLine.picture` names. Refused for a request, and where there is none here. */
    group_picture: In<OnConv, GroupPicture>;
    leave_group: In<OnConv, null>;

    accept_request: In<OnConv, null>;
    decline_request: In<OnConv, null>;
    acknowledge_safety: In<OnConv, null>;

    /** As the person types: my own account first, the people I talk to, and the account of exactly the name typed with what the chain says of it (`state`). It never raises a question of Contacts (a nickname is found only once Chat is allowed there). */
    people: In<{ filter: string }, Person[]>;
    /** Whether Contacts lets Chat look names up (so that `people` finds a contact by a nickname). Asks the person nothing. */
    contacts_lookup: In<Record<string, never>, boolean>;
    /**
     * The person's own press, "Search my contacts": `people` with what the text stands for in Contacts. Where they
     * have not decided yet, CONTACTS ASKS THEM (in the dock: its sheet over this page) and the call waits for the
     * answer; it fails with Contacts' refusal ("declined: …", or "needs-user: …" where the question was put off).
     */
    people_in_contacts: In<{ filter: string }, Person[]>;
    /**
     * THE PEER INTRODUCER (`dock.peer`, which only the page reaches; ./peer.ts): what arrived there for Chat, from
     * `instance` of `from` (the dock's words). An envelope of Chat's message schema, or it is dropped.
     */
    peer_in: In<{ from: string; instance: string; bytes: Hex }, null>;
    /** The knocks to send now: one for each account a message waits for because it has no chat key, once. */
    knocks_out: In<Record<string, never>, PeerOut[]>;
    /** The node took the knock for `to`: it is not sent again. */
    knock_sent: In<{ to: string }, null>;
} & CallMethods &
    RtcMethods;

/** Something for the page to send through `dock.peer`: `instance` "" is every instance of `to`. */
export type PeerOut = { to: string; instance: string; bytes: Hex };

export type Events = {
    /** Work waits for a transaction: call `sync()`. */
    sync_wanted: Record<string, never>;
    typing: { conv: Hex; account: string; on: boolean };
    /** How the account stands changed (what the query `status` says). */
    status: Record<string, never>;
    call: CallLine;
    /** Send this through `dock.peer`. */
    peer_send: PeerOut;
    /** What `knocks_out()` answers changed. */
    knock_wanted: Record<string, never>;
} & RtcEvents;

export type EventName = keyof Events;

// ------------------------------------------------------------- the plugin

/** What the page has of the plugin: `clientPlugin<Methods, Events>()` of common-lib is one; the tests' fake another. */
export interface ChatPlugin {
    call<K extends keyof Methods>(method: K, args: Methods[K]["args"]): Promise<Methods[K]["result"]>;
    on<K extends EventName>(event: K, handler: (args: Events[K]) => void): () => void;
    state(): ClientPluginState;
    onState(handler: (state: ClientPluginState) => void): () => void;
    onSession(handler: (state: ClientPluginState) => void): () => void;
}

/** What the plugin said when it refused, for the user. */
export const why = (error: unknown) => (error instanceof Error ? error.message : String(error));

export const ms = (at: Ms): number => Number(at);

// ------------------------------------------------------------------- bytes
// (Bytes cross to the plugin as hex text: the supervisor packs them. Nothing here is a format of the app's.)

export const toHex = (bytes: Uint8Array): Hex => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");

export const fromHex = (hex: Hex): Uint8Array => {
    if (hex.length % 2 || /[^0-9a-fA-F]/.test(hex)) throw new Error("not hex text");
    const out = new Uint8Array(hex.length / 2);
    for (let i = 0; i < out.length; ++i) out[i] = parseInt(hex.slice(2 * i, 2 * i + 2), 16);
    return out;
};

/** A conversation's id as an address may carry it: 32 hex digits. */
export const isConv = (text: string | undefined): text is Hex => !!text && /^[0-9a-f]{32}$/.test(text);
