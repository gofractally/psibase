// What the page shows, read from Favor's client plugin, and what it tells
// the plugin to do. No React here, so that it is tested alone against a
// fake plugin (model.test.ts).
//
// - People (every tie, in EVERY denomination: there is no choice of
//   denomination that could hide somebody), settings, the newest history
//   and the requests are read at the start, again whenever the plugin says
//   `changed`, and again after every command: the figures on the screen are
//   always the chain's, read again, never worked out here.
// - THE UNITS are the plugin's own (`units()`: the same for everybody,
//   nothing asked of the node). They are read once, with the first
//   reading, and kept by code: a record names its unit by its code, and
//   what the page holds of it carries the unit's letters and places
//   (record.ts). A person who types a unit names it by its letters, which
//   are looked up among these (money.mjs).
// - NAMES AND PICTURES COME THROUGH PROFILES, by Favor's plugin's
//   `profiles` (one call for a list of accounts). That call may raise
//   Profiles' question, and then does not answer until the person decides:
//   so it is NEVER waited for. The people are drawn at once by account and
//   identicon; profiles fill in when they come. Where Profiles says no,
//   nothing more is asked by itself (no second question): the page says so
//   in one line, with a way to ask again.
import { accountsIn } from "./people";
import { type Connection, type Done, type FavorPlugin, type Made, type Person, type PluginState, type Quote, ROWS, type Settings, type Unit, pageOf } from "./plugin";
import type * as wire from "./plugin";
import { type Counted, type Entry, type Request, type Tie, counted, entryOf, requestOf, tieOf } from "./record";
import { why } from "./words";

/** The most pages of people read by themselves (50 ties each); beyond that the page offers "Show more people". */
export const PEOPLE_PAGES = 10;
/** The most accounts one `profiles` call names (the plugin's `MAX_PROFILES`). */
export const PROFILES_AT_ONCE = 50;

export type Profiles =
    /** Not asked yet, or nothing to ask. */
    | { state: "idle" }
    /** There are people to show, and Profiles has not been asked on this device: the person may ask ("Show names and pictures"). */
    | { state: "offer" }
    /** Asked; no answer yet (the person may be deciding). */
    | { state: "asking" }
    | { state: "shown" }
    /** Profiles said no, in `text`. `hop`: on a page of its own, what `proceed` takes to go and decide. `again`: it was asked again and still said no. */
    | { state: "refused"; text: string; hop?: string; again: boolean };

export type Listed<T> = { rows: T[]; more: boolean; end: string | null; busy: boolean; failure: string };

export type Snapshot = {
    /** The account; "": nobody; undefined: not known yet. */
    user: string | undefined;
    /** The plugin's units, for a form that looks one up by the letters a person typed; none until they are read. */
    units: Unit[];
    /** null: not read yet. */
    ties: Tie[] | null;
    tiesMore: boolean;
    settings: Settings | null;
    history: Listed<Entry>;
    requests: Listed<Request>;
    /** What Profiles said, by account. */
    known: Record<string, Person>;
    profiles: Profiles;
    /** Why the people could not be read; empty: they could. */
    failure: string;
    /** Counts the readings: for a view that wants to know something was read again. */
    read: number;
};

/**
 * WHETHER PROFILES ANSWERED THIS ACCOUNT'S FAVOR ON THIS DEVICE BEFORE. Profiles' plugin puts its own question to
 * the person the first time another app's plugin asks it for a profile. A QUESTION COMES UP WHEN THE PERSON DOES
 * SOMETHING THAT NEEDS IT, NOT WHEN A PAGE OPENS: so opening Favor asks Profiles nothing unless it answered here
 * before (then there is nothing left to ask the person). Until then the people are shown by their account names,
 * with one line that offers the names and pictures; the press on it is what asks.
 */
export type Remembered = { get(user: string): boolean; set(user: string, answered: boolean): void };
/** Nothing is remembered: every opening waits for the person's press. */
export const FORGETFUL: Remembered = { get: () => false, set: () => undefined };

/**
 * ONE THING A PERSON MEANS TO RECORD (a favor returned): the form that records it holds one of these for as long as
 * it is open. The plugin's reference for it is asked for with the first try and handed back with every try after,
 * so that trying again records once.
 */
export type Once = { reference?: string };

const none = <T>(): Listed<T> => ({ rows: [], more: false, end: null, busy: false, failure: "" });
/** Where the list goes on from: the page's last cursor; a page with no rows has none (""), and the place is as before. */
const endOf = <T>(page: Connection<T>, before: string | null) => page.pageInfo.endCursor || before;

