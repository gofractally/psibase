// A PLUGIN'S FILE THAT WAS NOT GIVEN, AND WHEN THE PAGE ABOVE IS ASKED FOR A SIGN-IN (utils.ts `wasmFromUrl`).
//
// The legacy supervisor's frame fetches a plugin's file from THE PLUGIN'S OWN HOST: whatever service the plugin is
// of, which may be any app's. The request goes under the account's token where host:auth keeps one for the page's
// app, else under the guest's, else under none. Where the answer is not the file, the file is not had
// (`DownloadFailed`), and the one question is whether the frame also asks the page above it to send the visitor to
// sign in (guest-session.ts `requestSignIn`), which takes the tab away from the page.
//
// ONLY THE NODE'S WORD ASKS (host/not-taken.ts, the rule the host's own requests go by):
//   - the node's sign that the token was passed over, on an answer that is not the file, WHATEVER ITS STATUS: a
//     chain service cannot send it;
//   - a 401 to a request that carried NO token at all: there the node's 401 says "sign in".
// A 401 or a 403 with no sign, to a request that carried a token, is THE ANSWERER'S OWN WORD about the file. Read by
// its status, an app's service that answers 401 at its plugin's file would have every page that reaches that plugin
// taken to the sign-in page, under a token the node took.
//
// WHICH ANSWER IS THE FILE: a 2xx, but for one case. UNDER AN ACCOUNT'S TOKEN an answer that carries the sign is no
// answer about the file, whatever its status: a site's stored file never carries the sign, so an answer at a file's
// path that does came from a server that is told who asks, and it was told "nobody". It is not handed on and not
// kept, and the page above is asked. WHERE NOBODY IS SIGNED IN (the guest's token, or none) the asker is nobody, and
// a 2xx is the file whatever else it carries.
//
// THE LIMIT, held here under its own name: a node's own second gate (x-proxy's, for a host an operator routes
// through it on a node that requires identity) refuses a visitor who has no account with a 401 that carries no sign,
// the guest's token being a session. That visitor is not sent to sign in by this answer: the file is not had, and the
// call that needed it says so.
//
// What is played is the browser's `fetch` itself: the address and the `Authorization` each request left under are
// kept, and the status and the `WWW-Authenticate` the frame is handed are each test's.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { heldName } from "./test/held-name";

/** The sign as the node writes it (packages/local/XHttp/src/XHttp.cpp `passedOverValue`). */
const SIGN = 'Bearer error="invalid_token"';
/** A plugin's file at its service's own host on this network. */
const FILE = "https://chess.psibase.localhost/plugin.wasm";
/** The component parser's file, at the supervisor's own host (utils.ts `parser`). */
const PARSER = "https://supervisor.psibase.localhost/common/component_parser.wasm";
const BYTES = new Uint8Array([0, 97, 115, 109, 13, 0, 1, 0]);
/** What the frame posts to the page above it, once, where it asks. */
const ASKED = [[{ type: "PSIBASE_SIGN_IN_REQUIRED" }, "*"]];

const played = vi.hoisted(() => ({
    /** What the plugin's host answers: the status, the `WWW-Authenticate` the frame is handed (null: none), the file's version. */
    node: { status: 200, challenges: null as string | null, etag: null as string | null },
    /** The address and the `Authorization` each request for a plugin's file left under (null: none), in order. */
    left: [] as { url: string; authorization: string | null }[],
    /** What was kept for the next page load: the address, the version, the bytes. */
    kept: [] as unknown[][],
}));
vi.mock("./plugin/file-cache", async (actual) => ({
    ...(await actual<typeof import("./plugin/file-cache")>()),
    keepFile: async (...args: unknown[]) => void played.kept.push(args),
}));
// (What the component parser's bytes are made into is not this test's: whatever bytes are had load.)
vi.mock("./component-loading", async (actual) => ({
    ...(await actual<typeof import("./component-loading")>()),
    loadBasic: async () => ({ exports: "the parser" }),
}));

/**
 * The browser's request, played. (What the frame's modules ask as they load, the chain's id and the network's name,
 * is answered so that they load: the name by the branding service's own packed answer, test/held-name.ts.)
 */
const answered = async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input);
    if (!url.endsWith(".wasm")) return { ok: true, status: 200, json: async () => "c0ffee", arrayBuffer: async () => heldName.unset.answer().buffer };
    played.left.push({ url, authorization: new Headers(init?.headers).get("Authorization") });
    const { status, challenges, etag } = played.node;
    const said: Record<string, string | null> = { "www-authenticate": challenges, etag };
    return {
        ok: status >= 200 && status < 300,
        status,
        headers: { get: (name: string) => said[name.toLowerCase()] ?? null },
        arrayBuffer: async () => BYTES.slice().buffer,
    };
};

