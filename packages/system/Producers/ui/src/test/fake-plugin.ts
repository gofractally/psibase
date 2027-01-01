import { type ClientPluginState, accountName, accountNumber } from "@psibase/common-lib";

import { KIND, type LiveItem, type Methods, OUTCOME, type ProducersPlugin, VOTE } from "@/lib/plugin";
import type { Candidate, Card, Change, Decision, Release, Result, Running, Seat, Settings, UpgradeMade } from "@/lib/types";

import { type Answers, type FakeRequest, type Said, bytesOf, requestOf } from "./fake-queries";

export type Call = { method: keyof Methods; args: Record<string, unknown> };
export type QueryName = keyof Answers;

export type Opened = FakeRequest & {
    stopped: boolean;
    onItem: (item: LiveItem) => void;
    onEnd?: (error?: string) => void;
    last: string | null;
};

export const acct = (name: string) => ({ value: accountNumber(name) });
const named = (account: { value: bigint | number }) => accountName(BigInt(account.value));

export const idOf = (...first: number[]) => Uint8Array.from({ length: 32 }, (_, at) => first[at] ?? at);
export const keyOf = (seed: number) => Uint8Array.from({ length: 33 }, (_, at) => (seed + at) & 255);
const VERIFIER = idOf(0x5e, 0x1f);

export const card = (over: Partial<Card> = {}): Card => ({ peer: "", operator: "", country: "", site: "", contact: "", software: [0, 0, 0], ...over });
export const seat = (name: string, seed: number, says: Partial<Card> | null = {}): Seat => ({
    account: acct(name),
    keyVerifier: VERIFIER,
    keyId: idOf(seed, seed + 1, seed + 2, seed + 3, seed + 4, seed + 5, seed + 6, seed + 7),
    key: keyOf(seed),
    card: says ? card({ operator: `${name} nodes`, country: "IS", peer: `p2p.${name}.example:8090`, software: [0, 30, 1], ...says }) : null,
});
export const offer = (name: string, seed: number, over: Partial<Candidate> = {}): Candidate => ({
    account: acct(name),
    endpoint: `psi.${name}.example`,
    keyVerifier: VERIFIER,
    keyId: idOf(seed, seed + 1, seed + 2, seed + 3, seed + 4, seed + 5, seed + 6, seed + 7),
    key: keyOf(seed),
    proven: true,
    finality: false,
    producer: false,
    card: card({ operator: `${name} nodes`, country: "CL", peer: `p2p.${name}.example:8090`, software: [0, 30, 1] }),
    ...over,
});
export const limit = (value: number, least: number, most: number) => ({ value, least, most });

// Mirrors the refusal of ../../query-service/src/lib.rs.
const NOT_PRODUCER = "not authorized: for the producers";

export class FakePlugin implements ProducersPlugin {
    calls: Call[] = [];
    opened: Opened[] = [];

    bft = false;
    maxProducers = 21;
    seats: Seat[] = [];
    pending: { sinceBlock: number; bft: boolean; producers: Seat[] } | null = null;
    offers: Candidate[] = [];
    decisions: Decision[] = [];
    results: Result[] = [];
    releases: Release[] = [];
    upgrades: UpgradeMade[] = [];
    runs: Running[] = [];
    frozen = new Set<string>();
    settings: Settings = {
        maxProducers: limit(21, 1, 128),
        maxBlockSize: limit(1048576, 65536, 8388608),
        maxCallDepth: limit(6, 2, 32),
        maxServices: limit(32, 4, 256),
        maxUiEvents: limit(64, 0, 1024),
    };
    ownKeyNotBefore: number | null = null;
    readKeyId = idOf(0xa5, 0x6d, 0x7c, 0x67, 0x5b, 0xe7, 0x7d, 0xf0);
    neededIs?: number;
    pageSize = 100;
    nextId = 20;
    now = 1798400000;
    block = 1204300;

