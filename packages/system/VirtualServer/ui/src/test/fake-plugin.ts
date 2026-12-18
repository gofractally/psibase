// The client plugin, played at its API (../lib/plugin.ts) from the shapes
// of the service's interface (../../../INTERFACE.md): a network and an
// account in memory that answer as the plugin does, with the plugin's own
// words, and a record of every call, so that a test can say what the page
// asked. The scenarios are the mock-up's: a quiet network, a surge in
// progress, an account with a reservation (whose history the network
// keeps, or does not), one with none, nobody signed in, and a network that
// does not bill. It also says what the service says while a page is open:
// a block's figures (`block`), and a transaction's billing (`billed`).
import type { ClientPluginState } from "@psibase/common-lib";

import { type Bar, type Events, type Fuel, type History, type Holding, type Live, type Methods, type Move, type Overview, type OwnBar, type Param, type Quote, RANGES, type ResourcesPlugin } from "@/lib/plugin";

export type Call = { method: keyof Methods; args: Record<string, unknown> };

const MB = 1_000_000;
/** 4 December 2026, in days since 1970. */
export const TODAY = 20_791;

const fixed = (value: number) => value.toFixed(4);
const grouped = (value: number) => {
    const [whole, fraction] = fixed(Math.abs(value)).split(".");
    return `${value < 0 ? "-" : ""}${whole.replace(/\B(?=(\d{3})+(?!\d))/g, ",")}.${fraction}`;
};
const psi = (value: number) => `${grouped(value)} psi`;
const disk = (bytes: number) => (bytes >= 1000 * MB ? `${(bytes / (1000 * MB)).toFixed(1)} GB` : `${(bytes / MB).toFixed(1)} MB`);

export class FakePlugin implements ResourcesPlugin {
    calls: Call[] = [];
    billing = true;
    /** The curve's price of a megabyte, and the network's surge on it (parts per million). */
    spot = 16.82;
    surgePpm = 0;
    /** A surge of the last days that is over now. */
    pastSurgePpm = 0;
    /** The account's own surge (parts per million of the curve's price). */
    ownSurgePpm = 0;
    capacity = 19_000 * MB;
    system = 1_100 * MB;
    inUse = 8_800 * MB;
    networkReserved = 1_500 * MB;
    /** Freed disk in the pool, and the account's share of it that waits. */
    pool = 0;
    waiting = 0;
    /** The account: bytes reserved and in use, and what the reservation cost. */
    reserved = 0;
    paid = 0;
    basis = 0;
    fuel = 4812.4;
    /** The first fuel the account was given (the chain's), the least a top-up level may be, and of the fuel what still waits in the escrow. */
    initial = 5000;
    least = 2.75;
    fuelWaiting = 0;
    /** The auto-fill setting THIS DEVICE keeps; null: nothing is kept, and the defaults stand. */
    kept: { on: boolean; threshold_percent: number; top_up: string; at: number } | null = null;
    /** What the top-up level is: the device's own, or the first fuel. */
    get fuelCapacity() {
        return this.kept?.top_up ? Number(this.kept.top_up) / 10_000 : this.initial;
    }
    get threshold() {
        const setting = this.kept ?? { on: true, threshold_percent: 20 };
        return setting.on ? setting.threshold_percent : 0;
    }
    /** The client does not say the id of an applied fill or setting (the browser's host, as installed 2026-12-10). */
    silentIds = false;
    /** The account's balance of the billing token, which only the wallet says: what a fill is bought with. */
    wallet = 10_000;
    moves: Move[] = [];
    /** What a method fails with, if it is to fail. */
    failing: Partial<Record<keyof Methods, string>> = {};
    /** How many bars of figures the network has, at any resolution. */
    barsKept = 400;
    /** Whether the network keeps the account's history (its own choice). */
    historyOn = true;
    /** The page's open question for the network's figures as of a later block, if one is. */
    held: ((overview: Overview) => void) | null = null;
    private handlers: { [K in keyof Events]?: ((args: Events[K]) => void)[] } = {};
    private stateHandlers: ((state: ClientPluginState) => void)[] = [];

    constructor(public user = "alice") {}

    // ---- what a test puts there ----

