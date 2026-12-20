// The client plugin, mocked at the page's contract (../plugin.ts). IT HOLDS
// WHAT IT LAST READ, AS THE PLUGIN DOES: the letters of the world
// (`inboxLetters`, `sentLetters`) are read into what it holds when a watch
// of a folder is opened with nothing held, and at `check`; a letter a test
// puts in the world meanwhile is in no answer until then. Its watches are
// answered once when opened and again whenever what they select is
// another, and every answer says `followed: false`. Every call and every
// watch is written down, so that a test can say what the page asked.
import type { ClientPluginState } from "@psibase/common-lib";

import type { Inbox, Letter, Live, MailPlugin, Methods, Row, Sent, Stop } from "@/plugin";

export type Call = { method: keyof Methods; args: Record<string, unknown> };

/** A letter of the world: its row and its text. */
export type Written = Row & { body: string };

/** 12:00 UTC of 10 December 2026. */
export const NOON = Date.UTC(2026, 11, 10, 12);

export const id = (n: number): string => n.toString(16).padStart(32, "0");

export const letter = (n: number, from: string, subject: string, body: string, more: Partial<Written> = {}): Written => ({
    id: id(n),
    from,
    to: "bob",
    subject,
    first_line: body.split("\n").find((line) => line.trim()) ?? "",
    body,
    time_ms: NOON - n * 60_000,
    in_reply_to: "",
    unread: true,
    pending: false,
    ...more,
});

const row = ({ body: _body, ...rest }: Written): Row => rest;

export class FakePlugin implements MailPlugin {
    calls: Call[] = [];
    user = "bob";
    session = 1;
    status: ClientPluginState["status"] = "live" as ClientPluginState["status"];
    /** The world: what a read finds. */
    inboxLetters: Written[] = [];
    sentLetters: Written[] = [];
    unopened = 0;
    /** The device's clock, as the plugin reads it when it reads a folder. */
    clock = NOON;
    /** What a read of the inbox fails with (a watch says it, `check` rejects with it); null: it does not. */
    inboxFails: string | null = null;
    /** What the next `send` answers (a state of `api::sent`), or throws. */
    sendState = 1;
    sendFails: Error | null = null;
    /** A send waits until the test lets it go (`hold()`): the letter is pending meanwhile. */
    holding = false;
    hold: (() => void) | null = null;
    /** A watch that is opened is not answered until `push()`. */
    late = false;
    /** Every watch that was opened, in order: "inbox", "sent", "letter <id>". */
    opened: string[] = [];

    private held: { inbox: (Inbox & { letters: Written[] }) | null; sent: (Sent & { letters: Written[] }) | null; pending: Written[] } = { inbox: null, sent: null, pending: [] };
    private inboxError: string | null = null;
    private watches = new Set<{ name: string; say: () => void; over: (error: string) => void }>();
    private watchers = new Set<(state: ClientPluginState) => void>();

    state(): ClientPluginState {
        return { status: this.status, reason: "", user: this.user, service: "mail", session: this.session };
    }
    onState(handler: (state: ClientPluginState) => void) {
        this.watchers.add(handler);
        handler(this.state());
        return () => void this.watchers.delete(handler);
    }
    onSession() {
        return () => undefined;
    }
    /** The state changed: every watcher is told. Another account: nothing is held of the one before. */
    tell() {
        this.held = { inbox: null, sent: null, pending: [] };
        for (const watcher of this.watchers) watcher(this.state());
    }
    count(method: keyof Methods) {
        return this.calls.filter((call) => call.method === method).length;
    }
    /** The watches that are open now, by name. */
    open() {
        return [...this.watches].map((watch) => watch.name).sort();
    }

    // ---- reading: only here does the world come into what is held ----

