// Forum's client plugin (../../client-plugin/api/src/lib.rs), as this page
// calls it, and NOTHING ELSE this page talks to. The page is a view of it:
// every read and every command is one of these methods, and what is shown
// is read again when one of these events says it changed.
//
// THIS IS THE ONE FILE that knows the plugin's signatures. A changed method,
// record or event is a change here (and where the compiler then points).
//
// How the names are spelled is what psio's `JsonText` writes: a record's
// members as the Rust names them (snake case: `members_only`, `reply_to`),
// a connection's own members in camel case (`pageInfo`, `hasNextPage`:
// rust/psibase_client_plugin/src/page.rs), an absent optional as `null`, a
// tuple as an array. Arguments are an object by parameter name.
import { type ClientPluginState, clientPlugin } from "@psibase/common-lib";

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
    block: number;
};

// ----------------------------------------------------------------- records

export type MemberRef = { no: number; account: string };

export type Community = {
    id: number;
    slug: string;
    name: string;
    glyph: string;
    hue: number;
    description: string;
    created: number;
    owner: string;
    members_only: boolean;
    invite_only: boolean;
    members_invite: boolean;
    members: number;
    topics: number;
    posts: number;
    last_activity: number;
};

export type Category = {
    id: number;
    name: string;
    description: string;
    hue: number;
    staff_only: boolean;
    topics: number;
};

export const ROLE = { member: 0, moderator: 1, admin: 2, left: 255 } as const;
export const STANDING = { ok: 0, silenced: 1, banned: 2, invited: 3 } as const;

export type Membership = {
    community: number;
    slug: string;
    name: string;
    glyph: string;
    hue: number;
    /** For an invitation: the inviter's number. */
    member_no: number;
    role: number;
    standing: number;
    until: number;
    owner: boolean;
    unseen: number;
};

export type Topic = {
    id: number;
    category: number;
    title: string;
    pinned: boolean;
    closed: boolean;
    unlisted: boolean;
    author: MemberRef;
    created: number;
    bumped: number;
    replies: number;
    likes: number;
    last_poster: MemberRef;
    posters: MemberRef[];
    /** The highest post number seen on this device; 0: never opened. */
    read: number;
};

export type Post = {
    number: number;
    author: MemberRef;
    time: number;
    reply_to: number;
    edited: number;
    deleted: boolean;
    hidden: boolean;
    text: string;
    unreadable: boolean;
    mentions: MemberRef[];
    likes: number;
    liked: boolean;
    text_len: number;
    stored_len: number;
};

export type Member = {
    no: number;
    account: string;
    role: number;
    topics: number;
    posts: number;
    likes_received: number;
    last_post: number;
};

export type CommunityView = {
    community: Community;
    readable: boolean;
    categories: Category[];
    pinned: Topic[];
    staff: Member[];
    membership: Membership | null;
};

export type PostRef = { topic: number; post: number; time: number; title: string };

export const NOTICE = { reply: 1, mention: 2, like: 3, staff: 5 } as const;

export type Notification = {
    community: number;
    seq: number;
    kind: number;
    actor: MemberRef;
    topic: number;
    post: number;
    time: number;
    title: string;
    seen: boolean;
};

export type Flag = {
    topic: number;
    post: number;
    reporter: MemberRef;
    reason: number;
    time: number;
    title: string;
};

export type LogEntry = {
    seq: number;
    kind: number;
    actor: MemberRef;
    target: MemberRef;
    topic: number;
    post: number;
    time: number;
};

export type Person = {
    account: string;
    display_name: string;
    bio: string;
    avatar: string;
};

export type Meta = { name: string; glyph: string; hue: number; description: string };

// ----------------------------------------------------------------- methods

type Read<A extends object, R> = { args: A; result: R };
/** A command: one transaction; its id. */
type Command<A extends object> = { args: A; result: string };
type InTopic = { community: number; topic: number };
type OnPost = InTopic & { post: number };
type Policy = { members_only: boolean; invite_only: boolean; members_invite: boolean };

