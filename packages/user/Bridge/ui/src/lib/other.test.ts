import { describe, expect, it } from "vitest";

import { type Peer, type Windows, otherWindow, type DockWindow, dockWindows } from "./other";
import type { Answer, Posted } from "./talk";

const chain = "ab".repeat(32);
const id = "0123456789abcdef01234567";

const played = () => {
    const opened: string[] = [];
    const sent: { message: unknown; origin: string }[] = [];
    const peer: Peer & { closed: boolean } = { closed: false, postMessage: (message, origin) => void sent.push({ message, origin }) };
    let heard: (from: unknown, origin: string, data: unknown) => void = () => {};
    let tick: () => void = () => {};
    let stopped = 0;
    const windows: Windows = {
        open: (address) => (opened.push(address), peer),
        onMessage: (fn) => ((heard = fn), () => {}),
    };
    const other = otherWindow(windows, (run) => ((tick = run), () => void stopped++));
    return { other, opened, sent, peer, say: (from: unknown, origin: string, data: unknown) => heard(from, origin, data), tick: () => tick(), stopped: () => stopped };
};

describe("the other chain's window", () => {
    it("is opened at the provider's check page and asked at that origin only, until it says it heard", () => {
        const p = played();
        expect(p.other.open("chainb.example:8443")).toBe(true);
        expect(p.opened).toEqual(["https://bridge.chainb.example:8443/check.html"]);
        const answers: Answer[] = [];
        p.other.ask({ bridge: 1, type: "ask", id, fromChain: chain, body: "AD4" }, (answer) => answers.push(answer));
        p.tick();
        expect(p.sent.map((s) => s.origin)).toEqual(["https://bridge.chainb.example:8443", "https://bridge.chainb.example:8443"]);
        p.say(p.peer, "https://bridge.chainb.example:8443", { bridge: 1, type: "heard", id });
        expect(p.stopped()).toBe(1);
        p.say(p.peer, "https://bridge.chainb.example:8443", { bridge: 1, type: "answer", id, ok: true, chain });
        expect(answers).toEqual([{ bridge: 1, type: "answer", id, ok: true, chain }]);
        // Once: a second answer is nobody's.
        p.say(p.peer, "https://bridge.chainb.example:8443", { bridge: 1, type: "answer", id, ok: false, chain });
        expect(answers.length).toBe(1);
    });

    it("reads nothing from another window, another origin, another exchange, or a shape it does not know", () => {
        const p = played();
        p.other.open("chainb.example");
        const answers: Answer[] = [];
        p.other.ask({ bridge: 1, type: "ask", id, fromChain: chain, body: "AD4" }, (answer) => answers.push(answer));
        const yes = { bridge: 1, type: "answer", id, ok: true, chain };
        p.say({}, "https://bridge.chainb.example", yes);
        p.say(p.peer, "https://bridge.chainb.example.evil.example", yes);
        p.say(p.peer, "https://tokens.chainb.example", yes);
        p.say(p.peer, "https://bridge.chainb.example", { ...yes, id: "ffffffffffffffffffffffff" });
        p.say(p.peer, "https://bridge.chainb.example", { ...yes, why: "because" });
        p.say(p.peer, "https://bridge.chainb.example", "yes");
        expect(answers).toEqual([]);
        p.say(p.peer, "https://bridge.chainb.example", yes);
        expect(answers.length).toBe(1);
    });

    it("hands a transfer over the same way, and posts nothing into a closed window", () => {
        const p = played();
        p.other.open("chainb.example");
        const done: Posted[] = [];
        const wanted: number[] = [];
        p.other.post({ bridge: 1, type: "post", id, fromChain: chain, seq: "7", body: "AD4", proof: null }, (posted) => done.push(posted), (want) => wanted.push(want.changes));
        expect(p.sent.length).toBe(1);
        // The window asks for the proof, saying where its chain is.
        p.say(p.peer, "https://bridge.chainb.example", { bridge: 1, type: "want", id, changes: 4 });
        expect(wanted).toEqual([4]);
        expect(done).toEqual([]);
        // How a press there went is heard each time: too early first, then received.
        p.say(p.peer, "https://bridge.chainb.example", { bridge: 1, type: "posted", id, ok: false, by: "" });
        p.say(p.peer, "https://bridge.chainb.example", { bridge: 1, type: "posted", id, ok: true, by: "" });
        expect(done.map((posted) => posted.ok)).toEqual([false, true]);
        p.peer.closed = true;
        p.tick();
        expect(p.sent.length).toBe(1);
        expect(p.other.isOpen("chainb.example")).toBe(false);
        // Opened again by another press: a new window at the same address.
        p.peer.closed = false;
        expect(p.other.isOpen("chainb.example")).toBe(true);
        p.say(p.peer, "https://bridge.chainb.example", { bridge: 1, type: "posted", id, ok: true, by: "" });
        expect(done[2]).toEqual({ bridge: 1, type: "posted", id, ok: true, by: "" });
    });

    it("takes back a window it did not open itself, from that window's own “here” at the expected origin, and from nothing else", () => {
        const p = played();
        let found = 0;
        p.other.expect("chainb.example", () => found++);
        expect(p.other.isOpen("chainb.example")).toBe(false);
        const here = { bridge: 1, type: "here", id };
        // Another origin's window, a message that is no "here", something that is no window: not taken.
        p.say(p.peer, "https://bridge.evil.example", here);
        p.say(p.peer, "https://bridge.chainb.example", { bridge: 1, type: "heard", id });
        p.say("not a window", "https://bridge.chainb.example", here);
        expect(found).toBe(0);
        p.say(p.peer, "https://bridge.chainb.example", here);
        expect(found).toBe(1);
        expect(p.other.isOpen("chainb.example")).toBe(true);
        expect(p.opened).toEqual([]);
        // It is this page's window now: a transfer is handed to it, at that origin. Its later "here" is nothing.
        p.other.post({ bridge: 1, type: "post", id, fromChain: chain, seq: "7", body: "AD4", proof: null }, () => {});
        expect(p.sent.map((s) => s.origin)).toEqual(["https://bridge.chainb.example"]);
        p.say(p.peer, "https://bridge.chainb.example", here);
        expect(found).toBe(1);
    });

    it("tells the page when the window it opened says it is a new one, once", () => {
        const p = played();
        let fresh = 0;
        p.other.open("chainb.example", () => fresh++);
        // From another origin: nothing.
        p.say(p.peer, "https://bridge.evil.example", { bridge: 1, type: "fresh", id });
        expect(fresh).toBe(0);
        p.say(p.peer, "https://bridge.chainb.example", { bridge: 1, type: "fresh", id });
        p.say(p.peer, "https://bridge.chainb.example", { bridge: 1, type: "fresh", id });
        expect(fresh).toBe(1);
    });

    it("says so when the browser opened no window", () => {
        const other = otherWindow({ open: () => null, onMessage: () => () => {} }, () => () => {});
        expect(other.open("chainb.example")).toBe(false);
        expect(other.isOpen("chainb.example")).toBe(false);
    });

    describe("under the dock: the dock opens the window and passes the messages", () => {
        /** The dock library's window, played: what the page posted into it, and a way to speak and to close as it. */
        const docked = () => {
            const posted: unknown[] = [];
            const asked: string[] = [];
            const handlers = new Set<(data: unknown) => void>();
            let close: () => void = () => undefined;
            let answer: { resolve(w: DockWindow): void; reject(e: Error): void } | null = null;
            const made: DockWindow = { post: (data) => posted.push(data), onMessage: (handler) => (handlers.add(handler), () => void handlers.delete(handler)), close: () => close(), closed: new Promise<void>((done) => (close = done)) };
            const windows = dockWindows((address) => (asked.push(address), new Promise<DockWindow>((resolve, reject) => (answer = { resolve, reject }))));
            let tick: () => void = () => undefined;
            const other = otherWindow(windows, (run) => ((tick = run), () => (tick = () => undefined)));
            return { other, posted, asked, say: (data: unknown) => handlers.forEach((handler) => handler(data)), tick: () => tick(), open: async () => (answer!.resolve(made), await Promise.resolve()), refuse: async () => (answer!.reject(new Error("Not now")), await Promise.resolve(), await Promise.resolve()), close: async () => (close(), await Promise.resolve(), await Promise.resolve()) };
        };
        const ask = { bridge: 1 as const, type: "ask" as const, id, fromChain: chain, body: "AD4" };

        it("asks the dock for the check window's address; what is said before the person pressed Open goes nowhere, and is repeated once the window is there", async () => {
            const d = docked();
            expect(d.other.open("chainb.example")).toBe(true);
            expect(d.asked).toEqual(["https://bridge.chainb.example/check.html"]);
            const answers: boolean[] = [];
            d.other.ask(ask, (answer) => answers.push(answer.ok));
            expect(d.posted).toEqual([]);
            await d.open();
            d.tick();
            expect(d.posted).toEqual([ask]);
            // Heard and answered through the dock: read as that window's, at the address's own origin.
            d.say({ bridge: 1, type: "heard", id });
            d.say({ bridge: 1, type: "answer", id, ok: true, chain });
            expect(answers).toEqual([true]);
            // A message that is none of the shapes is not read, as on a page of its own.
            d.say({ dock: 1, type: "from", app: "bridge" });
            expect(answers).toEqual([true]);
        });

        it("a window the person declined, or closed, is not open: the page is told, and nothing more is posted", async () => {
            const d = docked();
            let gone = 0;
            d.other.open("chainb.example", undefined, () => gone++);
            await d.refuse();
            expect(gone).toBe(1);
            expect(d.other.isOpen("chainb.example")).toBe(false);
            // Asked for again on another press, opened, then closed by the person.
            d.other.open("chainb.example", undefined, () => gone++);
            expect(d.asked).toHaveLength(2);
            await d.open();
            expect(d.other.isOpen("chainb.example")).toBe(true);
            await d.close();
            expect(d.other.isOpen("chainb.example")).toBe(false);
            d.other.ask(ask, () => undefined);
            d.tick();
            expect(d.posted).toEqual([]);
            expect(gone).toBe(1);
        });
    });
});
