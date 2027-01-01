// The client plugin, mocked at its API (../lib/plugin.ts): it holds what a
// test puts there, answers as the plugin does, tells the page when
// something changed, and writes down every call it was given, so that a
// test can say what the page asked.
import type { ClientPluginState } from "@psibase/common-lib";

import {
    type About,
    type BridgePlugin,
    type ChainSeen,
    type Connection,
    type Deposit,
    type Events,
    type Holdings,
    type Methods,
    type Network,
    OWN_BALANCE,
    type Page,
    type Progress,
    STATE,
    type Sendable,
    type Source,
    type UsedProvider,
    type Waiting,
} from "@/lib/plugin";

export type Call = { method: keyof Methods; args: Record<string, unknown> };

export const HERE = "aa".repeat(32);
export const THERE = "bb".repeat(32);
export const THIRD = "cc".repeat(32);

/** What a link says of a transfer, as the plugin carries it. */
export const SAID = "AD6qqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqcAAAACAMqaOwAAAADoAwAAAAAAAAAAAAAAOkA-AFjMNI4AAAAAA";

/** A transfer's proof: the bytes, and as `export`'s answer is carried to the page (the host's text step: hex, upper case). */
export const PROOF = Uint8Array.from([0x50, 0x52, 0x4f, 0x4f, 0x46]);
export const PROOF_CARRIED = "50524F4F46";

export const linkOf = (from: string, seq: number) => `/receive?from=${from}&n=${seq}&body=${SAID}`;

export const progress = (seq: number, state: string, more: Partial<Progress> = {}): Progress => ({
    to_chain: THERE,
    seq,
    token: 7,
    token_name: "cfe",
    amount: "10.00",
    units: 1000,
    receiver: "bob",
    locked: true,
    state,
    problem: "",
    link: linkOf(HERE, seq),
    has_body: true,
    expires: 0,
    expired: false,
    arrived: false,
    arrived_by: "",
    ...more,
});

export const waiting = (seq: number, state: string, more: Partial<Waiting> = {}): Waiting => ({
    from_chain: THERE,
    seq,
    state,
    problem: "",
    kept: true,
    has_body: true,
    token: 12,
    token_name: "cfe",
    amount: "10.00",
    units: 1000,
    receiver: "bob",
    refused: "",
    ...more,
});

export const deposit = (token = 12, amount = "2.00", token_name = "cfe"): Deposit => ({
    token,
    token_name,
    amount,
    units: 200,
});

const connection = <T>(rows: T[]): Connection<T> => ({
    edges: rows.map((node, i) => ({ node, cursor: `C${i}` })),
    pageInfo: { hasNextPage: false },
    block: 0,
});

/**
 * One page of a list the chain gives by pages (`deposits`, the wrapped
 * tokens of `holdings`), as the plugin answers it: forward only, 100 rows
 * at most, and where more follow the cursor the next page is asked after.
 * (A cursor here is a row's place in the list a test put there, `C7`:
 * after the row at place 7. The page hands a cursor back as it got it,
 * and reads nothing in it.)
 *
 * `emptyAt`: the places at which an answer comes with NO ROW and says
 * more follow, once for each time the place is named: the chain looked at
 * tokens with nothing and stopped there. Its cursor (`C7x`, then `C7xx`)
 * goes on from the same place.
 */
const pageOf = <T>(rows: T[], page: Page | undefined, emptyAt: number[] = []): Connection<T> => {
    const size = Math.min(Math.max(page?.first ?? 100, 1), 100);
    const after = page?.after ?? "";
    const from = after ? parseInt(after.slice(1), 10) + 1 : 0;
    // (How many answers with no row this place has given: an `x` for each.)
    const given = after.length - after.replace(/x+$/, "").length;
    if (emptyAt.filter((place) => place === from).length > given) {
        return { edges: [], pageInfo: { hasNextPage: true, endCursor: `C${from - 1}${"x".repeat(given + 1)}` }, block: 0 };
    }
    const edges = rows.slice(from, from + size).map((node, i) => ({ node, cursor: `C${from + i}` }));
    return {
        edges,
        pageInfo: {
            hasNextPage: from + size < rows.length,
            endCursor: edges.length ? edges[edges.length - 1].cursor : null,
        },
        block: 0,
    };
};

const NOT_SIGNED_IN = "not-signed-in: sign in first";

