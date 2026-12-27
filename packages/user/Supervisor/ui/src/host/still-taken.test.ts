// @vitest-environment node
// WHOSE A TOKEN IS, AS THE NODE SAYS (./still-taken.ts): what the check of a shared host's token asks the node, and
// what each answer comes to: the token is still taken (true), it was given up (false), or that is NOT KNOWN
// (undefined), which is neither. What the shared host DOES with each of the three is held in ./remote.test.ts, which
// hands `serveHost` a check of its own; that the host's worker hands it THIS one, in ./worker.test.ts.
//
// "Given up" ends the session on every page where the key store has no other token. So the one answer that says
// nothing of the token, the node's 403, is held here as not known (gofractally/psibase#3476).
import { afterEach, describe, expect, it, vi } from "vitest";

import { APP_PLACEHOLDER, type ToHost } from "./remote";
import { stillTaken } from "./still-taken";

type Hello = Extract<ToHost, { t: "hello" }>;
const hello: Hello = { t: "hello", user: "alice", token: undefined, chain: "c0ffee", siblingTemplate: `https://${APP_PLACEHOLDER}.example/`, lock: "lock-a" };

/** The node: every request is answered by `answer`; `asked` is each request as it left (address, who asks, cookies, cache). */
const node = (answer: () => Promise<unknown>) => {
    const asked: unknown[] = [];
    vi.stubGlobal(
        "fetch",
        vi.fn(async (url: string, init?: { headers?: Record<string, string>; credentials?: string; cache?: string }) => {
            asked.push([url, init?.headers, init?.credentials, init?.cache]);
            return answer();
        }),
    );
    return asked;
};
/** An answer of `status` whose body, read as JSON, is `body` (undefined: it is no JSON). */
const says = (status: number, body: unknown) => async () => ({
    ok: status >= 200 && status < 300,
    status,
    json: async () => {
        if (body === undefined) throw new SyntaxError("Unexpected end of JSON input");
        return body;
    },
});
/** What the check comes to where the node answers by `answer`. */
const word = async (answer: () => Promise<unknown>) => (node(answer), stillTaken(hello, "t0k"));

afterEach(() => vi.unstubAllGlobals());

describe("whose a token is, as the node says (the check of a shared host's token)", () => {
    it("asks `/common/whoami` at the supervisor's own host of the frame's network, with the token ALONE (no cookie goes with it), and never from a cache", async () => {
        const asked = node(says(200, { account: "alice" }));
        await stillTaken(hello, "t0k");
        expect(asked).toEqual([["https://supervisor.example/common/whoami", { Authorization: "Bearer t0k" }, "omit", "no-store"]]);
    });

    it("200 THAT NAMES THE FRAME'S USER: the token is still taken", async () => {
        expect(await word(says(200, { account: "alice" }))).toBe(true);
    });

    it("200 THAT NAMES ANOTHER ACCOUNT, OR NOBODY: given up", async () => {
        expect([await word(says(200, { account: "bob" })), await word(says(200, { account: null }))]).toEqual([false, false]);
    });

    it("401, the node's own `sign in`: given up", async () => {
        expect(await word(says(401, { error: "sign-in required" }))).toBe(false);
    });

    it("403 IS NOT KNOWN, which is not `given up`: the node's refusal of a request between hosts says nothing of the token", async () => {
        // (Read as given up, the shared host asked the frames for the token and, with no other, ended the session.)
        // Whatever comes with it is not read: not as nobody's either.
        expect(await word(says(403, { account: null }))).toBeUndefined();
    });

    it("A 500, AND A NODE THAT DID NOT ANSWER, ARE NOT KNOWN", async () => {
        expect(await word(says(500, { account: null }))).toBeUndefined();
        const unanswered = async () => {
            throw new TypeError("Failed to fetch");
        };
        expect(await word(unanswered)).toBeUndefined();
    });

    it("ANYTHING ELSE IS NOT KNOWN: a node from before `whoami` (404), an answer that names no account, one that is nothing, and one that is no JSON", async () => {
        expect(await word(says(404, { account: null }))).toBeUndefined();
        expect(await word(says(200, {}))).toBeUndefined();
        expect(await word(says(200, null))).toBeUndefined();
        expect(await word(says(200, undefined))).toBeUndefined();
    });
});
