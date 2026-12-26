import { describe, expect, it } from "vitest";

// (THE OTHER SIDE, as it is in the tree: the supervisor's frame's own reading of what the dock answers a send. What
// this file's end of a send leads to there is run, not read.)
import { type RoleDoors, sendOrHand } from "../../../Supervisor/ui/src/host/roles-submit";
import { type RecheckAt, rechecker, sendAfterRecheck } from "./recheck";
import { ROLES_SUBMIT_REPLY } from "./submit-asked";

const turn = () => new Promise<void>((go) => setTimeout(go, 0));
/** What a send is ended with where its re-check failed: written here, not read from the code. */
const NOT_CONFIRMED = "The account you act as could not be confirmed: nothing was sent, try again";

/**
 * THE PAGE, as an asking needs it. `asks`: each asking made of the frame, with the block it was asked at and the two
 * ways it ends: `confirm` (the frame answered, and the stack is confirmed) and `fail`. AS THE PAGE'S OWN ASKING DOES,
 * an asking leaves the stack NOT CONFIRMED from the moment it is made until the frame has answered; and a stack that
 * is to be asked again by itself (`laters`: at which block) waits to be asked again. `afters`: the askings, by their
 * place in `asks`, after which the page did what it does after one. `failures`: what was said of a failed asking.
 */
const page = (state: Partial<{ signedIn: boolean; inRole: boolean; confirmed: boolean; unread: boolean }> = {}) => {
    const is = { signedIn: true, inRole: true, confirmed: true, unread: false, ...state };
    const asks: { atLeast: number | undefined; confirm(): void; fail(why: unknown): void }[] = [];
    const afters: number[] = [];
    const laters: (number | undefined)[] = [];
    const failures: unknown[] = [];
    const will: { askThrows?: unknown; afterThrows?: unknown } = {};
    const at: RecheckAt = {
        inRole: () => is.inRole,
        confirmed: () => is.confirmed,
        unread: () => is.unread,
        begin: (atLeast) => {
            if (!is.signedIn) return undefined;
            let mine = -1;
            return {
                ask: () => {
                    if (will.askThrows !== undefined) throw will.askThrows;
                    is.confirmed = false;
                    mine = asks.length;
                    return new Promise<void>((confirm, fail) => void asks.push({ atLeast, confirm: () => ((is.confirmed = true), confirm()), fail }));
                },
                after: () => {
                    if (will.afterThrows !== undefined) throw will.afterThrows;
                    afters.push(mine);
                },
            };
        },
        later: (atLeast) => {
            is.unread = true;
            laters.push(atLeast);
        },
        failed: (why) => void failures.push(why),
    };
    return { at, is, asks, afters, laters, failures, will };
};
const blocks = (p: ReturnType<typeof page>) => p.asks.map((asking) => asking.atLeast);

describe("the stack in use is confirmed again: which asking is under way", () => {
    it("a send's re-check asks the frame, once; a second send's meanwhile joins it and asks nothing; both have their answer when the frame has answered, and what the page does after an asking is then done, once", async () => {
        const p = page();
        const k = rechecker(p.at);
        const ended: string[] = [];
        void k.recheck().then(() => ended.push("first"));
        void k.recheck().then(() => ended.push("second"));
        await turn();
        expect([blocks(p), ended, p.afters]).toEqual([[undefined], [], []]);
        p.asks[0].confirm();
        await turn();
        expect([ended.sort(), p.afters]).toEqual([["first", "second"], [0]]);
    });
    it("nothing is asked where nobody acts as an account, by a send or by an event; nor where nobody is signed in", async () => {
        for (const state of [{ inRole: false }, { inRole: false, confirmed: false, unread: true }]) {
            const p = page(state);
            const k = rechecker(p.at);
            void k.recheck();
            void k.recheck(77);
            await turn();
            expect(p.asks).toEqual([]);
        }
        // (Nobody is signed in: there is no asking to make, and whoever asked has their answer.)
        await expect(rechecker(page({ signedIn: false }).at).now()).resolves.toBeUndefined();
    });
    it("an event while the stack waits to be asked again (it could not be read) is asked for at once, at the event's block; a send meanwhile asks nothing", async () => {
        const p = page({ confirmed: false, unread: true });
        const k = rechecker(p.at);
        void k.recheck();
        await turn();
        expect(p.asks).toEqual([]);
        void k.recheck(77);
        await turn();
        expect(blocks(p)).toEqual([77]);
    });
    it("an event while the stack is not confirmed and does not wait to be asked again (the page is asking by another road) asks nothing beside that", async () => {
        const p = page({ confirmed: false });
        void rechecker(p.at).recheck(77);
        await turn();
        expect(p.asks).toEqual([]);
    });
    it.each([
        ["ended well", (p: ReturnType<typeof page>) => p.asks[0].confirm()],
        ["FAILED", (p: ReturnType<typeof page>) => p.asks[0].fail(new Error("the page could not draw"))],
    ])("an event while an asking is under way is asked for when that one has %s, at the event's block, and not before", async (_how, end) => {
        const p = page();
        const k = rechecker(p.at);
        void k.recheck().catch(() => undefined);
        void k.recheck(77).catch(() => undefined);
        await turn();
        expect(blocks(p)).toEqual([undefined]);
        end(p);
        await turn();
        expect(blocks(p)).toEqual([undefined, 77]);
    });
    it("two events behind one asking are asked for one after the other: never two askings at once", async () => {
        const p = page();
        const k = rechecker(p.at);
        void k.recheck();
        void k.recheck(77);
        void k.recheck(78);
        p.asks[0].confirm();
        await turn();
        expect(blocks(p)).toEqual([undefined, 77]);
        p.asks[1].confirm();
        await turn();
        expect(blocks(p)).toEqual([undefined, 77, 78]);
    });
});

