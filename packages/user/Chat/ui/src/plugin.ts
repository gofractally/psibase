// Chat's client plugin, as this page calls it, and NOTHING ELSE this page
// talks to. The page is a view of it: every read and every command is one
// of these methods, and what is shown is read again when one of these
// events says it changed.
//
// THIS IS THE ONE FILE that knows the plugin's signatures: they are those
// of the plugin's own `../../client-plugin/api/src/lib.rs` (and of
// ../../DESIGN.md, "The client plugin's API", which that file follows). A
// changed method, record or event is a change here, and where the compiler
// then points. The carriers' half of the API (`rtc_*`, `intro_state`,
// `presence`, `call_local`, ...) is in ./rtc/types.ts: the components never call it.
//
// How a value is spelled in JSON: a record's members as the Rust names them
// (snake case), a connection's own members in camel case (`pageInfo`),
// bytes as hex text (a conversation, a message, a call: 16 bytes, 32 hex
// digits), a 64-bit integer that does not fit a number as text, an absent
// optional as `null`. Arguments are an object by parameter name.
import type { ClientPluginState } from "@psibase/common-lib";

import type { CallMethods, RtcEvents, RtcMethods } from "@/rtc/types";

export type { CallLine, CallPeer, CallState } from "@/rtc/types";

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
    /** Whether Chat is open for the account on this device, or what stands in the way (`KeysState`). */
    keys: KeysState;
    /** The version of the account's key roots that Chat is open under; 0: it is not open. */
    key_version: number;
    /** This device's id; "" while Chat is not open. */
    device: Hex | "";
    introducer: "provider" | "chain" | "none";
    /** Work that waits for a transaction (mails to acknowledge, receipts and messages to send): not 0 means `sync` has something to do. */
    pending: number;
};

/**
 * THE ACCOUNT'S KEYS IN CHAT ON THIS DEVICE (the plugin's api, `keys`). The keys are the account's vault's, made
 * from its passkey; their public roots are published by the platform at sign-in. Chat asks the person nothing:
 *   "":              `open` has not been called for this account;
 *   "ready":         Chat is open;
 *   "pending":       the account's key roots are not on the network yet (a moment after sign-in): open again;
 *   "locked":        the vault is locked on this device;
 *   "other-passkey": this device's vault was opened with another passkey than the one the roots were made with;
 *   "apart":         the browser keeps the vault's storage apart from this page.
 */
export type KeysState = "" | "ready" | "pending" | "locked" | "other-passkey" | "apart";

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
    /** Something of mine is "waiting": for the other account to sign in (it has published no key roots yet), or for a direct channel. */
    waiting: boolean;
    /** A group's picture, where it has one and its bytes are on this device: their SHA-256 (64 hex digits; `group_picture` gives the bytes). null: the generated one is drawn. Always null for a request. */
    picture: string | null;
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
    /** A group call is on here, as far as this device knows, that it is not in: the call button joins it. */
    call_on: boolean;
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

/** How many accounts a group call holds (chat-core `wire::MAX_CALL_PARTIES`: a mesh, every device sends to every other). */
export const MAX_CALL_PARTIES = 4;

export type MessageKind = "text" | "call" | "group" | "safety";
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
     *   kind "call":   what became of the call `from` made, for this account: "answered" | "missed" | "declined" |
     *                  "no-answer" | "cancelled" | "busy"; `text` is "video" or "voice", a space, and the seconds it
     *                  was talked for (0 unless answered);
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
 *   "ready":      it has published its key roots; a message is sealed to it and sent at once;
 *   "no-key":     the account EXISTS and has not signed in since accounts have key roots (a service's account
 *                 never will). It can be written to: the message waits on this device ("waiting") and is sent
 *                 when it signs in. It cannot be put in a group before that;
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

// ----------------------------------------------------------------- methods

/**
 * THE PERSON'S SETTINGS (client-plugin api `Settings`): one sealed file in the account's Files, the same on every
 * device. `hide_length`: what this account keeps on the chain is filled up to one of a few sizes before it is sealed
 * (on until the person says otherwise); what goes device to device always is.
 */
export type Settings = { hide_length: boolean };
/** The room Chat has in the account's Files. */
export type Space = { granted: boolean; quota: number | string; used: number | string };