export type Methods = {
    // reading: no transaction
    communities: Read<{ page: Page }, Connection<Community>>;
    my_communities: Read<{ page: Page }, Connection<Membership>>;
    community: Read<{ slug: string }, CommunityView | null>;
    topics: Read<{ community: number; category: number; page: Page }, Connection<Topic>>;
    topic: Read<InTopic, Topic | null>;
    posts: Read<InTopic & { page: Page }, Connection<Post>>;
    likes: Read<OnPost & { page: Page }, Connection<MemberRef>>;
    members: Read<{ community: number; page: Page }, Connection<Member>>;
    member: Read<{ community: number; account: string }, Member | null>;
    member_posts: Read<{ community: number; member: number; page: Page }, Connection<PostRef>>;
    notifications: Read<{ community: number; page: Page }, Connection<Notification>>;
    review_queue: Read<{ community: number; page: Page }, Connection<Flag>>;
    staff_log: Read<{ community: number; page: Page }, Connection<LogEntry>>;
    person: Read<{ account: string }, Person>;

    /**
     * Each text as HTML this page may put into its document: read and cleaned in the plugin, in the order asked.
     * `topic_link`: the address in Home of the topic's posts; `authors`: who wrote each post of it the page has.
     */
    render: Read<{ texts: { text: string; mentions: string[] }[]; topic_link: string; authors: { number: number; author: string }[] }, string[]>;

    // on the device: no transaction
    mark_read: Read<OnPost, null>;
    mark_seen: Read<{ community: number }, null>;
    save_draft: Read<InTopic & { title: string; text: string }, null>;
    /** `[title, text]`; both empty for none. */
    draft: Read<InTopic, [string, string]>;

    // commands
    create_community: Command<{ slug: string; meta: Meta } & Policy>;
    set_policy: Command<{ community: number } & Policy>;
    set_meta: Command<{ community: number; meta: Meta }>;
    set_category: Command<{
        community: number;
        category: number;
        name: string;
        description: string;
        hue: number;
        staff_only: boolean;
    }>;
    remove_category: Command<{ community: number; category: number }>;
    transfer_ownership: Command<{ community: number; to: string }>;
    join: Command<{ community: number }>;
    leave: Command<{ community: number }>;
    invite: Command<{ community: number; account: string }>;
    accept_invite: Command<{ community: number }>;
    decline_invite: Command<{ community: number }>;
    /** ASSUMED to resolve with the link's secret (the interface's comment), not a transaction id. */
    create_invite_link: Command<{ community: number; uses: number; days: number }>;
    join_with_link: Command<{ community: number; secret: string }>;
    set_role: Command<{ community: number; account: string; role: number }>;
    silence: Command<{ community: number; account: string; days: number }>;
    ban: Command<{ community: number; account: string }>;
    unban: Command<{ community: number; account: string }>;
    new_topic: Command<{ community: number; category: number; title: string; text: string }>;
    reply: Command<InTopic & { reply_to: number; mentions: string[]; text: string }>;
    edit_post: Command<OnPost & { text: string }>;
    edit_topic: Command<InTopic & { title: string; category: number }>;
    delete_post: Command<OnPost>;
    like: Command<OnPost & { on: boolean }>;
    flag: Command<OnPost & { reason: number }>;
    set_topic_flags: Command<InTopic & { pinned: boolean; closed: boolean; unlisted: boolean }>;
    hide_post: Command<OnPost & { hidden: boolean }>;
    resolve_flags: Command<OnPost>;
};

export type Events = {
    /** A list or a topic changed; `topic` 0: not one topic. */
    changed: { community: number; topic: number };
    noticed: { community: number };
    membership_changed: { community: number };
    settings_changed: { community: number };
    local_changed: { community: number };
};

export type EventName = keyof Events;

// ------------------------------------------------------------- the plugin

/**
 * What the page has of the plugin: `clientPlugin<Methods, Events>()` of
 * common-lib is one; the fixture of a dev build (./fixture.ts) is another.
 */
export interface ForumPlugin {
    call<K extends keyof Methods>(method: K, args: Methods[K]["args"]): Promise<Methods[K]["result"]>;
    on<K extends EventName>(event: K, handler: (args: Events[K]) => void): () => void;
    state(): ClientPluginState;
    onState(handler: (state: ClientPluginState) => void): () => void;
    onSession(handler: (state: ClientPluginState) => void): () => void;
}

/** The address flag of a dev build's fixture; kept for the tab once seen. */
const fixtureAsked = () => {
    const query = new URLSearchParams(window.location.search);
    if (query.has("fixture")) {
        window.sessionStorage.setItem("forum-fixture", query.get("as") ?? window.sessionStorage.getItem("forum-fixture") ?? "alice");
    }
    return window.sessionStorage.getItem("forum-fixture");
};

/** Whether the page runs on the dev fixture: never in a production build. */
export const onFixture = () => import.meta.env.DEV && fixtureAsked() !== null;

/**
 * This page's own app's client plugin: nothing here names a service. In a
 * DEV build only, `?fixture=1` (and `&as=<account>`, empty for nobody)
 * gives a plugin in memory instead, for looking at the page without a
 * chain; a production build has neither the flag nor the data.
 */
export const loadPlugin = async (): Promise<ForumPlugin> => {
    if (import.meta.env.DEV) {
        const as = fixtureAsked();
        if (as !== null) return (await import("./fixture")).fixturePlugin(as);
    }
    return clientPlugin<Methods, Events>();
};

/** What the plugin said when it refused, for the user. */
export const why = (error: unknown) => (error instanceof Error ? error.message : String(error));
