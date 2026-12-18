// The client plugin, played at its API (../lib/plugin.ts): a list in
// memory that answers the page's LIVE QUERIES as the plugin does and does
// its commands (with the plugin's own sentences). It writes down every call
// it was given (`calls`: the page's commands; a read is no call of this
// plugin's) and every live query opened (`opened`), so that a test can say
// what the page asked. What changes (by a command, or put there by a test
// as another tab's change) is TOLD to the open queries (`tell`), each of
// which is answered again if its answer differs: as the plugin does.
import type { ClientPluginState } from "@psibase/common-lib";

import type { Contact, ContactsPlugin, Granted, Imported, LiveItem, Methods, Outcome } from "@/lib/plugin";

import { type FakeRequest, bytesOf, requestOf } from "./fake-queries";

/** A live query the page opened. */
export type Opened = FakeRequest & {
    stopped: boolean;
    onItem: (item: LiveItem) => void;
    onEnd?: (error?: string) => void;
    /** The answer sent last, as JSON: one that does not differ is not sent again. */
    last: string | null;
};

export type QueryName = "status" | "contacts" | "contact" | "permissions";

/** A record with its members named in camel case, as an answer names them. */
const camel = (value: unknown): unknown => {
    if (Array.isArray(value)) return value.map(camel);
    if (value === null || typeof value !== "object") return value;
    return Object.fromEntries(Object.entries(value).map(([key, member]) => [key.replace(/_([a-z])/g, (_, letter: string) => letter.toUpperCase()), camel(member)]));
};

export type Call = { method: keyof Methods; args: Record<string, unknown> };

const DONE: Outcome = { problem: "", text: "" };

const shown = (contact: Contact) => (contact.nickname || contact.account).toLowerCase();

export class FakePlugin implements ContactsPlugin {
    calls: Call[] = [];
    /** Every live query the page opened, in order. */
    opened: Opened[] = [];
    /** The plugin could not be started, and why: a live query ends with these words, and the state stays `starting`. */
    unreachable?: string;
    private wasUnreachable = false;
    /** A query that fails, and its words. */
    failing: Partial<Record<QueryName, string>> = {};
    /** For a test: what an answer names as its account, in place of who is signed in. */
    answersAs?: string;
    private stateHandlers: ((state: ClientPluginState) => void)[] = [];
    /** For a test: a call's answer is given only at `release()`. */
    holdCalls = false;
    private held: (() => void)[] = [];
    release() {
        this.holdCalls = false;
        this.held.splice(0).forEach((release) => release());
    }
    list: Contact[] = [];
    granted: Granted[] = [];
    /** The accounts of the network, besides the contacts. */
    accounts = new Set<string>();
    profilesOn = false;
    profilesRefused = false;
    /** What `import_list` answers, whatever the text. */
    importing: Imported | null = null;

    constructor(public user = "alice") {}

    // ---- what a test puts there ----

    has(account: string, nickname = "", note = "", more: Partial<Contact> = {}) {
        this.list.push({ account, nickname, note, added_at: 1796385600, display_name: "", avatar: "", bio: "", ...more });
        return this;
    }
    allows(app: string, since = 1796212800) {
        this.granted.push({ app, what: "resolve", since });
        return this;
    }
    made(method: keyof Methods) {
        return this.calls.filter((call) => call.method === method).map((call) => call.args);
    }
    asked(name: QueryName) {
        return this.opened.filter((query) => query.name === name);
    }
    /** The open queries are answered again, each only if its answer differs (as when another view changed the list). */
    tell() {
        for (const query of this.opened) this.answer(query);
    }

    // ---- the plugin ----

    state(): ClientPluginState {
        if (this.unreachable !== undefined) return { status: "starting", user: "", service: "contacts", session: 0 } as unknown as ClientPluginState;
        return { status: "live", user: this.user, service: "contacts", session: 1 } as unknown as ClientPluginState;
    }
    onState(handler: (state: ClientPluginState) => void) {
        this.stateHandlers.push(handler);
        handler(this.state());
        return () => {};
    }
    onSession() {
        return () => {};
    }
    live(query: Uint8Array, onItem: (item: LiveItem) => void, onEnd?: (error?: string) => void): () => void {
        const one: Opened = { ...requestOf(query), stopped: false, onItem, onEnd, last: null };
        this.opened.push(one);
        // (Never within the call that opens it: the first answer comes after.)
        void Promise.resolve().then(() => {
            if (one.stopped) return;
            if (this.unreachable !== undefined) {
                this.wasUnreachable = true;
                one.stopped = true;
                return onEnd?.(this.unreachable);
            }
            // (The plugin is there now, where it was not: whoever waited for its state is told.)
            if (this.wasUnreachable) {
                this.wasUnreachable = false;
                for (const handler of this.stateHandlers) handler(this.state());
            }
            this.answer(one);
        });
        return () => {
            one.stopped = true;
        };
    }