type In<A extends object, R> = { args: A; result: R };
type OnConv = { conv: Hex };

export type Methods = {
    status: In<Record<string, never>, Status>;
    /**
     * OPENS CHAT for the signed-in account on this device, and answers the status: `keys` says "ready", or what
     * stands in the way. No transaction, and nobody is asked anything: the account's key roots are read from the
     * network and its vault gives the key of this device's store.
     */
    open: In<Record<string, never>, Status>;
    /**
     * Does the work that waits for a transaction (`Status.pending`), in one: a view calls it when it hears
     * `sync_wanted` (a plugin acting on an event cannot submit; a page's call can). How many transactions it made.
     */
    sync: In<Record<string, never>, number>;

    settings: In<Record<string, never>, Settings>;
    /** Holds on this device at once and is written to the account's Files. Asks the person nothing: where Files does not take it, `settings_note` says why. */
    set_settings: In<{ settings: Settings }, null>;
    /** "": the settings are in the account's Files. Otherwise why they are on this device only, in plain words. */
    settings_note: In<Record<string, never>, string>;
    space: In<Record<string, never>, Space>;
    /**
     * The person's own press: where Chat has no room in Files yet, FILES ASKS THEM (in the dock: its sheet over this
     * page), and the settings are written. It fails with `files-asked: …`, `files-declined: …` or `files-full: …`
     * and a sentence of Chat's own.
     */
    files_room: In<Record<string, never>, Space>;

    conversations: In<{ page: Page }, Connection<ConvLine>>;
    conversation: In<OnConv, ConvInfo>;
    messages: In<OnConv & { page: Page }, Connection<MessageLine>>;
    attachment: In<OnConv & { id: Hex; index: number }, Hex>;
    /** The message's id. It is stored at once ("sending"); the call returns when its transaction was applied or refused (the line's `state` says which). */
    send_text: In<OnConv & { text: string; reply_to: Hex | null; attachments: OutAttachment[] }, Hex>;
    /** Tries a "failed" message again. */
    retry: In<OnConv & { id: Hex }, null>;
    react: In<OnConv & { target: Hex; emoji: string; on: boolean }, null>;
    delete_for_me: In<OnConv & { id: Hex }, null>;
    mark_read: In<OnConv, null>;
    /** When that message was first read on any of my devices; 0: not read. */
    seen_at: In<OnConv & { id: Hex }, Ms>;
    /** The connections to other devices as they are now. */
    channels: In<Record<string, never>, Channel[]>;
    set_draft: In<OnConv & { text: string }, null>;
    typing: In<OnConv & { on: boolean }, null>;

    /** Any account that exists (one that has not signed in yet: what is written waits), and my own (Notes to self). Refused for a name that is no account. */
    open_dm: In<{ account: string }, Hex>;
    /** `members`: the others, NONE to 31. With none the group is me alone (no transaction) and people are added later. Each must have signed in (its key roots are on the network). */
    create_group: In<{ name: string; members: string[]; picture: OutPicture | null }, Hex>;
    /** The added get the group's log and what is written from then on, nothing from before. Each must have signed in (its key roots are on the network). */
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
    /** The accounts that knocked: "X wants to write to you", and nothing else (a knock has no content). */
    knocks: In<Record<string, never>, string[]>;
    /** The knocks to send now: one for each account a message waits for because it has published no key roots, once. */
    knocks_out: In<Record<string, never>, PeerOut[]>;
    /** The node took the knock for `to`: it is not sent again. */
    knock_sent: In<{ to: string }, null>;
} & CallMethods &
    RtcMethods;

/** Something for the page to send through `dock.peer`: `instance` "" is every instance of `to`. */
export type PeerOut = { to: string; instance: string; bytes: Hex };

export type Events = {
    /** Read that conversation's line and its thread again. An empty `conv`: the list of conversations. */
    changed: { conv: Hex | "" };
    /** Work waits for a transaction: call `sync()`. */
    sync_wanted: Record<string, never>;
    typing: { conv: Hex; account: string; on: boolean };
    /** What `status()` answers changed: ask again. */
    status: Record<string, never>;
    /** Send this through `dock.peer`. */
    peer_send: PeerOut;
    /** What `knocks()` answers changed. */
    knock: { from: string };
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
