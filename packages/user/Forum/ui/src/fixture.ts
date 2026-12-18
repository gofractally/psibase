// A DEV BUILD'S FIXTURE: the plugin's interface (./plugin.ts) over a few
// communities in memory, for looking at the page without a chain
// (`?fixture=1`, `&as=<account>`; `&as=` for nobody). It is imported only
// behind `import.meta.env.DEV`, so a production build has none of it.
//
// It is NOT the plugin: it checks little, and it answers a command after a
// moment and then emits the event the plugin would. Nothing here says the
// page works against the real one.
import type { ClientPluginState } from "@psibase/common-lib";

import type {
    Category,
    Community,
    Connection,
    EventName,
    Events,
    Flag,
    ForumPlugin,
    LogEntry,
    Member,
    MemberRef,
    Membership,
    Methods,
    Notification,
    Page,
    Person,
    Post,
    Topic,
} from "./plugin";

const NOW = Math.floor(Date.now() / 1000);
const H = 3600;
const D = 86400;

const PEOPLE: Record<string, { display_name: string; bio: string }> = {
    alice: { display_name: "Alice Marsh", bio: "Builds services. Asks too many questions about cursors." },
    bob: { display_name: "Bob Okafor", bio: "Moderator here. Runs a node in his garage." },
    carol: { display_name: "Carol Diaz", bio: "" },
    heidi: { display_name: "Heidi Lund", bio: "Founder." },
    frank: { display_name: "", bio: "" },
    niaj: { display_name: "Niaj", bio: "New here." },
    mallory: { display_name: "Mallory", bio: "" },
};

type StoredPost = Omit<Post, "liked" | "likes" | "mentions" | "text_len" | "stored_len"> & { likedBy: string[]; mentions: string[] };
type StoredTopic = { topic: Omit<Topic, "read" | "replies" | "likes" | "last_poster" | "posters">; posts: StoredPost[] };
type Place = { no: number; role: number; standing: number; until: number; joined: number };
type Stored = {
    community: Omit<Community, "members" | "topics" | "posts" | "last_activity">;
    categories: Omit<Category, "topics">[];
    places: Map<string, Place>;
    topics: StoredTopic[];
    flags: Flag[];
    log: LogEntry[];
    notices: Map<string, Notification[]>;
};

const places = (...rows: [string, number, number?, number?][]) =>
    new Map(rows.map(([account, role, standing = 0, until = 0], i) => [account, { no: i + 1, role, standing, until, joined: NOW - (40 - i) * D }]));

const post = (number: number, by: [number, string], hoursAgo: number, text: string, more: Partial<StoredPost> = {}): StoredPost => ({
    number,
    author: { no: by[0], account: by[1] },
    time: NOW - Math.round(hoursAgo * H),
    reply_to: 0,
    edited: 0,
    deleted: false,
    hidden: false,
    text,
    unreadable: false,
    likedBy: [],
    mentions: [],
    ...more,
});

const A: [number, string] = [1, "alice"];
const B: [number, string] = [2, "bob"];
const C: [number, string] = [3, "carol"];
const N: [number, string] = [4, "niaj"];
const M: [number, string] = [5, "mallory"];

const long: StoredPost[] = Array.from({ length: 130 }, (_, i) =>
    post(i + 1, [A, B, C, N][i % 4], 300 - i * 2, i === 0 ? "A long topic, to try the window of posts: **130 posts**." : `Post number ${i + 1} of the long topic.`, {
        reply_to: i > 0 && i % 7 === 0 ? i - 3 : 0,
    }),
);

