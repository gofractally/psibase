// A FRAME WHOSE LOCK IS FREED WITH NO WORD OF ITS OWN HAS VANISHED (remote.ts `lastGone`, gofractally/psibase#3205):
// its document was kept by the browser (Safari keeps a page that is left, frees its locks, and the kept document
// still holds the shared worker under its name), or unloaded, or it crashed. The host forgets the frame and ends as
// before, EVERYTHING IT KNEW OF ITS USER IS FORGOTTEN, and whoever runs it is NOT told to end: a worker that ended
// itself there was handed, ended, to the next page's frame, which was never welcomed. It is told only when every
// frame left by its own word (`bye`); the frames of remote-last-gone.test.ts do.
import { describe, expect, it } from "vitest";

import type { Channel, ClientHost } from "./host";
import { type FromHost, type ToHost, memoryPorts, serveHost } from "./remote";

type Hello = Extract<ToHost, { t: "hello" }>;
const hello = (lock: string, token?: string): Hello => ({ t: "hello", user: "ann", token, chain: "c", siblingTemplate: "https://x-app-placeholder.example/", lock });
const turns = async () => {
    for (let i = 0; i < 20; i++) await Promise.resolve();
};

const setup = () => {
    const locks = new Map<string, () => void>();
    /** Every host that was made: for whom, what it was called with, how often it was ended. */
    const hosts: { hello: Hello; token: () => string | undefined; refused: () => void; calls: { channel: Channel; id: number; method: string }[]; ended: number }[] = [];
    let empty = 0;
    let now = 0;
    const timers: { at: number; run: () => void }[] = [];
    /** What the node was asked of a token, in the order asked: `answer` is the node's word. */
    const asked: { token: string; answer(taken: boolean | undefined): void }[] = [];
    const connect = serveHost(
        async (first, services) => {
            const made = { hello: first, token: services.token, refused: services.refused, calls: [] as { channel: Channel; id: number; method: string }[], ended: 0 };
            hosts.push(made);
            return {
                attach: () => undefined,
                detach: () => undefined,
                notBelow: () => undefined,
                renewed: () => undefined,
                call: (channel: Channel, id: number, method: string) => void made.calls.push({ channel, id, method }),
                end: () => void (made.ended += 1),
                settled: () => Promise.resolve(),
            } as unknown as ClientHost;
        },
        (lock, run) => void locks.set(lock, run),
        { now: () => now, setTimeout: (run, ms) => void timers.push({ at: now + ms, run }) },
        (_hello, token) => new Promise((answer) => void asked.push({ token, answer })),
        () => void (empty += 1),
    );
    /** Time passes: every timer due by then is run. */
    const pass = async (ms: number) => {
        now += ms;
        for (const timer of timers.splice(0)) {
            if (timer.at <= now) timer.run();
            else timers.push(timer);
        }
        await turns();
    };
    /** A frame connects and says who it is (a person's frame states no token in its hello: frame.ts `greeting`). */
    const frame = async (lock: string) => {
        const ports = memoryPorts();
        connect(ports.host);
        const heard: FromHost[] = [];
        ports.frame.onMessage((message) => void heard.push(message));
        ports.frame.post(hello(lock));
        await turns();
        const say = async (message: ToHost) => {
            ports.frame.post(message);
            await turns();
        };
        return {
            heard,
            say,
            /** Its lock is freed and it said nothing. */
            vanish: async () => {
                locks.get(lock)!();
                await turns();
            },
            welcomes: () => heard.filter((m) => m.t === "welcome"),
            renews: () => heard.filter((m) => m.t === "renew").length,
            /** Its pages that were told the session is over. */
            signedOut: () => heard.filter((m) => m.t === "payload" && m.payload.kind === "state" && /^signed-out/.test(m.payload.state.reason ?? "")).length,
            replies: () => heard.filter((m) => m.t === "payload" && m.payload.kind === "reply"),
        };
    };
    return { frame, locks, hosts, asked, empty: () => empty, pass };
};

