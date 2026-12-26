// Favor's client plugin, played at its API for the tests: it answers from
// rows held here, notes what it was asked, and can hold or refuse the
// `profiles` call as Profiles does while the person decides.
//
// EVERY METHOD IS PLAYED BY THE PLUGIN'S OWN MAP (`FavorMethods`, plugin.ts):
// `played` has one function for each method, taking that method's arguments
// and giving its result, so tsc refuses a played answer the real plugin
// would not give, and a method the plugin has that is not played here.
// What is held is as the plugin gives it to a page: a unit by its code, an
// amount as a whole number of the unit's smallest steps (a number, or its
// digits as text), bytes as hex digits in upper case.
import type { Connection, Done, Entry, FavorEvents, FavorMethods, FavorPlugin, Page, Person, PluginState, Request, Settings, Tie, Unit } from "../plugin";
import { counted, entryOf, tieOf } from "../record";

/** Five of the built-in units, as the plugin's `units()` has them (favor-core's table): their codes, letters, names and places. */
export const JPY = 392;
export const USD = 840;
export const BTC = 1000;
export const PSI = 1002;
export const HOUR = 1003;
export const UNITS: Unit[] = [
    { code: JPY, letters: "JPY", name: "Yen", places: 0 },
    { code: USD, letters: "USD", name: "US Dollar", places: 2 },
    { code: BTC, letters: "BTC", name: "Bitcoin", places: 8 },
    { code: PSI, letters: "PSI", name: "PSI", places: 4 },
    { code: HOUR, letters: "HOUR", name: "hour", places: 2 },
];

/** The kinds of a history entry, by the plugin's numbers. */
export const SHOWN_TO_YOU = 1;
export const SHOWN_BY_YOU = 2;
export const PASSED_ON = 3;
export const RETURN_RECORDED = 4;
export const RETURNED = 5;
export const INVITE_SHOWN_TO_YOU = 6;
export const INVITE_SHOWN_BY_YOU = 7;

export const tie = (peer: string, unit: number, over: Partial<Tie> = {}): Tie => ({
    peer,
    unit,
    shown_to_you: 0,
    shown_by_you: 0,
    you_extend: 0,
    they_extend: 0,
    can_flow_to_you: 0,
    can_flow_to_them: 0,
    your_fee_ppm: 0,
    their_fee_ppm: 0,
    your_forwarding: true,
    their_forwarding: true,
    ...over,
});

/** An entry of 200 PSI (2000000 steps of a unit of four places). */
export const entry = (id: number, kind: number, peer: string, over: Partial<Entry> = {}): Entry => ({
    id,
    kind,
    unit: PSI,
    peer,
    amount: 2000000,
    from: "",
    to: "",
    received: 0,
    sent: 0,
    earned: 0,
    memo: "",
    time: 1796860800 + id,
    ...over,
});

const BY_CODE = new Map(UNITS.map((unit) => [unit.code, unit]));
/** The same rows as the page holds them (record.ts), by the units above: for the tests of the page's words. */
export const heldTie = (peer: string, unit: number, over: Partial<Tie> = {}) => tieOf(tie(peer, unit, over), counted(BY_CODE, unit));
export const heldEntry = (id: number, kind: number, peer: string, over: Partial<Entry> = {}) => {
    const given = entry(id, kind, peer, over);
    return entryOf(given, counted(BY_CODE, given.unit));
};

const pageOf = <T>(rows: T[], page: Page): Connection<T> => {
    const from = page.after ? Number(page.after) + 1 : 0;
    const size = page.first ?? 25;
    const edges = rows.slice(from, from + size).map((node, i) => ({ node, cursor: String(from + i) }));
    // (A page with no rows has empty cursors, as the plugin's has.)
    return { edges, pageInfo: { hasNextPage: from + size < rows.length, hasPreviousPage: from > 0, startCursor: edges[0]?.cursor ?? "", endCursor: edges.at(-1)?.cursor ?? "" }, block: 1 };
};

const done = (text: string, reference: string | null = null): Done => ({ text, block: 2, transaction: "aa", reference });

type Played = { [K in keyof FavorMethods]: (args: FavorMethods[K]["args"]) => Promise<FavorMethods[K]["result"]> };

