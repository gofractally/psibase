// A PLUGIN'S PREPARED QUERY (plugin-host.ts `sendRequest`, `preparedQuery`; gofractally/psibase#3275).
//
// The http plugin's `post-pql` POSTs a query's bytes to `/pql` of the plugin's own service and says on the wire that
// they are one (`Content-Type: application/x-pql`). A POST with a body of bytes was taken for a WRITE: each such read
// emptied what the queries of a moment ago were answered and paused that memory for three seconds. A prepared query
// is a QUERY, as a POST to `/graphql` is: remembered for a moment per exact request (its bytes, where it goes, who
// asks), given again to a call that is made again, and asked at or after the block of an event where its call reads
// because of one. A POST to `/pql` that does not say the type, and that type sent anywhere else, are what they were.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { Supervisor } from "../supervisor";
import { PluginHost, beginQueryRound, endQueryRounds } from "./plugin-host";

type Header = { key: string; value: string };
type Response = { status: number; headers: Header[]; body: unknown };
type Request = { uri: string; method: string; headers: Header[]; body?: { tag: string; val: Uint8Array | string } };

describe("a plugin's prepared query: bytes POSTed to /pql as application/x-pql", () => {
    /** The block a call must be answered at or after because of an event (Supervisor.readAtLeast); undefined: none. */
    let atLeast: number | undefined;
    const supervisor = {
        sendingFor: () => ({app: "example", shell: "home"}),
        checkOutgoing: () => undefined,
        pushAnswered: () => undefined,
        get readAtLeast() {
            return atLeast;
        },
    } as unknown as Supervisor;
    let host: { sendRequest(req: Request): Response };
    /** Every request that REACHED THE NODE in a test, in order: its body's bytes, and the headers the host added to it. */
    let reached: { body: number[]; more: Record<string, string> }[];
    /** The block the node says its answers are of. */
    let block: number;
    let test = 0;

    const AT = "https://auth-sig.psibase.localhost/pql";
    const PQL = "application/x-pql";
    const PLAIN = "application/octet-stream";
    /** A POST of bytes as the http plugin makes it: where it goes, what it says its body is (null: it says nothing), and whose token it carries. */
    const post = (bytes: number[], { uri = AT, type = PQL as string | null, token = "a-token" } = {}): Request => ({
        uri,
        method: "POST",
        headers: [...(type === null ? [] : [{ key: "Content-Type", value: type }]), { key: "Authorization", value: `Bearer ${token}` }],
        body: { tag: "bytes", val: Uint8Array.from(bytes) },
    });
    /** What the node answers to the n-th request that reaches it in a test: an answer says which reaching it is of. */
    const answer = (n: number) => ({ tag: "bytes", val: Uint8Array.of(n) });
    /** What a request is answered. */
    const asked = (req: Request) => host.sendRequest(req).body;
    /** A transaction pushed: a write. */
    const push = () => asked(post([9, 9], { uri: "https://transact.psibase.localhost/push_transaction", type: PLAIN }));
    const QUERY = [0x10, 0, 0, 0, 7];

    beforeEach(() => {
        // (The memory of a moment ago is the module's own and outlives a test: each test begins a minute after the last,
        // when nothing of it is remembered and no pause of it is on.)
        vi.useFakeTimers();
        vi.setSystemTime(Date.UTC(2026, 0, 1) + ++test * 60_000);
        window.location.href = "https://supervisor.psibase.localhost/";
        atLeast = undefined;
        block = 41;
        reached = [];
        const made = new PluginHost(supervisor);
        vi.spyOn(made as unknown as { sendRequestNow: (req: Request, withCredentials: boolean, more?: Record<string, string>) => Response }, "sendRequestNow").mockImplementation(
            (req, _withCredentials, more = {}) => {
                reached.push({ body: Array.from(req.body?.val as Uint8Array), more });
                return {
                    status: 200,
                    headers: [
                        { key: "Content-Type", value: PLAIN },
                        { key: "Psibase-Block", value: String(block) },
                    ],
                    body: answer(reached.length),
                };
            },
        );
        host = made as unknown as { sendRequest(req: Request): Response };
        endQueryRounds();
    });
    afterEach(() => {
        endQueryRounds();
        vi.useRealTimers();
    });

    it("THE SAME QUERY ASKED AGAIN WITHIN A MOMENT IS ONE REQUEST TO THE NODE: the second is answered what the first was", () => {
        expect([asked(post(QUERY)), asked(post(QUERY)), reached.length]).toEqual([answer(1), answer(1), 1]);
    });

    it("ANOTHER BODY IS ANOTHER QUESTION: two queries that differ in one byte both reach the node, and each is remembered as itself", () => {
        const other = [0x10, 0, 0, 0, 8];
        expect([asked(post(QUERY)), asked(post(other)), asked(post(QUERY)), asked(post(other)), reached.map((r) => r.body)]).toEqual([answer(1), answer(2), answer(1), answer(2), [QUERY, other]]);
    });

    it("THE BYTES ARE TOLD APART WHOLE: 01 23 and 12 03 are two questions (each byte is two digits of what a query is known by)", () => {
        expect([asked(post([0x01, 0x23])), asked(post([0x12, 0x03])), reached.length]).toEqual([answer(1), answer(2), 2]);
    });

    it("WHO ASKS IS PART OF THE QUESTION: the same bytes under another's token reach the node, and nobody is answered what another was", () => {
        expect([asked(post(QUERY)), asked(post(QUERY, { token: "anothers-token" })), asked(post(QUERY)), reached.length]).toEqual([answer(1), answer(2), answer(1), 2]);
    });

    it("A WRITE BETWEEN EMPTIES IT: the same query asked after a transaction was pushed reaches the node again", () => {
        const before = asked(post(QUERY));
        push();
        expect([before, asked(post(QUERY)), reached.length]).toEqual([answer(1), answer(3), 3]);
    });

    it("WITHOUT THE CONTENT TYPE IT IS NOT A QUERY: bytes POSTed to /pql as plain bytes, or as no type at all, are sent every time and remembered never; and, as any write, they empty what was remembered", () => {
        const kept = asked(post(QUERY));
        const plain = [asked(post(QUERY, { type: PLAIN })), asked(post(QUERY, { type: PLAIN })), asked(post(QUERY, { type: null })), asked(post(QUERY, { type: null }))];
        expect([kept, plain, asked(post(QUERY))]).toEqual([answer(1), [answer(2), answer(3), answer(4), answer(5)], answer(6)]);
    });

    it("THE TYPE ALONE DOES NOT MAKE ONE: application/x-pql POSTed to another path of the service is sent every time", () => {
        const elsewhere = { uri: "https://auth-sig.psibase.localhost/pql/write" };
        expect([asked(post(QUERY, elsewhere)), asked(post(QUERY, elsewhere)), reached.length]).toEqual([answer(1), answer(2), 2]);
    });

    it("A CALL MADE AGAIN IS GIVEN WHAT ITS QUERIES WERE ANSWERED THE FIRST TIME, in the order it asked them: the node is not asked again, though a write of the first round emptied the memory of a moment ago", () => {
        const other = [0x10, 0, 0, 0, 8];
        beginQueryRound(false);
        const first = [asked(post(QUERY)), asked(post(other))];
        push();
        beginQueryRound(true);
        const again = [asked(post(QUERY)), asked(post(other))];
        endQueryRounds();
        expect([first, again, reached.length]).toEqual([[answer(1), answer(2)], [answer(1), answer(2)], 3]);
    });

    it("A READ BECAUSE OF AN EVENT IS NOT ANSWERED FROM BEFORE IT: what is remembered of block 41 does not serve a call that must read at block 50; the node is asked and told the block, and what it then answers serves the next", () => {
        const before = asked(post(QUERY));
        atLeast = 50;
        block = 50;
        const because = asked(post(QUERY));
        const next = asked(post(QUERY));
        expect([before, because, next, reached.map((r) => r.more)]).toEqual([answer(1), answer(2), answer(2), [{}, { "Psibase-At-Least-Block": "50" }]]);
    });
});
