// @vitest-environment node
// WHICH CODE CHECKS A KEY, as a client plugin asks its host (`key_checkers`): the body of `GET /common/checkers`
// as the node gave it, handed on UNREAD. First what the host is given for it (deps.ts, over a played node: the
// request, and what each answer of the node becomes); then the host call itself (host.ts, over a played reading),
// driven as the broker drives the host: a call stamped with the asking app, the answer as the JSON the broker packs.
import { frame, unpackAnswer } from "./service-fixture";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { HostCall } from "./broker";
import { type Environment, makeDeps } from "./deps";
import { ClientHost, type HostDeps, UNKNOWN_METHOD } from "./host";
import { memorySubscribed } from "./subscribed";

const AS_BYTES = "application/octet-stream";
/** A body of two entries' length (16 bytes each). Nothing here reads it as a list: nor does the host. */
const LIST = Uint8Array.from({ length: 32 }, (_, at) => at + 1);
const hexOf = (bytes: Uint8Array) => Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
const turns = () => new Promise((r) => setTimeout(r, 0));
/** What a reading came to: its bytes in hex, or the words it failed with. */
const cameTo = (reading: Promise<Uint8Array>) => reading.then(hexOf, (e: Error) => `FAILED ${e.message}`);

// (EVERY FAILURE IS OF ONE KIND, `host`: the host could not get what was asked. The words tell them apart.)
describe("the list of key checkers as the host is given it (deps.ts `keyCheckers`)", () => {
    afterEach(() => vi.unstubAllGlobals());

    /** The node's answer: `body` with `status`, as the content type `type` (null: it names none). */
    const says = (body: Uint8Array | string, type: string | null = AS_BYTES, status = 200) =>
        new Response(body as BodyInit, { status, headers: type === null ? {} : { "Content-Type": type } });
    /** A host's reading over a node that answers `answer` (told which asking it is); what the node was asked is kept. A TOKEN IS HELD. */
    const node = async (answer: (asking: number) => Response) => {
        const asked: { url: string; init: unknown }[] = [];
        const refused = vi.fn();
        vi.stubGlobal(
            "fetch",
            vi.fn(async (url: string, init?: unknown) => {
                asked.push({ url, init });
                return answer(asked.length);
            }),
        );
        const deps = await makeDeps({
            user: "alice",
            token: () => "a-token",
            chain: "c0ffee",
            session: 1,
            sibling: (app, path) => `https://${app}.example${path}`,
            submit: async () => ({ id: "", block: 0, floor: 0 }),
            refused,
            outside: () => Promise.reject(new Error("no outside request in this test")),
            log: () => undefined,
        } as Environment);
        return { read: deps.keyCheckers!, asked, refused };
    };

    it("ONE request: transact's host, the path of the list, for bytes, never out of a cache, and AS NOBODY (no token goes with it, though one is held)", async () => {
        const n = await node(() => says(LIST));
        await n.read();
        expect(n.asked).toEqual([{ url: "https://transact.example/common/checkers", init: { cache: "no-store", headers: { Accept: AS_BYTES } } }]);
    });

    it("the body as the node gave it: bytes the host could not read as a list (a byte short of two entries) go through unchanged", async () => {
        const n = await node(() => says(LIST.subarray(0, 31)));
        expect(await cameTo(n.read())).toBe(hexOf(LIST.subarray(0, 31)));
    });

    it("no bytes, answered as bytes, ARE an answer: no bytes (the empty list is the node's to say)", async () => {
        const n = await node(() => says(new Uint8Array(0)));
        expect(await cameTo(n.read())).toBe("");
    });

    it("asked again at every call: an answer that changed is the one given, and a failure is not kept either", async () => {
        const n = await node((asking) => (asking === 2 ? says("busy", "text/plain", 503) : says(asking === 1 ? LIST : LIST.subarray(16))));
        expect([await cameTo(n.read()), await cameTo(n.read()), await cameTo(n.read())]).toEqual([
            hexOf(LIST),
            "FAILED host: the node did not say which code checks a key (503): busy",
            hexOf(LIST.subarray(16)),
        ]);
    });

    it("a node that has no such path (404) fails in the node's own words with the status: never an answer of no bytes", async () => {
        const n = await node(() => says("Not found", "text/plain", 404));
        expect(await cameTo(n.read())).toBe("FAILED host: the node did not say which code checks a key (404): Not found");
    });

    it("any other status fails the same way, with or without words; a 401 puts nobody's sign-in in doubt (it was asked as nobody)", async () => {
        const wordless = await node(() => says("", null, 502));
        expect(await cameTo(wordless.read())).toBe("FAILED host: the node did not say which code checks a key (502)");
        const n = await node(() => says("who is this", "text/plain", 401));
        expect(await cameTo(n.read())).toBe("FAILED host: the node did not say which code checks a key (401): who is this");
        expect(n.refused).not.toHaveBeenCalled();
    });

    it("a 200 that is not answered as bytes is no answer, whatever its body: it fails and says the content type it came as", async () => {
        const page = await node(() => says(LIST, "text/html; charset=utf-8"));
        expect(await cameTo(page.read())).toBe("FAILED host: the node did not say which code checks a key: its answer is not bytes (text/html; charset=utf-8)");
        const untyped = await node(() => says(new Uint8Array(0), null));
        expect(await cameTo(untyped.read())).toBe("FAILED host: the node did not say which code checks a key: its answer is not bytes (no content type)");
    });

    it("a content type that is empty, or only spaces, is said as `no content type`, never as `()`: an empty header is not told from a missing one", async () => {
        // (The header is handed AS IT STANDS: a `Response` would have trimmed it before anybody read it.)
        const typedAs = (type: string) => ({ status: 200, headers: { get: () => type } }) as unknown as Response;
        const empty = await node(() => typedAs(""));
        expect(await cameTo(empty.read())).toBe("FAILED host: the node did not say which code checks a key: its answer is not bytes (no content type)");
        const spaces = await node(() => typedAs("  "));
        expect(await cameTo(spaces.read())).toBe("FAILED host: the node did not say which code checks a key: its answer is not bytes (no content type)");
    });

    it("a node that was not reached fails and says why", async () => {
        const n = await node(() => {
            throw new TypeError("Failed to fetch");
        });
        expect(await cameTo(n.read())).toBe("FAILED host: the node did not say which code checks a key: it was not reached (Failed to fetch)");
    });
});