const dev: Stored = {
    community: {
        id: 1,
        slug: "psibase-dev",
        name: "psibase developers",
        glyph: "ψ",
        hue: 258,
        description: "Building services, plugins and apps on psibase. Questions welcome.",
        created: NOW - 200 * D,
        owner: "alice",
        members_only: false,
        invite_only: false,
        members_invite: true,
    },
    categories: [
        { id: 1, name: "Announcements", description: "Releases and news from the maintainers.", hue: 12, staff_only: true },
        { id: 2, name: "Help", description: "Ask how to do something.", hue: 210, staff_only: false },
        { id: 3, name: "Show and tell", description: "What you built.", hue: 140, staff_only: false },
        { id: 4, name: "Design", description: "Proposals and how things should work.", hue: 300, staff_only: false },
    ],
    places: places(["alice", 2], ["bob", 1], ["carol", 0], ["niaj", 0], ["mallory", 0, 1, NOW + 5 * D]),
    topics: [
        {
            topic: { id: 1, category: 1, title: "Welcome: read this first", pinned: true, closed: true, unlisted: false, author: { no: 1, account: "alice" }, created: NOW - 190 * D, bumped: NOW - 30 * D },
            posts: [post(1, A, 190 * 24, "# Welcome\n\nThis is where people who build on psibase talk.\n\n- Be kind.\n- Search before you ask.\n- Say what you tried.", { likedBy: ["bob", "carol", "niaj"] })],
        },
        {
            topic: { id: 2, category: 2, title: "How do cursors work in a client plugin's connections?", pinned: false, closed: false, unlisted: false, author: { no: 3, account: "carol" }, created: NOW - 2 * D, bumped: NOW - 2 * H },
            posts: [
                post(1, C, 48, "I have a list that can grow. The docs say *every list is a connection*.\n\nDo I build the cursor myself from the row's key?\n\n```\nlet page = Page::after(20, my_cursor);\n```", { likedBy: ["alice"] }),
                post(2, A, 30, "No: a cursor is **opaque**. You only ever pass back what an earlier answer handed you:\n\n1. ask for `first: 20`\n2. take `pageInfo.endCursor`\n3. ask for `first: 20, after: <that>`\n\n> the view never builds a cursor\n\nSee [the Relay spec](https://relay.dev/graphql/connections.htm).", { likedBy: ["carol", "bob", "niaj"], reply_to: 1 }),
                post(3, B, 20, "What @alice said. And going backwards is `last` with `before`.\n\nNote that @admin is not a mention here, and neither is <b>this</b> bold.", { mentions: ["alice"], likedBy: ["carol"] }),
                post(4, M, 10, "buy cheap tokens at my site", { hidden: true }),
                post(5, C, 4, "That makes sense, thank you both. `hasPreviousPage` was the part I had missed.", { reply_to: 2, edited: NOW - 3 * H }),
                post(6, N, 2, "Following along: this helped me too.", {}),
            ],
        },
        {
            topic: { id: 3, category: 3, title: "A forum app, with posts compressed in the plugin", pinned: false, closed: false, unlisted: false, author: { no: 2, account: "bob" }, created: NOW - 5 * D, bumped: NOW - 9 * H },
            posts: [
                post(1, B, 120, "Posts are compressed with Brotli before the transaction is built. Short ones stay as they are.", { likedBy: ["alice", "carol", "niaj", "mallory"] }),
                post(2, A, 9, "Nice. How short is short?", { likedBy: ["bob"] }),
            ],
        },
        {
            topic: { id: 4, category: 4, title: "Proposal: a group audience for events", pinned: false, closed: false, unlisted: false, author: { no: 1, account: "alice" }, created: NOW - 12 * D, bumped: NOW - 26 * H },
            posts: long,
        },
        {
            topic: { id: 5, category: 2, title: "Is there a markdown renderer in shared-ui?", pinned: false, closed: false, unlisted: false, author: { no: 4, account: "niaj" }, created: NOW - 3 * H, bumped: NOW - 3 * H },
            posts: [post(1, N, 3, "I could not find one. Did I miss it?")],
        },
        {
            topic: { id: 6, category: 4, title: "Moderation notes (unlisted)", pinned: false, closed: false, unlisted: true, author: { no: 2, account: "bob" }, created: NOW - 8 * D, bumped: NOW - 7 * D },
            posts: [post(1, B, 190, "Notes for staff.")],
        },
    ],
    flags: [{ topic: 2, post: 4, reporter: { no: 3, account: "carol" }, reason: 1, time: NOW - 9 * H, title: "How do cursors work in a client plugin's connections?" }],
    log: [
        { seq: 2, kind: 1, actor: { no: 2, account: "bob" }, target: { no: 5, account: "mallory" }, topic: 2, post: 4, time: NOW - 8 * H },
        { seq: 1, kind: 2, actor: { no: 2, account: "bob" }, target: { no: 5, account: "mallory" }, topic: 0, post: 0, time: NOW - 8 * H },
    ],
    notices: new Map([
        [
            "alice",
            [
                { community: 1, seq: 3, kind: 2, actor: { no: 2, account: "bob" }, topic: 2, post: 3, time: NOW - 20 * H, title: "How do cursors work in a client plugin's connections?", seen: false },
                { community: 1, seq: 2, kind: 3, actor: { no: 3, account: "carol" }, topic: 2, post: 2, time: NOW - 28 * H, title: "How do cursors work in a client plugin's connections?", seen: false },
                { community: 1, seq: 1, kind: 1, actor: { no: 1, account: "alice" }, topic: 3, post: 2, time: NOW - 9 * H, title: "A forum app, with posts compressed in the plugin", seen: true },
            ],
        ],
    ]),
};