    unreachable?: string;
    failing: Partial<Record<QueryName, string>> = {};
    refuses?: string;
    lost?: "timeout" | "session-ended";
    fails?: { source: "plugin" | "host"; code?: string; message: string };
    private stateHandlers: ((state: ClientPluginState) => void)[] = [];
    private sessionHandlers: ((state: ClientPluginState) => void)[] = [];

    constructor(public user = "alice") {}

    asked(name: QueryName) {
        return this.opened.filter((query) => query.name === name);
    }
    open() {
        return this.opened.filter((query) => !query.stopped);
    }
    tell() {
        for (const query of this.opened) this.answer(query);
    }
    starts() {
        this.unreachable = undefined;
        for (const handler of this.stateHandlers) handler(this.state());
    }
    signsIn(user: string) {
        this.user = user;
        for (const handler of [...this.stateHandlers, ...this.sessionHandlers]) handler(this.state());
    }
    get needed() {
        const n = this.seats.length;
        return this.neededIs ?? (this.bft ? Math.floor((n * 2) / 3) + 1 : Math.floor(n / 2) + 1);
    }
    isProducer(name = this.user) {
        return this.seats.some((one) => named(one.account) === name);
    }
    proposes(kind: number, change: Change, proposer: string, over: Partial<Decision> = {}): Decision {
        const decision = {
            id: this.nextId++,
            kind,
            change,
            proposer: acct(proposer),
            proposed: this.now - 5 * 3600,
            expires: this.now + 7 * 86400 - 5 * 3600,
            yes: [acct(proposer)],
            no: [],
            needed: this.needed,
            ...over,
        } as Decision;
        this.decisions.push(decision);
        this.decisions.sort((a, b) => a.id - b.id);
        return decision;
    }
    ends(id: number, outcome: number) {
        const decision = this.decisions.find((one) => one.id === id);
        if (!decision) return;
        this.decisions = this.decisions.filter((one) => one !== decision);
        this.results.unshift({ id, kind: decision.kind, change: decision.change, outcome, yes: decision.yes.length, no: decision.no.length, block: this.block, at: this.now } as Result);
        const change: Change = decision.change;
        if (outcome !== OUTCOME.APPLIED) return;
        if (decision.kind === KIND.FREEZE && change.account) this.frozen.add(named(change.account));
        if (decision.kind === KIND.UNFREEZE && change.account) this.frozen.delete(named(change.account));
        if (decision.kind === KIND.MAX_PRODUCERS) this.settings = { ...this.settings, maxProducers: { ...this.settings.maxProducers, value: change.most ?? 0 } };
    }
    votes(id: number, voter: string, vote: number) {
        const decision = this.decisions.find((one) => one.id === id);
        if (!decision) throw new Error("no such decision is open");
        const out = (list: { value: bigint }[]) => list.filter((one) => named(one) !== voter);
        decision.yes = out(decision.yes);
        decision.no = out(decision.no);
        if (vote === VOTE.YES) decision.yes.push(acct(voter));
        if (vote === VOTE.NO) decision.no.push(acct(voter));
        if (decision.yes.length >= decision.needed) this.ends(id, OUTCOME.APPLIED);
        else if (decision.no.length > this.seats.length - decision.needed) this.ends(id, OUTCOME.REFUSED);
    }

    state(): ClientPluginState {
        if (this.unreachable !== undefined) return { status: "starting", user: "", service: "producers", session: 0 } as unknown as ClientPluginState;
        return { status: "live", user: this.user, service: "producers", session: 1 } as unknown as ClientPluginState;
    }
    onState(handler: (state: ClientPluginState) => void) {
        this.stateHandlers.push(handler);
        handler(this.state());
        return () => {
            this.stateHandlers = this.stateHandlers.filter((one) => one !== handler);
        };
    }
    onSession(handler: (state: ClientPluginState) => void) {
        this.sessionHandlers.push(handler);
        return () => {
            this.sessionHandlers = this.sessionHandlers.filter((one) => one !== handler);
        };
    }
    live(query: Uint8Array, onItem: (item: LiveItem) => void, onEnd?: (error?: string) => void): () => void {
        const one: Opened = { ...requestOf(query), stopped: false, onItem, onEnd, last: null };
        this.opened.push(one);
        void Promise.resolve().then(() => {
            if (one.stopped) return;
            if (this.unreachable !== undefined) {
                one.stopped = true;
                return onEnd?.(this.unreachable);
            }
            this.answer(one);
        });
        return () => {
            one.stopped = true;
        };
    }