export class FakePlugin implements BridgePlugin {
    calls: Call[] = [];
    /** What the bridge holds for the person, and what is here: the whole of each. The plugin answers them a page at a time. */
    deposits: Deposit[] = [];
    waitingRows: Waiting[] = [];
    sentRows: Progress[] = [];
    held: Holdings = { wrapped: [], locked: [] };
    /** The places in each of those two lists at which an answer has no row and says more follow (`pageOf`). */
    emptyAt: { deposits: number[]; wrapped: number[] } = { deposits: [], wrapped: [] };
    /** A method whose answer waits for this, where a test holds it back. */
    waitFor: Partial<Record<keyof Methods, Promise<void>>> = {};
    providers: Record<string, string> = {};
    /** The providers this device has sent to, each with its chain. */
    used: UsedProvider[] = [];
    /** This chain's id, as the plugin answers it. */
    chainId = HERE;
    /** What a test adds to what the bridge says of token 12. */
    aboutMore: Partial<About> = {};
    /** The networks this one knows, as their cards show them; and what an offer says beyond the played default. */
    networkRows: Network[] = [THERE, THIRD].map((chain) => ({ chain, name: "", name_time: 0, same_name: false, provider: "", status: "connected", logo: "", display_name: "", changes: 0, last_update: 0, tokens: [], sent: "0", received: "0" }));
    /** How many times `export` still answers that the transfer cannot be proven yet. */
    notReady = 0;
    /** What each chain has proven of its name, and what the relay app could not say of one. */
    names: Record<string, { name: string; name_time: number; same_name?: boolean }> = {};
    problems: Record<string, string> = {};
    /**
     * The person's tokens, as the wallet lets the bridge see them. Null:
     * the plugin cannot list them (and it is not for want of the grant).
     */
    tokens: (Omit<Sendable, "sources"> & { sources?: Source[] })[] | null = null;
    /** The wallet lets the bridge read the person's balances; and what the person answers when asked. */
    granted = true;
    answer: "granted" | "refused" = "granted";
    /** What `receive` answers, where a test says (the wallet's part refused, say). */
    receives: string | null = null;
    /** What a link opens to, where a test says; else a ready transfer for bob. */
    found: Waiting | null = null;
    /** A method that is refused with this text, until a test takes it away. */
    refuse: Partial<Record<keyof Methods, string>> = {};
    /** What the relay app answers when asked for a relay to the network at an address. */
    /** A network's picture as the plugin answers it, by its id; none: refused. */
    logos: Record<string, { image: string; content_type: string }> = {};
    relayTo: Record<string, { chain: string; name: string; usable: boolean }> = {};
    /** The hops the page handed back on the person's press (`proceed`), in order. */
    proceeded: string[] = [];
    proceed(need: { hop: string }) {
        this.proceeded.push(need.hop);
    }
    /**
     * WHAT THE PLUGIN READS A TYPED TOKEN AS (its one reading: `preview`,
     * `send`, `about`), where a test says: by the text, trimmed and in small
     * letters. Else a number is that token (called as the person's list
     * calls it, or `#<number>`), and a name the token so called in the
     * list, or `cfe` (token 7). Null: no such token.
     */
    reads: Record<string, { token: number; token_name: string }> = {};
    read(text: string): { token: number; token_name: string } | null {
        const named = text.trim().toLowerCase();
        if (this.reads[named]) return this.reads[named];
        const held = this.tokens?.find((token) => String(token.token) === named || token.token_name.toLowerCase() === named);
        if (held) return { token: held.token, token_name: held.token_name };
        // (A number: the token of that number, as a test said it is read, else as it is listed above.)
        const said = Object.values(this.reads).find((read) => String(read.token) === named);
        if (said) return said;
        if (/^[1-9][0-9]{0,9}$/.test(named)) return { token: Number(named), token_name: named === "7" ? "cfe" : `#${named}` };
        return named === "cfe" ? { token: 7, token_name: "cfe" } : null;
    }
    private handlers: { [K in keyof Events]?: ((args: Events[K]) => void)[] } = {};

    constructor(public user = "alice") {}

    made(method: keyof Methods) {
        return this.calls.filter((call) => call.method === method).map((call) => call.args);
    }
    /** The calls that are not the reads of a load. */
    acts() {
        const reads = ["holdings", "sent", "waiting", "deposits", "provider", "chain", "chains", "sendable", "used_providers", "this_chain", "networks", "relay_to", "logo"];
        return this.calls.filter((call) => !reads.includes(call.method));
    }