export class Model {
    private snapshot: Snapshot;
    private listeners = new Set<() => void>();
    private stops: (() => void)[] = [];
    /** The latest reading: an answer to an earlier one is dropped. */
    private reading = 0;
    /** Counts the accounts the page has been: an answer about an earlier one is dropped. */
    private session = 0;
    private tiesEnd: string | null = null;
    /** The plugin's units by code, and as it listed them. Not an account's: they stay when the account changes. */
    private units = new Map<number, Unit>();
    private unitList: Unit[] = [];
    private unitsRead: Promise<void> | null = null;
    /** Accounts Profiles was asked about, or is about to be. */
    private asked = new Set<string>();
    private waiting: string[] = [];
    private asking = false;
    /** The person asked for names and pictures on this page ("Show names and pictures", "Ask again"). */
    private pressed = false;
    private soon: ReturnType<typeof setTimeout> | undefined;

    /**
     * `shown`: whether the page is shown to the person now (`dock.visible`: the dock's word in the dock, the
     * document's at Favor's own address). News of the chain that comes while it is not is NOT read then: the page
     * reads once when it is shown again (app.tsx, `dock.every`), as DOCK-APPS.md section 13 asks.
     */
    constructor(
        private plugin: FavorPlugin,
        private remembered: Remembered = FORGETFUL,
        private shown: () => boolean = () => true,
    ) {
        this.snapshot = this.blank(this.userOf(plugin.state()));
    }

    private userOf = (state: PluginState): string | undefined => (state.status === "starting" ? undefined : (state.user ?? ""));
    private blank = (user: string | undefined): Snapshot => ({
        user,
        units: this.unitList,
        ties: null,
        tiesMore: false,
        settings: null,
        history: none(),
        requests: none(),
        known: {},
        profiles: { state: "idle" },
        failure: "",
        read: 0,
    });

    get = (): Snapshot => this.snapshot;
    subscribe = (listener: () => void): (() => void) => {
        this.listeners.add(listener);
        return () => void this.listeners.delete(listener);
    };
    private set(change: Partial<Snapshot>) {
        this.snapshot = { ...this.snapshot, ...change };
        for (const listener of [...this.listeners]) listener();
    }

    /** Begins: hears the plugin's state and its `changed`, and reads. Returns the stop. */
    start(): () => void {
        const fresh = (state: PluginState) => {
            const user = this.userOf(state);
            if (user === this.snapshot.user) return;
            // Another account, or nobody: everything read is void.
            this.reading++;
            this.session++;
            this.asking = false;
            this.pressed = false;
            this.asked.clear();
            this.waiting = [];
            this.tiesEnd = null;
            this.snapshot = this.blank(user);
            this.set({});
            if (user) void this.refresh();
        };
        this.stops = [
            this.plugin.onState(fresh),
            this.plugin.onSession(fresh),
            // (Several commands' events together are one reading.)
            this.plugin.on("changed", () => {
                // (In the back: nothing is read as each event comes. The one read on return covers them all.)
                if (!this.shown()) return;
                clearTimeout(this.soon);
                this.soon = setTimeout(() => void (this.shown() && this.refresh()), 50);
            }),
        ];
        if (this.snapshot.user) void this.refresh();
        return () => {
            clearTimeout(this.soon);
            for (const stop of this.stops) stop();
            this.stops = [];
        };
    }

    /** Reads again what is shown: people, settings, the newest history, the requests. `quiet`: a failure is not shown (a reading nobody asked for). */
    async refresh(quiet = false): Promise<void> {
        if (!this.snapshot.user) return;
        const mine = ++this.reading;
        try {
            const [, ties, settings, history, requests] = await Promise.all([
                this.readUnits(),
                this.allTies(),
                this.plugin.call("settings", {}),
                // The newest entries; older ones "Load more" brought are kept (`newest`).
                this.plugin.call("history", { page: pageOf(ROWS) }),
                this.plugin.call("requests", { page: pageOf(ROWS) }),
            ]);
            if (mine !== this.reading) return;
            this.tiesEnd = ties.end;
            const rows = ties.rows.map(this.tieNow);
            this.set({
                units: this.unitList,
                ties: rows,
                tiesMore: ties.more,
                settings,
                history: this.newest(history),
                requests: { rows: requests.edges.map((edge) => this.requestNow(edge.node)), more: requests.pageInfo.hasNextPage, end: endOf(requests, null), busy: false, failure: "" },
                failure: "",
                read: this.snapshot.read + 1,
            });
            this.wantProfiles(accountsIn(rows, this.snapshot.history.rows));
        } catch (error) {
            if (mine === this.reading && !quiet) this.set({ failure: why(error) });
        }
    }

