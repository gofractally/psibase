// The client plugin, mocked at its API (../plugin.ts; ../../../DESIGN.md,
// "The client plugin's API"): conversations in memory that answer as the
// plugin does and every call written down, so that a test can say what the
// page asked. It also plays the chain's key row and the plugin's own
// rules that the page shows the refusals of (only the admin removes; a
// request has no attachment to give).
import type { ClientPluginState } from "@psibase/common-lib";

import type { ChatPlugin, Connection, ConvInfo, ConvLine, Events, Hex, KeysState, Member, MessageLine, Methods, Page, Person, PersonState, Settings, Space, Status } from "@/plugin";

export type Call = { method: keyof Methods; args: Record<string, unknown> };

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
    messages: (MessageLine & { bytes?: Hex[] })[];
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

export const NO_ROOM = "This setting is kept on this device only for now. Chat has no room in your Files yet: give it room (below), and your other devices will have it too.";

export class FakePlugin implements ChatPlugin {
    calls: Call[] = [];
    convs: Conv[] = [];
    /** Contacts and Profiles: who the account knows, and every account of the network (`state`: "no-key" has not signed in yet). */
    contacts: Person[] = [];
    accounts = new Map<string, { name: string; avatar: string; state: PersonState }>();
    online = new Set<string>();
    /** The accounts a verified direct channel is open to. */
    direct = new Set<string>();
    /** The groups a call is on in that this device is not in. */
    callOn = new Set<string>();
    /** Contacts' own: nicknames (lower case) only Contacts knows -> the account. */
    book = new Map<string, string>();
    /** Whether Contacts lets Chat look names up; "ask": it would ask the person first. */
    lookup: "allowed" | "ask" = "allowed";
    /** What the person answers when Contacts asks (`people_in_contacts`): "put-off" is the dock's own Not now, "hop" a page of its own. */
    contactsAnswer: "allow" | "declined" | "put-off" | "hop" = "allow";
    // ---- the account's keys ----
    /** What `open` answers (`KeysState`): what the vault and the network would make of this account on this device. */
    keysWillBe: KeysState = "pending";
    /** Chat is open (`open` answered "ready"). */
    opened = false;
    /** What `status().keys` says while Chat is not open. */
    private said: KeysState = "";
    keyVersion = 0;
    /** Work that waits for a transaction (`Status.pending`). */
    pending = 0;
    /** The typing and call methods answer as the plugin of today does: "not built yet". */
    built = true;
    private handlers: { [K in keyof Events]?: ((args: Events[K]) => void)[] } = {};
    private nextId = 1000;
    private nextCall = 1;
    now = NOON;

    constructor(
        public user = "alice",
        private status_: ClientPluginState["status"] = "live",
    ) {
        this.account(user, "", true);
    }

    // ---- what a test puts there ----