    private said<K extends QueryName>(name: K, variables: Record<string, unknown>): { data: Answers[K]; errors?: { message: string }[] } {
        const producer = this.isProducer();
        const account = (variables.account ?? variables.after) as { value: bigint | number } | undefined;
        const offers = [...this.offers].sort((a, b) => (a.account.value < b.account.value ? -1 : a.account.value > b.account.value ? 1 : 0));
        const page = (from: Candidate[]) => ({ candidates: from.slice(0, this.pageSize), next: from.length > this.pageSize ? from[this.pageSize - 1].account : null });
        const answers: { [N in QueryName]: () => { data: Answers[N]; errors?: { message: string }[] } } = {
            me: () => ({ data: { me: { producer, candidate: this.offers.some((one) => named(one.account) === this.user), ownKeyNotBefore: this.ownKeyNotBefore } } }),
            network: () => ({ data: { network: { bft: this.bft, needed: this.needed, maxProducers: this.maxProducers, producers: this.seats, pending: this.pending } } }),
            candidates: () => ({ data: { candidates: page(offers) } }),
            candidatesAfter: () => ({ data: { candidates: page(offers.filter((one) => one.account.value > BigInt(account!.value))) } }),
            candidate: () => ({ data: { candidate: this.offers.find((one) => named(one.account) === named(account!)) ?? null } }),
            decisions: () => (producer ? { data: { decisions: this.decisions } } : { data: { decisions: null }, errors: [{ message: NOT_PRODUCER }] }),
            decision: () => {
                const open = this.decisions.find((one) => one.id === variables.id) ?? null;
                const admits = (decision: Decision) => decision.kind === KIND.ADMIT && named((decision.change as Change).account!) === this.user;
                if (!producer && !this.decisions.some(admits)) return { data: { decision: null }, errors: [{ message: NOT_PRODUCER }] };
                return { data: { decision: producer || (open && admits(open)) ? open : null } };
            },
            results: () => ({ data: { results: this.results } }),
            releases: () => ({ data: { releases: this.releases } }),
            settings: () => ({ data: { settings: this.settings } }),
            upgrade: () => ({ data: { upgrade: this.upgrades.find((one) => one.result === variables.result) ?? null } }),
            running: () => ({ data: { running: this.runs.find((one) => named(one.account) === named(account!)) ?? null } }),
            frozen: () => ({ data: { frozen: this.frozen.has(named(account!)) ? { account: { value: BigInt(account!.value) } } : null } }),
        };
        return answers[name]();
    }

    private answer(query: Opened) {
        if (query.stopped) return;
        const name = query.name as QueryName;
        const failing = this.failing[name];
        const said: Said = failing ? { data: { [name === "candidatesAfter" ? "candidates" : name]: null }, errors: [{ message: failing }] } : this.said(name, query.variables);
        const text = JSON.stringify(said, (_, v: unknown) => (typeof v === "bigint" ? `${v}n` : v instanceof Uint8Array ? Array.from(v) : v));
        if (text === query.last) return;
        query.last = text;
        query.onItem({ block: this.block, pending: false, followed: true, answer: bytesOf(structuredClone(said)) });
    }