    /** The plugin's units, asked for once. Where the call fails nothing is kept: the next reading asks again. */
    private readUnits(): Promise<void> {
        return (this.unitsRead ??= this.plugin.call("units", {}).then(
            (units) => {
                this.unitList = units;
                for (const unit of units) this.units.set(unit.code, unit);
            },
            (error) => {
                this.unitsRead = null;
                throw error;
            },
        ));
    }

    /** What an amount of the unit `code` is written with. */
    unit = (code: number): Counted => counted(this.units, code);
    private tieNow = (tie: wire.Tie): Tie => tieOf(tie, this.unit(tie.unit));
    private entryNow = (entry: wire.Entry): Entry => entryOf(entry, this.unit(entry.unit));
    private requestNow = (request: wire.Request): Request => requestOf(request, this.unit(request.unit));

    /**
     * The newest page of history, read again, put before the older entries "Load more" already brought (which are
     * kept, with the place to go on from): ids are the record's numbers, and the list is the newest first.
     */
    private newest(page: Connection<wire.Entry>): Listed<Entry> {
        const rows = page.edges.map((edge) => this.entryNow(edge.node));
        const held = this.snapshot.history;
        const last = rows.at(-1);
        const older = last && held.rows.length > rows.length ? held.rows.filter((entry) => entry.id < last.id) : [];
        if (older.length) return { rows: [...rows, ...older], more: held.more, end: held.end, busy: held.busy, failure: "" };
        return { rows, more: page.pageInfo.hasNextPage, end: endOf(page, null), busy: false, failure: "" };
    }

    /** Every tie, a page at a time, up to `PEOPLE_PAGES` pages. */
    private async allTies(from: string | null = null, pages = PEOPLE_PAGES): Promise<{ rows: wire.Tie[]; more: boolean; end: string | null }> {
        const rows: wire.Tie[] = [];
        let end = from;
        let more = true;
        for (let n = 0; n < pages && more; n++) {
            const page = await this.plugin.call("people", { page: pageOf(ROWS, end) });
            rows.push(...page.edges.map((edge) => edge.node));
            end = endOf(page, end);
            more = page.pageInfo.hasNextPage && page.edges.length > 0;
        }
        return { rows, more, end };
    }

    /** "Show more people": the pages after the last tie read. */
    async morePeople(): Promise<void> {
        const mine = this.session;
        try {
            const next = await this.allTies(this.tiesEnd, 2);
            if (mine !== this.session) return;
            this.tiesEnd = next.end;
            const rows = next.rows.map(this.tieNow);
            this.set({ ties: [...(this.snapshot.ties ?? []), ...rows], tiesMore: next.more });
            this.wantProfiles(accountsIn(rows));
        } catch (error) {
            if (mine === this.session) this.set({ failure: why(error) });
        }
    }

    /** "Load more": the page of history after the last entry read (older ones). */
    async moreHistory(): Promise<void> {
        const held = this.snapshot.history;
        if (held.busy || !held.more) return;
        const mine = this.session;
        this.set({ history: { ...held, busy: true, failure: "" } });
        try {
            const page = await this.plugin.call("history", { page: pageOf(ROWS, held.end) });
            if (mine !== this.session) return;
            const rows = page.edges.map((edge) => this.entryNow(edge.node));
            const now = this.snapshot.history.rows;
            const have = new Set(now.map((entry) => entry.id));
            this.set({ history: { rows: [...now, ...rows.filter((entry) => !have.has(entry.id))], more: page.pageInfo.hasNextPage && rows.length > 0, end: endOf(page, held.end), busy: false, failure: "" } });
            this.wantProfiles(accountsIn([], rows));
        } catch (error) {
            if (mine === this.session) this.set({ history: { ...this.snapshot.history, busy: false, failure: why(error) } });
        }
    }

    async moreRequests(): Promise<void> {
        const held = this.snapshot.requests;
        if (held.busy || !held.more) return;
        const mine = this.session;
        this.set({ requests: { ...held, busy: true, failure: "" } });
        try {
            const page = await this.plugin.call("requests", { page: pageOf(ROWS, held.end) });
            if (mine !== this.session) return;
            this.set({ requests: { rows: [...held.rows, ...page.edges.map((edge) => this.requestNow(edge.node))], more: page.pageInfo.hasNextPage && page.edges.length > 0, end: endOf(page, held.end), busy: false, failure: "" } });
        } catch (error) {
            if (mine === this.session) this.set({ requests: { ...this.snapshot.requests, busy: false, failure: why(error) } });
        }
    }

    // ---- names and pictures, through Profiles ----