describe("a plugin's key_checkers (host.ts)", () => {
    /** What a plugin's own read of its service asks (any query). */
    const A_READ = frame("read", { request: { content_type: "application/graphql", body: new TextEncoder().encode("{ any }") } });

    /**
     * A host over a played reading of the list; none: a host made without the call. The host's waits are kept,
     * not run. `more`: what else the host is given.
     */
    const made = (reading?: () => Promise<Uint8Array>, more: Partial<HostDeps> = {}) => {
        const replies: { id: number; method: string; value: unknown }[] = [];
        const waits: { run: () => void; after: number }[] = [];
        const read = vi.fn(reading ?? (async () => LIST));
        const host = new ClientHost({
            user: "alice",
            chain: "c0ffee",
            subscribed: memorySubscribed(),
            ...(reading ? { keyCheckers: read } : {}),
            now: () => 0,
            setTimeout: (run: () => void, after: number) => void waits.push({ run, after }),
            clearTimeout: () => undefined,
            log: () => undefined,
            ...more,
        } as unknown as HostDeps);
        const inner = host as unknown as { hostCall(call: HostCall): void; answer(id: number, method: string, body: string | Uint8Array): void };
        inner.answer = (id, method, body) => void replies.push({ id, method, value: unpackAnswer(inner, id, method, body) });
        let last = 100;
        /** `app`'s plugin asks the host, as the broker hands the call on, with the call's body as it is (`json`); its answer, where one came. */
        const call = async (app: string, args: string | typeof A_READ = "{}", notification = false, method = "key_checkers") => {
            const id = ++last;
            inner.hostCall({ id, from: app, app, origin: app, root: 0, own: false, notification, confirm: false, method, ...(typeof args === "string" ? { json: args } : args) } as HostCall);
            for (let i = 0; i < 20 && !replies.some((reply) => reply.id === id); ++i) await turns();
            const reply = replies.find((one) => one.id === id);
            return reply && { method: reply.method, value: reply.value };
        };
        return { call, read, waits };
    };

    it("is answered the bytes that were read, as hex text (as the broker reads bytes)", async () => {
        const h = made(async () => LIST);
        expect(await h.call("auth-sig")).toEqual({ method: "ok", value: hexOf(LIST) });
    });

    it("no bytes are answered as no bytes: an answer, not a failure", async () => {
        const h = made(async () => new Uint8Array(0));
        expect(await h.call("auth-sig")).toEqual({ method: "ok", value: "" });
    });

    it("nothing of the call's body is read: whatever it says, and where it cannot be read at all, the answer is the same", async () => {
        const h = made(async () => LIST);
        for (const json of ["{}", '{"app":"transact","host":"elsewhere.example","path":"/common/other"}', '{"unreadable":"no shape for this body"}', "{", ""])
            expect(await h.call("tokens", json), json).toEqual({ method: "ok", value: hexOf(LIST) });
    });

    it("a plugin of ANY app may ask, and every asking is its own reading: nothing is kept for the next, of another app or of the same", async () => {
        let readings = 0;
        const h = made(async () => Uint8Array.of(++readings));
        expect(await h.call("auth-sig")).toEqual({ method: "ok", value: "01" });
        expect(await h.call("auth-multi")).toEqual({ method: "ok", value: "02" });
        expect(await h.call("shop")).toEqual({ method: "ok", value: "03" });
        expect(await h.call("shop")).toEqual({ method: "ok", value: "04" });
    });

    it("a reading that failed fails the call in its words, as they are: never an answer of no bytes", async () => {
        const words = "host: the node did not say which code checks a key (404): Not found";
        const h = made(async () => {
            throw new Error(words);
        });
        expect(await h.call("tokens")).toEqual({ method: "error", value: words });
    });

    it("said with nobody to answer (a notification), nothing is read and nothing is answered", async () => {
        const h = made(async () => LIST);
        expect(await h.call("tokens", "{}", true)).toBeUndefined();
        expect(h.read).not.toHaveBeenCalled();
    });

    it("a host made without it answers `no such method`", async () => {
        const h = made();
        expect(await h.call("tokens")).toEqual({ method: "error", value: `${UNKNOWN_METHOD}key_checkers` });
    });

    it("it is ONE OF THE APP'S READS: after two of them failed in a row (this one, and a read of its service) the app's next asking waits before the node is asked, and one that is answered ends the wait", async () => {
        let fails = true;
        const h = made(
            async () => {
                if (fails) throw new Error("host: the node did not say which code checks a key (503)");
                return LIST;
            },
            {
                read: async () => {
                    throw new Error("refused: the node refused the query (500): no");
                },
            },
        );
        /** The waits the host set for a read (not its own short housekeeping). */
        const held = () => h.waits.filter((wait) => wait.after >= 500);
        // One failure of each: two in a row for the app.
        await h.call("tokens");
        await h.call("tokens", A_READ, false, "read");
        // The third is held: the node is not asked yet.
        const third = h.call("tokens");
        await turns();
        expect([h.read.mock.calls.length, held().map((wait) => wait.after)]).toEqual([1, [500]]);
        // The wait is over, and this time the node answers.
        fails = false;
        for (const wait of held()) wait.run();
        await third;
        // Answered: the app's next asking goes to the node at once (one that were held would not be answered here).
        expect(await h.call("tokens")).toEqual({ method: "ok", value: hexOf(LIST) });
    });
});