    async call<K extends keyof Methods>(method: K, args: Methods[K]["args"]): Promise<Methods[K]["result"]> {
        this.calls.push({ method, args: args as Record<string, unknown> });
        if (this.lost) throw Object.assign(new Error(this.lost === "timeout" ? "the plugin did not answer in time" : "the session ended"), { name: "ClientPluginError", source: "host", code: this.lost });
        if (this.fails) throw Object.assign(new Error(this.fails.message), { name: "ClientPluginError", source: this.fails.source, code: this.fails.code });
        if (this.refuses) throw Object.assign(new Error(this.refuses), { name: "ClientPluginError", source: "plugin" });
        const done = <T>(result: T) => {
            this.tell();
            return result as unknown as Methods[K]["result"];
        };
        const propose = (kind: number, change: Change) => {
            const decision = this.proposes(kind, change, this.user, { proposed: this.now, expires: this.now + 7 * 86400 });
            if (decision.yes.length >= decision.needed) this.ends(decision.id, OUTCOME.APPLIED);
            return done(decision.id);
        };
        const mine = this.offers.find((one) => named(one.account) === this.user);
        switch (method) {
            case "vote": {
                const { id, vote } = args as Methods["vote"]["args"];
                this.votes(id, this.user, vote);
                return done(null);
            }
            case "withdraw":
                this.ends((args as Methods["withdraw"]["args"]).id, OUTCOME.WITHDRAWN);
                return done(null);
            case "propose_account": {
                const { kind, account } = args as Methods["propose_account"]["args"];
                return propose(kind, { account: acct(account) });
            }
            case "propose_number": {
                const { kind, value } = args as Methods["propose_number"]["args"];
                const member = kind === KIND.MAX_PRODUCERS ? "most" : kind === KIND.SNAPSHOT_INTERVAL ? "seconds" : kind === KIND.GO_BACK ? "result" : kind === KIND.MAX_BLOCK_SIZE ? "bytes" : kind === KIND.MAX_CALL_DEPTH ? "depth" : kind === KIND.MAX_SERVICES ? "services" : "events";
                return propose(kind, { [member]: value });
            }
            case "propose_set": {
                const { bft, producers } = args as Methods["propose_set"]["args"];
                return propose(KIND.SET, { bft, producers: producers.map(acct) });
            }
            case "propose_upgrade":
                return propose(KIND.UPGRADE, { release: (args as Methods["propose_upgrade"]["args"]).release });
            case "offer": {
                const { endpoint, peer } = args as Methods["offer"]["args"];
                const read = offer(this.user, 0xc0, { endpoint, keyId: this.readKeyId, card: peer ? card({ peer }) : (mine?.card ?? null), producer: this.isProducer() });
                this.offers = [...this.offers.filter((one) => one !== mine), read];
                const digits = (bytes: Uint8Array) => Array.from(bytes, (byte) => byte.toString(16).toUpperCase().padStart(2, "0")).join("");
                return done({ key_verifier: digits(read.keyVerifier), key_id: digits(read.keyId) });
            }
            case "keep": {
                const { endpoint, says } = args as Methods["keep"]["args"];
                if (mine) {
                    mine.endpoint = endpoint;
                    mine.card = card({ ...says, software: says.software ? says.software.split(".").map(Number) : [0, 0, 0] });
                }
                return done(null);
            }
            case "leave":
                this.offers = this.offers.filter((one) => one !== mine);
                return done(null);
            default: {
                const own = this.seats.find((one) => named(one.account) === this.user);
                if (own && mine) Object.assign(own, { keyId: mine.keyId, key: mine.key, keyVerifier: mine.keyVerifier });
                return done(null);
            }
        }
    }
}

export class FakeHome {
    signInsAsked = 0;
    private handler?: (path: string) => void;
    askSignIn() {
        this.signInsAsked++;
    }
    onPlace(handler: (path: string) => void) {
        this.handler = handler;
        return () => {
            this.handler = undefined;
        };
    }
    names(path: string) {
        this.handler?.(path);
    }
}

