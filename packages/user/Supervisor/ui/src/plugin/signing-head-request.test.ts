// A PLUGIN'S GET OF THE CHAIN'S HEAD (plugin-host.ts `sendRequest`; doc/consensus/claims.md, section 8).
//
// Every GET of a plugin is a query with two memories: what the same request was answered a moment ago (two seconds,
// across calls), and what it was answered in the round before of a call that is made again. A transaction must not
// be built for a head out of either: WITH A SIGNING IN HAND (the supervisor is inside `finish-tx`) the request is
// answered by the signing's own head, which the supervisor read once, and by nothing else. OUTSIDE a signing it is
// the ordinary query it was: a plugin may read the head to show a time.
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { Supervisor } from "../supervisor";
import { PluginHost, beginQueryRound, endQueryRounds } from "./plugin-host";

type Response = { status: number; headers: { key: string; value: string }[]; body: unknown };

describe("a plugin's GET of the chain's head", () => {
    /** What the supervisor answers when asked for the signing's head: the head, or undefined (no signing in hand). */
    let forSigning: Response | undefined;
    let refuses: Error | undefined;
    const supervisor = {
        checkOutgoing: () => undefined,
        pushAnswered: () => undefined,
        headForSigning: () => {
            if (refuses) throw refuses;
            return forSigning;
        },
    } as unknown as Supervisor;
    const SIGNING_HEAD: Response = { status: 200, headers: [{ key: "content-type", value: "application/octet-stream" }], body: { tag: "bytes", val: Uint8Array.of(66, 1, 2, 3) } };
    let sent: string[];
    let host: { sendRequest(req: unknown): Response };
    let test = 0;
    /** The request, as one plugin of one test makes it (the header keeps a test's requests out of another test's memory). */
    const get = (uri = "https://transact.psibase.localhost/common/tapos/head", method = "GET") => ({ uri, method, headers: [{ key: "Authorization", value: `test ${test}` }] });

    beforeEach(() => {
        window.location.href = "https://supervisor.psibase.localhost/";
        test++;
        forSigning = undefined;
        refuses = undefined;
        sent = [];
        const made = new PluginHost(supervisor);
        let block = 40;
        vi.spyOn(made as unknown as { sendRequestNow: (req: { uri: string; method: string }) => Response }, "sendRequestNow").mockImplementation((req) => {
            sent.push(`${req.method} ${new URL(req.uri).pathname}`);
            return { status: 200, headers: [{ key: "Psibase-Block", value: String(++block) }], body: { tag: "json", val: `the node's answer ${block}` } };
        });
        host = made as unknown as { sendRequest(req: unknown): Response };
        endQueryRounds();
    });

    it("WITH A SIGNING IN HAND it is answered by the signing's head, though the same request was answered a moment ago and in this call's round", () => {
        // An ordinary reading first: remembered for two seconds, and kept for the call's rounds.
        beginQueryRound(false);
        host.sendRequest(get());
        forSigning = SIGNING_HEAD;
        expect(host.sendRequest(get())).toBe(SIGNING_HEAD);
        // The call is made again: at the same place the round before had the ordinary answer first, then the signing's.
        beginQueryRound(true);
        expect(host.sendRequest(get())).toBe(SIGNING_HEAD);
        endQueryRounds();
        // Only the ordinary reading went to the node through the plugin's path.
        expect(sent).toEqual(["GET /common/tapos/head"]);
    });

    it("THE SIGNING'S HEAD ENTERS NEITHER MEMORY: the same request with no signing in hand, in the call made again and a moment later, goes to the node", () => {
        beginQueryRound(false);
        forSigning = SIGNING_HEAD;
        host.sendRequest(get());
        forSigning = undefined;
        // The call is made again, and this time the plugin asks where no signing is in hand.
        beginQueryRound(true);
        const again = host.sendRequest(get());
        endQueryRounds();
        // The first answer the node gave in this test, and the only request that went to it.
        expect([again.body, sent]).toEqual([{ tag: "json", val: "the node's answer 41" }, ["GET /common/tapos/head"]]);
    });

    it("OUTSIDE A SIGNING it is the ordinary query it was: asked of the node once, and answered the same where its call is made again", () => {
        beginQueryRound(false);
        const first = host.sendRequest(get());
        beginQueryRound(true);
        const again = host.sendRequest(get());
        endQueryRounds();
        expect([sent, again]).toEqual([["GET /common/tapos/head"], first]);
    });

    it.each([
        ["a longer path", "https://transact.psibase.localhost/common/tapos/headx", "GET"],
        ["a shorter path", "https://transact.psibase.localhost/common/tapos", "GET"],
        ["another method", "https://transact.psibase.localhost/common/tapos/head", "POST"],
        ["a host outside this network", "https://node.example/common/tapos/head", "GET"],
    ])("only a GET of the head at an address of this network asks for the signing's head: not %s", (_name, uri, method) => {
        forSigning = SIGNING_HEAD;
        expect(host.sendRequest(get(uri, method))).not.toBe(SIGNING_HEAD);
    });

    // (The path and the method decide, nothing else of the request: host:http's `get-bytes` says it accepts
    // `application/octet-stream`, and a plugin that says nothing or something else is answered the same head.)
    it.each([
        ["another service's address of this network, with a query string", "https://tokens.psibase.localhost/common/tapos/head?now", "application/octet-stream"],
        ["a request that says it accepts JSON", "https://transact.psibase.localhost/common/tapos/head", "application/json"],
    ])("every GET of the head on this network asks for the signing's head: %s", (_name, uri, accept) => {
        forSigning = SIGNING_HEAD;
        const asked = get(uri);
        expect(host.sendRequest({ ...asked, headers: [...asked.headers, { key: "Accept", value: accept }] })).toBe(SIGNING_HEAD);
    });

    it("a signing that has no head ends the plugin's request with the supervisor's own error, and the node is not asked in its place", () => {
        refuses = new Error("host: the chain has no head block yet: nothing was signed");
        let thrown: unknown;
        try {
            host.sendRequest(get());
        } catch (e) {
            thrown = e;
        }
        expect([thrown === refuses, sent]).toEqual([true, []]);
    });
});
