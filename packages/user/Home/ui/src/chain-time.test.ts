// THE CHAIN'S TIME, OR NOT KNOWN (chain-time.ts): what counts as a time, when Home's own plugin is asked for it, when
// its event is heard, and what is taken of what it says; and, on a node that tells the page of no block, when the
// node's head is read by a request instead. The plugin is played here: its answers to `chain_time` and its event.
// So is the node: each request of its head waits until the test answers it.
import { afterEach, describe, expect, it, vi } from "vitest";

import { NOT_KNOWN, chainClock, timeSaid } from "./chain-time";

/**
 * HOME'S OWN PLUGIN, PLAYED: each question waits in `asks` until the test answers it; `say` is its event, said to
 * whoever hears it then (`hearing`: how many do).
 */
const plugin = (options: { headThrows?: boolean } = {}) => {
    const asks: { answer(value: unknown): void; fail(why: string): void }[] = [];
    /** THE NODE, PLAYED: each request of its head, waiting for the test's answer (the head's time, in seconds). */
    const heads: { answer(value: unknown): void; fail(why: string): void }[] = [];
    const heard = new Set<(record: unknown) => void>();
    const clock = chainClock({
        ask: () => new Promise((answer, fail) => void asks.push({ answer, fail: (why) => fail(new Error(why)) })),
        hear: (handler) => {
            // (Each listener its own, as the door gives them: the same handler given twice is two.)
            const mine = (record: unknown) => handler(record);
            heard.add(mine);
            return () => void heard.delete(mine);
        },
        head: () => {
            if (options.headThrows) throw new Error("no way to the node");
            return new Promise((answer, fail) => void heads.push({ answer, fail: (why) => fail(new Error(why)) }));
        },
    });
    const told: number[] = [];
    const stop = clock.subscribe((time) => void told.push(time));
    /** Each time whether the time is followed was said to be another: what it was then. */
    const roads: boolean[] = [];
    clock.onRoad(() => void roads.push(clock.followed()));
    const settled = async () => {
        for (let turn = 0; turn < 4; turn++) await Promise.resolve();
    };
    return { clock, asks, heads, told, roads, stop, hearing: () => heard.size, say: (record: unknown) => [...heard].forEach((one) => one(record)), settled };
};
/** What a moment was answered, once it was: undefined while it waits. */
const answerOf = (moment: Promise<boolean>) => {
    const got: { read?: boolean } = {};
    void moment.then((read) => void (got.read = read));
    return got;
};

describe("what counts as a time", () => {
    it("whole seconds above 0 and within 32 bits are a time", () => {
        expect(timeSaid(1)).toBe(1);
        expect(timeSaid(1_797_724_800)).toBe(1_797_724_800);
        expect(timeSaid(0xffff_ffff)).toBe(0xffff_ffff);
    });
    it("no time, 0 and a time before 1970 are not known", () => {
        expect(timeSaid(null)).toBe(NOT_KNOWN);
        expect(timeSaid(undefined)).toBe(NOT_KNOWN);
        expect(timeSaid(0)).toBe(NOT_KNOWN);
        expect(timeSaid(-5)).toBe(NOT_KNOWN);
    });
    it("a part of a second, more than 32 bits and what is no number are not known", () => {
        expect(timeSaid(1_797_724_800.5)).toBe(NOT_KNOWN);
        expect(timeSaid(0x1_0000_0000)).toBe(NOT_KNOWN);
        expect(timeSaid(Number.NaN)).toBe(NOT_KNOWN);
        expect(timeSaid("1797724800")).toBe(NOT_KNOWN);
        expect(timeSaid({ time: 1_797_724_800 })).toBe(NOT_KNOWN);
    });
});

