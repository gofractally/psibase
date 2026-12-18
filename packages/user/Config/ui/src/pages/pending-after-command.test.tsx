// @vitest-environment happy-dom
//
// WHAT THE PAGES SHOW AFTER THEIR OWN COMMAND, with nothing else to make
// them read again (gofractally/psibase#2583): the shared query client no
// longer reads on a return to the tab or because a page mounted, so a
// command must say what it changed. The pages' own hooks run here, on the
// shared client, over a model of what the chain holds; the window is never
// focused and nothing waits on a clock.
import { QueryClientProvider } from "@tanstack/react-query";
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { queryClient } from "@shared/lib/query-client";

import { PendingTransaction } from "./pending-transaction";
import { PendingTransactions } from "./pending-transactions";

/** What the chain holds: the proposals, and who answered each. */
type Proposal = { id: number; proposer: string; responses: { account: string; accepted: boolean }[] };
const chain: { proposals: Proposal[]; reads: number } = { proposals: [], reads: 0 };
const TXID = "ab".repeat(32);
const details = (p: Proposal) => ({
    id: p.id,
    proposeDate: "2026-12-15T12:00:00Z",
    proposer: p.proposer,
    txid: TXID,
    autoExec: false,
    actionList: { actions: [{ sender: "prod", service: "notes", method: "write", rawData: "" }] },
});

vi.mock("@/lib/get-staged-tx", () => ({
    getStagedTx: async (id: number) => {
        chain.reads++;
        const found = chain.proposals.find((p) => p.id === id);
        return { details: found ? details(found) : null, responses: { nodes: found ? [...found.responses] : [] } };
    },
}));
// The list of proposals and a proposal's history are asked through this one door.
vi.mock("@shared/lib/graphql/graphql-auth", () => ({
    graphqlAuth: async (_call: unknown, query: string) => {
        chain.reads++;
        if (query.includes("getStaged")) return { getStaged: { nodes: chain.proposals.map((p) => { const d = details(p); return { id: d.id, txid: d.txid, proposer: d.proposer, proposeDate: d.proposeDate }; }) } };
        if (query.includes("txidHistory")) return { txidHistory: { nodes: [] } };
        throw new Error(`not modelled: ${query}`);
    },
}));
// The commands: each changes what the chain holds, as the service would.
vi.mock("@shared/lib/supervisor", () => ({
    supervisor: {
        functionCall: async ({ intf, method, params }: { intf: string; method: string; params: number[] }) => {
            if (intf !== "staged") throw new Error(`not modelled: ${intf}.${method}`);
            const at = chain.proposals.findIndex((p) => p.id === params[0]);
            if (method === "accept") chain.proposals[at].responses.push({ account: "alice", accepted: true });
            else if (method === "reject") chain.proposals[at].responses.push({ account: "alice", accepted: false });
            else if (method === "remove" || method === "execute") chain.proposals.splice(at, 1);
            else throw new Error(`not modelled: ${method}`);
        },
    },
}));
vi.mock("@/hooks/use-published-schemas", () => ({ usePublishedSchemas: (services: string[]) => Object.fromEntries(services.map((service) => [service, { state: "none" }])) }));
vi.mock("@shared/hooks/use-chain-id", () => ({ useChainId: () => ({ data: undefined }) }));
vi.mock("@shared/hooks/use-current-user", () => ({ useCurrentUser: () => ({ data: "alice" }), getCurrentUser: () => "alice" }));
vi.mock("@shared/shadcn/ui/sonner", () => ({ toast: { loading: () => 1, success: () => 1, error: () => 1 } }));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
let root: Root | null = null;
const show = async (entries: string[]) => {
    const host = document.createElement("div");
    document.body.append(host);
    root = createRoot(host);
    await act(async () =>
        root!.render(
            <QueryClientProvider client={queryClient}>
                <MemoryRouter initialEntries={entries} initialIndex={entries.length - 1}>
                    <Routes>
                        <Route path="/pending-transactions" element={<PendingTransactions />} />
                        <Route path="/pending-transactions/:id" element={<PendingTransaction />} />
                    </Routes>
                </MemoryRouter>
            </QueryClientProvider>,
        ),
    );
    await settled();
};
/** Lets what was asked be answered and drawn (no read here waits on a timer). */
const settled = async () => {
    for (let i = 0; i < 5; i++) await act(async () => { await new Promise((done) => setTimeout(done, 0)); });
};
const words = (el: Element | null) => (el?.textContent ?? "").replace(/\s+/g, " ").trim();
const button = (name: string) => Array.from(document.querySelectorAll("button")).find((b) => words(b) === name) ?? null;
const press = async (el: Element | null) => {
    expect(el).toBeTruthy();
    await act(async () => { (el as HTMLElement).click(); });
    await settled();
};
/** The Yes, No rows of the page's table of answers. */
const answers = () => Array.from(document.querySelectorAll("tbody tr")).map(words).filter((row) => /(Yes|No)$/.test(row));

beforeEach(() => {
    document.body.innerHTML = "";
    queryClient.clear();
    chain.reads = 0;
    chain.proposals = [{ id: 7, proposer: "alice", responses: [] }];
});
afterEach(async () => {
    await act(async () => root?.unmount());
    root = null;
});

describe("a pending transaction's pages after their own commands, the window never focused", () => {
    // THE FAULT: Accept changed the chain and the page went on showing no answer until the tab was left and come back to.
    it("ACCEPT: the page shows the account's Yes", async () => {
        await show(["/pending-transactions/7"]);
        expect(answers()).toEqual([]);
        await press(button("Accept"));
        expect(answers()).toEqual(["aliceYes"]);
    });
    it("REJECT: the page shows the account's No", async () => {
        await show(["/pending-transactions/7"]);
        await press(button("Reject"));
        expect(answers()).toEqual(["aliceNo"]);
    });
    // THE FAULT: the list, read before the proposal was opened, was shown again as it had been read: with the proposal that had just run.
    it("EXECUTE: the list it returns to no longer has the proposal", async () => {
        await show(["/pending-transactions"]);
        expect(words(document.body)).toContain("#7");
        await press(button("Open"));
        await press(button("Execute"));
        expect(words(document.body)).toContain("No pending transactions.");
        expect(words(document.body)).not.toContain("#7");
    });
    it("REMOVE: the list it returns to no longer has the proposal", async () => {
        await show(["/pending-transactions"]);
        await press(button("Open"));
        // (The proposer's own button has no words: it is the one after Execute.)
        const remove = Array.from(document.querySelectorAll("button")).find((b) => words(b) === "" && !b.disabled) ?? null;
        await press(remove);
        expect(words(document.body)).toContain("No pending transactions.");
    });
    // The other half of the rule: what was read is not read again because a page was shown again.
    it("the list shown a second time is not read a second time", async () => {
        await show(["/pending-transactions"]);
        const read = chain.reads;
        expect(read).toBeGreaterThan(0);
        await act(async () => root?.unmount());
        await show(["/pending-transactions"]);
        expect(chain.reads).toBe(read);
        expect(words(document.body)).toContain("#7");
    });
});
