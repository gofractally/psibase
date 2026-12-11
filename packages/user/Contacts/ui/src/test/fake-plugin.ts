// The client plugin, mocked at its API (../lib/plugin.ts): a list in
// memory that answers as the plugin does (with the plugin's own sentences)
// and writes down every call it was given, so that a test can say what the
// page asked.
import type { ClientPluginState } from "@psibase/common-lib";

import type {
    Connection,
    Contact,
    ContactsPlugin,
    Events,
    Granted,
    Imported,
    Methods,
    Outcome,
    Page,
    Status,
} from "@/lib/plugin";

export type Call = { method: keyof Methods; args: Record<string, unknown> };

const DONE: Outcome = { problem: "", text: "" };

const shown = (contact: Contact) => (contact.nickname || contact.account).toLowerCase();

export class FakePlugin implements ContactsPlugin {
    calls: Call[] = [];
    list: Contact[] = [];
    granted: Granted[] = [];
    /** The accounts of the network, besides the contacts. */
    accounts = new Set<string>();
    profilesOn = false;
    profilesRefused = false;
    /** What `import_list` answers, whatever the text. */
    importing: Imported | null = null;
    private handlers: { [K in keyof Events]?: ((args: Events[K]) => void)[] } = {};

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
    /** The plugin says so (as when another view changed the list). */
    emit<K extends keyof Events>(event: K, args: Events[K]) {
        for (const handler of [...(this.handlers[event] ?? [])]) handler(args);
    }

    // ---- the plugin ----

    state(): ClientPluginState {
        return { status: "live", user: this.user, service: "contacts", session: 1 } as unknown as ClientPluginState;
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

    private page<T>(all: T[], page: Page): Connection<T> {
        const from = page.after ? Number(page.after) + 1 : 0;
        const to = Math.min(all.length, from + (page.first ?? all.length));
        return {
            edges: all.slice(from, to).map((node, i) => ({ node, cursor: String(from + i) })),
            pageInfo: { hasNextPage: to < all.length, endCursor: to > from ? String(to - 1) : null },
        };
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
                case "status":
                    return {
                        contacts: this.list.length,
                        profiles_on: this.profilesOn,
                        profiles_refused: this.profilesRefused,
                        waiting: 0,
                    } satisfies Status;
                case "contacts":
                    return this.page(this.ordered(), (args as Methods["contacts"]["args"]).page);
                case "find": {
                    const a = args as Methods["find"]["args"];
                    return this.page(this.ordered().filter((c) => c.nickname.toLowerCase().startsWith(a.prefix.toLowerCase())), a.page);
                }
                case "contact":
                    return this.list.find((c) => c.account === (args as Methods["contact"]["args"]).account) ?? null;
                case "add": {
                    const a = args as Methods["add"]["args"];
                    if (this.list.some((c) => c.account === a.account))
                        return { problem: "already-a-contact", text: `${a.account} is in your contacts already.` };
                    if (!this.accounts.has(a.account))
                        return { problem: "no-such-account", text: `There is no account named ${a.account} on this network.` };
                    const names = this.names(a.account, a.nickname);
                    if (names.problem) return names;
                    this.has(a.account, a.nickname, a.note);
                    this.emit("contacts_changed", {});
                    return DONE;
                }
                case "edit": {
                    const a = args as Methods["edit"]["args"];
                    const names = this.names(a.account, a.nickname);
                    if (names.problem) return names;
                    Object.assign(this.list.find((c) => c.account === a.account)!, { nickname: a.nickname, note: a.note });
                    this.emit("contacts_changed", {});
                    return DONE;
                }
                case "remove": {
                    const a = args as Methods["remove"]["args"];
                    this.list = this.list.filter((c) => c.account !== a.account);
                    this.emit("contacts_changed", {});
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
                    if (!result.problem) this.emit("contacts_changed", {});
                    return result;
                }
                case "show_profiles":
                    this.profilesOn = (args as Methods["show_profiles"]["args"]).on;
                    this.emit("contacts_changed", {});
                    return this.profilesOn;
                case "permissions":
                    return this.page(this.granted, (args as Methods["permissions"]["args"]).page);
                case "revoke": {
                    const { app } = args as Methods["revoke"]["args"];
                    this.granted = this.granted.filter((g) => g.app !== app);
                    this.emit("permission_changed", { app });
                    return null;
                }
            }
        };
        return answer() as Methods[K]["result"];
    }
}