    /** One answer of an open query, sent if it differs from the last. */
    private answer(query: Opened) {
        if (query.stopped) return;
        const name = query.name as QueryName;
        const v = query.variables as { first: number; prefix: string; account: string };
        const user = this.answersAs ?? this.user;
        let said: { data: Record<string, unknown>; errors?: { message: string }[] };
        if (this.failing[name]) said = { data: { user, [name]: null }, errors: [{ message: this.failing[name]! }] };
        else if (!this.user) said = { data: { user, [name]: null }, errors: [{ message: "not-signed-in" }] };
        else {
            switch (name) {
                case "status":
                    said = { data: { user, status: { contacts: this.list.length, profiles_on: this.profilesOn, profiles_refused: this.profilesRefused, waiting: 0 } } };
                    break;
                case "contacts": {
                    const all = this.ordered().filter((c) => !v.prefix || c.nickname.toLowerCase().startsWith(v.prefix.toLowerCase()));
                    said = { data: { user, contacts: { rows: all.slice(0, v.first), more: all.length > v.first } } };
                    break;
                }
                case "contact":
                    said = { data: { user, contact: this.list.find((c) => c.account === v.account) ?? null } };
                    break;
                case "permissions":
                    said = { data: { user, permissions: this.granted } };
                    break;
            }
        }
        const text = JSON.stringify(camel(said));
        if (text === query.last) return;
        query.last = text;
        query.onItem({ block: 0, pending: false, followed: true, answer: bytesOf(camel(said)) });
    }

    private ordered() {
        return [...this.list].sort((a, b) => shown(a).localeCompare(shown(b)) || a.account.localeCompare(b.account));
    }
    private names(account: string, nickname: string): Outcome {
        const other = this.list.find((c) => c.account !== account && c.nickname && c.nickname.toLowerCase() === nickname.toLowerCase());
        if (nickname && other)
            return { problem: "nickname-taken", text: `You already call ${other.account} “${other.nickname}”. A nickname is one contact's.` };
        return DONE;
    }

    async call<K extends keyof Methods>(method: K, args: Methods[K]["args"]): Promise<Methods[K]["result"]> {
        this.calls.push({ method, args: args as Record<string, unknown> });
        const answer = (): unknown => {
            switch (method) {
                case "add": {
                    const a = args as Methods["add"]["args"];
                    if (this.list.some((c) => c.account === a.account))
                        return { problem: "already-a-contact", text: `${a.account} is in your contacts already.` };
                    if (!this.accounts.has(a.account))
                        return { problem: "no-such-account", text: `There is no account named ${a.account} on this network.` };
                    const names = this.names(a.account, a.nickname);
                    if (names.problem) return names;
                    this.has(a.account, a.nickname, a.note);
                    this.tell();
                    return DONE;
                }
                case "edit": {
                    const a = args as Methods["edit"]["args"];
                    const names = this.names(a.account, a.nickname);
                    if (names.problem) return names;
                    Object.assign(this.list.find((c) => c.account === a.account)!, { nickname: a.nickname, note: a.note });
                    this.tell();
                    return DONE;
                }
                case "remove": {
                    const a = args as Methods["remove"]["args"];
                    this.list = this.list.filter((c) => c.account !== a.account);
                    this.tell();
                    return DONE;
                }
                case "export_list":
                    return JSON.stringify(this.list.map(({ account, nickname, note }) => ({ account, nickname, note })));
                case "import_list": {
                    const result = this.importing ?? {
                        problem: "not-a-list",
                        text: "That text is cut off or was changed: it cannot be read as a list of contacts.",
                        added: 0,
                        changed: 0,
                        kept: 0,
                        skipped: [],
                    };
                    if (!result.problem) this.tell();
                    return result;
                }
                case "show_profiles":
                    this.profilesOn = (args as Methods["show_profiles"]["args"]).on;
                    this.tell();
                    return this.profilesOn;
                case "revoke": {
                    const { app } = args as Methods["revoke"]["args"];
                    this.granted = this.granted.filter((g) => g.app !== app);
                    this.tell();
                    return null;
                }
            }
        };
        const result = answer() as Methods[K]["result"];
        // (For a test: the command's own answer comes later than what it changed, which the open queries were told.)
        if (this.holdCalls) await new Promise<void>((release) => this.held.push(release));
        return result;
    }
}