export const four = (user = "alice"): FakePlugin => {
    const plugin = new FakePlugin(user);
    plugin.bft = true;
    plugin.seats = [seat("alice", 0x10), seat("bob", 0x20), seat("carol", 0x30), seat("dave", 0x40, { software: [0, 30, 0] })];
    plugin.offers = [
        ...plugin.seats.map((one) => offer(accountName(one.account.value), 0, { keyId: one.keyId, key: one.key, producer: true, card: one.card })),
        offer("erin", 0x50),
        offer("frank", 0x60, { proven: false }),
    ];
    plugin.releases = [
        {
            id: idOf(0x63, 0x5c, 0xf8, 0x46, 0x53, 0xa5, 0x6d, 0x70),
            folder: idOf(0xa5, 0x6d, 0x7c, 0x67, 0x5b, 0xe7, 0x7d, 0xf0),
            label: "0.30.1",
            node: [0, 30, 1],
            accounts: [{ account: acct("accounts"), folder: idOf(0x11, 0x22), code: [{ sub: 0, name: "service.wasm", hash: idOf(0x33, 0x44) }] }],
            by: acct("carol"),
            named: plugin.now - 26 * 3600,
            until: null,
        },
    ];
    plugin.nextId = 12;
    plugin.proposes(KIND.ADMIT, { account: acct("erin") }, "bob", { yes: [acct("bob"), acct("carol")] });
    plugin.proposes(KIND.UPGRADE, { release: plugin.releases[0].id }, "carol", { no: [acct("dave")] });
    plugin.proposes(KIND.MAX_BLOCK_SIZE, { bytes: 2097152 }, "alice");
    const ended = (id: number, kind: number, change: Change, outcome: number, yes: number, no: number, days: number) =>
        ({ id, kind, change, outcome, yes, no, block: 1204300 - days * 1000, at: plugin.now - days * 86400 }) as Result;
    plugin.results = [
        ended(11, KIND.SNAPSHOT_INTERVAL, { seconds: 86400 }, OUTCOME.APPLIED, 3, 0, 3),
        ended(10, KIND.REMOVE, { account: acct("mallory") }, OUTCOME.APPLIED, 4, 0, 9),
        ended(9, KIND.MAX_PRODUCERS, { most: 21 }, OUTCOME.REFUSED, 1, 3, 15),
        ended(8, KIND.FREEZE, { account: acct("spammer") }, OUTCOME.APPLIED, 3, 0, 16),
        ended(7, KIND.ADMIT, { account: acct("frank") }, OUTCOME.EXPIRED, 2, 0, 24),
        ended(5, KIND.UPGRADE, { release: idOf(0xa5, 0x6d, 0x7c, 0x67, 0x5b, 0xe7, 0x7d, 0xf0) }, OUTCOME.APPLIED, 3, 0, 30),
    ];
    const ran = { account: acct("accounts"), folder: idOf(0x77, 0x88), code: [{ sub: 0, name: "service.wasm", hash: idOf(0x99, 0xaa) }] };
    plugin.upgrades = [
        {
            result: 5,
            release: idOf(0xa5, 0x6d, 0x7c, 0x67, 0x5b, 0xe7, 0x7d, 0xf0),
            label: "0.30.0",
            before: [
                { account: acct("accounts"), was: ran },
                { account: acct("tokens"), was: null },
            ],
        },
    ];
    plugin.runs = [{ account: acct("accounts"), folder: idOf(0x11, 0x22), code: [{ sub: 0, name: "service.wasm", hash: idOf(0x33, 0x44) }], before: idOf(0x77, 0x88) }];
    plugin.frozen.add("spammer");
    return plugin;
};

export const one = (user = "alice"): FakePlugin => {
    const plugin = new FakePlugin(user);
    plugin.seats = [seat("alice", 0x10)];
    plugin.offers = [offer("alice", 0, { keyId: plugin.seats[0].keyId, key: plugin.seats[0].key, producer: true, card: plugin.seats[0].card })];
    plugin.nextId = 1;
    return plugin;
};