    /** The mock-up's account: 109.8 MB reserved at 8.37, 277.9 MB in use. */
    holds(reserved = 109.8 * MB, paid = 277.9 * MB, basis = 919.026) {
        Object.assign(this, { reserved, paid, basis });
        this.moves = [
            this.move("useReserved", 23.4 * MB, 0, TODAY, "from your reservation"),
            this.move("giveBack", 100 * MB, 753.22, TODAY - 9, "paid into your fuel", 133.2 * MB),
            this.move("free", 40 * MB, 0, TODAY - 18, "returned to your reserved disk at what it cost you", 233.2 * MB),
            this.move("reserve", 256 * MB, -2191.99, TODAY - 77, "from the curve; curve 2,191.9900 psi + surge 0.0000 psi", 256 * MB),
        ];
        return this;
    }
    surging(ppm = 125_000) {
        this.surgePpm = ppm;
        return this;
    }
    made(method: keyof Methods) {
        return this.calls.filter((call) => call.method === method).map((call) => call.args);
    }
    emit<K extends keyof Events>(event: K, args: Events[K]) {
        for (const handler of [...(this.handlers[event] ?? [])]) handler(args);
    }
    /** Another account signs in (or nobody). */
    becomes(user: string) {
        this.user = user;
        for (const handler of this.stateHandlers) handler(this.state());
    }

    /** Disk others freed: 950 MB in the pool, 12 MB of it this account's, and an earlier share already made reserved. */
    shares() {
        this.pool = 950 * MB;
        this.waiting = 12 * MB;
        this.moves.unshift(this.move("redeemed", 5 * MB, 0, TODAY - 2, "your share of freed disk became reserved, at what your disk in use cost you"));
        return this;
    }

    /** The network keeps no history of this account. */
    keepsNoHistory() {
        this.historyOn = false;
        return this;
    }
    /** A new block, as the service says it to everybody: the network's figures with `change` made. */
    block(change: Partial<Pick<FakePlugin, "spot" | "surgePpm" | "inUse" | "networkReserved" | "pool">>) {
        Object.assign(this, change);
        this.emit("network", { overview: { ...this.overview(), block: 1_796_001 } });
    }
    /** A later block is there: the page's open question for the network's figures is answered. */
    laterBlock(change: Partial<Pick<FakePlugin, "spot" | "surgePpm" | "inUse" | "networkReserved" | "pool">>) {
        Object.assign(this, change);
        const answer = this.held;
        this.held = null;
        answer?.({ ...this.overview(), block: 1_796_005 });
    }
    /** A transaction of the account's, as the service says it to its payer. */
    billed(row: Move) {
        const live: Live = {
            row,
            reserved: this.reserved,
            in_use: this.paid,
            reserved_text: disk(this.reserved),
            in_use_text: disk(this.paid),
            avg_cost_text: this.reserved ? `${psi(this.basis / (this.reserved / MB))} / MB` : "",
            cost_in_use_text: psi((this.paid / MB) * 8.56),
            cost_in_use_per_mb_text: this.paid ? `${psi(8.56)} / MB` : "",
            give_back_text: psi(this.basis * 0.9),
            give_back_per_mb_text: this.reserved ? `${psi((this.basis * 0.9) / (this.reserved / MB))} / MB` : "",
            fuel_text: fixed(this.fuel),
        };
        this.emit("billed", { live });
    }
    /** A transaction of the account's that removed as many billed bytes as it wrote: its disk is as it was. */
    rewrites() {
        this.fuel -= 0.01;
        const row: Move = { ...this.move("useReserved", 0, 0, TODAY, "Wrote 1,024 B, removed 1,024 B: no change to your disk"), kinds: "same", action: "No change", disk_text: "" };
        if (this.historyOn) this.moves.unshift(row);
        this.billed(row);
    }
    /** The account stores `bytes` from its reservation: what the service does and says. */
    stores(bytes: number) {
        this.basis -= (bytes / this.reserved) * this.basis;
        this.reserved -= bytes;
        this.paid += bytes;
        this.fuel -= 0.01;
        const row = this.move("useReserved", bytes, 0, TODAY, "from your reservation");
        if (this.historyOn) this.moves.unshift(row);
        this.billed(row);
    }