describe("a plugin's file that was not given (utils.ts `wasmFromUrl`)", () => {
    const posted = vi.fn();
    let parent: PropertyDescriptor | undefined;
    /** The frame's module, loaded anew for each test: what it has asked, and the token it holds, are the document's. */
    let frame: typeof import("./utils");

    /** The plugin's host answers so, and the file is asked for: what the frame is handed, or the failure's name and address. */
    const fetched = async (status: number, challenges: string | null, keep = false, etag: string | null = null) => {
        played.node = { status, challenges, etag };
        return frame.wasmFromUrl(FILE, keep).then(
            (bytes) => ({ bytes: [...bytes] }),
            (failure: { name?: string; url?: string }) => ({ failed: failure.name, url: failure.url }),
        );
    };
    const NOT_HAD = { failed: "DownloadFailed", url: FILE };
    /** A guest's session on this browser: a passkey with no account. */
    const guest = () =>
        window.localStorage.setItem("psibase.guest-session.v1", JSON.stringify({ token: "guest-token", guest: "0a", exp: Math.floor(Date.now() / 1000) + 3600, publicKey: "", credentialId: "" }));

    beforeEach(async () => {
        window.location.href = "https://supervisor.psibase.localhost/";
        window.localStorage.clear();
        played.left.length = 0;
        played.kept.length = 0;
        posted.mockReset();
        vi.stubGlobal("fetch", answered);
        // (The frame HAS a page above it.)
        parent = Object.getOwnPropertyDescriptor(window, "parent");
        Object.defineProperty(window, "parent", { configurable: true, value: { postMessage: posted } });
        vi.resetModules();
        frame = await import("./utils");
        await frame.networkNamePromise;
    });
    afterEach(() => {
        if (parent) Object.defineProperty(window, "parent", parent);
        else delete (window as { parent?: unknown }).parent;
    });

    it("UNDER WHICH TOKEN THE FILE IS ASKED FOR, AT THE PLUGIN'S OWN HOST: the account's where the frame holds one, else the guest's, else none", async () => {
        await fetched(200, null);
        guest();
        await fetched(200, null);
        frame.setQueryToken("account-token");
        await fetched(200, null);
        expect(played.left).toEqual([
            { url: FILE, authorization: null },
            { url: FILE, authorization: "Bearer guest-token" },
            { url: FILE, authorization: "Bearer account-token" },
        ]);
    });

    it("A BARE 401 UNDER THE ACCOUNT'S TOKEN IS THE PLUGIN'S HOST'S OWN WORD: nobody is asked for a sign-in, and the file is not had", async () => {
        frame.setQueryToken("account-token");
        expect(await fetched(401, null)).toEqual(NOT_HAD);
        expect(played.left).toEqual([{ url: FILE, authorization: "Bearer account-token" }]);
        expect(posted.mock.calls).toEqual([]);
    });

    it("A VISITOR WITH NO ACCOUNT, REFUSED WITH A BARE 401 UNDER THE GUEST'S TOKEN (a node's own second gate does so): nobody is asked for a sign-in, and the file is not had", async () => {
        guest();
        expect(await fetched(401, null)).toEqual(NOT_HAD);
        expect(played.left).toEqual([{ url: FILE, authorization: "Bearer guest-token" }]);
        expect(posted.mock.calls).toEqual([]);
    });

    it("A 403 WITH NO SIGN IS THE ANSWERER'S OWN WORD, under a token and under none: nobody is asked", async () => {
        expect(await fetched(403, null)).toEqual(NOT_HAD);
        frame.setQueryToken("account-token");
        expect(await fetched(403, null)).toEqual(NOT_HAD);
        expect(played.left.map((request) => request.authorization)).toEqual([null, "Bearer account-token"]);
        expect(posted.mock.calls).toEqual([]);
    });

    it("A 401 TO A REQUEST THAT CARRIED NO TOKEN AT ALL IS THE NODE'S: the page above is asked, and the file is not had", async () => {
        expect(await fetched(401, null)).toEqual(NOT_HAD);
        expect(played.left).toEqual([{ url: FILE, authorization: null }]);
        expect(posted.mock.calls).toEqual(ASKED);
    });

    it.each([
        { under: "the account's token", status: 401 },
        { under: "the guest's token", status: 401 },
        { under: "the account's token", status: 403 },
        { under: "the account's token", status: 404 },
        { under: "the account's token", status: 500 },
    ])("THE NODE'S SIGN ON AN ANSWER THAT IS NOT THE FILE ASKS, WHATEVER THE STATUS ($status under $under): the page above is asked, and the file is not had", async ({ under, status }) => {
        if (under === "the guest's token") guest();
        else frame.setQueryToken("account-token");
        // (The sign beside another challenge of the answer's list is the sign all the same: host/passed-over.ts.)
        expect(await fetched(status, `Basic realm="up", ${SIGN}`)).toEqual(NOT_HAD);
        expect(posted.mock.calls).toEqual(ASKED);
    });

    it("THE PAGE ABOVE IS ASKED ONCE: a second file the node did not give asks nobody again", async () => {
        expect([await fetched(401, null), await fetched(401, null)]).toEqual([NOT_HAD, NOT_HAD]);
        expect(posted.mock.calls).toEqual(ASKED);
    });

    it("UNDER AN ACCOUNT'S TOKEN A 2xx THAT CARRIES THE NODE'S SIGN IS NOT THE FILE (it was made for nobody): the file is not had, nothing is kept though the caller said to keep it, and the page above is asked", async () => {
        frame.setQueryToken("account-token");
        expect(await fetched(200, SIGN, true, '"v1"')).toEqual(NOT_HAD);
        expect(played.left).toEqual([{ url: FILE, authorization: "Bearer account-token" }]);
        expect(played.kept).toEqual([]);
        expect(posted.mock.calls).toEqual(ASKED);
    });

    it("UNDER AN ACCOUNT'S TOKEN A 2xx WITH NO SIGN IS THE FILE: its bytes are handed on, nobody is asked, and it is kept under its version only where the caller says so", async () => {
        frame.setQueryToken("account-token");
        expect(await fetched(200, null, false, '"v1"')).toEqual({ bytes: [...BYTES] });
        expect(played.kept).toEqual([]);
        await fetched(200, null, true, '"v2"');
        expect(played.kept).toEqual([[FILE, '"v2"', BYTES]]);
        expect(posted.mock.calls).toEqual([]);
    });

    it.each([
        { under: "the guest's token", authorization: "Bearer guest-token" },
        { under: "no token", authorization: null },
    ])("WHERE NOBODY IS SIGNED IN (under $under) A 2xx IS THE FILE, WHATEVER THE SIGN: its bytes are handed on, and nobody is asked", async ({ under, authorization }) => {
        if (under === "the guest's token") guest();
        expect(await fetched(200, SIGN)).toEqual({ bytes: [...BYTES] });
        expect(played.left).toEqual([{ url: FILE, authorization }]);
        expect(posted.mock.calls).toEqual([]);
    });

    // A FILE IS ASKED FOR ONLY AT AN ADDRESS OF THIS NETWORK (guest-session.ts `isNetworkUrl`: the network's root or a
    // host under it, at this document's port). What comes by this road is code the frame runs, and both who ask by
    // it (a plugin's file, plugin/plugin.ts; the component parser's, `parser`) make their address for a host of this
    // network: any other address has no asker of its own. So NO REQUEST IS MADE for it, under no token and under
    // none, and the file is not had, as where a host does not give it.
    it.each([
        { why: "another host", url: "https://outside.example/plugin.wasm" },
        // A host of this network is only the START of this host's name.
        { why: "a network host as a prefix", url: "https://chess.psibase.localhost.outside.example/plugin.wasm" },
        // This host's name ends with the letters of the network's root, with no dot before them.
        { why: "the root as a bare ending", url: "https://outsidepsibase.localhost/plugin.wasm" },
        { why: "a network host, another port", url: "https://chess.psibase.localhost:8443/plugin.wasm" },
    ])("AN ADDRESS THAT IS NOT OF THIS NETWORK ($why) IS NOT ASKED FOR, whoever is signed in: no request is made, the file is not had, nothing is kept and nobody is asked for a sign-in", async ({ url }) => {
        played.node = { status: 200, challenges: null, etag: '"v1"' };
        const asked = () =>
            frame.wasmFromUrl(url, true).then(
                (bytes) => ({ bytes: [...bytes] }),
                (failure: { name?: string; url?: string }) => ({ failed: failure.name, url: failure.url }),
            );
        const came = [await asked()];
        guest();
        came.push(await asked());
        frame.setQueryToken("account-token");
        came.push(await asked());
        const notHad = { failed: "DownloadFailed", url };
        // FAULT CAUGHT: the address is asked: under the account's token, or under none.
        expect({ came, left: played.left, kept: played.kept, posted: posted.mock.calls }).toEqual({ came: [notHad, notHad, notHad], left: [], kept: [], posted: [] });
    });

    it("THE COMPONENT PARSER'S FILE COMES BY THE SAME ROAD (`parser`), so the same holds of it: under an account's token a 2xx with the sign is not it, and the page above is asked", async () => {
        frame.setQueryToken("account-token");
        played.node = { status: 200, challenges: SIGN, etag: null };
        const came = await frame.parser().then(
            () => "the parser was had",
            (failure: { name?: string; url?: string }) => ({ failed: failure.name, url: failure.url }),
        );
        expect(came).toEqual({ failed: "DownloadFailed", url: PARSER });
        expect(played.left).toEqual([{ url: PARSER, authorization: "Bearer account-token" }]);
        expect(posted.mock.calls).toEqual(ASKED);
    });
});