    private readInbox() {
        if (this.inboxFails !== null) {
            this.inboxError = this.inboxFails;
            return false;
        }
        this.inboxError = null;
        this.held.inbox = { letters: this.inboxLetters.map((l) => ({ ...l })), unopened: this.unopened, read_ms: this.clock };
        return true;
    }
    private readSent() {
        this.held.sent = { letters: this.sentLetters.map((l) => ({ ...l })), read_ms: this.clock };
    }
    /** Every open watch says what it selects now, where that is another than it said last. */
    push() {
        for (const watch of [...this.watches]) watch.say();
    }
    /** The watches of `name` are over, as the page's module says it (./live.ts): nothing more is said by them. */
    end(name: string, error: string) {
        for (const watch of [...this.watches].filter((one) => one.name === name)) watch.over(error);
    }

    private watch<T>(name: string, before: () => void, answer: () => Live<T>, onItem: (item: Live<T>) => void): Stop {
        this.opened.push(name);
        before();
        let last = "";
        const one = {
            name,
            say: () => {
                const item = answer();
                const text = JSON.stringify(item);
                if (text === last) return;
                last = text;
                onItem(item);
            },
            over: (error: string) => {
                this.watches.delete(one);
                onItem({ pending: false, followed: false, error });
            },
        };
        this.watches.add(one);
        if (!this.late) one.say();
        return () => void this.watches.delete(one);
    }

    watchInbox(onItem: (item: Live<Inbox | null>) => void): Stop {
        return this.watch(
            "inbox",
            () => void (this.held.inbox || this.readInbox()),
            () =>
                this.inboxError !== null && !this.held.inbox
                    ? { pending: false, followed: false, error: this.inboxError }
                    : { pending: false, followed: false, data: this.held.inbox && { ...this.held.inbox, letters: this.held.inbox.letters.map(row) } },
            onItem,
        );
    }
    watchSent(onItem: (item: Live<Sent | null>) => void): Stop {
        return this.watch(
            "sent",
            () => void (this.held.sent || this.readSent()),
            () => ({ pending: this.held.pending.length > 0, followed: false, data: this.held.sent && { read_ms: this.held.sent.read_ms, letters: [...this.held.pending, ...this.held.sent.letters].map(row) } }),
            onItem,
        );
    }
    watchLetter(id: string, onItem: (item: Live<Letter | null>) => void): Stop {
        return this.watch(
            `letter ${id}`,
            () => undefined,
            () => {
                const found = [...this.held.pending, ...(this.held.inbox?.letters ?? []), ...(this.held.sent?.letters ?? [])].find((l) => l.id === id);
                return { pending: false, followed: false, data: found ? { row: row(found), body: found.body } : null };
            },
            onItem,
        );
    }

    async call<K extends keyof Methods>(method: K, args: Methods[K]["args"]): Promise<Methods[K]["result"]> {
        this.calls.push({ method, args });
        const answer = async (): Promise<Methods[keyof Methods]["result"]> => {
            switch (method) {
                case "check": {
                    const read = this.readInbox();
                    if (this.held.sent) this.readSent();
                    this.push();
                    if (!read) throw new Error(this.inboxFails!);
                    return null;
                }
                case "mark_read": {
                    const { id } = args as Methods["mark_read"]["args"];
                    for (const l of [...this.inboxLetters, ...(this.held.inbox?.letters ?? [])]) if (l.id === id) l.unread = false;
                    this.push();
                    return null;
                }
                case "send": {
                    const sent = args as Methods["send"]["args"];
                    if (this.sendFails) throw this.sendFails;
                    if (this.sendState !== 1) return { state: this.sendState, id: "" };
                    const made = letter(900 + this.sentLetters.length, this.user, sent.subject, sent.body, { to: sent.to, in_reply_to: sent.in_reply_to, unread: false });
                    if (this.holding) {
                        this.held.pending.unshift({ ...made, pending: true });
                        this.push();
                        await new Promise<void>((resolve) => (this.hold = resolve));
                        this.held.pending = this.held.pending.filter((l) => l.id !== made.id);
                    }
                    // (Stored: where the letters sent are held it is one of them now, with no read.)
                    this.sentLetters.unshift(made);
                    this.held.sent?.letters.unshift({ ...made });
                    this.push();
                    return { state: 1, id: made.id };
                }
                default:
                    throw new Error(`the page asked for ${method}`);
            }
        };
        return (await answer()) as Methods[K]["result"];
    }
}
