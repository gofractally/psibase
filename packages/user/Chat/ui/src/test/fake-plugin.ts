// The client plugin, mocked at its API (../plugin.ts; ../../../DESIGN.md,
// "The client plugin's API"): conversations in memory that answer as the
// plugin does and every call written down, so that a test can say what the
// page asked. It also plays the chain's key row and the plugin's own
// rules that the page shows the refusals of (only the admin removes; a
// request has no attachment to give).
//
// IT ANSWERS THE PAGE'S LIVE QUERIES TOO (../reads.ts), as the plugin does:
// each open query at once, and again whenever what it selects is another
// (and never otherwise), whoever changed it. A test that changes what is
// in memory by hand says so (`told`), as the plugin's engine does.
// (The page's own reading of the plugin's bytes is ../reads-live.test.ts,
// over answers the plugin itself wrote.)
import { accountName, accountNumber } from "../../../../../shared-ui/lib/account-codec.ts";
import { accountNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
import type { ClientPluginState } from "@psibase/common-lib";

import type { ChatPlugin, Connection, ConvInfo, ConvLine, Events, Hex, Member, MessageLine, Methods, Page, Person, PersonState, Status } from "@/plugin";
import type { ChatReads, ListName, ListPage, Live, Place, Standing, ThreadPage } from "@/reads";

export type Call = { method: keyof Methods; args: Record<string, unknown> };
/** A live query the page opened: which, and with what. */
export type Asked =
    | { query: "standing" }
    | { query: ListName; first: number; after: Place | null }
    | { query: "conversation"; conv: Hex }
    | { query: "messages"; conv: Hex; last: number; before: number | null };

/** How the plugin words an account: its number's own text (the name where it is readable, `#` and 13 letters where it is hashed). */
export const worded = (account: string) => accountName(accountNumber(account));

type Conv = {
    conv: Hex;
    group: boolean;
    title: string;
    admin: string | null;
    members: string[];
    request: boolean;
    safety_changed: boolean;
    waiting: boolean;
    left: boolean;
    draft: string;
    /** A group's picture: what was set, by its (played) hash. */
    picture: { hash: string; mime: string; bytes: Hex } | null;
    read_to: number;
    /** How many lines it ever had: the next line's number. (A line that is deleted keeps its number.) */
    count: number;
    /** `n`: the line's number in the conversation, the cursor of `messages`. */
    messages: (MessageLine & { n: number; bytes?: Hex[] })[];
};

export const hex16 = (n: number): Hex => n.toString(16).padStart(32, "0");

/** What stands for the SHA-256 of a picture's bytes here: 64 hex digits that differ where the bytes do. */
export const pictureHash = (bytes: Hex): string => {
    let h = 2166136261;
    for (const c of bytes) h = Math.imul(h ^ c.charCodeAt(0), 16777619);
    return (h >>> 0).toString(16).padStart(8, "0").repeat(8);
};

/** 12:00 UTC of 10 December 2026: the middle of that day in every time zone a test is run in. */
export const NOON = Date.UTC(2026, 11, 10, 12);
export const DAY = 86_400_000;

/** The methods that answer whoever is signed in, whatever seed is open (the plugin's `mine()` is not asked). */
const ANSWERED_TO_ANYONE = new Set<string>(["make_seed_needed", "unlock", "settings_read", "settings_write", "contacts_lookup", "peer_in", "call_start", "call_accept", "call_decline", "call_hangup", "call_sdp"]);

export class FakePlugin implements ChatPlugin, ChatReads {
    calls: Call[] = [];
    /** Every live query that was opened, in order; `open`: how many are open now. */
    asked: Asked[] = [];
    open = 0;
    /** What every answer says as `followed`: the node sends the plugin the service's events. */
    followed = true;
    /** Why every live query ends, at once and saying so; "": they are answered. */
    ends = "";
    /** Each open live query: answers again if what it says is another. */
    private watches = new Set<() => void>();
    /** Each open live query: ends it, saying why. */
    private endings = new Set<(why: string) => void>();
    /** How often the plugin was told that the person opened Chat or came back to the list (`refresh`), and took it. */
    refreshed = 0;
    /**
     * THE SEED THAT IS OPEN HERE IS ANOTHER ACCOUNT'S than the one signed in (somebody else signed in after it was
     * opened): every method that answers or changes what is held fails with `locked`, and the queries say what a
     * device with no open seed says, until this account's seed is handed over (`unlock`).
     */
    anothers = false;
    /** The methods the plugin fails, and with what words: what a test makes it refuse, whatever it holds. */
    refuses = new Map<string, string>();
    private session = 1;
    private stateHandlers = new Set<(state: ClientPluginState) => void>();
    convs: Conv[] = [];
    /** Contacts and Profiles: who the account knows, and every account of the network (`state`: "no-key" never opened Chat). */
    contacts: Person[] = [];
    accounts = new Map<string, { name: string; avatar: string; state: PersonState }>();
    online = new Set<string>();
    /** The accounts a verified direct channel is open to. */
    direct = new Set<string>();
    /** Contacts' own: nicknames (lower case) only Contacts knows -> the account. */
    book = new Map<string, string>();
    /** Whether Contacts lets Chat look names up; "ask": it would ask the person first. */
    lookup: "allowed" | "ask" = "allowed";
    /** What the person answers when Contacts asks (`people_in_contacts`): "put-off" is the dock's own Not now, "hop" a page of its own. */
    contactsAnswer: "allow" | "declined" | "put-off" | "hop" = "allow";
    // ---- identity ----
    seed: Hex | null = null;
    /** The seed whose keys the chain has for the account; null: it has no key row. */
    chainSeed: Hex | null = null;
    keyVersion = 0;
    /** The account's file `apps/chat/identity` (sealed bytes, hex). */
    file: Hex | null = null;
    /** Work that waits for a transaction (`Status.pending`). */
    pending = 0;
    /** The typing and call methods answer as the plugin of today does: "not built yet". */
    built = true;
    private handlers: { [K in keyof Events]?: ((args: Events[K]) => void)[] } = {};
    private nextId = 1000;
    private nextCall = 1;
    now = NOON;

    /** `user`: who is signed in, as it was typed (the plugin's state says it so). */
    constructor(
        public user = "alice",
        public status_: ClientPluginState["status"] = "live",
    ) {
        this.account(this.me, "", true);
    }
    /** The account signed in as THE PLUGIN words it in everything it answers. */
    get me() {
        return worded(this.user);
    }

    // ---- what a test puts there ----

    /** The account has its keys and they are the chain's: what most tests start from. */
    ready(seed: Hex = "11".repeat(32)) {
        this.seed = this.chainSeed = seed;
        this.keyVersion = 1;
        return this;
    }
    /** An account of the network. `opened`: it has opened Chat (it has a chat key). */
    account(account: string, name = "", opened = true, avatar = "") {
        this.accounts.set(account, { name, avatar, state: opened ? "ready" : "no-key" });
        return this;
    }
    contact(account: string, nickname = "", name = "", opened = true, avatar = "") {
        this.account(account, name, opened, avatar);
        this.contacts.push({ account, nickname, name, avatar, state: opened ? "ready" : "no-key", me: false });
        return this;
    }
    /** The key an account that never opened Chat now has: what waited for it goes. */
    opens(account: string) {
        this.accounts.get(account)!.state = "ready";
        for (const c of this.convs.filter((x) => !x.group && x.members.includes(account)))
            for (const line of c.messages.filter((m) => m.state === "waiting")) {
                line.state = "sent";
                line.note = "";
                c.waiting = false;
                this.emit("changed", { conv: c.conv });
            }
        return this;
    }
    dm(n: number, peer: string, more: Partial<Conv> = {}) {
        if (!this.accounts.has(peer)) this.account(peer);
        this.convs.push({ conv: hex16(n), group: false, title: this.shown(peer), admin: null, members: [this.me, peer], request: false, safety_changed: false, waiting: false, left: false, draft: "", picture: null, read_to: 0, count: 0, messages: [], ...more });
        return this;
    }
    group(n: number, title: string, members: string[], admin = this.me, more: Partial<Conv> = {}) {
        members.forEach((m) => this.accounts.has(m) || this.account(m));
        this.convs.push({ conv: hex16(n), group: true, title, admin, members, request: false, safety_changed: false, waiting: false, left: false, draft: "", picture: null, read_to: 0, count: 0, messages: [], ...more });
        return this;
    }
    /** A line of conversation `n`. `at`: ms; a text of somebody else's counts as unread until `mark_read`. */
    say(n: number, from: string, text: string, at: number, more: Partial<MessageLine & { bytes: Hex[] }> = {}) {
        const conv = this.conv(hex16(n));
        const line = { n: conv.count++, id: hex16(this.nextId++), from, mine: from === this.me, sent_ms: at, kind: "text" as const, text, reply_to: null, reply_preview: null, reactions: [], attachments: [], state: "sent" as const, note: "", ...more };
        conv.messages.push(line);
        return line;
    }
    /** Who knocked ("X wants to write to you"). */
    knocked: string[] = [];
    made(method: keyof Methods) {
        return this.calls.filter((call) => call.method === method).map((call) => call.args);
    }
    emit<K extends keyof Events>(event: K, args: Events[K]) {
        for (const handler of [...(this.handlers[event] ?? [])]) handler(args);
        // (What the plugin says by an event it changed in memory first: its open queries answer.)
        this.told();
    }
    /** What is in memory was changed: every open live query whose answer is now another answers again. */
    told() {
        for (const answer of [...this.watches]) answer();
    }
    conv(conv: Hex) {
        const found = this.convs.find((c) => c.conv === conv);
        if (!found) throw new Error("There is no such conversation.");
        return found;
    }
    private shown(account: string) {
        return this.contacts.find((c) => c.account === account)?.nickname || this.accounts.get(account)?.name || account;
    }

    // ---- the plugin ----

    state(): ClientPluginState {
        return { status: this.status_, reason: "", user: this.user, service: "chat", session: this.session };
    }
    onState(handler: (state: ClientPluginState) => void) {
        this.stateHandlers.add(handler);
        handler(this.state());
        return () => void this.stateHandlers.delete(handler);
    }
    /**
     * THE PLUGIN WAS STARTED AGAIN: the session the page talked to is over. As common-lib does it, in one turn: every
     * open live query ends saying so, then the state says the new session. The new plugin has no seed yet.
     */
    restart() {
        this.session++;
        this.seed = null;
        for (const end of [...this.endings]) end("the session ended: the plugin was started again");
        for (const handler of [...this.stateHandlers]) handler(this.state());
    }
    onSession() {
        return () => {};
    }
    on<K extends keyof Events>(event: K, handler: (args: Events[K]) => void) {
        const list = (this.handlers[event] ??= []) as ((args: Events[K]) => void)[];
        list.push(handler);
        return () => {
            list.splice(list.indexOf(handler), 1);
        };
    }

    // ---- its live queries (../reads.ts) ----

    /** One open live query: `says` is asked now and at each `told`, and told on when it is another. */
    private watch<T>(asked: Asked, says: () => T | undefined, tell: (now: Live<T>) => void): () => void {
        this.asked.push(asked);
        this.open++;
        let said: string | undefined;
        let over = false;
        const close = () => {
            if (over) return;
            over = true;
            this.open--;
            this.watches.delete(answer);
            this.endings.delete(end);
        };
        /** The query is over, and not by the page's own closing: said once, with why. */
        const end = (why: string) => {
            if (over) return;
            close();
            tell({ data: undefined, error: why, pending: false, followed: false });
        };
        const answer = () => {
            if (over) return;
            if (this.ends) return end(this.ends);
            const now: Live<T> = { data: says(), error: undefined, pending: this.sending(), followed: this.followed };
            const text = JSON.stringify(now);
            if (text === said) return;
            said = text;
            tell(now);
        };
        this.watches.add(answer);
        this.endings.add(end);
        // (Never while it is being opened: an answer comes to a page as a message.)
        void Promise.resolve().then(answer);
        return close;
    }
    /** Something of the person's own is on its way to the chain. */
    private sending() {
        return this.convs.some((c) => c.messages.some((m) => m.mine && m.state === "sending"));
    }
    standing(tell: (now: Live<Standing>) => void) {
        return this.watch(
            { query: "standing" },
            () => {
                const { user, unlocked, published, mismatch, key_version, pending } = this.statusNow();
                return { status: { user, unlocked, published, mismatch, key_version, pending }, knocks: [...this.knocked] };
            },
            tell,
        );
    }
    /** A line's place in the order of the lists: the time its last line says, then the conversation. */
    private placeOf(line: ConvLine): Place {
        return Number(line.last_at_ms).toString(16).padStart(16, "0") + line.conv;
    }
    list(which: ListName, first: number, after: Place | null, tell: (now: Live<ListPage>) => void) {
        const time = (place: Place) => place.slice(0, 16);
        const conv = (place: Place) => place.slice(16);
        // The latest first; of the same time, the conversations in the order of their ids.
        const later = (x: Place, y: Place) => (time(x) !== time(y) ? time(x) > time(y) : conv(x) < conv(y));
        return this.watch<ListPage>(
            { query: which, first, after },
            () => {
                // (The seed is not open: the plugin says of the lists nothing yet.)
                if (!this.mine) return undefined;
                const all = this.convs
                    .filter((c) => c.request === (which === "requests"))
                    .map((c) => this.lineOf(c))
                    .sort((x, y) => (later(this.placeOf(x), this.placeOf(y)) ? -1 : 1));
                const rest = after === null ? all : all.filter((line) => later(after, this.placeOf(line)));
                const rows = rest.slice(0, Math.min(first, 100));
                return { rows, more: rows.length < rest.length, next: rows.length ? this.placeOf(rows[rows.length - 1]) : null };
            },
            tell,
        );
    }

    conversation(conv: Hex, tell: (now: Live<ConvInfo | null>) => void) {
        return this.watch<ConvInfo | null>(
            { query: "conversation", conv },
            () => {
                if (!this.mine) return undefined;
                const c = this.convs.find((x) => x.conv === conv);
                return c ? this.infoOf(c) : null;
            },
            tell,
        );
    }
    /** As the plugin: a page is the NUMBERS `[before - last, before)`, and what was deleted of them is not a line. */
    messages(conv: Hex, last: number, before: number | null, tell: (now: Live<ThreadPage>) => void) {
        return this.watch<ThreadPage>(
            { query: "messages", conv, last, before },
            () => {
                if (!this.mine) return undefined;
                const c = this.convs.find((x) => x.conv === conv);
                if (!c) return { rows: [], more: false, next: null };
                const end = before === null ? c.count : Math.min(before, c.count);
                const start = Math.max(0, end - Math.min(last, 100));
                // (A request's attachments are not told of at all.)
                const rows = c.messages.filter((m) => m.n >= start && m.n < end).map(({ bytes: _bytes, n, ...line }) => ({ n, line: c.request ? { ...line, attachments: [] } : line }));
                return { rows, more: start > 0, next: start < end ? start : null };
            },
            tell,
        );
    }
    /** (As ../reads-live.ts: the plugin's `refresh`, and a refusal is taken quietly.) */
    refresh() {
        void this.call("refresh", {}).catch(() => undefined);
    }
    /** What is held is the signed-in account's to ask for. */
    private get mine() {
        return this.seed !== null && !this.anothers;
    }
    /** As the plugin says who is in a conversation: a group's members, the person among them; of a conversation of two, the other account (of the one with oneself, the account itself). */
    private infoOf(c: Conv): ConvInfo {
        const members = c.group ? c.members : [c.members.find((m) => m !== this.me) ?? this.me];
        return {
            conv: c.conv,
            group: c.group,
            title: c.title,
            admin: c.admin,
            members: members.map((m) => this.memberOf(m)),
            request: c.request,
            safety_changed: c.safety_changed,
            draft: c.draft,
            left: c.left,
            picture: c.group && !c.request ? (c.picture?.hash ?? null) : null,
            direct: c.members.some((m) => m !== this.me) && c.members.every((m) => m === this.me || this.direct.has(m)),
        };
    }

    /** A page of `all`, with the row's place in it as the cursor. */
    private page<T>(all: T[], page: Page): Connection<T> {
        let from = 0;
        let to = all.length;
        if (page.after !== null) from = Number(page.after) + 1;
        if (page.before !== null) to = Number(page.before);
        if (page.first !== null) to = Math.min(to, from + page.first);
        else if (page.last !== null) from = Math.max(from, to - page.last);
        const edges = all.slice(from, to).map((node, i) => ({ node, cursor: String(from + i) }));
        return { edges, pageInfo: { hasNextPage: to < all.length, hasPreviousPage: from > 0, startCursor: edges[0]?.cursor ?? "", endCursor: edges.at(-1)?.cursor ?? "" } };
    }
    private lineOf(c: Conv): ConvLine {
        const lastLine = c.messages.at(-1);
        // (The conversation with oneself has one member: its peer is the account itself.)
        const peer = c.group ? null : (c.members.find((m) => m !== this.me) ?? this.me);
        return {
            conv: c.conv,
            group: c.group,
            peer,
            title: c.title,
            last_text: lastLine?.text ?? "",
            last_at_ms: Number(lastLine?.sent_ms ?? 0),
            last_from: lastLine?.from ?? null,
            unread: c.messages.filter((m) => !m.mine && m.kind === "text" && Number(m.sent_ms) > c.read_to).length,
            request: c.request,
            safety_changed: c.safety_changed,
            online: !!peer && peer !== this.me && this.online.has(peer),
            waiting: c.waiting,
            picture: c.group && !c.request ? (c.picture?.hash ?? null) : null,
        };
    }
    private memberOf(account: string): Member {
        const contact = this.contacts.find((c) => c.account === account);
        const known = this.accounts.get(account);
        return { account, name: known?.name ?? "", nickname: contact?.nickname ?? "", avatar: known?.avatar ?? "", online: this.online.has(account) };
    }
    private statusNow(): Status {
        return {
            // (Who is signed in, as the host has the name: as it was typed.)
            user: this.user,
            unlocked: this.mine,
            published: this.mine && this.seed === this.chainSeed,
            mismatch: this.mine && this.chainSeed !== null && this.seed !== this.chainSeed,
            // (Another account's seed is open: nothing is known of this one but who it is and how introductions travel.)
            key_version: this.anothers ? 0 : this.keyVersion,
            device: this.mine ? "d1".repeat(16) : "",
            introducer: "none",
            pending: this.anothers ? 0 : this.pending,
        };
    }

    async call<K extends keyof Methods>(method: K, args: Methods[K]["args"]): Promise<Methods[K]["result"]> {
        this.calls.push({ method, args: args as Record<string, unknown> });
        if (this.anothers && !ANSWERED_TO_ANYONE.has(method)) throw new Error("locked");
        const refused = this.refuses.get(method);
        if (refused !== undefined) throw new Error(refused);
        const a = args as Record<string, never>;
        const answer = (): unknown => {
            switch (method as keyof Methods) {
                case "status":
                case "knocks":
                    // (The page shows these by a live query, `standing`.)
                    throw new Error(`${method}: the page asks this by a live query`);
                case "make_seed_needed":
                    return this.chainSeed === null;
                case "unlock":
                    if (!/^[0-9a-f]{64}$/.test(a.seed)) throw new Error("a chat seed is 32 bytes");
                    this.seed = a.seed;
                    this.anothers = false;
                    this.emit("status", {});
                    this.emit("changed", { conv: "" });
                    return this.statusNow();
                case "publish_keys":
                    if (this.seed === null) throw new Error("Chat has no key to publish.");
                    if (this.chainSeed !== this.seed) {
                        this.chainSeed = this.seed;
                        this.keyVersion += 1;
                    }
                    this.emit("status", {});
                    return this.statusNow();
                case "sync": {
                    const had = this.pending;
                    this.pending = 0;
                    this.told();
                    return had ? 1 : 0;
                }
                case "retry": {
                    const line = this.conv(a.conv).messages.find((m) => m.id === a.id && m.state === "failed");
                    if (!line) throw new Error("that message did not fail");
                    line.state = "sending";
                    line.note = "";
                    this.emit("changed", { conv: a.conv });
                    return null;
                }
                case "settings_read":
                    return this.file;
                case "settings_write":
                    this.file = a.bytes;
                    return null;
                case "conversations":
                    return this.page(
                        this.convs.map((c) => this.lineOf(c)).sort((x, y) => Number(y.last_at_ms) - Number(x.last_at_ms)),
                        (args as Methods["conversations"]["args"]).page,
                    );
                case "conversation":
                case "messages":
                    // (The page shows these by live queries of the same names.)
                    throw new Error(`${method}: the page asks this by a live query`);
                case "opened":
                    if (this.seed === null) throw new Error("locked");
                    this.conv(a.conv);
                    return null;
                case "refresh":
                    if (this.seed === null) throw new Error("locked: the chat seed has not been opened on this device yet");
                    this.refreshed++;
                    return null;
                case "attachment": {
                    const { conv, id, index } = args as Methods["attachment"]["args"];
                    const c = this.conv(conv);
                    if (c.request) throw new Error("Accept the request to see what is attached.");
                    const bytes = c.messages.find((m) => m.id === id)?.bytes?.[index];
                    if (bytes === undefined) throw new Error("There is no such attachment.");
                    return bytes;
                }
                case "send_text": {
                    const s = args as Methods["send_text"]["args"];
                    const c = this.conv(s.conv);
                    const answered = s.reply_to ? c.messages.find((m) => m.id === s.reply_to) : undefined;
                    // Nobody else there: a note to self is read, a line in a group of one is sent. To an account with no chat key: it waits.
                    const others = c.members.filter((m) => m !== this.me);
                    const unopened = others.filter((m) => this.accounts.get(m)?.state === "no-key");
                    if (unopened.length) c.waiting = true;
                    const line = this.say(Number.parseInt(s.conv, 16), this.me, s.text, (this.now += 1000), {
                        state: others.length === 0 ? (c.group ? "sent" : "read") : unopened.length ? "waiting" : "sending",
                        note: unopened.length ? `${unopened.join(", ")} has not opened Chat yet. This waits on this device and is sent the first time they open Chat.` : "",
                        reply_to: s.reply_to,
                        reply_preview: answered?.text ?? null,
                        attachments: s.attachments.map((at, index) => ({ index, name: at.name, mime: at.mime, size: at.bytes.length / 2 })),
                        bytes: s.attachments.map((at) => at.bytes),
                    });
                    this.emit("changed", { conv: c.conv });
                    return line.id;
                }
                case "react": {
                    const r = args as Methods["react"]["args"];
                    const line = this.conv(r.conv).messages.find((m) => m.id === r.target);
                    if (!line) throw new Error("There is no such message.");
                    let reaction = line.reactions.find((x) => x.emoji === r.emoji);
                    if (r.on) {
                        if (!reaction) line.reactions.push((reaction = { emoji: r.emoji, by: [] }));
                        if (!reaction.by.includes(this.me)) reaction.by.push(this.me);
                    } else if (reaction) reaction.by = reaction.by.filter((by) => by !== this.me);
                    line.reactions = line.reactions.filter((x) => x.by.length);
                    this.emit("changed", { conv: r.conv });
                    return null;
                }
                case "delete_for_me": {
                    const c = this.conv(a.conv);
                    c.messages = c.messages.filter((m) => m.id !== a.id);
                    this.emit("changed", { conv: c.conv });
                    return null;
                }
                case "mark_read": {
                    const c = this.conv(a.conv);
                    const to = Math.max(0, ...c.messages.map((m) => Number(m.sent_ms)));
                    if (to !== c.read_to) {
                        c.read_to = to;
                        this.emit("changed", { conv: c.conv });
                    }
                    return null;
                }
                case "set_draft":
                    this.conv(a.conv).draft = a.text;
                    // (An open query that shows the conversation says its draft.)
                    this.told();
                    return null;
                case "knocks_out":
                    return [];
                case "peer_in":
                case "knock_sent":
                    return null;
                case "typing":
                    if (!this.built) throw new Error("not built yet");
                    return null;
                case "open_dm": {
                    const account: string = a.account;
                    if (!this.accounts.has(account)) throw new Error(`there is no account named ${account}`);
                    const self = account === this.me;
                    let c = this.convs.find((x) => !x.group && (self ? x.members.every((m) => m === account) : x.members.includes(account)));
                    if (!c) {
                        this.dm(this.nextId++, account, self ? { title: "Notes to self", members: [account] } : {});
                        c = this.convs.at(-1)!;
                    }
                    return c.conv;
                }
                case "create_group": {
                    const g = args as Methods["create_group"]["args"];
                    if (g.members.length + 1 > 32) throw new Error("A group has at most 32 members.");
                    const keyless = g.members.find((m) => this.accounts.get(m)?.state !== "ready");
                    if (keyless) throw new Error(`${keyless} has no chat key yet: an account can be added to a group after it has opened Chat`);
                    const n = this.nextId++;
                    this.group(n, g.name, [this.me, ...g.members]);
                    this.say(n, this.me, g.name, (this.now += 1000), { kind: "group", note: "created" });
                    if (g.picture) {
                        if (g.picture.bytes.length / 2 > 8192) throw new Error("a group's picture is 1 to 8192 bytes: the view makes it small before it is set");
                        this.conv(hex16(n)).picture = { hash: pictureHash(g.picture.bytes), ...g.picture };
                        this.say(n, this.me, pictureHash(g.picture.bytes), (this.now += 1000), { kind: "group", note: "picture" });
                    }
                    this.emit("changed", { conv: hex16(n) });
                    return hex16(n);
                }
                case "add_members": {
                    const g = args as Methods["add_members"]["args"];
                    const c = this.conv(g.conv);
                    if (c.members.length + g.members.length > 32) throw new Error("A group has at most 32 members.");
                    c.members.push(...g.members);
                    this.say(Number.parseInt(g.conv, 16), this.me, g.members.join(" "), (this.now += 1000), { kind: "group", note: "added" });
                    this.emit("changed", { conv: c.conv });
                    return null;
                }
                case "remove_members": {
                    const g = args as Methods["remove_members"]["args"];
                    const c = this.conv(g.conv);
                    if (c.admin !== this.me) throw new Error("Only the group's admin can remove a member.");
                    c.members = c.members.filter((m) => !g.members.includes(m));
                    this.say(Number.parseInt(g.conv, 16), this.me, g.members.join(" "), (this.now += 1000), { kind: "group", note: "removed" });
                    this.emit("changed", { conv: c.conv });
                    return null;
                }
                case "rename_group": {
                    const c = this.conv(a.conv);
                    c.title = a.name;
                    this.say(Number.parseInt(a.conv, 16), this.me, a.name, (this.now += 1000), { kind: "group", note: "renamed" });
                    this.emit("changed", { conv: c.conv });
                    return null;
                }
                case "set_group_picture": {
                    const g = args as Methods["set_group_picture"]["args"];
                    const c = this.conv(g.conv);
                    if (!c.members.includes(this.me)) throw new Error("you are not a member of this group any more");
                    if (g.bytes.length / 2 > 8192) throw new Error("a group's picture is 1 to 8192 bytes: the view makes it small before it is set");
                    c.picture = { hash: pictureHash(g.bytes), mime: g.mime, bytes: g.bytes };
                    this.say(Number.parseInt(g.conv, 16), this.me, c.picture.hash, (this.now += 1000), { kind: "group", note: "picture" });
                    this.emit("changed", { conv: c.conv });
                    return null;
                }
                case "remove_group_picture": {
                    const c = this.conv(a.conv);
                    if (c.picture) {
                        c.picture = null;
                        this.say(Number.parseInt(a.conv, 16), this.me, "", (this.now += 1000), { kind: "group", note: "picture" });
                        this.emit("changed", { conv: c.conv });
                    }
                    return null;
                }
                case "group_picture": {
                    const c = this.conv(a.conv);
                    if (c.request) throw new Error("accept the request to see its picture");
                    if (!c.picture) throw new Error("this group has no picture on this device");
                    return c.picture;
                }
                case "leave_group":
                    this.convs = this.convs.filter((c) => c.conv !== a.conv);
                    this.emit("changed", { conv: a.conv });
                    return null;
                case "accept_request":
                    this.conv(a.conv).request = false;
                    this.emit("changed", { conv: a.conv });
                    return null;
                case "decline_request":
                    this.convs = this.convs.filter((c) => c.conv !== a.conv);
                    this.emit("changed", { conv: a.conv });
                    return null;
                case "acknowledge_safety":
                    this.conv(a.conv).safety_changed = false;
                    this.emit("changed", { conv: a.conv });
                    return null;
                case "people":
                case "people_in_contacts": {
                    const filter = (a.filter as string).trim().toLowerCase();
                    const found = this.contacts.filter((c) => !filter || [c.account, c.nickname, c.name].some((text) => text.toLowerCase().includes(filter))).map((c) => ({ ...c, state: this.accounts.get(c.account)?.state ?? c.state }));
                    // The account itself, first: "Notes to self".
                    const own = this.accounts.get(this.me);
                    if (!filter || this.me.includes(filter) || "notes to self".startsWith(filter)) found.unshift({ account: this.me, nickname: "", name: own?.name ?? "", avatar: own?.avatar ?? "", state: "ready", me: true });
                    // The name that was typed: an account (with or without a chat key), or none.
                    const exact = this.accounts.get(filter);
                    const nameLike = accountNamePattern.test(filter);
                    const stands = this.lookup === "allowed" || (method === "people_in_contacts" && this.contactsAnswer === "allow") ? this.book.has(filter) : false;
                    if (exact && filter !== this.me && !found.some((c) => c.account === filter)) found.push({ account: filter, nickname: "", name: exact.name, avatar: exact.avatar, state: exact.state, me: false });
                    else if (!exact && nameLike && !stands) found.push({ account: filter, nickname: "", name: "", avatar: "", state: "no-account", me: false });
                    if (method === "people_in_contacts") {
                        if (this.lookup === "ask") {
                            if (this.contactsAnswer === "declined") throw new Error("declined: you did not let chat look up your contacts' names");
                            if (this.contactsAnswer === "put-off") throw new Error("needs-user: contacts chat-resolve-1: whether chat may look up names in your contacts is yours to decide, in contacts");
                            if (this.contactsAnswer === "hop")
                                throw Object.assign(new Error("needs-user: contacts chat-resolve-1: whether chat may look up names in your contacts is yours to decide, in contacts"), { needs: { app: "contacts", hop: "hop-1" } });
                        }
                        this.lookup = "allowed";
                    }
                    const known = this.lookup === "allowed" ? this.book.get(filter) : undefined;
                    const said = known ? this.accounts.get(known) : undefined;
                    if (known && said && !found.some((c) => c.account === known)) found.push({ account: known, nickname: filter, name: said.name, avatar: said.avatar, state: said.state, me: false });
                    return found;
                }
                case "contacts_lookup":
                    return this.lookup === "allowed";
                case "call_start": {
                    if (!this.built) throw new Error("not built yet");
                    const s = args as Methods["call_start"]["args"];
                    const call = hex16(0xca11 + this.nextCall++);
                    this.emit("call", { call, conv: s.conv, from: this.me, video: s.video, state: "ringing-out", reason: "", verified: false, peers: [] });
                    return call;
                }
                case "call_accept":
                case "call_decline":
                case "call_hangup":
                    return null;
                default:
                    // (The carriers' reports: taken and not answered.)
                    if (!this.built) throw new Error("not built yet");
                    return null;
            }
        };
        return answer() as Methods[K]["result"];
    }
}
