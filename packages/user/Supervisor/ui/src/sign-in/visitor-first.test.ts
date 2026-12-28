// On the way to the vault's own page the node is told of the visitor first (sign-in/visitor-first.ts): the one
// post and what it carries, and that nothing is kept, told or left until it is answered 200.
import { describe, expect, it } from "vitest";

import { type Doings, visitorFirst } from "./visitor-first";

const NOW_S = 1_900_000_000;
// (Of a token's form. No row reads it: only where it goes.)
const TOKEN = "aaaa.bbbb.cccc";

interface Sent {
    address: string;
    init: { method: string; credentials: string; referrerPolicy: string; headers: Record<string, string>; body: string };
}

/**
 * A page whose doings write down, in order, what was done. Its posts are answered by hand (`answer`, `fail`), so a
 * row sees what stands while one is on its way; `left`: the seconds the token has left when the page starts.
 */
const page = (left = 3600) => {
    const done: string[] = [];
    const sent: Sent[] = [];
    const said: string[] = [];
    const waits: { resolve: (answer: { status: number }) => void; reject: (e: unknown) => void }[] = [];
    const clock = { s: NOW_S };
    let press: (() => void) | undefined;
    const doings: Doings<string, string> = {
        session: { token: TOKEN, exp: NOW_S + left },
        // (Part of a second on: the form's figure is whole seconds.)
        now: () => clock.s * 1000 + 250,
        post: (address, init) => {
            done.push("post");
            sent.push({ address, init });
            return new Promise((resolve, reject) => waits.push({ resolve, reject }));
        },
        keep: async () => {
            done.push("keep");
            return "kept";
        },
        tell: async (kept) => {
            done.push(`tell:${kept}`);
            return "told";
        },
        leave: (kept, told) => void done.push(`leave:${kept}:${told}`),
        waiting: () => void done.push("waiting"),
        says: (words, again) => {
            done.push("says");
            said.push(words);
            press = again;
        },
    };
    return {
        doings,
        done,
        sent,
        said,
        clock,
        answer: (n: number, status: number) => waits[n].resolve({ status }),
        fail: (n: number) => waits[n].reject(new TypeError("Load failed")),
        press: () => press?.(),
    };
};

/** Everything that can run now has run. */
const settled = () => new Promise<void>((r) => setTimeout(r, 0));

/** How the step ended, as its caller sees it: "going" while it has not. */
const watch = (step: Promise<void>) => {
    const seen: { ended: "going" | "done" | "threw"; error?: unknown } = { ended: "going" };
    step.then(
        () => void (seen.ended = "done"),
        (e) => {
            seen.ended = "threw";
            seen.error = e;
        },
    );
    return seen;
};

const fields = (body: string) => [...new URLSearchParams(body)].sort(([a], [b]) => a.localeCompare(b));

describe("the one post that tells the node of the visitor", () => {
    it("goes to this page's own host: the route alone, with no host in its address", async () => {
        const p = page();
        void visitorFirst(p.doings);
        await settled();
        expect(p.sent.map((s) => s.address)).toEqual(["/common/accept-session"]);
    });
    it("is a form, posted with this browser's cookies and with this page's origin said", async () => {
        const p = page();
        void visitorFirst(p.doings);
        await settled();
        const { body: _body, ...how } = p.sent[0].init;
        expect(how).toEqual({
            method: "POST",
            credentials: "same-origin",
            referrerPolicy: "strict-origin-when-cross-origin",
            headers: { "Content-Type": "application/x-www-form-urlencoded" },
        });
    });
    it("carries the token, the path, the visitor alone, only where none stands, and ten minutes: each once, nothing more", async () => {
        const p = page();
        void visitorFirst(p.doings);
        await settled();
        expect(fields(p.sent[0].init.body)).toEqual([
            ["ifNoVisitor", "1"],
            ["maxAge", "600"],
            ["path", "/"],
            ["token", TOKEN],
            ["visitorOnly", "1"],
        ]);
    });
});

describe("how long the post asks for: the lesser of ten minutes and what the token has left", () => {
    const asked = async (left: number) => {
        const p = page(left);
        void visitorFirst(p.doings);
        await settled();
        return new URLSearchParams(p.sent[0].init.body).get("maxAge");
    };
    it("a token with under ten minutes left is posted with what it has", async () => {
        expect(await asked(240)).toBe("240");
        expect(await asked(599)).toBe("599");
        expect(await asked(1)).toBe("1");
    });
    it("one with ten minutes or more is posted with ten minutes", async () => {
        expect(await asked(600)).toBe("600");
        expect(await asked(601)).toBe("600");
    });
    it("one that has ended is posted with nothing, never with less: the figure is digits alone", async () => {
        expect(await asked(0)).toBe("0");
        expect(await asked(-5)).toBe("0");
    });
});

