// A call made again (the vault was asked part way: Supervisor.lockedEntry,
// Supervisor.hostSubmit) is given the answers its QUERIES had the first
// time (plugin-host.ts). A push is not a query: it is sent every time it is
// made, and the reply the supervisor reads for a client plugin's
// transaction (`pushAnswered`) is the node's own, never a replayed one.
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { Supervisor } from "../supervisor";
import { PluginHost, beginQueryRound, endQueryRounds } from "./plugin-host";

type Response = { status: number; headers: { key: string; value: string }[]; body: unknown };

describe("a push in a call that is made again", () => {
    const checked: string[] = [];
    const answered: Response[] = [];
    const supervisor = {
        sendingFor: () => ({ app: "example", shell: "home" }),
        checkOutgoing: (req: { uri: string }) => void checked.push(req.uri),
        pushAnswered: (_req: unknown, response: Response) => void answered.push(response),
    } as unknown as Supervisor;
    let sent: string[];
    let host: { sendRequest(req: unknown): Response };
    const get = { uri: "https://transact.psibase.localhost/common/tapos/head", method: "GET", headers: [] };
    const push = () => ({
        uri: "https://transact.psibase.localhost/push_transaction",
        method: "POST",
        headers: [],
        body: { tag: "bytes", val: new Uint8Array([1, 2, 3]) },
    });

    beforeEach(() => {
        checked.length = 0;
        answered.length = 0;
        sent = [];
        const made = new PluginHost(supervisor);
        let block = 40;
        vi.spyOn(made as unknown as { sendRequestNow: (req: { uri: string; method: string }) => Response }, "sendRequestNow").mockImplementation((req) => {
            sent.push(`${req.method} ${new URL(req.uri).pathname}`);
            return { status: 200, headers: [{ key: "Psibase-Block", value: String(++block) }], body: null };
        });
        host = made as unknown as { sendRequest(req: unknown): Response };
        endQueryRounds();
    });

    it("a query is answered as the first time; the push is sent again, and its reply is the node's", () => {
        // The first round: a query, then the push.
        beginQueryRound(false);
        const head1 = host.sendRequest(get);
        const reply1 = host.sendRequest(push());
        // The call is made again.
        beginQueryRound(true);
        const head2 = host.sendRequest(get);
        const reply2 = host.sendRequest(push());
        endQueryRounds();

        // The query went out once and was replayed; the push went out twice.
        expect(sent).toEqual(["GET /common/tapos/head", "POST /push_transaction", "POST /push_transaction"]);
        expect(head2).toEqual(head1);
        // Each push's reply is its own, from the node.
        expect(reply1.headers[0].value).toBe("42");
        expect(reply2.headers[0].value).toBe("43");
        // And each was handed to the supervisor as it came: the last one is the last round's.
        expect(answered.map((r) => r.headers[0].value)).toEqual(["41", "42", "43"]);
        expect(answered[answered.length - 1]).toBe(reply2);
        // Every request passed the door, replayed or not.
        expect(checked).toHaveLength(4);
    });

    it("a push is not answered from what a query was answered a moment ago either", () => {
        const a = host.sendRequest(push());
        const b = host.sendRequest(push());
        expect(sent).toEqual(["POST /push_transaction", "POST /push_transaction"]);
        expect(a.headers[0].value).not.toBe(b.headers[0].value);
        expect(answered).toHaveLength(2);
    });
});