    move(kind: string, bytes: number, tokens: number, day: number, detail: string, reservedAfter = this.reserved): Move {
        const grows = kind === "reserve" || kind === "free" || kind === "redeemed";
        const action = { reserve: "Reserve", useReserved: "Use", useMarket: "Use", free: "Free", giveBack: "Give back", pooled: "To the pool", redeemed: "From the pool", returned: "Returned" }[kind]!;
        return {
            block: day * 8640,
            time: day * 86_400 + 43_200,
            kinds: kind,
            action,
            disk_text: `${grows ? "+" : "-"}${disk(bytes)}`,
            tokens_text: tokens === 0 ? "" : `${tokens > 0 ? "+" : ""}${psi(tokens)}`,
            reserved_text: disk(reservedAfter),
            in_use_text: disk(this.paid),
            avg_cost_text: reservedAfter > 0 ? `${psi(8.37)} / MB` : "",
            detail,
            reserved: reservedAfter,
            in_use: this.paid,
        };
    }

    // ---- the plugin ----

    state(): ClientPluginState {
        return { status: "live", user: this.user, service: "vserver", session: 1 } as unknown as ClientPluginState;
    }
    onState(handler: (state: ClientPluginState) => void) {
        this.stateHandlers.push(handler);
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

    private overview(): Overview {
        if (!this.billing) {
            return {
                billing: false, token_label: "", cpu_text: "", cpu_usage_pct: "", net_text: "", net_usage_pct: "", cpu: "", net: "", capacity: 0, in_use: 0, reserved: 0, system: 0, left: 0,
                capacity_text: "", in_use_text: "", reserved_text: "", system_text: "", pool_text: "", left_text: "", pool: 0, allocated_pct: 0, spot: "", spot_text: "", surge: "", surge_text: "",
                surge_on: false, surge_pct: "", index: "", index_text: "", index_window: "", block: 0,
            };
        }
        const surge = (this.spot * this.surgePpm) / 1_000_000;
        const left = this.capacity - this.system - this.inUse - this.networkReserved - this.pool;
        return {
            billing: true,
            token_label: "psi",
            cpu_text: "8.10 psi / ms",
            cpu_usage_pct: "42.0000",
            net_text: "0.90 psi / kB",
            net_usage_pct: "1.2500",
            cpu: "8.10",
            net: "0.90",
            capacity: this.capacity,
            in_use: this.inUse,
            reserved: this.networkReserved,
            system: this.system,
            pool: this.pool,
            left,
            capacity_text: disk(this.capacity),
            in_use_text: disk(this.inUse),
            reserved_text: disk(this.networkReserved),
            system_text: disk(this.system),
            pool_text: disk(this.pool),
            left_text: disk(left),
            allocated_pct: Math.floor(((this.capacity - left) * 100) / this.capacity),
            spot: fixed(this.spot),
            spot_text: `${psi(this.spot)} / MB`,
            surge: fixed(surge),
            surge_text: `${psi(surge)} / MB`,
            surge_on: surge > 0,
            surge_pct: `${this.surgePpm / 10_000}%`,
            index: "16.4400",
            index_text: "16.4400 psi / MB",
            index_window: "1 day",
            block: 1_796_000,
        };
    }

    /**
     * The network's bars over a range: the price of disk rises 30% over the
     * last 30 bars, CPU 85%, network falls 6%; a surge on the last three if
     * one is in progress. The last bar is the one still open.
     */
    private bars(days: number): Bar[] {
        const range = RANGES.find((r) => r.days === days)!;
        const n = Math.min({ 7: 84, 30: 90, 90: 90, 365: 92 }[days]!, this.barsKept);
        const end = Math.floor((TODAY * 86_400) / range.seconds) * range.seconds;
        return Array.from({ length: n }, (_, i) => {
            const ago = n - 1 - i;
            const close = this.spot / (1 + (0.3 * Math.min(ago, 30)) / 30);
            const ppm = this.surgePpm || this.pastSurgePpm;
            const peak = ppm > 0 && ago < 3 ? ((this.spot * ppm) / 1_000_000) * (1 + (2 - ago) * 0.25) : 0;
            const cpu = 8.1 / (1 + (0.85 * Math.min(ago, 30)) / 30);
            const net = 0.9 * (1 + (0.06 * Math.min(ago, 30)) / 30);
            const of = (v: number) => v.toFixed(2);
            return {
                time: end - ago * range.seconds,
                complete: ago > 0,
                spot_open: fixed(close * 0.99),
                spot_high: fixed(close * 1.02),
                spot_low: fixed(close * 0.98),
                spot_close: fixed(close),
                surge_open: fixed(peak * 0.2),
                surge_high: fixed(peak),
                surge_low: "0.0000",
                surge_close: fixed(ago === 0 ? (this.spot * this.surgePpm) / 1_000_000 : peak * 0.5),
                cpu_open: of(cpu),
                cpu_high: of(cpu * 1.1),
                cpu_low: of(cpu * 0.9),
                cpu_close: of(cpu),
                net_open: of(net),
                net_high: of(net),
                net_low: of(net),
                net_close: of(net),
                in_use: this.inUse - ago * 20 * MB,
                reserved: this.networkReserved,
                system: this.system - ago * 2 * MB,
                pool: this.pool,
                capacity: this.capacity,
                index: fixed(close * 0.98),
            };
        });
    }

    private holding(): Holding {
        const giveBack = this.basis * 0.9;
        return {
            account: this.user,
            reserved: this.reserved,
            in_use: this.paid,
            reserved_text: disk(this.reserved),
            in_use_text: disk(this.paid),
            waiting: this.waiting,
            waiting_text: disk(this.waiting),
            avg_cost_text: this.reserved ? `${psi(this.basis / (this.reserved / MB))} / MB` : "",
            give_back_text: psi(giveBack),
            give_back_per_mb_text: this.reserved ? `${psi(giveBack / (this.reserved / MB))} / MB` : "",
            give_back_fee_pct: "10%",
            cost_in_use_text: psi((this.paid / MB) * 8.56),
            cost_in_use_per_mb_text: this.paid ? `${psi(8.56)} / MB` : "",
            spot_text: `${psi(this.spot)} / MB`,
            surge_on: this.ownSurgePpm > 0,
            surge_pct: `${this.ownSurgePpm / 10_000}%`,
            taken_text: "1.2 MB",
            allowance_text: "4.2 MB",
            history_on: this.historyOn,
            history_price_text: "0.0100 psi",
        };
    }

    /** INTERFACE.md's formulas, with a flat curve: enough for what the page says. */
    private quote(bytes: number): Quote {
        const mb = bytes / MB;
        const curve = mb * this.spot;
        const network = (curve * this.surgePpm) / 1_000_000;
        const account = this.user ? (curve * this.ownSurgePpm) / 1_000_000 : 0;
        const total = curve + network + account;
        const giveBackBytes = this.user ? Math.min(bytes, this.reserved) : 0;
        const share = this.reserved ? (giveBackBytes / this.reserved) * this.basis : 0;
        const back = this.user ? ((bytes / (this.reserved + bytes)) * (this.basis + curve) * 0.9) : 0;
        return {
            bytes,
            disk_text: disk(bytes),
            curve_text: psi(curve),
            network_surge_text: psi(network),
            account_surge_text: psi(account),
            total_text: psi(total),
            total: String(Math.round(total * 10_000)),
            back_text: this.user ? psi(back) : "",
            give_back_bytes: giveBackBytes,
            give_back_disk_text: disk(giveBackBytes),
            give_back_text: psi(share * 0.9),
            give_back_fee_text: psi(share * 0.1),
            give_back: String(Math.round(share * 0.9 * 10_000)),
            estimate: "An estimate: the price is the curve's when your transaction is applied, and it moves with every reservation made before yours.",
        };
    }

    /** The account's disk over the range's bars, where its history is kept. */
    private ownBars(days: number): OwnBar[] {
        if (!this.historyOn || (this.reserved === 0 && this.paid === 0)) return [];
        const bars = this.bars(days).slice(-78);
        return bars.map((bar, i) => ({ time: bar.time, in_use: Math.round((this.paid * (i + 1)) / bars.length), reserved: this.reserved }));
    }

    private history(count: number, before: string): History {
        // The network keeps records only for an account that asked it to.
        const kept = this.historyOn ? this.moves : [];
        const from = before ? Number(before) : 0;
        const rows = kept.slice(from, from + count);
        return { rows, more: from + count < kept.length, cursor: String(from + count) };
    }

    private fuelNow(): Fuel {
        const units = (value: number) => String(Math.round(value * 10_000));
        return {
            enabled: this.billing,
            token: 1,
            balance: units(this.fuel),
            balance_text: fixed(this.fuel),
            capacity: units(this.fuelCapacity),
            capacity_text: fixed(this.fuelCapacity),
            threshold_percent: this.threshold,
            credit: units(this.fuel - this.fuelWaiting),
            credit_text: fixed(this.fuel - this.fuelWaiting),
            waiting: units(this.fuelWaiting),
            waiting_text: fixed(this.fuelWaiting),
            initial: units(this.initial),
            initial_text: fixed(this.initial),
            least: units(this.least),
            least_text: fixed(this.least),
        };
    }

    private own() {
        if (!this.user) throw new Error("sign in first");
    }

    async call<K extends keyof Methods>(method: K, args: Methods[K]["args"]): Promise<Methods[K]["result"]> {
        this.calls.push({ method, args: args as Record<string, unknown> });
        if (this.failing[method]) throw new Error(this.failing[method]);
        // Held by the node until it has the block: answered by `laterBlock`.
        if (method === "overview_after") return new Promise<Overview>((resolve) => (this.held = resolve)) as Promise<Methods[K]["result"]>;
        const answer = (): unknown => {
            switch (method) {
                case "overview":
                    return this.overview();
                case "bars":
                    return this.bars((args as Methods["bars"]["args"]).days);
                case "params":
                    return [
                        { name: "Replay factor", value: "5" },
                        { name: "Objective storage", value: "19.0 GB" },
                        { name: "Disk: fee on giving back", value: "10%" },
                        { name: "Disk surge: target growth", value: "88.5 MB a day" },
                    ] satisfies Param[];
                case "holding":
                    this.own();
                    return this.holding();
                case "quote":
                    return this.quote((args as Methods["quote"]["args"]).bytes);
                case "history": {
                    this.own();
                    const a = args as Methods["history"]["args"];
                    return this.history(a.count, a.before);
                }
                case "own_bars":
                    this.own();
                    return this.ownBars((args as Methods["own_bars"]["args"]).days);
                case "keep_history":
                    this.own();
                    this.historyOn = (args as Methods["keep_history"]["args"]).on;
                    this.emit("disk_changed", {});
                    return "5a5a5a5a5a5a5a5a5a5a";
                case "fuel":
                    this.own();
                    return this.fuelNow();
                case "fill": {
                    this.own();
                    // At most what is missing, no more than the account has; empty: nothing was moved.
                    const added = Math.min(Math.max(0, this.fuelCapacity - this.fuel), this.wallet);
                    if (added <= 0) return "";
                    this.wallet -= added;
                    this.fuel += added;
                    this.fuelWaiting = 0;
                    return this.silentIds ? "" : "f111f111f111f111f111";
                }
                case "auto_fill":
                    this.own();
                    return this.kept ?? { on: true, threshold_percent: 20, top_up: "", at: 0 };
                case "set_auto_fill": {
                    this.own();
                    // (Kept on the device: no transaction, so no id, and nothing of the wallet's moves.)
                    const a = args as Methods["set_auto_fill"]["args"];
                    if (!(a.threshold_percent >= 1 && a.threshold_percent <= 100)) throw new Error("fuel is filled when below 1 to 100 percent of the top-up level");
                    if (a.top_up !== "" && Number(a.top_up) < Math.round(this.least * 10_000)) throw new Error(`a top-up level is at least ${fixed(this.least)}: what the network says an account needs to act`);
                    this.kept = { ...a };
                    return null;
                }
                case "reserve": {
                    this.own();
                    const { bytes } = args as Methods["reserve"]["args"];
                    const quote = this.quote(bytes);
                    const curve = (bytes / MB) * this.spot;
                    this.reserved += bytes;
                    this.basis += curve;
                    this.fuel -= Number(quote.total) / 10_000;
                    const row = this.move("reserve", bytes, -Number(quote.total) / 10_000, TODAY, `from the curve; curve ${quote.curve_text} + surge ${quote.network_surge_text}`);
                    if (this.historyOn) this.moves.unshift(row);
                    this.billed(row);
                    this.emit("disk_changed", {});
                    return "a1b2c3d4e5f60718293a";
                }
                case "give_back": {
                    this.own();
                    const { bytes } = args as Methods["give_back"]["args"];
                    if (bytes > this.reserved) throw new Error("you hold less than that reserved");
                    const paid = Number(this.quote(bytes).give_back) / 10_000;
                    this.basis -= (bytes / this.reserved) * this.basis;
                    this.reserved -= bytes;
                    this.fuel += paid;
                    const row = this.move("giveBack", bytes, paid, TODAY, "paid into your fuel");
                    if (this.historyOn) this.moves.unshift(row);
                    this.billed(row);
                    this.emit("disk_changed", {});
                    return "0f1e2d3c4b5a69788796";
                }
            }
        };
        return answer() as Methods[K]["result"];
    }
}
