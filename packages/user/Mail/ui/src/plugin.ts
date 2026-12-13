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
    body: string;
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
export type Attached = { name: string; mime: string; size: Ms; token: string };
export type Compose = { draft: Hex | ""; to: string[]; cc: string[]; bcc: string[]; subject: string; body: string; in_reply_to: Hex | ""; ttl_s: number; attachments: Attached[] };
export type Refused = { address: string; why: "no-keys" | "no-account" | "other-network" | "not-an-address" };
export type Sent = { id: Hex | ""; thread: Hex | ""; state: string; note: string; refused: Refused[]; waiting: string[]; transactions: number };
export type Person = { account: string; nickname: string; name: string; avatar: string; state: "ready" | "no-keys" | "no-account" | "other-network" | "not-an-address"; me: boolean };
export type RuleView = { n: number; field: string; contains: string; action: string; label: string };
export type Settings = { signature: string; ttl_s: number; read_timer_s: number; keep_network: boolean; copy_provider: boolean; keep_device: boolean; sync_devices: boolean; notify: "all" | "inbox" | "none" };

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
    attach: M<{ name: string; mime: string; bytes: string }, Attached>;
    attachment: M<{ id: Hex; index: number }, string>;
    people: M<{ filter: string }, Person[]>;
    people_in_contacts: M<{ filter: string }, Person[]>;
    knocks: M<None, string[]>;
    knock_seen: M<{ from: string[] }, null>;
};

export type Events = {
    /** Read the folders and the list again; `thread` not empty: that thread too. */
    changed: { thread: Hex | "" };
    status: None;
    arrived: { from: string; subject: string; thread: Hex };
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
export const why = (error: unknown) => (error instanceof Error ? error.message : String(error)).replace(/^[a-z-]+: /, "");
export const ms = (at: Ms): number => Number(at);