export class FakePlugin implements FavorPlugin {
    user: string | null = "newcomer";
    units: Unit[] = UNITS;
    /** "refuse": `units` fails, as a plugin that could not be reached does. */
    unitsDoes: "answer" | "refuse" = "answer";
    ties: Tie[] = [];
    /** The newest first, as the plugin gives it. */
    entries: Entry[] = [];
    made: Request[] = [];
    settingsNow: Settings = { request_only: false, routing_ready: true, server_time: 1796860800 };
    people: Record<string, Person> = {};
    /** "answer": at once. "hold": not until `release()`. "refuse": fails with Profiles' words. */
    profilesDoes: "answer" | "hold" | "refuse" = "answer";
    /** "refuse": `record_return` fails, as when no reply came. */
    returnDoes: "answer" | "refuse" = "answer";
    calls: { method: string; args: unknown }[] = [];
    private held: (() => void)[] = [];
    private handlers = new Set<() => void>();
    private stateHandlers = new Set<(state: PluginState) => void>();
    private references = 0;

    count = (method: string) => this.calls.filter((call) => call.method === method).length;
    /** What `method` was sent, each time it was called. */
    sent = (method: keyof FavorMethods) => this.calls.filter((call) => call.method === method).map((call) => call.args);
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

    private played: Played = {
        login: async () => null,
        made_by_invite: async () => false,
        units: async () => {
            if (this.unitsDoes === "refuse") throw new Error("unavailable: Favor's plugin did not answer");
            return this.units;
        },
        people: async ({ page }) => pageOf(this.ties, page),
        history: async ({ page }) => pageOf(this.entries, page),
        requests: async ({ page }) => pageOf(this.made, page),
        settings: async () => this.settingsNow,
        tie: async ({ peer, unit }) => this.ties.find((t) => t.peer === peer && t.unit === unit) ?? null,
        profiles: async ({ accounts }) => {
            if (this.profilesDoes === "refuse") throw new Error("declined: you did not let Favor read profiles");
            if (this.profilesDoes === "hold") await new Promise<void>((go) => this.held.push(go));
            return accounts.map((account) => this.people[account] ?? { account, display_name: "", avatar: "" });
        },
        extend: async ({ peer, unit, amount, fee_ppm, forwarding }) => {
            const at = this.ties.findIndex((t) => t.peer === peer && t.unit === unit);
            const next = { ...(at < 0 ? tie(peer, unit) : this.ties[at]), you_extend: amount, your_fee_ppm: fee_ppm, your_forwarding: forwarding };
            if (at < 0) this.ties.push(next);
            else this.ties[at] = next;
            this.emitChanged();
            return done(`You extend @${peer} good will of ${amount} steps of unit ${unit}.`);
        },
        // (The reference is the plugin's own, made when the quote is asked for.)
        quote: async ({ payee, unit, amount }) => ({ payee, unit, amount, fee: 0, total: amount, expires_at: this.settingsNow.server_time + 60, reference: "0A".repeat(16), encoded_route: "07".repeat(491) }),
        record_favor: async ({ quote }) => done(`Recorded a favor @${quote.payee} showed you.`, quote.reference),
        reference: async () => (++this.references).toString(16).toUpperCase().padStart(32, "0"),
        record_return: async ({ peer, reference }) => {
            if (this.returnDoes === "refuse") throw new Error("unknown-outcome: no reply came");
            return done(`Recorded that @${peer} returned a favor.`, reference);
        },
        set_receiving: async ({ request_only }) => {
            this.settingsNow = { ...this.settingsNow, request_only };
            this.emitChanged();
            return done("Set.");
        },
        create_request: async ({ unit, amount, valid_seconds, from }) => {
            const made = { hash: "9F".repeat(32), unit, amount, expires_at: this.settingsNow.server_time + valid_seconds, from, secret: "5B".repeat(32) };
            this.made.push(made);
            return { done: done("Request made."), hash: made.hash, secret: made.secret, expires_at: made.expires_at };
        },
        revoke_request: async ({ hash }) => {
            this.made = this.made.filter((request) => request.hash.toLowerCase() !== hash.toLowerCase());
            return done("Request withdrawn.");
        },
    };

    call<K extends keyof FavorMethods>(method: K, args: FavorMethods[K]["args"]): Promise<FavorMethods[K]["result"]> {
        this.calls.push({ method, args });
        return this.played[method](args);
    }
    on<K extends keyof FavorEvents>(_event: K, handler: (args: FavorEvents[K]) => void): () => void {
        const told = () => handler({});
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
