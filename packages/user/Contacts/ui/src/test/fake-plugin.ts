// The client plugin, mocked at the pages' contract (../lib/plugin.ts): a
// list in memory. ITS WATCHES ARE ANSWERED AS THE PLUGIN'S ARE: once when
// opened, and again whenever what one selects is another (after something
// was done, or when a test says the plugin has more: `push`). It does what
// it is asked with the plugin's own sentences, and writes down every call
// and every watch, so that a test can say what the page asked.
import type { ClientPluginState } from "@psibase/common-lib";

import type {
    Asking,
    Contact,
    ContactsPlugin,
    Granted,
    Imported,
    Listed,
    Live,
    Methods,
    Outcome,
    Stop,
    Window,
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
    /** The requests of other apps that wait. */
    waiting: Asking[] = [];
    /** What `show_profiles` fails with; "": it does not. */
    profilesSay = "";
    /** What the watches say of themselves: changes made elsewhere arrive by themselves. */
    followed = true;
    /** It does what it is asked, and its watches are not answered again until `push`. */
    silent = false;
    /** A watch that is opened is not answered until `push`. */
    late = false;
    /** For a test: a call's own answer is given only at `release()` (its watches were answered before). */
    holdCalls = false;
    private held: (() => void)[] = [];
    release() {
        this.holdCalls = false;
        this.held.splice(0).forEach((release) => release());
    }
    /** Every watch that was opened, in order: "list 0 20 null", "contact bob", "permissions", "request r1". */
    opened: string[] = [];
    private watches = new Set<{ name: string; say: () => void; fail: (error: string) => void }>();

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
    /** THE PLUGIN ANSWERS ITS OPEN WATCHES AGAIN: each whose answer is another than the one it gave last. */
    push() {
        for (const watch of [...this.watches]) watch.say();
    }
    /** The watches that are open now, by name. */
    open() {
        return [...this.watches].map((watch) => watch.name);
    }
    /** The open watch of that name could not be read. */
    fail(name: string, error: string) {
        for (const watch of [...this.watches]) if (watch.name === name) watch.fail(error);
    }
    private changed() {
        if (!this.silent) this.push();
    }

    // ---- what a page watches ----

    private watch<T>(name: string, now: () => T, onItem: (item: Live<T>) => void): Stop {
        // (Nobody signed in: no watch is open, as the page's own module of the plugin has it.)
        if (!this.user) return () => {};
        this.opened.push(name);
        let last: string | undefined;
        const watch = {
            name,
            say: () => {
                const item = { pending: false, followed: this.followed, data: now() };
                const text = JSON.stringify(item);
                if (text === last) return;
                last = text;
                onItem(item);
            },
            fail: (error: string) => {
                last = undefined;
                onItem({ pending: false, followed: this.followed, error });
            },
        };
        this.watches.add(watch);
        // (The first answer comes after the watch was opened, never inside the call that opens it.)
        if (!this.late)
            queueMicrotask(() => {
                if (this.watches.has(watch)) watch.say();
            });
        return () => void this.watches.delete(watch);
    }
    watchList(window: Window, onItem: (item: Live<Listed>) => void): Stop {
        return this.watch(
            `list ${window.skip} ${window.first} ${window.prefix}`,
            () => {
                const prefix = window.prefix?.trim().toLowerCase();
                const all = prefix === undefined ? this.ordered() : this.ordered().filter((c) => c.nickname.toLowerCase().startsWith(prefix));
                return {
                    status: { contacts: this.list.length, profiles_on: this.profilesOn, profiles_refused: this.profilesRefused, waiting: this.waiting.length },
                    contacts: all.slice(window.skip, window.skip + window.first).map((c) => ({ ...c })),
                    total: all.length,
                };
            },
            onItem,
        );
    }
    watchContact(account: string, onItem: (item: Live<Contact | null>) => void): Stop {
        return this.watch(`contact ${account}`, () => this.list.find((c) => c.account === account) ?? null, onItem);
    }
    watchPermissions(onItem: (item: Live<Granted[]>) => void): Stop {
        return this.watch("permissions", () => [...this.granted], onItem);
    }
    watchRequest(id: string, onItem: (item: Live<Asking | null>) => void): Stop {
        return this.watch(`request ${id}`, () => this.waiting.find((asking) => asking.id === id) ?? null, onItem);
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
                    return DONE;
                }
                case "edit": {
                    const a = args as Methods["edit"]["args"];
                    const names = this.names(a.account, a.nickname);
                    if (names.problem) return names;
                    Object.assign(this.list.find((c) => c.account === a.account)!, { nickname: a.nickname, note: a.note });
                    return DONE;
                }
                case "remove": {
                    const a = args as Methods["remove"]["args"];
                    this.list = this.list.filter((c) => c.account !== a.account);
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
                    return result;
                }
                case "show_profiles":
                    if (this.profilesSay) throw new Error(this.profilesSay);
                    this.profilesOn = (args as Methods["show_profiles"]["args"]).on;
                    return null;
                case "revoke": {
                    const { app } = args as Methods["revoke"]["args"];
                    this.granted = this.granted.filter((g) => g.app !== app);
                    return null;
                }
                case "made_by_invite":
                    return true;
                case "answer_request":
                case "choose": {
                    const { id } = args as { id: string };
                    this.waiting = this.waiting.filter((asking) => asking.id !== id);
                    return null;
                }
                case "answer_suggestion": {
                    const a = args as Methods["answer_suggestion"]["args"];
                    const asking = this.waiting.find((one) => one.id === a.id);
                    const account = asking?.text.split("\n")[0] ?? "";
                    if (a.add && account && !this.list.some((c) => c.account === account)) {
                        const names = this.names(account, a.nickname);
                        if (names.problem) return names;
                        this.has(account, a.nickname);
                    }
                    this.waiting = this.waiting.filter((one) => one.id !== a.id);
                    return DONE;
                }
            }
        };
        const result = answer() as Methods[K]["result"];
        this.changed();
        // (For a test: the command's own answer comes later than what it changed, which the open watches were told.)
        if (this.holdCalls) await new Promise<void>((release) => this.held.push(release));
        return result;
    }
}