describe("when Home's own plugin is asked", () => {
    it("nothing is asked while nobody wants the time, though the host is live", () => {
        const { clock, asks } = plugin();
        clock.hostSaid(true, false);
        expect(asks.length).toBe(0);
        expect(clock.now()).toBe(NOT_KNOWN);
    });
    it("nothing is asked before the host says it is live", () => {
        const { clock, asks } = plugin();
        clock.want(true);
        clock.hostSaid(false, false);
        expect(asks.length).toBe(0);
    });
    it("wanted, and the host says it is live: asked once", () => {
        const { clock, asks } = plugin();
        clock.want(true);
        clock.hostSaid(true, false);
        expect(asks.length).toBe(1);
    });
    it("wanted while the host is live already: asked at once, once", () => {
        const { clock, asks } = plugin();
        clock.hostSaid(true, false);
        clock.want(true);
        clock.want(true);
        expect(asks.length).toBe(1);
    });
    it("the host says again that it is live, as the same session: not asked again", () => {
        const { clock, asks } = plugin();
        clock.want(true);
        clock.hostSaid(true, false);
        clock.hostSaid(true, false);
        expect(asks.length).toBe(1);
    });
    it("another session of the host: its plugin is asked", () => {
        const { clock, asks } = plugin();
        clock.want(true);
        clock.hostSaid(true, false);
        clock.hostSaid(true, true);
        expect(asks.length).toBe(2);
    });
    it("connected again after the host said it was not: asked again", () => {
        const { clock, asks } = plugin();
        clock.want(true);
        clock.hostSaid(true, false);
        clock.hostSaid(false, false);
        expect(asks.length).toBe(1);
        clock.hostSaid(true, false);
        expect(asks.length).toBe(2);
    });
    it("nothing is asked of a host that says it is not live, another session or not", () => {
        const { clock, asks } = plugin();
        clock.want(true);
        clock.hostSaid(false, false);
        clock.hostSaid(false, true);
        expect(asks.length).toBe(0);
    });
    it("another account: nothing is asked until its host says it is live, and then it is, though it is not said to be another session", () => {
        const { clock, asks } = plugin();
        clock.want(true);
        clock.hostSaid(true, false);
        clock.forget();
        clock.want(true);
        expect(asks.length).toBe(1);
        clock.hostSaid(true, false);
        expect(asks.length).toBe(2);
    });
    it("nobody wants it any more: the next host is not asked", () => {
        const { clock, asks } = plugin();
        clock.want(true);
        clock.hostSaid(true, false);
        clock.want(false);
        clock.hostSaid(true, true);
        expect(asks.length).toBe(1);
    });
    it("wanted again after a while it was not, of the same host: asked again, once", () => {
        const { clock, asks } = plugin();
        clock.want(true);
        clock.hostSaid(true, false);
        clock.want(false);
        clock.want(false);
        expect(asks.length).toBe(1);
        clock.want(true);
        clock.want(true);
        expect(asks.length).toBe(2);
    });
});

describe("when the plugin's event is heard", () => {
    it("not while nobody wants the time: what the plugin says then is not taken", () => {
        const { clock, told, hearing, say } = plugin();
        expect(hearing()).toBe(0);
        clock.hostSaid(true, false);
        expect(hearing()).toBe(0);
        say({ time: 100 });
        expect(clock.now()).toBe(NOT_KNOWN);
        expect(told).toEqual([]);
    });
    it("wanted: heard, by one listener however often it is said to be wanted", () => {
        const { clock, hearing } = plugin();
        clock.want(true);
        clock.want(true);
        expect(hearing()).toBe(1);
    });
    it("nobody wants it any more: heard no longer", () => {
        const { clock, hearing, say } = plugin();
        clock.want(true);
        say({ time: 100 });
        clock.want(false);
        expect(hearing()).toBe(0);
        say({ time: 101 });
        expect(clock.now()).toBe(100);
    });
    it("wanted again: heard again, by one listener", () => {
        const { clock, told, hearing, say } = plugin();
        clock.want(true);
        clock.want(false);
        clock.want(true);
        expect(hearing()).toBe(1);
        say({ time: 102 });
        expect(told).toEqual([102]);
    });
});