describe("the last frame's lock is freed and it said no `bye` (a document the browser kept)", () => {
    it("whoever runs the host is NOT told to end; the host is ended; the next frame is asked for the token and gets a new host", async () => {
        const s = setup();
        const a = await s.frame("lock-a");
        expect(a.welcomes()).toEqual([{ t: "welcome", needToken: true }]);
        await a.say({ t: "token", token: "t-a" });
        expect(s.hosts).toHaveLength(1);
        await a.vanish();
        expect([s.hosts[0].ended, s.empty()]).toEqual([1, 0]);
        // (The next page's frame joins the same runner by its name: it is answered, and as a first frame is.)
        const b = await s.frame("lock-b");
        expect(b.welcomes()).toEqual([{ t: "welcome", needToken: true }]);
        expect(s.hosts).toHaveLength(1);
        await b.say({ t: "token", token: "t-b" });
        expect(s.hosts).toHaveLength(2);
        expect(s.hosts[1].token()).toBe("t-b");
        // (Made for the frame that asked now.)
        expect(s.hosts[1].hello.lock).toBe("lock-b");
        expect([s.hosts[1].ended, s.empty()]).toEqual([0, 0]);
    });

    it("one frame left by its word and one vanished: not told to end; nor when a later frame comes and leaves by its word", async () => {
        const s = setup();
        const a = await s.frame("lock-a");
        await a.say({ t: "token", token: "t" });
        const b = await s.frame("lock-b");
        await a.say({ t: "bye" });
        await a.vanish();
        expect([s.hosts[0].ended, s.empty()]).toEqual([0, 0]);
        await b.vanish();
        expect([s.hosts[0].ended, s.empty()]).toEqual([1, 0]);
        const c = await s.frame("lock-c");
        await c.say({ t: "token", token: "t" });
        await c.say({ t: "bye" });
        await c.vanish();
        expect([s.hosts[1].ended, s.empty()]).toEqual([1, 0]);
    });

    it("a frame's word that comes after its lock: it left, it did not vanish; whoever runs the host is told then", async () => {
        const s = setup();
        const a = await s.frame("lock-a");
        await a.say({ t: "token", token: "t" });
        await a.vanish();
        expect([s.hosts[0].ended, s.empty()]).toEqual([1, 0]);
        await a.say({ t: "bye" });
        expect(s.empty()).toBe(1);
        // (Once: the word said again is nobody's.)
        await a.say({ t: "bye" });
        expect(s.empty()).toBe(1);
    });

    it("a frame that vanished and says who it is again, on the port it has, is on the host again: when it leaves by its word, whoever runs the host is told", async () => {
        const s = setup();
        const a = await s.frame("lock-a");
        await a.say({ t: "token", token: "t" });
        await a.vanish();
        await a.say(hello("lock-a2"));
        await a.say({ t: "token", token: "t" });
        expect(s.hosts).toHaveLength(2);
        await a.say({ t: "bye" });
        s.locks.get("lock-a2")!();
        await turns();
        expect([s.hosts[1].ended, s.empty()]).toEqual([1, 1]);
    });

    it("a word that comes after its lock ends nothing under a frame that came meanwhile", async () => {
        const s = setup();
        const a = await s.frame("lock-a");
        await a.say({ t: "token", token: "t" });
        await a.vanish();
        const b = await s.frame("lock-b");
        await b.say({ t: "token", token: "t" });
        await a.say({ t: "bye" });
        expect([s.hosts[1].ended, s.empty()]).toEqual([0, 0]);
    });
});

