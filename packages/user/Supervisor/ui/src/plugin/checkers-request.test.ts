// A PLUGIN'S GET OF WHICH CODE CHECKS A KEY (plugin-host.ts `sendRequest`; gofractally/psibase#3275).
//
// Every GET of a plugin is a query with two memories: what the same request was answered a moment ago (two seconds,
// across calls), and what it was answered in the round before of a call that is made again. The hash of the code that
// checks a key is read when a transaction is formed, every time, and never kept: so a GET of the list is answered by
// THE NODE, each time, and by neither memory, and its answer enters neither. The chain's head keeps its own rule
// (signing-head-request.test.ts), and every other path is the ordinary query it was.
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { Supervisor } from "../supervisor";
import { PluginHost, beginQueryRound, endQueryRounds } from "./plugin-host";

type Response = { status: number; headers: { key: string; value: string }[]; body: unknown };

describe("a plugin's GET of the list of key checkers", () => {
    /** What the supervisor answers when asked for the signing's head: the head, or undefined (no signing in hand). */
    let forSigning: Response | undefined;
    const supervisor = { checkOutgoing: () => undefined, pushAnswered: () => undefined, headForSigning: () => forSigning } as unknown as Supervisor;
    const SIGNING_HEAD: Response = { status: 200, headers: [{ key: "content-type", value: "application/octet-stream" }], body: { tag: "bytes", val: Uint8Array.of(66, 1, 2, 3) } };
    let host: { sendRequest(req: unknown): Response };
    let test = 0;
    const CHECKERS = "https://transact.psibase.localhost/common/checkers";
    /** The request, as one plugin of one test makes it (the header keeps a test's requests out of another test's memory). */
    const get = (uri = CHECKERS) => ({ uri, method: "GET", headers: [{ key: "Authorization", value: `checkers test ${test}` }] });
    /** What the node answers to the n-th request that reaches it in a test: an answer says which reaching it is of. */
    const answer = (n: number) => ({ tag: "json", val: `the node's answer ${n}` });
    /** What a GET is answered. */
    const asked = (uri?: string) => host.sendRequest(get(uri)).body;

    beforeEach(() => {
        window.location.href = "https://supervisor.psibase.localhost/";
        test++;
        forSigning = undefined;
        const made = new PluginHost(supervisor);
        let n = 0;
        vi.spyOn(made as unknown as { sendRequestNow: () => Response }, "sendRequestNow").mockImplementation(() => {
            n++;
            return { status: 200, headers: [{ key: "Psibase-Block", value: String(40 + n) }], body: answer(n) };
        });
        host = made as unknown as { sendRequest(req: unknown): Response };
        endQueryRounds();
    });

    it("TWO GETS OF IT IN ONE ROUND BOTH REACH THE NODE: the second is not what the first was answered a moment ago", () => {
        beginQueryRound(false);
        const both = [asked(), asked()];
        endQueryRounds();
        expect(both).toEqual([answer(1), answer(2)]);
    });

    it("IT ENTERS NEITHER MEMORY: where its call is made again, and outside any call, the node is asked every time", () => {
        beginQueryRound(false);
        const first = asked();
        // The call is made again: at the same place the round before had the node's first answer.
        beginQueryRound(true);
        const again = asked();
        endQueryRounds();
        expect([first, again, asked(), asked()]).toEqual([answer(1), answer(2), answer(3), answer(4)]);
    });

    it("ANOTHER PATH, EVEN ONE THAT BEGINS AS IT DOES, IS THE ORDINARY QUERY IT WAS: asked of the node once, answered from memory a moment later and where its call is made again", () => {
        const other = "https://transact.psibase.localhost/common/checkers-of-old";
        beginQueryRound(false);
        const first = asked(other);
        const soon = asked(other);
        beginQueryRound(true);
        const again = asked(other);
        endQueryRounds();
        expect([first, soon, again]).toEqual([answer(1), answer(1), answer(1)]);
    });

    it("THE HEAD'S RULE IS ITS OWN, AND UNCHANGED: with a signing in hand the head is the signing's, and the list is still the node's, now", () => {
        forSigning = SIGNING_HEAD;
        beginQueryRound(false);
        const head = host.sendRequest(get("https://transact.psibase.localhost/common/tapos/head"));
        const list = [asked(), asked()];
        endQueryRounds();
        expect([head, list]).toEqual([SIGNING_HEAD, [answer(1), answer(2)]]);
    });
});
