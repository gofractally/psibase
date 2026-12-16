// The client plugin, mocked at its API (../plugin.ts): letters in memory
// that answer as the plugin does, and every call written down, so that a
// test can say what the page asked.
import type { ClientPluginState } from "@psibase/common-lib";

import type { Inbox, MailPlugin, Message, Methods, Sent } from "@/plugin";

export type Call = { method: keyof Methods; args: Record<string, unknown> };

/** 12:00 UTC of 10 December 2026. */
export const NOON = Date.UTC(2026, 11, 10, 12);

export const id = (n: number): string => n.toString(16).padStart(32, "0");

export const letter = (n: number, from: string, subject: string, body: string, more: Partial<Message> = {}): Message => ({
    id: id(n),
    from,
    to: "bob",
    subject,
    first_line: body.split("\n").find((line) => line.trim()) ?? "",
    body,
    time_ms: NOON - n * 60_000,
    in_reply_to: "",
    unread: true,
    ...more,
});

export class FakePlugin implements MailPlugin {
    calls: Call[] = [];
    user = "bob";
    session = 1;
    status: ClientPluginState["status"] = "live" as ClientPluginState["status"];
    inboxLetters: Message[] = [];
    sentLetters: Message[] = [];
    unopened = 0;
    /** What the next `send` answers (a state of `api::sent`), or throws. */
    sendState = 1;
    sendFails: Error | null = null;
    inboxFails: Error | null = null;
    /** A send waits until the test lets it go. */
    hold: (() => void) | null = null;
    holding = false;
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
    /** The state changed: every watcher is told. */
    tell() {
        for (const watcher of this.watchers) watcher(this.state());
    }
    count(method: keyof Methods) {
        return this.calls.filter((call) => call.method === method).length;
    }

    async call(method: string, args: Record<string, unknown> = {}): Promise<never> {
        this.calls.push({ method: method as keyof Methods, args });
        const answer = async (): Promise<Inbox | Message[] | Sent | null> => {
            switch (method) {
                case "inbox":
                    if (this.inboxFails) throw this.inboxFails;
                    return { letters: this.inboxLetters.map((l) => ({ ...l })), unopened: this.unopened };
                case "sent":
                    return this.sentLetters.map((l) => ({ ...l }));
                case "mark_read": {
                    const found = this.inboxLetters.find((l) => l.id === args.id);
                    if (found) found.unread = false;
                    return null;
                }
                case "send": {
                    if (this.holding) await new Promise<void>((resolve) => (this.hold = resolve));
                    if (this.sendFails) throw this.sendFails;
                    if (this.sendState !== 1) return { state: this.sendState, id: "" };
                    const made = letter(900 + this.sentLetters.length, this.user, String(args.subject), String(args.body), { to: String(args.to), in_reply_to: String(args.in_reply_to), unread: false });
                    this.sentLetters.unshift(made);
                    return { state: 1, id: made.id };
                }
                default:
                    throw new Error(`the page asked for ${method}`);
            }
        };
        return (await answer()) as never;
    }
}