const founders: Stored = {
    community: {
        id: 2,
        slug: "founders",
        name: "Founders’ table",
        glyph: "🔒",
        hue: 40,
        description: "A private room for the people who started this network.",
        created: NOW - 90 * D,
        owner: "heidi",
        members_only: true,
        invite_only: true,
        members_invite: false,
    },
    categories: [{ id: 1, name: "General", description: "Everything.", hue: 40, staff_only: false }],
    places: places(["heidi", 2], ["frank", 0]),
    topics: [
        {
            topic: { id: 1, category: 1, title: "Budget for next quarter", pinned: false, closed: false, unlisted: false, author: { no: 1, account: "heidi" }, created: NOW - 4 * D, bumped: NOW - 4 * D },
            posts: [post(1, [1, "heidi"], 96, "Numbers inside.")],
        },
    ],
    flags: [],
    log: [],
    notices: new Map(),
};

const woodshop: Stored = {
    community: {
        id: 3,
        slug: "woodshop",
        name: "Woodshop",
        glyph: "🪵",
        hue: 80,
        description: "Hand tools, joinery and the occasional disaster. Anyone reads; members write.",
        created: NOW - 60 * D,
        owner: "frank",
        members_only: false,
        invite_only: true,
        members_invite: true,
    },
    categories: [{ id: 1, name: "Projects", description: "What is on the bench.", hue: 80, staff_only: false }],
    places: new Map([
        ["frank", { no: 1, role: 2, standing: 0, until: 0, joined: NOW - 60 * D }],
        ["carol", { no: 2, role: 0, standing: 0, until: 0, joined: NOW - 20 * D }],
        // Invited by member 1, for a week.
        ["alice", { no: 1, role: 0, standing: 3, until: NOW + 6 * D, joined: 0 }],
    ]),
    topics: [
        {
            topic: { id: 1, category: 1, title: "First dovetails", pinned: false, closed: false, unlisted: false, author: { no: 1, account: "frank" }, created: NOW - 6 * D, bumped: NOW - 5 * D },
            posts: [post(1, [1, "frank"], 144, "Gappy, but they hold."), post(2, [2, "carol"], 120, "They all start gappy.")],
        },
    ],
    flags: [],
    log: [],
    notices: new Map(),
};

const garden: Stored = {
    community: {
        id: 4,
        slug: "gardening",
        name: "Backyard Growers",
        glyph: "🌱",
        hue: 140,
        description: "Vegetables, soil and patience. Members only, and anyone may join.",
        created: NOW - 30 * D,
        owner: "carol",
        members_only: true,
        invite_only: false,
        members_invite: false,
    },
    categories: [{ id: 1, name: "Beds", description: "", hue: 140, staff_only: false }],
    places: places(["carol", 2], ["niaj", 0], ["bob", 0]),
    topics: [],
    flags: [],
    log: [],
    notices: new Map(),
};

const refuse = (text: string): never => {
    throw new Error(text);
};