    /** The account's key roots are on the network and its vault is open here: what most tests start from. */
    ready() {
        this.keysWillBe = "ready";
        this.keyVersion = 1;
        return this;
    }
    /** What stands in the way from now on (or nothing: "ready"), as the plugin says it when it happens. */
    keysBecome(state: KeysState) {
        this.keysWillBe = state;
        if (state !== "ready" && this.opened) {
            this.opened = false;
            this.said = state;
            this.emit("status", {});
        }
        return this;
    }
    /** An account of the network. `opened`: it has signed in (its key roots are on the network). */
    account(account: string, name = "", opened = true, avatar = "") {
        this.accounts.set(account, { name, avatar, state: opened ? "ready" : "no-key" });
        return this;
    }
    contact(account: string, nickname = "", name = "", opened = true, avatar = "") {
        this.account(account, name, opened, avatar);
        this.contacts.push({ account, nickname, name, avatar, state: opened ? "ready" : "no-key", me: false });
        return this;
    }
    /** An account that had not signed in does: what waited for it goes. */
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
        this.convs.push({ conv: hex16(n), group: false, title: this.shown(peer), admin: null, members: [this.user, peer], request: false, safety_changed: false, waiting: false, left: false, draft: "", picture: null, read_to: 0, messages: [], ...more });
        return this;
    }
    group(n: number, title: string, members: string[], admin = this.user, more: Partial<Conv> = {}) {
        members.forEach((m) => this.accounts.has(m) || this.account(m));
        this.convs.push({ conv: hex16(n), group: true, title, admin, members, request: false, safety_changed: false, waiting: false, left: false, draft: "", picture: null, read_to: 0, messages: [], ...more });
        return this;
    }
    /** A line of conversation `n`. `at`: ms; a text of somebody else's counts as unread until `mark_read`. */
    say(n: number, from: string, text: string, at: number, more: Partial<MessageLine & { bytes: Hex[] }> = {}) {
        const conv = this.conv(hex16(n));
        const line = { id: hex16(this.nextId++), from, mine: from === this.user, sent_ms: at, kind: "text" as const, text, reply_to: null, reply_preview: null, reactions: [], attachments: [], state: "sent" as const, note: "", ...more };
        conv.messages.push(line);
        return line;
    }
    /** The person's settings, the room Chat has in Files, and what Files answers when asked for room ("yes", or the plugin's failure). */
    settings: Settings = { hide_length: true };
    settingsNote = "";
    space: Space = { granted: false, quota: 0, used: 0 };
    filesAnswer = "yes";
    /** Who knocked ("X wants to write to you"). */
    knocked: string[] = [];
    made(method: keyof Methods) {
        return this.calls.filter((call) => call.method === method).map((call) => call.args);
    }
    emit<K extends keyof Events>(event: K, args: Events[K]) {
        for (const handler of [...(this.handlers[event] ?? [])]) handler(args);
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
        return { status: this.status_, reason: "", user: this.user, service: "chat", session: 1 };
    }
    onState(handler: (state: ClientPluginState) => void) {
        handler(this.state());
        return () => {};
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
        const peer = c.group ? null : (c.members.find((m) => m !== this.user) ?? this.user);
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
            online: !!peer && peer !== this.user && this.online.has(peer),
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
            user: this.user,
            keys: this.opened ? "ready" : this.said,
            key_version: this.opened ? this.keyVersion : 0,
            device: this.opened ? "d1".repeat(16) : "",
            introducer: "none",
            pending: this.pending,
        };
    }

    async call<K extends keyof Methods>(method: K, args: Methods[K]["args"]): Promise<Methods[K]["result"]> {
        this.calls.push({ method, args: args as Record<string, unknown> });
        const a = args as Record<string, never>;
        const answer = (): unknown => {
            switch (method as keyof Methods) {
                case "status":
                    return this.statusNow();
                case "open": {
                    const was = this.opened;
                    this.opened = this.keysWillBe === "ready";
                    this.said = this.keysWillBe;
                    if (this.opened && !was) {
                        this.emit("status", {});
                        this.emit("changed", { conv: "" });
                    }
                    return this.statusNow();
                }
                case "settings":
                    return { ...this.settings };
                case "set_settings":
                    this.settings = { ...(args as Methods["set_settings"]["args"]).settings };
                    this.settingsNote = this.space.granted ? "" : NO_ROOM;
                    return null;
                case "settings_note":
                    return this.settingsNote;
                case "space":
                    return { ...this.space };
                case "files_room":
                    if (this.filesAnswer !== "yes") throw new Error(this.filesAnswer);
                    this.space = { granted: true, quota: 16 << 20, used: 60 };
                    this.settingsNote = "";
                    return { ...this.space };
                case "sync": {
                    const had = this.pending;
                    this.pending = 0;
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
                case "conversations":
                    return this.page(
                        this.convs.map((c) => this.lineOf(c)).sort((x, y) => Number(y.last_at_ms) - Number(x.last_at_ms)),
                        (args as Methods["conversations"]["args"]).page,
                    );
                case "conversation": {
                    const c = this.conv(a.conv);
                    return { conv: c.conv, group: c.group, title: c.title, admin: c.admin, members: c.members.map((m) => this.memberOf(m)), request: c.request, safety_changed: c.safety_changed, draft: c.draft, left: c.left, picture: c.group && !c.request ? (c.picture?.hash ?? null) : null, direct: c.members.some((m) => m !== this.user) && c.members.every((m) => m === this.user || this.direct.has(m)), call_on: this.callOn.has(c.conv) } satisfies ConvInfo;
                }
                case "messages": {
                    const c = this.conv(a.conv);
                    // (A request's attachments are not told of at all.)
                    const lines = c.messages.map(({ bytes: _bytes, ...line }) => (c.request ? { ...line, attachments: [] } : line));
                    return this.page(lines, (args as Methods["messages"]["args"]).page);
                }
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
                    // Nobody else there: a note to self is read, a line in a group of one is sent. To an account that has not signed in: it waits.
                    const others = c.members.filter((m) => m !== this.user);
                    const unopened = others.filter((m) => this.accounts.get(m)?.state === "no-key");
                    if (unopened.length) c.waiting = true;
                    const line = this.say(Number.parseInt(s.conv, 16), this.user, s.text, (this.now += 1000), {
                        state: others.length === 0 ? (c.group ? "sent" : "read") : unopened.length ? "waiting" : "sending",
                        note: unopened.length ? `Waiting for ${unopened.map((m) => `@${m}`).join(", ")} to sign in. This waits on this device and is sent when they do.` : "",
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
                        if (!reaction.by.includes(this.user)) reaction.by.push(this.user);
                    } else if (reaction) reaction.by = reaction.by.filter((by) => by !== this.user);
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
                    return null;
                case "knocks":
                    return this.knocked;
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
                    const self = account === this.user;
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
                    if (keyless) throw new Error(`${keyless} has not signed in yet: an account can be added to a group after it has`);
                    const n = this.nextId++;
                    this.group(n, g.name, [this.user, ...g.members]);
                    this.say(n, this.user, g.name, (this.now += 1000), { kind: "group", note: "created" });
                    if (g.picture) {
                        if (g.picture.bytes.length / 2 > 8192) throw new Error("a group's picture is 1 to 8192 bytes: the view makes it small before it is set");
                        this.conv(hex16(n)).picture = { hash: pictureHash(g.picture.bytes), ...g.picture };
                        this.say(n, this.user, pictureHash(g.picture.bytes), (this.now += 1000), { kind: "group", note: "picture" });
                    }
                    this.emit("changed", { conv: hex16(n) });
                    return hex16(n);
                }
                case "add_members": {
                    const g = args as Methods["add_members"]["args"];
                    const c = this.conv(g.conv);
                    if (c.members.length + g.members.length > 32) throw new Error("A group has at most 32 members.");
                    c.members.push(...g.members);
                    this.say(Number.parseInt(g.conv, 16), this.user, g.members.join(" "), (this.now += 1000), { kind: "group", note: "added" });
                    this.emit("changed", { conv: c.conv });
                    return null;
                }
                case "remove_members": {
                    const g = args as Methods["remove_members"]["args"];
                    const c = this.conv(g.conv);
                    if (c.admin !== this.user) throw new Error("Only the group's admin can remove a member.");
                    c.members = c.members.filter((m) => !g.members.includes(m));
                    this.say(Number.parseInt(g.conv, 16), this.user, g.members.join(" "), (this.now += 1000), { kind: "group", note: "removed" });
                    this.emit("changed", { conv: c.conv });
                    return null;
                }
                case "rename_group": {
                    const c = this.conv(a.conv);
                    c.title = a.name;
                    this.say(Number.parseInt(a.conv, 16), this.user, a.name, (this.now += 1000), { kind: "group", note: "renamed" });
                    this.emit("changed", { conv: c.conv });
                    return null;
                }
                case "set_group_picture": {
                    const g = args as Methods["set_group_picture"]["args"];
                    const c = this.conv(g.conv);
                    if (!c.members.includes(this.user)) throw new Error("you are not a member of this group any more");
                    if (g.bytes.length / 2 > 8192) throw new Error("a group's picture is 1 to 8192 bytes: the view makes it small before it is set");
                    c.picture = { hash: pictureHash(g.bytes), mime: g.mime, bytes: g.bytes };
                    this.say(Number.parseInt(g.conv, 16), this.user, c.picture.hash, (this.now += 1000), { kind: "group", note: "picture" });
                    this.emit("changed", { conv: c.conv });
                    return null;
                }
                case "remove_group_picture": {
                    const c = this.conv(a.conv);
                    if (c.picture) {
                        c.picture = null;
                        this.say(Number.parseInt(a.conv, 16), this.user, "", (this.now += 1000), { kind: "group", note: "picture" });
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
                    const own = this.accounts.get(this.user);
                    if (!filter || this.user.includes(filter) || "notes to self".startsWith(filter)) found.unshift({ account: this.user, nickname: "", name: own?.name ?? "", avatar: own?.avatar ?? "", state: "ready", me: true });
                    // The name that was typed: an account (that has signed in, or not yet), or none.
                    const exact = this.accounts.get(filter);
                    const nameLike = /^[a-z][a-z0-9-]{0,17}$/.test(filter);
                    const stands = this.lookup === "allowed" || (method === "people_in_contacts" && this.contactsAnswer === "allow") ? this.book.has(filter) : false;
                    if (exact && filter !== this.user && !found.some((c) => c.account === filter)) found.push({ account: filter, nickname: "", name: exact.name, avatar: exact.avatar, state: exact.state, me: false });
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
                    this.emit("call", { info: { call, conv: s.conv, group: this.conv(s.conv).group, from: this.user, outgoing: true, video: s.video, state: "ringing-out", reason: "", verified: false, at_ms: this.now, active_ms: 0, audio: true, camera: s.video, peers: [] } });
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