describe("what is taken of what the plugin says", () => {
    it("not known until the plugin has said a time", async () => {
        const { clock, asks, told, settled } = plugin();
        clock.want(true);
        clock.hostSaid(true, false);
        expect(clock.now()).toBe(NOT_KNOWN);
        asks[0].answer(null);
        await settled();
        expect(clock.now()).toBe(NOT_KNOWN);
        expect(told).toEqual([]);
    });
    it("the answer's time is the chain's time, and whoever follows it is told", async () => {
        const { clock, asks, told, settled } = plugin();
        clock.want(true);
        clock.hostSaid(true, false);
        asks[0].answer(1_797_724_800);
        await settled();
        expect(clock.now()).toBe(1_797_724_800);
        expect(told).toEqual([1_797_724_800]);
    });
    it("the event's time is taken, where the answer had none", async () => {
        const { clock, asks, told, say, settled } = plugin();
        clock.want(true);
        clock.hostSaid(true, false);
        asks[0].answer(null);
        await settled();
        say({ time: 1_797_724_803 });
        expect(clock.now()).toBe(1_797_724_803);
        expect(told).toEqual([1_797_724_803]);
    });
    it("each later block's time is told, once", () => {
        const { clock, told, say } = plugin();
        clock.want(true);
        say({ time: 100 });
        say({ time: 101 });
        say({ time: 101 });
        expect(clock.now()).toBe(101);
        expect(told).toEqual([100, 101]);
    });
    it("the time never goes back: an earlier one is not taken, by the event or by an answer", async () => {
        const { clock, asks, told, say, settled } = plugin();
        clock.want(true);
        clock.hostSaid(true, false);
        say({ time: 200 });
        say({ time: 150 });
        asks[0].answer(120);
        await settled();
        expect(clock.now()).toBe(200);
        expect(told).toEqual([200]);
    });
    it("no time after a time takes nothing back", async () => {
        const { clock, asks, told, say, settled } = plugin();
        clock.want(true);
        clock.hostSaid(true, false);
        say({ time: 200 });
        say({ time: null });
        say({});
        asks[0].answer(null);
        await settled();
        expect(clock.now()).toBe(200);
        expect(told).toEqual([200]);
    });
    it("an event that says nothing readable is no time", () => {
        const { clock, told, say } = plugin();
        clock.want(true);
        say(undefined);
        say(null);
        say(300);
        say({ time: "300" });
        expect(clock.now()).toBe(NOT_KNOWN);
        expect(told).toEqual([]);
    });
    it("a question that fails is not known yet, silently: nothing is asked again, and the event is still heard", async () => {
        const { clock, asks, told, say, settled } = plugin();
        clock.want(true);
        clock.hostSaid(true, false);
        asks[0].fail("no such method");
        await settled();
        expect(clock.now()).toBe(NOT_KNOWN);
        clock.hostSaid(true, false);
        expect(asks.length).toBe(1);
        say({ time: 400 });
        expect(told).toEqual([400]);
    });
    it("who stopped following is told no more", () => {
        const { clock, told, stop, say } = plugin();
        clock.want(true);
        say({ time: 500 });
        stop();
        say({ time: 501 });
        expect(clock.now()).toBe(501);
        expect(told).toEqual([500]);
    });
});

