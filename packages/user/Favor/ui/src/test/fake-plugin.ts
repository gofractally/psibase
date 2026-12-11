// Favor's client plugin, faked at its API for the tests: it answers from
// rows held here, counts what it was asked, and can hold or refuse the
// `profiles` call as Profiles does while the person decides.
import type { Connection, Entry, Events, FavorPlugin, Methods, Person, PluginState, Request, Settings, Tie } from "../plugin";

export const tie = (peer: string, symbol: string, over: Partial<Tie> = {}): Tie => ({
    peer,
    symbol,
    shown_to_you: "0",
    shown_by_you: "0",
    you_extend: "0",
    they_extend: "0",
    can_flow_to_you: "0",
    can_flow_to_them: "0",
    your_fee_ppm: 0,
    their_fee_ppm: 0,
    your_forwarding: true,
    their_forwarding: true,
    ...over,
});

export const entry = (id: number, kind: string, peer: string, over: Partial<Entry> = {}): Entry => ({
    id: String(id),
    kind,
    symbol: "PSI",
    peer,
    amount: "200",
    from: "",
    to: "",
    received: "0",
    sent: "0",
    earned: "0",
    memo: "",
    time: 1796860800 + id,
    ...over,
});

const pageOf = <T>(rows: T[], first: number | null, after: string | null): Connection<T> => {
    const from = after ? Number(after) + 1 : 0;
    const size = first ?? 25;
    const edges = rows.slice(from, from + size).map((node, i) => ({ node, cursor: String(from + i) }));
    return { edges, pageInfo: { hasNextPage: from + size < rows.length, endCursor: edges.at(-1)?.cursor ?? null }, block: 1 };
};

export class FakePlugin implements FavorPlugin {
    user: string | null = "newcomer";
    ties: Tie[] = [];
    /** The newest first, as the plugin gives it. */
    entries: Entry[] = [];
    made: Request[] = [];
    settingsNow: Settings = { request_only: false, routing_ready: true, server_time: 1796860800 };
    people: Record<string, Person> = {};
    /** "answer": at once. "hold": not until `release()`. "refuse": fails with Profiles' words. */
    profilesDoes: "answer" | "hold" | "refuse" = "answer";
    calls: { method: string; args: unknown }[] = [];
    private held: (() => void)[] = [];
    private handlers = new Set<() => void>();
    private stateHandlers = new Set<(state: PluginState) => void>();

    count = (method: string) => this.calls.filter((call) => call.method === method).length;
    release() {
        for (const go of this.held.splice(0)) go();
    }
    emitChanged() {
        for (const handler of [...this.handlers]) handler();
    }
    become(user: string | null) {
        this.user = user;
        for (const handler of [...this.stateHandlers]) handler(this.state());
    }

    async call<K extends keyof Methods>(method: K, args: Methods[K]["args"]): Promise<Methods[K]["result"]> {
        this.calls.push({ method, args });
        const a = args as never as Record<string, never>;
        const answer = async (): Promise<unknown> => {
            switch (method) {
                case "people":
                    return pageOf(this.ties, (a.page as { first: number }).first, (a.page as { after: string | null }).after);
                case "history":
                    return pageOf(this.entries, (a.page as { first: number }).first, (a.page as { after: string | null }).after);
                case "requests":
                    return pageOf(this.made, (a.page as { first: number }).first, (a.page as { after: string | null }).after);
                case "settings":
                    return this.settingsNow;
                case "tie":
                    return this.ties.find((t) => t.peer === a.peer && t.symbol === a.symbol) ?? null;
                case "profiles": {
                    if (this.profilesDoes === "refuse") throw new Error("declined: you did not let Favor read profiles");
                    if (this.profilesDoes === "hold") await new Promise<void>((go) => this.held.push(go));
                    return (a.accounts as string[]).map((account) => this.people[account] ?? { account, display_name: "", avatar: "" });
                }
                case "extend": {
                    const at = this.ties.findIndex((t) => t.peer === a.peer && t.symbol === a.symbol);
                    const next = { ...(at < 0 ? tie(a.peer, a.symbol) : this.ties[at]), you_extend: a.amount as string, your_fee_ppm: a.fee_ppm as number, your_forwarding: a.forwarding as boolean };
                    if (at < 0) this.ties.push(next);
                    else this.ties[at] = next;
                    this.emitChanged();
                    return { text: `You extend @${a.peer} good will of ${a.amount} ${a.symbol}.`, block: 2, transaction: "aa", reference: "" };
                }
                case "set_receiving":
                    this.settingsNow = { ...this.settingsNow, request_only: a.request_only as boolean };
                    this.emitChanged();
                    return { text: "Set.", block: 2, transaction: "bb", reference: "" };
                default:
                    throw new Error(`the fake plugin has no ${method}`);
            }
        };
        return (await answer()) as Methods[K]["result"];
    }
    on<K extends keyof Events>(_event: K, handler: (args: Events[K]) => void): () => void {
        const told = () => handler({} as Events[K]);
        this.handlers.add(told);
        return () => void this.handlers.delete(told);
    }
    state(): PluginState {
        return { status: "ready", user: this.user };
    }
    onState(handler: (state: PluginState) => void): () => void {
        this.stateHandlers.add(handler);
        handler(this.state());
        return () => void this.stateHandlers.delete(handler);
    }
    onSession(): () => void {
        return () => undefined;
    }
}

/** Until what was started has settled (the model's readings are promises and one short timer). */
export const settle = () => new Promise<void>((done) => setTimeout(done, 80));