/** A page of `rows`, with cursors that mean something only here. */
const paged = <T>(rows: T[], page: Page): Connection<T> => {
    const cursor = (i: number) => `fx${(i * 7919 + 13).toString(36)}`;
    const index = (c: string) => (parseInt(c.slice(2), 36) - 13) / 7919;
    let from = 0;
    let to = rows.length;
    if (page.first !== null && page.last !== null) refuse("a page is `first` (+ `after`) or `last` (+ `before`), not both");
    if (page.first !== null) {
        if (page.after !== null) from = index(page.after) + 1;
        to = Math.min(rows.length, from + Math.min(page.first, 100));
    } else if (page.last !== null) {
        if (page.before !== null) to = index(page.before);
        from = Math.max(0, to - Math.min(page.last, 100));
    } else refuse("a page needs a size: `first` or `last`");
    const edges = rows.slice(from, to).map((node, i) => ({ node, cursor: cursor(from + i) }));
    return {
        edges,
        pageInfo: {
            hasNextPage: to < rows.length,
            hasPreviousPage: from > 0,
            startCursor: edges[0]?.cursor ?? "",
            endCursor: edges.at(-1)?.cursor ?? "",
        },
        block: 1,
    };
};

export const fixturePlugin = (user: string): ForumPlugin => {
    const all = [dev, founders, woodshop, garden];
    const state: ClientPluginState = { status: "live", reason: "", user, service: "forum", session: 1 };
    const handlers = new Map<EventName, Set<(args: never) => void>>();
    const emit = <K extends EventName>(event: K, args: Events[K]) =>
        handlers.get(event)?.forEach((handler) => (handler as (args: Events[K]) => void)(args));
    const read = new Map<string, number>(user === "alice" ? [["1/1", 1], ["1/2", 4], ["1/3", 2], ["1/4", 130]] : []);
    const drafts = new Map<string, [string, string]>();

    const of = (id: number) => all.find((s) => s.community.id === id) ?? refuse("no such community");
    const place = (s: Stored) => s.places.get(user);
    const isMember = (s: Stored, account = user) => {
        const p = s.places.get(account);
        return !!p && p.standing <= 1 && p.role !== 255;
    };
    const isStaff = (s: Stored) => isMember(s) && place(s)!.role >= 1;
    const readable = (s: Stored) => !s.community.members_only || isMember(s);
    const must = (s: Stored) => (readable(s) ? s : refuse("This community is members only."));
    const member = (s: Stored) => (isMember(s) ? place(s)! : refuse("You are not a member of this community."));
    const active = (s: Stored) => {
        const p = member(s);
        return p.standing === 1 && p.until > NOW ? refuse("You are silenced in this community.") : p;
    };
    const ref = (s: Stored, account: string): MemberRef => ({ no: s.places.get(account)?.no ?? 0, account });

    const communityOf = (s: Stored): Community => ({
        ...s.community,
        members: [...s.places.values()].filter((p) => p.standing <= 1).length,
        topics: s.topics.length,
        posts: s.topics.reduce((n, t) => n + t.posts.length, 0),
        last_activity: Math.max(s.community.created, ...s.topics.map((t) => t.topic.bumped)),
    });
    const topicOf = (s: Stored, t: StoredTopic): Topic => {
        const posters: MemberRef[] = [];
        for (const p of t.posts) if (!posters.some((x) => x.no === p.author.no) && posters.length < 4) posters.push(p.author);
        return {
            ...t.topic,
            replies: t.posts.length - 1,
            likes: t.posts.reduce((n, p) => n + p.likedBy.length, 0),
            last_poster: t.posts.at(-1)!.author,
            posters,
            read: read.get(`${s.community.id}/${t.topic.id}`) ?? 0,
        };
    };
    const postOf = (s: Stored, p: StoredPost): Post => {
        const visible = !p.deleted && (!p.hidden || isStaff(s) || p.author.account === user);
        const text = visible ? p.text : "";
        return {
            ...p,
            text,
            mentions: p.mentions.map((account) => ref(s, account)),
            likes: p.likedBy.length,
            liked: p.likedBy.includes(user),
            text_len: text.length,
            stored_len: text.length,
        };
    };
    const memberOf = (s: Stored, account: string, p: Place): Member => {
        const posts = s.topics.flatMap((t) => t.posts).filter((x) => x.author.account === account);
        return {
            no: p.no,
            account,
            role: p.role,
            topics: s.topics.filter((t) => t.topic.author.account === account).length,
            posts: posts.length,
            likes_received: posts.reduce((n, x) => n + x.likedBy.length, 0),
            last_post: Math.max(0, ...posts.map((x) => x.time)),
        };
    };
    const members = (s: Stored) => [...s.places.entries()].filter(([, p]) => p.standing <= 1).map(([account, p]) => memberOf(s, account, p));
    const membershipOf = (s: Stored): Membership | null => {
        const p = place(s);
        if (!p) return null;
        const notices = s.notices.get(user) ?? [];
        return {
            community: s.community.id,
            slug: s.community.slug,
            name: s.community.name,
            glyph: s.community.glyph,
            hue: s.community.hue,
            member_no: p.no,
            role: p.role,
            standing: p.standing,
            until: p.until,
            owner: s.community.owner === user,
            unseen: notices.filter((n) => !n.seen).length,
        };
    };
    const listed = (s: Stored, category: number) =>
        s.topics
            .filter((t) => !t.topic.unlisted && (!category || t.topic.category === category))
            .sort((a, b) => b.topic.bumped - a.topic.bumped);
    const topicIn = (s: Stored, id: number) => s.topics.find((t) => t.topic.id === id) ?? refuse("no such topic");
    const postIn = (s: Stored, topic: number, number: number) =>
        topicIn(s, topic).posts.find((p) => p.number === number) ?? refuse("no such post");

    /** A command: applied after a moment, as a block would, and then told. */
    const command = (apply: () => void, tell: () => void): Promise<string> =>
        new Promise((resolve, reject) => {
            if (!user) return reject(new Error("Sign in first."));
            window.setTimeout(() => {
                try {
                    apply();
                } catch (failure) {
                    return reject(failure);
                }
                resolve("fixture-transaction");
                tell();
            }, 500);
        });
    const notInFixture = () => Promise.reject(new Error("The dev fixture does not do this. Run against a chain."));

    const methods: { [K in keyof Methods]: (args: Methods[K]["args"]) => Methods[K]["result"] | Promise<Methods[K]["result"]> } = {
        communities: ({ page }) => paged([...all].map(communityOf).sort((a, b) => b.members - a.members), page),
        my_communities: ({ page }) => paged(all.map(membershipOf).filter((m): m is Membership => m !== null), page),
        community: ({ slug }) => {
            const s = all.find((x) => x.community.slug === slug);
            if (!s) return null;
            const open = readable(s);
            return {
                community: communityOf(s),
                readable: open,
                categories: open ? s.categories.map((c) => ({ ...c, topics: s.topics.filter((t) => t.topic.category === c.id && !t.topic.unlisted).length })) : [],
                pinned: open ? s.topics.filter((t) => t.topic.pinned).map((t) => topicOf(s, t)) : [],
                staff: members(s).filter((m) => m.role >= 1),
                membership: membershipOf(s),
            };
        },
        topics: ({ community, category, page }) => {
            const s = must(of(community));
            return paged(listed(s, category).map((t) => topicOf(s, t)), page);
        },
        topic: ({ community, topic }) => {
            const s = must(of(community));
            const t = s.topics.find((x) => x.topic.id === topic);
            return t ? topicOf(s, t) : null;
        },
        posts: ({ community, topic, page }) => {
            const s = must(of(community));
            return paged(topicIn(s, topic).posts.map((p) => postOf(s, p)), page);
        },
        likes: ({ community, topic, post, page }) => {
            const s = must(of(community));
            return paged(postIn(s, topic, post).likedBy.map((account) => ref(s, account)), page);
        },
        members: ({ community, page }) => paged(members(must(of(community))), page),
        member: ({ community, account }) => {
            const s = must(of(community));
            const p = s.places.get(account);
            return p && p.standing <= 1 ? memberOf(s, account, p) : null;
        },
        member_posts: ({ community, member: no, page }) => {
            const s = must(of(community));
            return paged(
                s.topics
                    .flatMap((t) => t.posts.filter((p) => p.author.no === no).map((p) => ({ topic: t.topic.id, post: p.number, time: p.time, title: t.topic.title })))
                    .sort((a, b) => b.time - a.time),
                page,
            );
        },
        notifications: ({ community, page }) => paged(of(community).notices.get(user) ?? [], page),
        review_queue: ({ community, page }) => {
            const s = of(community);
            return isStaff(s) ? paged(s.flags, page) : refuse("Staff only.");
        },
        staff_log: ({ community, page }) => {
            const s = of(community);
            return isStaff(s) ? paged(s.log, page) : refuse("Staff only.");
        },
        person: ({ account }): Person => ({ account, display_name: PEOPLE[account]?.display_name ?? "", bio: PEOPLE[account]?.bio ?? "", avatar: "" }),

        mark_read: ({ community, topic, post }) => {
            const key = `${community}/${topic}`;
            if ((read.get(key) ?? 0) < post) {
                read.set(key, post);
                window.setTimeout(() => emit("local_changed", { community }), 0);
            }
            return null;
        },
        mark_seen: ({ community }) => {
            const notices = of(community).notices.get(user) ?? [];
            if (notices.some((n) => !n.seen)) {
                notices.forEach((n) => (n.seen = true));
                window.setTimeout(() => emit("local_changed", { community }), 0);
            }
            return null;
        },
        save_draft: ({ community, topic, title, text }) => {
            if (title || text) drafts.set(`${community}/${topic}`, [title, text]);
            else drafts.delete(`${community}/${topic}`);
            window.setTimeout(() => emit("local_changed", { community }), 0);
            return null;
        },
        draft: ({ community, topic }) => drafts.get(`${community}/${topic}`) ?? ["", ""],

        join: ({ community }) => {
            const s = of(community);
            return command(
                () => {
                    if (s.community.invite_only) refuse("Joining this community is by invitation.");
                    if (place(s)?.standing === 2) refuse("You are banned from this community.");
                    s.places.set(user, { no: s.places.size + 1, role: 0, standing: 0, until: 0, joined: NOW });
                },
                () => emit("membership_changed", { community }),
            );
        },
        accept_invite: ({ community }) => {
            const s = of(community);
            return command(
                () => {
                    if (place(s)?.standing !== 3) refuse("No invitation is waiting.");
                    s.places.set(user, { no: s.places.size + 1, role: 0, standing: 0, until: 0, joined: NOW });
                },
                () => emit("membership_changed", { community }),
            );
        },
        decline_invite: ({ community }) => {
            const s = of(community);
            return command(
                () => void s.places.delete(user),
                () => emit("membership_changed", { community }),
            );
        },
        leave: ({ community }) => {
            const s = of(community);
            return command(
                () => void s.places.delete(user),
                () => emit("membership_changed", { community }),
            );
        },
        // NOT the plugin's drawing (that is Rust, in the plugin): the words as they were typed, a paragraph for each
        // block of lines. Enough to look at the page; nothing of Markdown, of a mention or of a quote is drawn here.
        render: ({ texts }) =>
            texts.map(({ text }) =>
                text
                    .split(/\n{2,}/)
                    .map((block) => `<p>${block.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/\n/g, "<br>")}</p>`)
                    .join(""),
            ),
        like: ({ community, topic, post, on }) => {
            const s = of(community);
            return command(
                () => {
                    active(s);
                    const p = postIn(s, topic, post);
                    p.likedBy = p.likedBy.filter((account) => account !== user);
                    if (on) p.likedBy.push(user);
                },
                () => emit("changed", { community, topic }),
            );
        },
        reply: ({ community, topic, reply_to, mentions, text }) => {
            const s = of(community);
            return command(
                () => {
                    const p = active(s);
                    const t = topicIn(s, topic);
                    if (t.topic.closed) refuse("This topic is closed.");
                    if (!text.trim()) refuse("A post needs some text.");
                    t.posts.push(post(t.posts.length + 1, [p.no, user], 0, text, { reply_to, mentions: mentions.filter((account) => isMember(s, account)) }));
                    t.topic.bumped = NOW;
                },
                () => emit("changed", { community, topic }),
            );
        },
        new_topic: ({ community, category, title, text }) => {
            const s = of(community);
            return command(
                () => {
                    const p = active(s);
                    const id = s.topics.length + 1;
                    s.topics.push({
                        topic: { id, category, title, pinned: false, closed: false, unlisted: false, author: { no: p.no, account: user }, created: NOW, bumped: NOW },
                        posts: [post(1, [p.no, user], 0, text)],
                    });
                },
                () => emit("changed", { community, topic: 0 }),
            );
        },
        edit_post: ({ community, topic, post: number, text }) => {
            const s = of(community);
            return command(
                () => {
                    active(s);
                    const p = postIn(s, topic, number);
                    if (p.author.account !== user && !isStaff(s)) refuse("Only the author or staff may edit a post.");
                    p.text = text;
                    p.edited = NOW;
                },
                () => emit("changed", { community, topic }),
            );
        },
        delete_post: ({ community, topic, post: number }) => {
            const s = of(community);
            return command(
                () => {
                    active(s);
                    const p = postIn(s, topic, number);
                    p.deleted = true;
                    p.text = "";
                },
                () => emit("changed", { community, topic }),
            );
        },
        hide_post: ({ community, topic, post: number, hidden }) => {
            const s = of(community);
            return command(
                () => {
                    if (!isStaff(s)) refuse("Staff only.");
                    postIn(s, topic, number).hidden = hidden;
                    s.flags = s.flags.filter((f) => !(f.topic === topic && f.post === number));
                },
                () => emit("changed", { community, topic }),
            );
        },
        resolve_flags: ({ community, topic, post: number }) => {
            const s = of(community);
            return command(
                () => {
                    if (!isStaff(s)) refuse("Staff only.");
                    s.flags = s.flags.filter((f) => !(f.topic === topic && f.post === number));
                },
                () => emit("changed", { community, topic }),
            );
        },
        set_topic_flags: ({ community, topic, pinned, closed, unlisted }) => {
            const s = of(community);
            return command(
                () => {
                    if (!isStaff(s)) refuse("Staff only.");
                    Object.assign(topicIn(s, topic).topic, { pinned, closed, unlisted });
                },
                () => emit("changed", { community, topic }),
            );
        },
        flag: ({ community, topic, post: number, reason }) => {
            const s = of(community);
            return command(
                () => {
                    const p = active(s);
                    s.flags.push({ topic, post: number, reporter: { no: p.no, account: user }, reason, time: NOW, title: topicIn(s, topic).topic.title });
                },
                () => emit("changed", { community, topic }),
            );
        },

        create_community: notInFixture,
        set_policy: notInFixture,
        set_meta: notInFixture,
        set_category: notInFixture,
        remove_category: notInFixture,
        transfer_ownership: notInFixture,
        invite: notInFixture,
        create_invite_link: notInFixture,
        join_with_link: notInFixture,
        set_role: notInFixture,
        silence: notInFixture,
        ban: notInFixture,
        unban: notInFixture,
        edit_topic: notInFixture,
    };

    return {
        call: (method, args) =>
            // An answer is never in the same turn, and a refusal is a rejection with the plugin's words.
            new Promise((resolve, reject) =>
                window.setTimeout(() => {
                    try {
                        resolve((methods[method] as (args: unknown) => never)(structuredClone(args)));
                    } catch (failure) {
                        reject(failure);
                    }
                }, 15),
            ).then((answer) => structuredClone(answer)) as never,
        on: (event, handler) => {
            const set = handlers.get(event) ?? new Set();
            handlers.set(event, set);
            set.add(handler as (args: never) => void);
            return () => set.delete(handler as (args: never) => void);
        },
        state: () => state,
        onState: (handler) => {
            handler(state);
            return () => undefined;
        },
        onSession: () => () => undefined,
    };
};