describe("a node that tells the page of no block: the head is read at a moment, by one request", () => {
    afterEach(() => void vi.useRealTimers());
    /** Somebody wants the time, Home's host is live, and its plugin said `time` (none: it said none yet). */
    const begun = (time?: number) => {
        const played = plugin();
        played.clock.want(true);
        played.clock.hostSaid(true, false);
        if (time !== undefined) played.say({ time });
        return played;
    };

    it("the time is followed until the host says it is not connected, and whoever shows it is told at each turn, once", () => {
        const { clock, roads } = begun(100);
        expect(clock.followed()).toBe(true);
        clock.hostLost(true);
        clock.hostLost(true);
        expect(clock.followed()).toBe(false);
        expect(roads).toEqual([false]);
        clock.hostLost(false);
        clock.hostLost(false);
        expect(clock.followed()).toBe(true);
        expect(roads).toEqual([false, true]);
    });
    it("who stopped being told whether the time is followed is told no more", () => {
        const { clock } = begun(100);
        let turns = 0;
        const stop = clock.onRoad(() => void turns++);
        clock.hostLost(true);
        expect(turns).toBe(1);
        stop();
        clock.hostLost(false);
        expect(turns).toBe(1);
    });
    it("CONNECTED: a moment requests nothing and is answered no (the plugin's road is the one)", async () => {
        const { clock, heads, settled } = begun(100);
        const got = answerOf(clock.moment());
        await settled();
        expect(heads.length).toBe(0);
        expect(got.read).toBe(false);
    });
    it("the host says it is not connected: nothing is requested by that alone", async () => {
        const { clock, heads, settled } = begun(100);
        clock.hostLost(true);
        await settled();
        expect(heads.length).toBe(0);
    });
    it("NOT CONNECTED: a moment makes one request; its time is the chain's time, whoever follows is told, and the moment is answered yes", async () => {
        const { clock, heads, told, settled } = begun(100);
        clock.hostLost(true);
        const got = answerOf(clock.moment());
        expect(heads.length).toBe(1);
        await settled();
        expect(got.read).toBe(undefined);
        heads[0].answer(160);
        await settled();
        expect(clock.now()).toBe(160);
        expect(told).toEqual([100, 160]);
        expect(got.read).toBe(true);
    });
    it("a time is learned this way where none was known", async () => {
        const { clock, heads, told, settled } = begun();
        clock.hostLost(true);
        void clock.moment();
        heads[0].answer(1_797_724_800);
        await settled();
        expect(clock.now()).toBe(1_797_724_800);
        expect(told).toEqual([1_797_724_800]);
    });
    it("a moment while a request is under way waits for that one: no second request, and both are answered by it", async () => {
        const { clock, heads, settled } = begun(100);
        clock.hostLost(true);
        const [one, two] = [answerOf(clock.moment()), answerOf(clock.moment())];
        await settled();
        expect(heads.length).toBe(1);
        heads[0].answer(160);
        await settled();
        expect([one.read, two.read]).toEqual([true, true]);
        expect(heads.length).toBe(1);
    });
    it("the next moment, once that request is over, makes one more", async () => {
        const { clock, heads, told, settled } = begun(100);
        clock.hostLost(true);
        void clock.moment();
        heads[0].answer(160);
        await settled();
        void clock.moment();
        expect(heads.length).toBe(2);
        heads[1].answer(220);
        await settled();
        expect(told).toEqual([100, 160, 220]);
    });
    it("NEVER ON A CLOCK: with no moment nothing is requested however long the host is not connected, and nothing waits on a timer", async () => {
        vi.useFakeTimers();
        const { clock, heads, settled } = begun(100);
        clock.hostLost(true);
        void clock.moment();
        heads[0].answer(160);
        await settled();
        await vi.advanceTimersByTimeAsync(24 * 3600 * 1000);
        expect(heads.length).toBe(1);
        expect(vi.getTimerCount()).toBe(0);
    });
    it("a request that fails: nothing is known by it, the moment is answered no, and it is not made again, by itself or after any wait", async () => {
        vi.useFakeTimers();
        const { clock, heads, told, settled } = begun();
        clock.hostLost(true);
        const got = answerOf(clock.moment());
        heads[0].fail("502");
        await settled();
        await vi.advanceTimersByTimeAsync(24 * 3600 * 1000);
        expect(clock.now()).toBe(NOT_KNOWN);
        expect(told).toEqual([]);
        expect(got.read).toBe(false);
        expect(heads.length).toBe(1);
        expect(vi.getTimerCount()).toBe(0);
        // (The next moment asks, as any moment does.)
        void clock.moment();
        expect(heads.length).toBe(2);
    });
    it("a request that cannot even be made is nothing known, and the moment is answered no", async () => {
        const played = plugin({ headThrows: true });
        played.clock.want(true);
        played.clock.hostLost(true);
        const got = answerOf(played.clock.moment());
        await played.settled();
        expect(got.read).toBe(false);
        expect(played.clock.now()).toBe(NOT_KNOWN);
    });
    it("THE TIME NEVER GOES BACK: a head that is earlier than the time known, or the same, is not taken, and nobody is told", async () => {
        const { clock, heads, told, settled } = begun(500);
        clock.hostLost(true);
        const earlier = answerOf(clock.moment());
        heads[0].answer(400);
        await settled();
        void clock.moment();
        heads[1].answer(500);
        await settled();
        expect(clock.now()).toBe(500);
        expect(told).toEqual([500]);
        // (It was read all the same: the apps may be asked for the moment.)
        expect(earlier.read).toBe(true);
    });
    it("what the request says is held to the form of a time: no number, a part of a second, more than 32 bits say nothing, and the moment is answered no", async () => {
        const { clock, heads, told, settled } = begun();
        clock.hostLost(true);
        const got: { read?: boolean }[] = [];
        for (const said of [Number.NaN, 1_797_724_800.5, 0x1_0000_0000, "1797724800", null]) {
            got.push(answerOf(clock.moment()));
            heads[heads.length - 1].answer(said);
            await settled();
        }
        expect(clock.now()).toBe(NOT_KNOWN);
        expect(told).toEqual([]);
        expect(got.map((one) => one.read)).toEqual([false, false, false, false, false]);
    });
    it("NOBODY WANTS THE TIME (nobody is signed in): a moment requests nothing, connected or not", async () => {
        const { clock, heads, settled } = plugin();
        const connected = answerOf(clock.moment());
        clock.hostLost(true);
        const not = answerOf(clock.moment());
        await settled();
        expect(heads.length).toBe(0);
        expect([connected.read, not.read]).toEqual([false, false]);
    });
    it("THE PAGE'S START: a moment before the plugin has said any time requests nothing while the host is connected, and the plugin's first time serves it", async () => {
        const { clock, asks, heads, settled } = begun();
        const got = answerOf(clock.moment());
        await settled();
        expect(heads.length).toBe(0);
        expect(got.read).toBe(undefined);
        asks[0].answer(100);
        await settled();
        expect(got.read).toBe(false);
        expect(heads.length).toBe(0);
        // (And the host says later that it is not connected: that moment is over, nothing is requested for it.)
        clock.hostLost(true);
        expect(heads.length).toBe(0);
    });
    it("the plugin's event serves the moment that waited, as its answer does", async () => {
        const { clock, asks, heads, say, settled } = begun();
        const got = answerOf(clock.moment());
        asks[0].answer(null);
        await settled();
        expect(got.read).toBe(undefined);
        say({ time: 101 });
        await settled();
        expect(got.read).toBe(false);
        expect(heads.length).toBe(0);
    });
    it("THE PAGE'S START AT A NODE AT ITS LIMIT: the plugin says no time, the host says it is not connected, and the one request is made then; the moment is answered by it", async () => {
        const { clock, asks, heads, told, settled } = begun();
        const got = answerOf(clock.moment());
        asks[0].answer(null);
        await settled();
        expect(heads.length).toBe(0);
        clock.hostLost(true);
        expect(heads.length).toBe(1);
        heads[0].answer(700);
        await settled();
        expect(got.read).toBe(true);
        expect(told).toEqual([700]);
    });
    it("two moments that waited are one request when the host says it is not connected", async () => {
        const { clock, heads, settled } = begun();
        const [one, two] = [answerOf(clock.moment()), answerOf(clock.moment())];
        clock.hostLost(true);
        expect(heads.length).toBe(1);
        heads[0].answer(700);
        await settled();
        expect([one.read, two.read]).toEqual([true, true]);
    });
    it("CONNECTED AGAIN: a moment before the plugin has said a time waits again, and once it has, a moment requests nothing", async () => {
        const { clock, heads, say, settled } = begun(100);
        clock.hostLost(true);
        clock.hostLost(false);
        const waits = answerOf(clock.moment());
        await settled();
        expect(waits.read).toBe(undefined);
        say({ time: 130 });
        await settled();
        expect(waits.read).toBe(false);
        const after = answerOf(clock.moment());
        await settled();
        expect(after.read).toBe(false);
        expect(heads.length).toBe(0);
    });
    it("connected again before the request came back: its time is taken if it is later, and the moment is answered no (the plugin's road is the one again)", async () => {
        const { clock, heads, settled } = begun(100);
        clock.hostLost(true);
        const got = answerOf(clock.moment());
        clock.hostLost(false);
        heads[0].answer(800);
        await settled();
        expect(clock.now()).toBe(800);
        expect(got.read).toBe(false);
    });
    it("nobody wants the time any more while the request is under way: what it says is not taken, and the moment is answered no", async () => {
        const { clock, heads, told, settled } = begun();
        clock.hostLost(true);
        const got = answerOf(clock.moment());
        clock.want(false);
        heads[0].answer(900);
        await settled();
        expect(clock.now()).toBe(NOT_KNOWN);
        expect(told).toEqual([]);
        expect(got.read).toBe(false);
    });
    it("nobody wants the time any more: the moment that waited is over, answered no, and nothing is requested for it later", async () => {
        const { clock, heads, settled } = begun();
        const got = answerOf(clock.moment());
        clock.want(false);
        await settled();
        expect(got.read).toBe(false);
        clock.hostLost(true);
        expect(heads.length).toBe(0);
    });
    it("ANOTHER ACCOUNT: the moment that waited is over, answered no; the next account's moment waits for what its own host says", async () => {
        const { clock, asks, heads, settled } = begun();
        const before = answerOf(clock.moment());
        asks[0].answer(null);
        clock.forget();
        await settled();
        expect(before.read).toBe(false);
        const mine = answerOf(clock.moment());
        clock.hostLost(true);
        expect(heads.length).toBe(1);
        heads[0].answer(700);
        await settled();
        expect(mine.read).toBe(true);
    });
    it("another account, of a host whose plugin had said a time: the next account's moment waits (its plugin has said none)", async () => {
        const { clock, heads, settled } = begun(100);
        clock.forget();
        const got = answerOf(clock.moment());
        await settled();
        expect(got.read).toBe(undefined);
        clock.hostLost(true);
        expect(heads.length).toBe(1);
    });
});