    state(): ClientPluginState {
        return { status: "live", user: this.user, service: "bridge", session: 1 } as unknown as ClientPluginState;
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
    /** The plugin says something changed. */
    changed() {
        for (const handler of [...(this.handlers.transfers_changed ?? [])]) handler({});
    }

    private seen(chain: string): ChainSeen {
        const named = this.names[chain];
        return {
            chain,
            name: named?.name ?? "",
            name_time: named?.name_time ?? 0,
            same_name: !!named?.same_name,
            provider: this.providers[chain] ?? "",
            problem: this.problems[chain] ?? "",
        };
    }

    private own() {
        if (!this.user) throw new Error(NOT_SIGNED_IN);
    }

    async call<K extends keyof Methods>(method: K, args: Methods[K]["args"]): Promise<Methods[K]["result"]> {
        this.calls.push({ method, args: args as Record<string, unknown> });
        // (A call a test holds back: it is answered, or refused, when the test lets it.)
        const wait = this.waitFor[method];
        if (wait) await wait;
        const refusal = this.refuse[method];
        if (refusal) {
            // ANOTHER APP NEEDS THE PERSON: as the library reports it on a page of its own host (`needsUser`). The hop
            // is the supervisor's and opaque to the page; here it reads as where it leads, so that a test can say so.
            const needs = /^needs-user: ([a-z][a-z0-9-]*) ([A-Za-z0-9_-]+): /.exec(refusal);
            const error = new Error(refusal);
            if (needs) Object.assign(error, { name: "ClientPluginError", needs: { app: needs[1], hop: `https://${needs[1]}.chain-a.example/approve.html?request=${needs[2]}&user=${this.user}` } });
            throw error;
        }
        const done = <R>(result: R) => result as Methods[K]["result"];
        const a = args as Record<string, unknown>;
        const same = (row: Waiting) => row.from_chain === a.from_chain && Number(row.seq) === a.seq;
        switch (method) {
            case "holdings": {
                // (What is locked comes with the first page only.)
                const page = a.page as Page | undefined;
                return done({ wrapped: pageOf(this.held.wrapped, page, this.emptyAt.wrapped), locked: page?.after ? [] : this.held.locked });
            }
            case "sent":
                this.own();
                return done(connection(this.sentRows));
            case "waiting":
                this.own();
                return done(connection(this.waitingRows));
            case "deposits":
                this.own();
                return done(pageOf(this.deposits, a.page as Page | undefined, this.emptyAt.deposits));
            case "take": {
                this.own();
                const taken = this.deposits.find((row) => row.token === a.token);
                this.deposits = this.deposits.filter((row) => row.token !== a.token);
                this.changed();
                return done({ id: "beef", block: 13, text: `${taken?.amount} ${taken?.token_name} is in your balance.` });
            }
            case "receive": {
                this.own();
                const row = this.waitingRows.find(same);
                this.waitingRows = this.waitingRows.filter((other) => !same(other));
                this.changed();
                if (this.receives !== null) {
                    // (Received, and not taken: it is in the deposit.)
                    if (row?.receiver === this.user) this.deposits.push({ token: row.token, token_name: row.token_name, amount: row.amount, units: row.units });
                    this.changed();
                    return done({ text: this.receives, taken: false });
                }
                this.changed();
                return done({ text: `Received: ${row?.amount} ${row?.token_name} is in your balance.`, taken: true });
            }
            case "void":
                this.own();
                this.waitingRows = this.waitingRows.map((row) => (same(row) ? { ...row, state: STATE.voided } : row));
                this.changed();
                return done(null);
            case "forget_link":
                this.own();
                this.waitingRows = this.waitingRows.filter((row) => !same(row));
                this.changed();
                return done(null);
            case "add_link": {
                this.own();
                const kept = { ...(this.found ?? waiting(Number(a.seq), STATE.ready)), from_chain: String(a.from_chain), seq: Number(a.seq), kept: true, has_body: a.body !== "" };
                if (!this.waitingRows.some(same)) this.waitingRows.push(kept);
                this.changed();
                return done(kept);
            }
            case "transfer":
                return done({ ...(this.found ?? waiting(Number(a.seq), STATE.ready)), from_chain: String(a.from_chain), seq: Number(a.seq), kept: false, has_body: a.body !== "" });
            case "prove_name":
                this.own();
                this.names[String(a.chain)] = { name: "network", name_time: 1_797_000_000 };
                this.changed();
                return done(null);
            case "send": {
                this.own();
                const seq = this.sentRows.length;
                const sentAs = this.read(String(a.token));
                if (!sentAs) throw new Error(`there is no token ${String(a.token).trim()}`);
                this.sentRows.push(progress(seq, STATE.sent, { to_chain: String(a.to_chain).toLowerCase(), receiver: String(a.receiver), amount: String(a.amount) }));
                this.changed();
                return done({
                    id: "f00d",
                    block: 12,
                    seq,
                    link: linkOf(HERE, seq),
                    text: `${a.amount} cfe is locked here. ${a.receiver} receives ${a.amount} cfe on chain bbbbbbbb…, which can be sent back at any time. It is on its way, as number ${seq}, and can be received there for ${a.days} days. Keep the link: it is what the transfer is received with.`,
                    token_name: sentAs.token_name,
                    to_chain: String(a.to_chain).toLowerCase(),
                });
            }
            case "take_back":
                this.own();
                this.sentRows = this.sentRows.map((row) => (row.to_chain === a.to_chain && Number(row.seq) === a.seq ? { ...row, state: STATE.takenBack } : row));
                this.changed();
                return done({ id: "cafe", block: 14, text: "Taken back: 10.00 cfe is in your balance again." });
            case "sendable":
                this.own();
                if (!this.granted) throw new Error("not-granted: the bridge may not read your balances");
                if (!this.tokens) throw new Error("the wallet could not be asked");
                // (Where a test says nothing of it, a token is paid from the balance and nowhere else.)
                return done(this.tokens.map((token) => ({ ...token, sources: token.sources ?? [{ what: "balance", from: OWN_BALANCE, name: "", amount: token.balance, whole_only: false }] })));
            case "ask_balances":
                this.own();
                this.granted = this.answer === "granted";
                return done(this.answer);
            case "provider":
                return done(this.providers[String(a.chain)] ?? "");
            case "chain":
                return done(this.seen(String(a.chain)));
            case "chains": {
                // Those this device sent to, and those a kept link is from. Signed out: none.
                if (!this.user) return done([]);
                const ids = [...new Set([...this.sentRows.map((row) => row.to_chain), ...this.waitingRows.map((row) => row.from_chain)])];
                return done(ids.map((id) => this.seen(id)));
            }
            case "logo":
                if (!this.logos[String(a.chain)]) throw new Error("not-allowed: the host is not on your list of outside hosts");
                return done(this.logos[String(a.chain)]);
            case "relay_to": {
                // (Played: the relay app answers for an address a test names; any other it cannot say, and the page reads relay's list later.)
                const reached = this.relayTo[String(a.address)];
                if (!reached) throw new Error("not-allowed: relay." + String(a.address) + " is not on your list of outside hosts");
                return done(reached);
            }
            case "networks":
                return done(this.networkRows);
            case "about": {
                // Token 12 is the wrapped token of the tests; 7 a token of this chain; no other exists.
                const named = String(a.token).trim().toLowerCase();
                const none = { exists: false, token: 0, token_name: "", bridged: false, home: this.seen(""), home_token: 0, home_name: "", home_issuer: "", same_name: "", unrecallable: false, unfreezable: false };
                // (What a test says a typed text is read as.)
                if (this.reads[named]) return done({ ...none, exists: true, ...this.reads[named] });
                if (named === "12") return done({ ...none, exists: true, token: 12, token_name: "#12", bridged: true, home: this.seen(THERE), home_token: 7, unrecallable: true, unfreezable: true, ...this.aboutMore });
                if (named === "7" || named === "cfe") return done({ ...none, exists: true, token: 7, token_name: "cfe", unrecallable: true });
                return done(none);
            }
            case "arrived":
                this.own();
                this.sentRows = this.sentRows.map((row) => (row.to_chain === a.to_chain && Number(row.seq) === a.seq ? { ...row, arrived: true, arrived_by: String(a.by || row.arrived_by) } : row));
                this.changed();
                return done(null);
            case "this_chain":
                return done(this.chainId);
            case "export":
                this.own();
                if (this.notReady > 0) {
                    this.notReady--;
                    throw new Error("not-ready: that message's block 12 is not proven final yet");
                }
                return done(PROOF_CARRIED);
            case "preview": {
                this.own();
                const read = this.read(String(a.token));
                if (!read) throw new Error(`there is no token ${String(a.token).trim()}`);
                return done({ body: SAID, ...read });
            }
            case "used_providers":
                return done(this.user ? this.used : []);
            case "use_provider": {
                this.own();
                const kept = this.used.find((row) => row.provider === a.provider);
                if (kept && kept.chain !== a.chain) throw new Error("that provider is kept for another chain");
                if (!kept) this.used.push({ provider: String(a.provider), chain: String(a.chain) });
                this.providers[String(a.chain)] = String(a.provider);
                return done(null);
            }
            case "set_provider":
                this.own();
                if (String(a.root).trim()) this.providers[String(a.chain)] = String(a.root).trim();
                else delete this.providers[String(a.chain)];
                this.changed();
                return done(null);
            default:
                throw new Error(`the page asked its plugin for ${method}`);
        }
    }
}