describe("what the host knew of its user is forgotten with its last frame", () => {
    it("THE WAIT FOR A TOKEN of the frame that vanished ends nobody's session: the next frame has its own, whole", async () => {
        const s = setup();
        // (Welcomed, asked for its token, and kept by the browser before it read it.)
        const a = await s.frame("lock-a");
        await s.pass(1000);
        await a.vanish();
        await s.pass(1000);
        const b = await s.frame("lock-b");
        await b.say({ t: "attach", ch: "1", app: "tokens" });
        // The first frame's wait runs out here.
        await s.pass(1000);
        expect(b.signedOut()).toBe(0);
        await s.pass(1999);
        expect(b.signedOut()).toBe(0);
        // (Its own does at its own time: a frame that states no token is still told so.)
        await s.pass(1);
        expect(b.signedOut()).toBe(1);
    });

    it("a token the node refused before is taken again: nothing is remembered against it", async () => {
        const s = setup();
        const a = await s.frame("lock-a");
        await a.say({ t: "token", token: "t" });
        await s.pass(3000);
        // (The node refuses it, no frame states another: the session ends, and the token is not taken again here.)
        s.hosts[0].refused();
        await s.pass(3000);
        expect(s.hosts[0].ended).toBe(1);
        await a.say({ t: "token", token: "t" });
        expect(s.hosts).toHaveLength(1);
        await a.vanish();
        const b = await s.frame("lock-b");
        await b.say({ t: "token", token: "t" });
        expect(s.hosts).toHaveLength(2);
        expect(s.hosts[1].token()).toBe("t");
    });

    it("how lately the frames were asked for the token is forgotten: a refusal of the next frame's token is asked about at once", async () => {
        const s = setup();
        const a = await s.frame("lock-a");
        await a.say({ t: "token", token: "t" });
        await s.pass(3000);
        s.hosts[0].refused();
        await turns();
        expect(a.renews()).toBe(1);
        await a.vanish();
        const b = await s.frame("lock-b");
        await b.say({ t: "token", token: "t-b" });
        s.hosts[1].refused();
        await turns();
        expect(b.renews()).toBe(1);
    });

    it("that the session had ended is forgotten: what the next frame's page calls before its token is stated waits for the host", async () => {
        const s = setup();
        const a = await s.frame("lock-a");
        await a.say({ t: "token", token: "t" });
        await s.pass(3000);
        s.hosts[0].refused();
        await s.pass(3000);
        expect(s.hosts[0].ended).toBe(1);
        await a.vanish();
        const b = await s.frame("lock-b");
        await b.say({ t: "attach", ch: "1", app: "tokens" });
        await b.say({ t: "call", ch: "1", id: 7, method: "balances", args: "[]" });
        expect(b.replies()).toEqual([]);
        expect(b.renews()).toBe(0);
        await b.say({ t: "token", token: "t-b" });
        expect(s.hosts[1].calls.map((c) => [c.id, c.method])).toEqual([[7, "balances"]]);
        expect(b.replies()).toEqual([]);
    });

    it("what a page of the vanished frame asked before there was a host is dropped: it is not answered when the next frame's session ends", async () => {
        const s = setup();
        const a = await s.frame("lock-a");
        await a.say({ t: "attach", ch: "1", app: "tokens" });
        await a.say({ t: "call", ch: "1", id: 5, method: "balances", args: "[]" });
        await a.vanish();
        const before = a.heard.length;
        const b = await s.frame("lock-b");
        await b.say({ t: "attach", ch: "1", app: "tokens" });
        // (No token from the next frame: its session ends, and what was held is answered so. Only its own.)
        await s.pass(3000);
        expect(b.signedOut()).toBe(1);
        expect(a.heard.slice(before)).toEqual([]);
    });

    it("what a page of the vanished frame asked while the token was in doubt is never run on the host of the next frame", async () => {
        const s = setup();
        const a = await s.frame("lock-a");
        await a.say({ t: "token", token: "t" });
        await a.say({ t: "attach", ch: "1", app: "tokens" });
        expect(s.asked).toHaveLength(1);
        // (It waits for the node's word of the token, which does not come.)
        await a.say({ t: "call", ch: "1", id: 9, method: "balances", args: "[]" });
        expect(s.hosts[0].calls).toEqual([]);
        await a.vanish();
        const b = await s.frame("lock-b");
        await b.say({ t: "token", token: "t-b" });
        expect(s.hosts).toHaveLength(2);
        expect(s.hosts[1].calls).toEqual([]);
        expect(s.hosts[0].calls).toEqual([]);
    });

    it("a frame the host has forgotten says nothing more to it: a token it states afterwards is not taken", async () => {
        const s = setup();
        const a = await s.frame("lock-a");
        await a.vanish();
        // (The kept document is shown again, and reads the token it was asked for long ago.)
        await a.say({ t: "token", token: "t-old" });
        const b = await s.frame("lock-b");
        expect(b.welcomes()).toEqual([{ t: "welcome", needToken: true }]);
        expect(s.hosts).toHaveLength(0);
        // (Nor a page it attaches and a call on it.)
        await b.say({ t: "token", token: "t-b" });
        await a.say({ t: "attach", ch: "2", app: "tokens" });
        await a.say({ t: "call", ch: "2", id: 1, method: "balances", args: "[]" });
        expect(s.hosts[0].calls).toEqual([]);
    });
});

describe("the node's word of a token that was in doubt, come after everything was forgotten", () => {
    /** A frame whose token was found given up by the node (asked at its page's attach), half a second ago; it vanished; the next frame states the same token. */
    const givenUpThenForgotten = async (answerFirst: "before" | "after") => {
        const s = setup();
        const a = await s.frame("lock-a");
        await a.say({ t: "token", token: "t" });
        await a.say({ t: "attach", ch: "1", app: "tokens" });
        if (answerFirst === "before") {
            s.asked[0].answer(false);
            await turns();
            expect(a.renews()).toBe(1);
        }
        await s.pass(500);
        await a.vanish();
        const b = await s.frame("lock-b");
        await b.say({ t: "token", token: "t" });
        await b.say({ t: "attach", ch: "1", app: "tokens" });
        // (The node's word of the token as the NEXT frame holds it: taken.)
        expect(s.asked).toHaveLength(2);
        s.asked[1].answer(true);
        await turns();
        return { s, b };
    };

    it("the frames of now are not asked for the token again when the wait of before is half over", async () => {
        const { s, b } = await givenUpThenForgotten("before");
        await s.pass(1000);
        expect(b.renews()).toBe(0);
    });

    it("the session of now is not ended when the wait of before runs out", async () => {
        const { s, b } = await givenUpThenForgotten("before");
        await s.pass(2500);
        expect([b.signedOut(), s.hosts[1].ended]).toEqual([0, 0]);
    });

    it("a word that comes only now is of a token nobody holds: nobody is asked, no session ends, and a refusal of now is asked about as if no word had come", async () => {
        const { s, b } = await givenUpThenForgotten("after");
        s.asked[0].answer(false);
        await turns();
        expect(b.renews()).toBe(0);
        await s.pass(3000);
        expect([b.signedOut(), s.hosts[1].ended]).toEqual([0, 0]);
        s.hosts[1].refused();
        await turns();
        expect(b.renews()).toBe(1);
    });
});
