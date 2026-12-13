// ChainMail's client plugin, as this page calls it, and NOTHING ELSE this page talks to. THE ONE FILE that knows
// the plugin's signatures: those of `../../client-plugin/api/src/lib.rs`.
//
// How a value is spelled in JSON: a record's members as the Rust names them, a connection's own members in camel
// case (`pageInfo`), bytes as hex text, a 64-bit integer that does not fit a number as text. Arguments are an
// object by parameter name.
import type { ClientPluginState } from "@psibase/common-lib";

export type Page = { first: number | null; after: string | null; last: number | null; before: string | null };
export type Connection<T> = { edges: { node: T; cursor: string }[]; pageInfo: { hasNextPage: boolean; hasPreviousPage: boolean; startCursor: string; endCursor: string } };
export const first = (n: number, after: string | null = null): Page => ({ first: n, after, last: null, before: null });

/** Hex text of 16 bytes: a message, a thread, a draft. */
export type Hex = string;
export type Ms = number | string;

export type Status = {
    user: string;
    open: boolean;
    /** `ready`; `no-roots`: the account's keys are not set up yet; `other-passkey`: this device's passkey is not the account's. */
    keys: "ready" | "no-roots" | "other-passkey";
    device: Hex | "";
    unread: number;
    waiting: number;
    introducer: string;
    devices: number;
    synced_ms: Ms;
};

export type Folder = { id: string; name: string; label: boolean; hue: number; unread: number; total: number };

export type ThreadLine = {
    thread: Hex;
    subject: string;
    snippet: string;
    people: string[];
    face: string;
    face_avatar: string;
    count: number;
    unread: boolean;
    starred: boolean;
    attachments: boolean;
    labels: string[];
    last_ms: Ms;
    draft: boolean;
    trouble: boolean;
};

export type AttachmentView = { index: number; name: string; mime: string; size: Ms };

export type MessageView = {
    id: Hex;
    from: string;
    from_name: string;
    from_avatar: string;
    to: string[];
    cc: string[];
    bcc: string[];
    subject: string;
    /** Markdown. */
    body: string;
    /** The same with the marks taken away (for a terminal; the page draws `body`). */
    body_text: string;
    sent_ms: Ms;
    expires_s: number;
    delete_s: number;
    attachments: AttachmentView[];
    mine: boolean;
    read: boolean;
    starred: boolean;
    place: "inbox" | "archive" | "trash" | "spam";
    labels: string[];
    state: "sending" | "waiting" | "sent" | "failed" | "received";
    note: string;
    direct: boolean;
    draft: boolean;
};

export type ThreadView = { thread: Hex; subject: string; labels: string[]; messages: MessageView[] };
/** What ChainMail may keep in the account's Files, and keeps (bytes). */
/** A direct connection as it is; `own`: another device of the same account. */
export type Channel = { cid: string; account: string; device: Hex; own: boolean; verified: boolean };
export type Space = { granted: boolean; quota: Ms; used: Ms };
export type Attached = { name: string; mime: string; size: Ms; token: string };
export type Compose = { draft: Hex | ""; to: string[]; cc: string[]; bcc: string[]; subject: string; body: string; in_reply_to: Hex | ""; ttl_s: number; attachments: Attached[] };
export type Refused = { address: string; why: "no-keys" | "no-account" | "other-network" | "not-an-address" };
export type Sent = { id: Hex | ""; thread: Hex | ""; state: string; note: string; refused: Refused[]; waiting: string[]; transactions: number };
export type Person = { account: string; nickname: string; name: string; avatar: string; state: "ready" | "no-keys" | "no-account" | "other-network" | "not-an-address"; me: boolean };
export type RuleView = { n: number; field: string; contains: string; action: string; label: string };
export type Settings = { signature: string; ttl_s: number; read_timer_s: number; keep_network: boolean; copy_host: boolean; keep_device: boolean; sync_devices: boolean; notify: "all" | "inbox" | "none"; hide_length: boolean };

type M<A, R> = { args: A; result: R };
type None = Record<string, never>;