    /** These accounts' profiles are wanted: asked for a list at a time, one call in the air, and never after a no. */
    private wantProfiles(accounts: string[]) {
        for (const account of accounts) {
            if (this.asked.has(account)) continue;
            this.asked.add(account);
            this.waiting.push(account);
        }
        if (this.snapshot.profiles.state === "refused") return;
        // NOTHING IS ASKED OF PROFILES BY A PAGE THAT MERELY OPENED (`Remembered`): the names are offered, not fetched.
        if (!this.pressed && !(this.snapshot.user && this.remembered.get(this.snapshot.user))) {
            if (this.waiting.length && this.snapshot.profiles.state === "idle") this.set({ profiles: { state: "offer" } });
            return;
        }
        void this.askProfiles(false);
    }

    /** The person pressed "Show names and pictures": Profiles is asked now, and may put its question to them. */
    showProfiles(): void {
        if (this.snapshot.profiles.state !== "offer") return;
        this.pressed = true;
        void this.askProfiles(false);
    }

    private async askProfiles(again: boolean): Promise<void> {
        if (this.asking || !this.waiting.length || !this.snapshot.user) return;
        this.asking = true;
        const mine = this.session;
        const batch = this.waiting.slice(0, PROFILES_AT_ONCE);
        if (this.snapshot.profiles.state !== "shown") this.set({ profiles: { state: "asking" } });
        try {
            const said = await this.plugin.call("profiles", { accounts: batch });
            if (mine !== this.session) return;
            this.asking = false;
            this.waiting = this.waiting.filter((account) => !batch.includes(account));
            const known = { ...this.snapshot.known };
            for (const person of said) known[person.account] = person;
            if (this.snapshot.user) this.remembered.set(this.snapshot.user, true);
            this.set({ known, profiles: { state: "shown" } });
            void this.askProfiles(false);
        } catch (error) {
            if (mine !== this.session) return;
            this.asking = false;
            // Profiles' no, in its words. The batch stays wanted: "ask again" asks for it.
            const needs = (error as { needs?: { hop?: string } } | null)?.needs;
            // (Whatever was remembered is over: the next opening asks nothing by itself.)
            if (this.snapshot.user) this.remembered.set(this.snapshot.user, false);
            this.set({ profiles: { state: "refused", text: why(error), ...(needs?.hop ? { hop: needs.hop } : {}), again } });
        }
    }

    /** The person pressed "Ask again" on the line that says names are not shown. */
    askProfilesAgain(): void {
        const refused = this.snapshot.profiles;
        if (refused.state !== "refused") return;
        this.pressed = true;
        // On a page of its own the decision is made at Profiles' own page: the library goes there.
        if (refused.hop && this.plugin.proceed) return this.plugin.proceed({ hop: refused.hop });
        void this.askProfiles(true);
    }

    // ---- commands: one transaction each; what is shown is read again after each ----

    private async then<T>(command: Promise<T>): Promise<T> {
        try {
            return await command;
        } finally {
            // Whatever it answered: the chain says what is so now.
            await this.refresh(true);
        }
    }

    // A unit goes by its code and an amount as the digits of its whole steps (a template of a BigInt: what the
    // plugin's `u64` takes as text, exact whatever its size). What is bytes to the plugin goes as hex digits.
    extend = (peer: string, unit: number, amount: bigint, fee_ppm: number, forwarding: boolean): Promise<Done> =>
        this.then(this.plugin.call("extend", { peer, unit, amount: `${amount}`, fee_ppm, forwarding }));
    /** `request_secret`: the secret of a request of the payee's, as hex digits; null: none. The quote's reference is the plugin's own: none is given. */
    quote = (payee: string, unit: number, amount: bigint, request_secret: string | null): Promise<Quote> =>
        this.plugin.call("quote", { payee, unit, amount: `${amount}`, request_secret });
    /** The quote goes back as the plugin gave it. */
    recordFavor = (quote: Quote, memo: string): Promise<Done> => this.then(this.plugin.call("record_favor", { quote, memo }));
    recordReturn = async (peer: string, unit: number, amount: bigint, once: Once): Promise<Done> => {
        once.reference ??= await this.plugin.call("reference", {});
        return this.then(this.plugin.call("record_return", { peer, unit, amount: `${amount}`, reference: once.reference }));
    };
    setReceiving = (request_only: boolean): Promise<Done> => this.then(this.plugin.call("set_receiving", { request_only }));
    /** `amount` 0: any amount. The secret and the name come back as hex digits in lower case, as the page shows them. */
    createRequest = (unit: number, amount: bigint, valid_seconds: number, from: string): Promise<Made> =>
        this.then(this.plugin.call("create_request", { unit, amount: `${amount}`, valid_seconds, from })).then((made) => ({ ...made, hash: made.hash.toLowerCase(), secret: made.secret.toLowerCase() }));
    revokeRequest = (hash: string): Promise<Done> => this.then(this.plugin.call("revoke_request", { hash }));
}