describe("a post that is not answered 200", () => {
    for (const status of [400, 401, 403, 404, 415, 500, 502, 201, 204])
        it(`${status}: the page says so, and nothing is kept, the vault is told nothing, the tab stays`, async () => {
            const p = page();
            const seen = watch(visitorFirst(p.doings));
            await settled();
            p.answer(0, status);
            await settled();
            expect(p.said).toEqual(["Could not reach the network."]);
            expect(p.done).toEqual(["post", "says"]);
            // (Said by the step itself: its caller is handed no failure to read as something else.)
            expect(seen.ended).toBe("going");
        });
    it("a request that fails: the same", async () => {
        const p = page();
        const seen = watch(visitorFirst(p.doings));
        await settled();
        p.fail(0);
        await settled();
        expect(p.said).toEqual(["Could not reach the network."]);
        expect(p.done).toEqual(["post", "says"]);
        expect(seen.ended).toBe("going");
    });
    it("however often: nothing is kept, the vault is told nothing, the tab stays", async () => {
        const p = page();
        void visitorFirst(p.doings);
        await settled();
        p.answer(0, 500);
        await settled();
        p.press();
        await settled();
        p.fail(1);
        await settled();
        expect(p.done).toEqual(["post", "says", "waiting", "post", "says"]);
        expect(p.said).toEqual(["Could not reach the network.", "Could not reach the network."]);
    });
});

describe("the order: the post, and only then what is kept, told and left", () => {
    it("until the 200 nothing is kept, the vault is told nothing, and the tab is not sent", async () => {
        const p = page();
        const seen = watch(visitorFirst(p.doings));
        await settled();
        expect(p.done).toEqual(["post"]);
        p.answer(0, 200);
        await settled();
        expect(p.done).toEqual(["post", "keep", "tell:kept", "leave:kept:told"]);
        expect(p.sent).toHaveLength(1);
        expect(p.said).toEqual([]);
        expect(seen.ended).toBe("done");
    });
    it("each of the three waits for the one before it", async () => {
        const p = page();
        let kept: ((value: string) => void) | undefined;
        let told: ((value: string) => void) | undefined;
        p.doings.keep = () => {
            p.done.push("keep");
            return new Promise<string>((r) => (kept = r));
        };
        p.doings.tell = (was) => {
            p.done.push(`tell:${was}`);
            return new Promise<string>((r) => (told = r));
        };
        void visitorFirst(p.doings);
        await settled();
        p.answer(0, 200);
        await settled();
        expect(p.done).toEqual(["post", "keep"]);
        kept?.("K");
        await settled();
        expect(p.done).toEqual(["post", "keep", "tell:K"]);
        told?.("T");
        await settled();
        expect(p.done).toEqual(["post", "keep", "tell:K", "leave:K:T"]);
    });
    it("what fails after the 200 is the caller's, as it was, and the tab is not sent", async () => {
        const p = page();
        const failure = new Error("no key");
        p.doings.keep = async () => {
            p.done.push("keep");
            throw failure;
        };
        const seen = watch(visitorFirst(p.doings));
        await settled();
        p.answer(0, 200);
        await settled();
        expect(seen).toEqual({ ended: "threw", error: failure });
        expect(p.done).toEqual(["post", "keep"]);
        expect(p.said).toEqual([]);
    });
});

describe('"Try again"', () => {
    it("does the step once more, and leaves when the 200 comes", async () => {
        const p = page();
        const seen = watch(visitorFirst(p.doings));
        await settled();
        p.answer(0, 400);
        await settled();
        p.press();
        await settled();
        expect(p.done).toEqual(["post", "says", "waiting", "post"]);
        p.answer(1, 200);
        await settled();
        expect(p.done).toEqual(["post", "says", "waiting", "post", "keep", "tell:kept", "leave:kept:told"]);
        expect(p.sent[1]).toEqual(p.sent[0]);
        expect(seen.ended).toBe("done");
    });
    it("pressed twice on one screen is one step more: one post more", async () => {
        const p = page();
        void visitorFirst(p.doings);
        await settled();
        p.answer(0, 400);
        await settled();
        p.press();
        p.press();
        await settled();
        expect(p.sent).toHaveLength(2);
    });
    it("posts what the token has left by then", async () => {
        const p = page(700);
        void visitorFirst(p.doings);
        await settled();
        p.answer(0, 502);
        await settled();
        expect(new URLSearchParams(p.sent[0].init.body).get("maxAge")).toBe("600");
        p.clock.s += 200;
        p.press();
        await settled();
        expect(new URLSearchParams(p.sent[1].init.body).get("maxAge")).toBe("500");
    });
    it("what fails after a later 200 is the caller's too", async () => {
        const p = page();
        const failure = new Error("no key");
        p.doings.tell = async () => {
            p.done.push("tell");
            throw failure;
        };
        const seen = watch(visitorFirst(p.doings));
        await settled();
        p.fail(0);
        await settled();
        p.press();
        await settled();
        p.answer(1, 200);
        await settled();
        expect(seen).toEqual({ ended: "threw", error: failure });
        expect(p.done).toEqual(["post", "says", "waiting", "post", "keep", "tell"]);
    });
});
