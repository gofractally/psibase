// THE CHAIN'S TIME, OR NOT KNOWN (chain-time.ts): what counts as a time, when Home's own plugin is asked for it, when
// its event is heard, and what is taken of what it says. The plugin is played here: its answers to `chain_time` and
// its event.
import { describe, expect, it } from "vitest";

import { NOT_KNOWN, chainClock, timeSaid } from "./chain-time";

/**
 * HOME'S OWN PLUGIN, PLAYED: each question waits in `asks` until the test answers it; `say` is its event, said to
 * whoever hears it then (`hearing`: how many do).
 */
const plugin = () => {
    const asks: { answer(value: unknown): void; fail(why: string): void }[] = [];
    const heard = new Set<(record: unknown) => void>();
    const clock = chainClock({
        ask: () => new Promise((answer, fail) => void asks.push({ answer, fail: (why) => fail(new Error(why)) })),
        hear: (handler) => {
            // (Each listener its own, as the door gives them: the same handler given twice is two.)
            const mine = (record: unknown) => handler(record);
            heard.add(mine);
            return () => void heard.delete(mine);
        },
    });
    const told: number[] = [];
    const stop = clock.subscribe((time) => void told.push(time));
    const settled = async () => {
        for (let turn = 0; turn < 4; turn++) await Promise.resolve();
    };
    return { clock, asks, told, stop, hearing: () => heard.size, say: (record: unknown) => [...heard].forEach((one) => one(record)), settled };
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
        clock.hostSaid("live", 7);
        expect(asks.length).toBe(0);
        expect(clock.now()).toBe(NOT_KNOWN);
    });
    it("nothing is asked before the host says it is live", () => {
        const { clock, asks } = plugin();
        clock.want(true);
        clock.hostSaid("starting", 0);
        expect(asks.length).toBe(0);
    });
    it("wanted, and the host says it is live: asked once", () => {
        const { clock, asks } = plugin();
        clock.want(true);
        clock.hostSaid("live", 7);
        expect(asks.length).toBe(1);
    });
    it("wanted while the host is live already: asked at once, once", () => {
        const { clock, asks } = plugin();
        clock.hostSaid("live", 7);
        clock.want(true);
        clock.want(true);
        expect(asks.length).toBe(1);
    });
    it("the host says again that it is live, as the same session: not asked again", () => {
        const { clock, asks } = plugin();
        clock.want(true);
        clock.hostSaid("live", 7);
        clock.hostSaid("live", 7);
        expect(asks.length).toBe(1);
    });
    it("a host that names no session is asked once too", () => {
        const { clock, asks } = plugin();
        clock.want(true);
        clock.hostSaid("live");
        clock.hostSaid("live");
        expect(asks.length).toBe(1);
    });
    it("another session of the host: its plugin is asked", () => {
        const { clock, asks } = plugin();
        clock.want(true);
        clock.hostSaid("live", 7);
        clock.hostSaid("live", 8);
        expect(asks.length).toBe(2);
    });
    it("connected again after the host said it was not: asked again", () => {
        const { clock, asks } = plugin();
        clock.want(true);
        clock.hostSaid("live", 7);
        clock.hostSaid("stale", 7);
        expect(asks.length).toBe(1);
        clock.hostSaid("live", 7);
        expect(asks.length).toBe(2);
    });
    it("nothing is asked of a host that says it is not live", () => {
        const { clock, asks } = plugin();
        clock.want(true);
        clock.hostSaid("not live", 7);
        clock.hostSaid("stale", 7);
        expect(asks.length).toBe(0);
    });
    it("another account: nothing is asked until its host says it is live, and then it is, whatever its number", () => {
        const { clock, asks } = plugin();
        clock.want(true);
        clock.hostSaid("live", 7);
        clock.forget();
        clock.want(true);
        expect(asks.length).toBe(1);
        clock.hostSaid("live", 7);
        expect(asks.length).toBe(2);
    });
    it("nobody wants it any more: the next host is not asked", () => {
        const { clock, asks } = plugin();
        clock.want(true);
        clock.hostSaid("live", 7);
        clock.want(false);
        clock.hostSaid("live", 8);
        expect(asks.length).toBe(1);
    });
    it("wanted again after a while it was not, of the same host: asked again, once", () => {
        const { clock, asks } = plugin();
        clock.want(true);
        clock.hostSaid("live", 7);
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
        clock.hostSaid("live", 7);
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
        clock.hostSaid("live", 7);
        expect(clock.now()).toBe(NOT_KNOWN);
        asks[0].answer(null);
        await settled();
        expect(clock.now()).toBe(NOT_KNOWN);
        expect(told).toEqual([]);
    });
    it("the answer's time is the chain's time, and whoever follows it is told", async () => {
        const { clock, asks, told, settled } = plugin();
        clock.want(true);
        clock.hostSaid("live", 7);
        asks[0].answer(1_797_724_800);
        await settled();
        expect(clock.now()).toBe(1_797_724_800);
        expect(told).toEqual([1_797_724_800]);
    });
    it("the event's time is taken, where the answer had none", async () => {
        const { clock, asks, told, say, settled } = plugin();
        clock.want(true);
        clock.hostSaid("live", 7);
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
        clock.hostSaid("live", 7);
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
        clock.hostSaid("live", 7);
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
        clock.hostSaid("live", 7);
        asks[0].fail("home has no method chain_time");
        await settled();
        expect(clock.now()).toBe(NOT_KNOWN);
        clock.hostSaid("live", 7);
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