describe("the stack in use is confirmed again: AN ASKING THAT FAILED IS OVER, AS ONE THAT ENDED WELL IS", () => {
    it("whoever waited on it is told that it failed; IT IS NOT KEPT as the asking under way, so a re-check right after it is not answered with that failure again; it is said; and the stack, left not confirmed, is asked again by itself", async () => {
        const p = page();
        const k = rechecker(p.at);
        const boom = new Error("the page could not draw");
        const first = k.recheck();
        p.asks[0].fail(boom);
        await expect(first).rejects.toBe(boom);
        // THE FAULT THIS HOLDS: the failed asking kept, and every later send answered with its failure until the page was loaded again.
        await expect(k.recheck()).resolves.toBeUndefined();
        expect(p.failures).toEqual([boom]);
        expect(p.laters).toEqual([undefined]);
    });
    it.each([
        ["what the page does after an asking threw: the stack is confirmed", (p: ReturnType<typeof page>, boom: Error) => ((p.will.afterThrows = boom), p.asks[0].confirm())],
        ["the asking failed once the role had been left: no role is in use", (p: ReturnType<typeof page>, boom: Error) => ((p.is.inRole = false), p.asks[0].fail(boom))],
    ])("a failure as any other, told and said, and nothing is asked again by itself (%s)", async (_what, end) => {
        const p = page();
        const k = rechecker(p.at);
        const boom = new Error("the page could not draw");
        const first = k.recheck();
        end(p, boom);
        await expect(first).rejects.toBe(boom);
        expect([p.failures, p.laters]).toEqual([[boom], []]);
    });
    it("an asking for an event that failed is asked again, by itself, at that event's block", async () => {
        const p = page({ confirmed: false, unread: true });
        const asked = rechecker(p.at).recheck(77);
        p.asks[0].fail(new Error("the page could not draw"));
        await asked.catch(() => undefined);
        expect(p.laters).toEqual([77]);
    });
    it("an asking that throws as it is made fails the same way: nothing is thrown at whoever asked", async () => {
        const p = page();
        const k = rechecker(p.at);
        const boom = new Error("the page could not draw");
        p.will.askThrows = boom;
        let asked: Promise<void> | undefined;
        expect(() => (asked = k.recheck())).not.toThrow();
        await expect(asked).rejects.toBe(boom);
    });
    it("an asking that ends after a newer one began does not end the newer one's being under way, and leaves the asking again to it", async () => {
        const p = page();
        const k = rechecker(p.at);
        void k.recheck().catch(() => undefined);
        // (The stack was confirmed meanwhile by another road, and a send asks again: a second asking, beside the first.)
        p.is.confirmed = true;
        void k.recheck();
        p.asks[0].fail(new Error("the page could not draw"));
        await turn();
        let joined = false;
        void k.recheck().then(() => (joined = true));
        await turn();
        // (A send now waits on the newer asking, which is still under way: it has no answer yet.)
        expect([p.asks.length, joined, p.laters]).toEqual([2, false, []]);
    });
});

