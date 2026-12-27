// THE NODE'S "SIGN IN" IS READ BY ITS WORDS ONLY ON ITS OWN STATUS (guest-session.ts `isSignInRequired`).
//
// Two of the legacy frame's own questions go out before, or without, an account, under the guest's token or under
// none: which service provides each import of a plugin (dyn-ld; plugin/service-context.ts `getServiceMap`) and the
// network's name (branding; utils.ts `getNetworkName`). Where the node's gate refuses such a request for lack of a
// session it answers 401 with the words "sign-in required" (packages/system/HttpServer/src/HttpServer.cpp), and the
// frame asks the page above it to send the visitor to sign in (`requestSignIn`), which takes the tab away.
//
// THE WORDS ARE THE GATE'S ONLY ON THE GATE'S STATUS. The body of every answer that failed becomes the failure's
// message (common-lib rpc.ts `throwIfError`): a 403 in the asked service's own words, a 500's refusal in the words
// of the service whose run failed. Read wherever they stand, the same words in such an answer are taken for the
// gate's. So they are read on a 401 and on nothing else; a failure that has no status is no answer at all.
// (The failure these two callers are handed carries the answer's status and its words, and none of its headers.)
//
// What is played is the browser's `fetch`: each of the two services answers with the status and the body the test
// sets, and the frame's own modules read it as they do in a page.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

/** The gate's own body (HttpServer.cpp). */
const GATE = '{"error":"sign-in required"}';
/** What the frame posts to the page above it, once, where it asks. */
const ASKED = [[{ type: "PSIBASE_SIGN_IN_REQUIRED" }, "*"]];

/**
 * What each of the two services answers: the status and the body. Status 0: there is no answer, and the request
 * fails with the body as its message.
 */
let said: Record<string, { status: number; body: string }>;
/**
 * The answer about the network's name waits for this: the frame asks at its load, and a test that reads the frame's
 * own promise of the name lets the answer go once it has that promise in hand.
 */
let hold: Promise<void>;

/** The browser's request, played. */
const answered = async (input: RequestInfo | URL) => {
    const url = String(input);
    if (url.endsWith("/common/chainid")) return { ok: true, status: 200, json: async () => "c0ffee" };
    const service = new URL(url, window.location.href).hostname.split(".")[0];
    if (!(service in said)) throw new Error(`the test plays no answer for ${url}`);
    if (service === "branding") await hold;
    const { status, body } = said[service];
    if (status === 0) throw new TypeError(body);
    return { ok: status >= 200 && status < 300, status, text: async () => body, json: async () => JSON.parse(body) };
};

/** The answers that fail, and whether the page above is asked. */
const ANSWERS = [
    { what: "the gate's 401, in its own words", status: 401, body: GATE, asks: true },
    { what: "a 403 whose body holds the words", status: 403, body: GATE, asks: false },
    { what: "a 500 whose refusal holds the words", status: 500, body: "sign-in required: so says the service whose run failed", asks: false },
    { what: "a 401 in other words", status: 401, body: '{"error":"not for a guest"}', asks: false },
    { what: "no answer at all, a failure whose message holds the words", status: 0, body: "sign-in required", asks: false },
];

describe("the node's refusal for lack of a session, read by its words (guest-session.ts `isSignInRequired`)", () => {
    const posted = vi.fn();
    let parent: PropertyDescriptor | undefined;

    beforeEach(() => {
        window.location.href = "https://supervisor.psibase.localhost/";
        window.localStorage.clear();
        said = {
            "dyn-ld": { status: 200, body: '{"data":{"depsFor":{"deps":[{"name":"clock","service":"chess-clock"}]}}}' },
            branding: { status: 200, body: '{"data":{"networkName":"psibase"}}' },
        };
        hold = Promise.resolve();
        posted.mockReset();
        vi.stubGlobal("fetch", answered);
        // (The frame HAS a page above it.)
        parent = Object.getOwnPropertyDescriptor(window, "parent");
        Object.defineProperty(window, "parent", { configurable: true, value: { postMessage: posted } });
        vi.resetModules();
    });
    afterEach(() => {
        if (parent) Object.defineProperty(window, "parent", parent);
        else delete (window as { parent?: unknown }).parent;
    });

    it.each(ANSWERS)("WHICH SERVICE PROVIDES A PLUGIN'S IMPORTS (dyn-ld), answered by $what: the question fails in the answer's words, and the page above is asked only for the gate's", async ({ status, body, asks }) => {
        said["dyn-ld"] = { status, body };
        const { getServiceMap } = await import("./plugin/service-context");
        expect(await getServiceMap("chess").then(() => "answered", (failure: Error) => failure.message)).toBe(body);
        expect(posted.mock.calls).toEqual(asks ? ASKED : []);
    });

    it.each(ANSWERS)("THE NETWORK'S NAME (branding), answered by $what: the frame's promise of the name fails in the answer's words, and the page above is asked only for the gate's", async ({ status, body, asks }) => {
        said.branding = { status, body };
        let letGo: () => void = () => undefined;
        hold = new Promise<void>((resolve) => (letGo = resolve));
        const frame = await import("./utils");
        const named = frame.networkNamePromise.then(() => "named", (failure: Error) => failure.message);
        letGo();
        expect(await named).toBe(body);
        expect(posted.mock.calls).toEqual(asks ? ASKED : []);
    });
});
