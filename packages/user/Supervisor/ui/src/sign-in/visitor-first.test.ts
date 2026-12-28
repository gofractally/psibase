// On the way to the vault's own page the node is told of the visitor first (sign-in/visitor-first.ts): the one
// post and what it carries, what the page does with each of the route's answers, and that nothing is kept, told or
// left until it is answered 200.
import { describe, expect, it } from "vitest";

import { type Answer, type Doings, visitorFirst } from "./visitor-first";

const NOW_S = 1_900_000_000;
// (Of a token's form. No row reads it: only where it goes.)
const TOKEN = "aaaa.bbbb.cccc";

/** The node's sign that a token is no session, as it writes it; and as it stands beside another challenge. */
const SIGN = 'Bearer error="invalid_token"';
const SIGN_BESIDE = `Basic realm="up", ${SIGN}`;

const NOT_REACHED = "Could not reach the network.";
const REFUSED = "The network refused the request.";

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
    // (All that `refused` was handed, each time: a press handed along with the sentence would show here.)
    const refusedWith: unknown[][] = [];
    const waits: { resolve: (answer: Answer) => void; reject: (e: unknown) => void }[] = [];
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
        ended: () => void done.push("ended"),
        refused: (...given: unknown[]) => {
            done.push("refused");
            refusedWith.push(given);
        },
    };
    return {
        doings,
        done,
        sent,
        said,
        refusedWith,
        clock,
        /** The post is answered: its status, and what its `WWW-Authenticate` holds (none where not given). */
        answer: (n: number, status: number, challenges?: string) =>
            waits[n].resolve({ status, headers: { get: (name) => (name.toLowerCase() === "www-authenticate" ? (challenges ?? null) : null) } }),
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
    it("is a form, posted with this browser's cookies, with this page's origin said, and under the token as its bearer: nothing more", async () => {
        const p = page();
        void visitorFirst(p.doings);
        await settled();
        const { body: _body, ...how } = p.sent[0].init;
        expect(how).toEqual({
            method: "POST",
            credentials: "same-origin",
            referrerPolicy: "strict-origin-when-cross-origin",
            headers: { "Content-Type": "application/x-www-form-urlencoded", Authorization: `Bearer ${TOKEN}` },
        });
    });
    it("says as its bearer the very token the form carries: the node's sign on the answer then speaks of that token", async () => {
        const p = page();
        void visitorFirst(p.doings);
        await settled();
        const inForm = new URLSearchParams(p.sent[0].init.body).get("token");
        expect(inForm).toBe(TOKEN);
        expect(p.sent[0].init.headers.Authorization).toBe(`Bearer ${inForm}`);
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
});

describe("a token with no whole second left: the guest session this page holds has ended", () => {
    for (const left of [0, -5])
        it(`${left} s left: nothing is posted, and the page goes its way for a session that has ended`, async () => {
            const p = page(left);
            const seen = watch(visitorFirst(p.doings));
            await settled();
            expect(p.sent).toEqual([]);
            expect(p.done).toEqual(["ended"]);
            // (The step hands its caller no end and no failure: the page stands on its first screen.)
            expect(seen.ended).toBe("going");
        });
});

describe("a 200: the node knows the browser", () => {
    it("is taken whatever else the answer carries: with the node's sign on it too, a visitor's cookie stands", async () => {
        const p = page();
        const seen = watch(visitorFirst(p.doings));
        await settled();
        p.answer(0, 200, SIGN);
        await settled();
        expect(p.done).toEqual(["post", "keep", "tell:kept", "leave:kept:told"]);
        expect(seen.ended).toBe("done");
    });
});

describe("a 401 that carries the node's sign: the guest session this page holds has ended", () => {
    for (const challenges of [SIGN, SIGN_BESIDE])
        it(`\`${challenges}\`: the page goes its way for a session that has ended, says nothing else, and posts no more`, async () => {
            const p = page();
            const seen = watch(visitorFirst(p.doings));
            await settled();
            p.answer(0, 401, challenges);
            await settled();
            expect(p.done).toEqual(["post", "ended"]);
            expect(p.said).toEqual([]);
            expect(p.refusedWith).toEqual([]);
            expect(seen.ended).toBe("going");
        });
});

describe("a 400 or a 403: the network refuses the request, and would refuse it the same again", () => {
    for (const status of [400, 403])
        for (const challenges of [undefined, SIGN])
            it(`${status}${challenges ? " with the node's sign" : ""}: the page says so with no "Try again", and posts no more`, async () => {
                const p = page();
                const seen = watch(visitorFirst(p.doings));
                await settled();
                p.answer(0, status, challenges);
                await settled();
                expect(p.done).toEqual(["post", "refused"]);
                // (The sentence and nothing with it: no press that asks once more.)
                expect(p.refusedWith).toEqual([[REFUSED]]);
                expect(p.said).toEqual([]);
                expect(seen.ended).toBe("going");
            });
});

describe("any other answer, and a post that is not answered", () => {
    for (const status of [401, 404, 415, 500, 502, 201, 204])
        it(`${status}: the page says so, and nothing is kept, the vault is told nothing, the tab stays`, async () => {
            const p = page();
            const seen = watch(visitorFirst(p.doings));
            await settled();
            p.answer(0, status);
            await settled();
            expect(p.said).toEqual([NOT_REACHED]);
            expect(p.done).toEqual(["post", "says"]);
            // (Said by the step itself: its caller is handed no failure to read as something else.)
            expect(seen.ended).toBe("going");
        });
    for (const challenges of ['Bearer realm="psibase"', 'Basic realm="up"'])
        it(`a 401 whose challenge is \`${challenges}\` and not the node's sign: the same`, async () => {
            const p = page();
            void visitorFirst(p.doings);
            await settled();
            p.answer(0, 401, challenges);
            await settled();
            expect(p.said).toEqual([NOT_REACHED]);
            expect(p.done).toEqual(["post", "says"]);
        });
    for (const status of [404, 500, 502])
        it(`${status} with the node's sign: the same, the ended way is taken on the route's 401 alone`, async () => {
            const p = page();
            void visitorFirst(p.doings);
            await settled();
            p.answer(0, status, SIGN);
            await settled();
            expect(p.said).toEqual([NOT_REACHED]);
            expect(p.done).toEqual(["post", "says"]);
        });
    it("a request that fails: the same", async () => {
        const p = page();
        const seen = watch(visitorFirst(p.doings));
        await settled();
        p.fail(0);
        await settled();
        expect(p.said).toEqual([NOT_REACHED]);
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
        expect(p.said).toEqual([NOT_REACHED, NOT_REACHED]);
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
        p.answer(0, 500);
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
        p.answer(0, 500);
        await settled();
        p.press();
        p.press();
        await settled();
        expect(p.sent).toHaveLength(2);
    });
    it("says the form's token as the bearer of the post it makes then, as of the first", async () => {
        const p = page();
        void visitorFirst(p.doings);
        await settled();
        p.answer(0, 500);
        await settled();
        p.press();
        await settled();
        expect(p.sent).toHaveLength(2);
        const inForm = new URLSearchParams(p.sent[1].init.body).get("token");
        expect(inForm).toBe(TOKEN);
        expect(p.sent[1].init.headers.Authorization).toBe(`Bearer ${inForm}`);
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
    it("posts nothing where the token has no whole second left by then: the page's way for a session that has ended", async () => {
        const p = page(700);
        const seen = watch(visitorFirst(p.doings));
        await settled();
        p.answer(0, 502);
        await settled();
        p.clock.s += 700;
        p.press();
        await settled();
        expect(p.done).toEqual(["post", "says", "waiting", "ended"]);
        expect(p.sent).toHaveLength(1);
        expect(seen.ended).toBe("going");
    });
    it("a 401 with the node's sign that comes then: the page's way for a session that has ended", async () => {
        const p = page();
        void visitorFirst(p.doings);
        await settled();
        p.fail(0);
        await settled();
        p.press();
        await settled();
        p.answer(1, 401, SIGN);
        await settled();
        expect(p.done).toEqual(["post", "says", "waiting", "post", "ended"]);
        expect(p.said).toEqual([NOT_REACHED]);
    });
    it('a 400 that comes then is said with no "Try again"', async () => {
        const p = page();
        void visitorFirst(p.doings);
        await settled();
        p.answer(0, 500);
        await settled();
        p.press();
        await settled();
        p.answer(1, 400);
        await settled();
        expect(p.done).toEqual(["post", "says", "waiting", "post", "refused"]);
        expect(p.refusedWith).toEqual([[REFUSED]]);
        expect(p.said).toEqual([NOT_REACHED]);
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