/** A send from its re-check on: `backs`, what the frame was answered; `handed`, how often the send was handed on. */
const send = (recheck: () => Promise<void>, stopped: () => string | null = () => null) => {
    const backs: object[] = [];
    let handed = 0;
    const over = sendAfterRecheck({ recheck, stopped, go: () => void handed++, back: (more) => void backs.push(more) });
    return { over, backs, handed: () => handed };
};
/**
 * THE SUPERVISOR'S FRAME'S OWN READING OF A SEND (its `sendOrHand`), with the dock played from the moment it has heard
 * the question: it answers that a role is in use, as main.ts does, and the rest is `sendAfterRecheck`. `signed`: how
 * many times the person's key signed; `ended`: how the page's call ended; `waiting`: the waits the frame still runs.
 */
const supervisorSends = async (recheck: () => Promise<void>) => {
    const timers: { ms: number; stopped: boolean }[] = [];
    let hears: ((data: unknown) => void) | undefined;
    const doors: RoleDoors = {
        post: (message) => {
            const id = (message as { id: string }).id;
            const back = (more: object) => hears?.({ type: ROLES_SUBMIT_REPLY, id, ...more });
            back({ role: true });
            // (A failure of the dock's own is not the frame's to see: only what it is answered is.)
            void sendAfterRecheck({ recheck, stopped: () => null, go: () => undefined, back }).catch(() => undefined);
        },
        hear: (heard) => {
            hears = heard;
            return () => void (hears = undefined);
        },
        timer: (_then, ms) => {
            const timer = { ms, stopped: false };
            timers.push(timer);
            return () => void (timer.stopped = true);
        },
    };
    const call: { signed: number; ended?: { block: number; floor: number } | { failed: string } } = { signed: 0 };
    void sendOrHand({ app: "chat", doors }, "team", "alice", { actions: [{ service: "chat", method: "say", data: Uint8Array.of(1) }], fuel: 0 }, async () => (++call.signed, { block: 7, floor: 7 })).then(
        (applied) => (call.ended = applied),
        (e: Error) => (call.ended = { failed: e.message }),
    );
    await turn();
    return { ...call, waiting: timers.filter((timer) => !timer.stopped).map((timer) => timer.ms) };
};

describe("a send in a role, from its re-check on", () => {
    it("the re-check ended well and nothing stops the send: it is handed on, once, and the frame is told nothing here (whoever takes it says the end)", async () => {
        const s = send(async () => undefined);
        await s.over;
        expect([s.handed(), s.backs]).toEqual([1, []]);
    });
    it("the account acted as is another once the re-check has ended: the send is ended in those words, and is not handed on", async () => {
        // (What stops a send is read AFTER its re-check: before it, nothing had changed.)
        let rechecked = false;
        const s = send(
            async () => void (rechecked = true),
            () => (rechecked ? "The account you act as has changed. Nothing was sent" : null),
        );
        await s.over;
        expect([s.handed(), s.backs]).toEqual([0, [{ role: true, done: true, ok: false, words: "The account you act as has changed. Nothing was sent" }]]);
    });
    it.each([
        ["the asking failed", () => Promise.reject(new Error("the page could not draw")), () => null],
        [
            "the asking threw as it was made",
            () => {
                throw new Error("the page could not draw");
            },
            () => null,
        ],
        [
            "what the stack is afterwards could not be read",
            async () => undefined,
            () => {
                throw new Error("no such account");
            },
        ],
    ] as [string, () => Promise<void>, () => string | null][])("THE RE-CHECK FAILED (%s): THE SEND IS ENDED. The frame is answered, once, that nothing was sent, in words, and the send is not handed on", async (_what, recheck, stopped) => {
        const s = send(recheck, stopped);
        await s.over;
        // THE FAULT THIS HOLDS: the failure lost, and the frame, which holds its page's call until it is told the end, never told one.
        expect([s.handed(), s.backs]).toEqual([0, [{ role: true, done: true, ok: false, words: NOT_CONFIRMED }]]);
    });
    it("the supervisor's own frame, told that a role is in use and then this end, signs NOTHING and ends its page's call in these words at once: it does not wait ten minutes for an end that would not come", async () => {
        expect(await supervisorSends(() => Promise.reject(new Error("the page could not draw")))).toEqual({ signed: 0, ended: { failed: NOT_CONFIRMED }, waiting: [] });
    });
});