export type Methods = {
    status: M<None, Status>;
    open: M<None, Status>;
    sync: M<None, number>;
    folders: M<None, Folder[]>;
    threads: M<{ folder: string; query: string; page: Page }, Connection<ThreadLine>>;
    thread: M<{ thread: Hex }, ThreadView>;
    send: M<{ message: Compose }, Sent>;
    save_draft: M<{ message: Compose }, Hex>;
    draft: M<{ id: Hex }, Compose>;
    discard_draft: M<{ id: Hex }, null>;
    answer: M<{ id: Hex; how: "reply" | "all" | "forward" }, Compose>;
    retry: M<{ id: Hex }, null>;
    mark: M<{ ids: Hex[]; what: string; threads: boolean }, null>;
    label: M<{ ids: Hex[]; label: string; on: boolean; threads: boolean }, null>;
    label_create: M<{ name: string; hue: number }, null>;
    label_delete: M<{ name: string }, null>;
    empty: M<{ folder: string }, number>;
    rules: M<None, RuleView[]>;
    rule_add: M<{ rule: RuleView }, number>;
    rule_remove: M<{ n: number }, null>;
    settings: M<None, Settings>;
    set_settings: M<{ settings: Settings }, null>;
    /** Empty: the settings are in the account's Files, for its other devices. Otherwise why not, in plain words. */
    settings_note: M<None, string>;
    attach: M<{ name: string; mime: string; bytes: string }, Attached>;
    attachment: M<{ id: Hex; index: number }, string>;
    space: M<None, Space>;
    people: M<{ filter: string }, Person[]>;
    people_in_contacts: M<{ filter: string }, Person[]>;
    knocks: M<None, string[]>;
    knock_seen: M<{ from: string[] }, null>;
    // The carriers (./carriers.ts): the page reports, the plugin decides. Bytes are hex.
    peer_in: M<{ from: string; instance: string; bytes: Hex }, null>;
    intro_state: M<{ up: boolean }, null>;
    presence: M<{ accounts: { account: string; online: boolean }[] }, null>;
    expect: M<{ accounts: string[] }, null>;
    rtc_local: M<{ cid: string; sdp: string }, null>;
    rtc_open: M<{ cid: string; fp_local: Hex; fp_remote: Hex }, null>;
    rtc_frame: M<{ cid: string; bytes: Hex }, null>;
    rtc_closed: M<{ cid: string }, null>;
    rtc_failed: M<{ cid: string }, null>;
    channels: M<None, Channel[]>;
};

export type Events = {
    /** Read the folders and the list again; `thread` not empty: that thread too. */
    changed: { thread: Hex | "" };
    status: None;
    arrived: { from: string; subject: string; thread: Hex };
    /** Send this through `dock.peer` (`instance` empty: to every instance of `to`). */
    peer_send: { to: string; instance: string; bytes: Hex };
    rtc_offer: { cid: string; account: string; device: Hex };
    rtc_answer: { cid: string; account: string; device: Hex; sdp: string };
    rtc_accept: { cid: string; sdp: string };
    rtc_send: { cid: string; bytes: Hex };
    rtc_close: { cid: string };
};

/** What the page has of the plugin: `clientPlugin<Methods, Events>()` of common-lib is one; the tests' fake another. */
export interface MailPlugin {
    call<K extends keyof Methods>(method: K, args: Methods[K]["args"]): Promise<Methods[K]["result"]>;
    on<K extends keyof Events>(event: K, handler: (args: Events[K]) => void): () => void;
    state(): ClientPluginState;
    onState(handler: (state: ClientPluginState) => void): () => void;
    onSession(handler: (state: ClientPluginState) => void): () => void;
}

/** What the plugin said when it refused, for the person. */
/** ChainMail's own kinds of failure (`mail_client_api::failure`); "": none of them. */
export type FailureKind = "files-full" | "files-declined" | "files-asked" | "";
export const kindOf = (error: unknown): FailureKind => {
    const said = (error instanceof Error ? error.message : String(error)).replace(/^plugin: /, "");
    const found = /^(files-full|files-declined|files-asked): /.exec(said);
    return found ? (found[1] as FailureKind) : "";
};
export const why = (error: unknown) => (error instanceof Error ? error.message : String(error)).replace(/^plugin: /, "").replace(/^[a-z-]+: /, "");
export const ms = (at: Ms): number => Number(at);

export const toHex = (bytes: Uint8Array): Hex => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
export const fromHex = (hex: Hex): Uint8Array => {
    if (hex.length % 2 || /[^0-9a-fA-F]/.test(hex)) throw new Error("not hex text");
    const out = new Uint8Array(hex.length / 2);
    for (let i = 0; i < out.length; ++i) out[i] = parseInt(hex.slice(2 * i, 2 * i + 2), 16);
    return out;
};
