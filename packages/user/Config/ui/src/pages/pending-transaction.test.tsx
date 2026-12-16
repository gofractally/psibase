// @vitest-environment happy-dom
//
// The page of one pending transaction, and the list that leads to it, over their hooks mocked at their API: what is
// shown, and what the buttons ask.
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { PendingTransaction } from "./pending-transaction";
import { PendingTransactions } from "./pending-transactions";

const asked: { accept: unknown[]; reject: unknown[]; execute: unknown[]; remove: unknown[] } = { accept: [], reject: [], execute: [], remove: [] };
const DETAILS = {
    id: 7,
    proposeDate: "2026-12-15T12:00:00Z",
    proposer: "mallory",
    txid: "ab".repeat(32),
    autoExec: true,
    actionList: {
        actions: [
            { sender: "prod", service: "tokens", method: "transfer", rawData: "0a0b0c" },
            { sender: "prod", service: "set-code", method: "init", rawData: "" },
        ],
    },
};
vi.mock("@/hooks/use-staged-transaction", () => ({ useStagedTransaction: () => ({ data: { details: DETAILS, responses: { nodes: [] } }, error: null, isLoading: false, isError: false }) }));
vi.mock("@/hooks/use-staged-transactions", () => ({ useStagedTransactions: () => ({ data: [{ id: 7, proposer: "mallory", txid: "ab".repeat(32), proposeDate: "2026-12-15T12:00:00Z" }], error: null, isLoading: false }) }));
vi.mock("@/hooks/use-accept-staged", () => ({ useAcceptStaged: () => ({ mutateAsync: (args: unknown) => void asked.accept.push(args), isPending: false }) }));
vi.mock("@/hooks/use-reject-staged", () => ({ useRejectStaged: () => ({ mutateAsync: (args: unknown) => void asked.reject.push(args), isPending: false }) }));
vi.mock("@/hooks/use-execute-staged", () => ({ useExecuteStaged: () => ({ mutateAsync: (args: unknown) => void asked.execute.push(args), isPending: false }) }));
vi.mock("@/hooks/use-remove-staged", () => ({ useRemoveStaged: () => ({ mutateAsync: (args: unknown) => void asked.remove.push(args), isPending: false }) }));
vi.mock("@/hooks/use-tx-history", () => ({ useTxHistory: () => ({ data: [] }) }));
vi.mock("@shared/hooks/use-chain-id", () => ({ useChainId: () => ({ data: undefined }) }));
vi.mock("@shared/hooks/use-current-user", () => ({ useCurrentUser: () => ({ data: "alice" }) }));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
let root: Root | null = null;
const show = async (entry: string | { pathname: string; state: unknown }) => {
    const host = document.createElement("div");
    document.body.append(host);
    root = createRoot(host);
    await act(async () =>
        root!.render(
            <MemoryRouter initialEntries={[entry]}>
                <Routes>
                    <Route path="/pending-transactions" element={<PendingTransactions />} />
                    <Route path="/pending-transactions/:id" element={<PendingTransaction />} />
                </Routes>
            </MemoryRouter>,
        ),
    );
};
const words = (el: Element | null) => (el?.textContent ?? "").replace(/\s+/g, " ").trim();
const one = (testid: string) => document.querySelector<HTMLElement>(`[data-testid="${testid}"]`);
const all = (testid: string) => Array.from(document.querySelectorAll<HTMLElement>(`[data-testid="${testid}"]`));
const button = (name: string) => Array.from(document.querySelectorAll("button")).find((b) => words(b) === name) ?? null;
const press = async (el: Element | null) => {
    expect(el).toBeTruthy();
    await act(async () => { (el as HTMLElement).click(); });
};

beforeEach(() => {
    document.body.innerHTML = "";
    for (const list of Object.values(asked)) list.length = 0;
});
afterEach(async () => {
    await act(async () => root?.unmount());
    root = null;
});

describe("a pending transaction's page", () => {
    // THE FAULT: opened by its address, the page offered Accept on a transaction the address chose, and said nothing of it.
    it("OPENED BY ITS ADDRESS says, above the buttons, that a link brought the person there; nothing is asked until a button is pressed", async () => {
        await show("/pending-transactions/7");
        expect(words(one("arrived-by-link"))).toBe("A link brought you to this transaction. Read it before you accept.");
        // Above the buttons: it comes before Accept in the page.
        const accept = button("Accept")!;
        expect(one("arrived-by-link")!.compareDocumentPosition(accept) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
        expect(asked).toEqual({ accept: [], reject: [], execute: [], remove: [] });
        await press(accept);
        expect(asked).toEqual({ accept: [[7]], reject: [], execute: [], remove: [] });
    });
    // THE FAULT: an action was shown by its sender, service and method only: what it carries was not on the page.
    it("shows, for each action, its arguments as far as the page can: how many packed bytes, and that they could not be shown", async () => {
        await show("/pending-transactions/7");
        expect(all("action-arguments").map(words)).toEqual(["3 packed bytes, could not be shown", "None"]);
        expect(words(document.body)).toContain("Arguments");
    });
    it("REACHED FROM THE LIST'S OWN PRESS does not say a link brought the person; the arguments are shown the same", async () => {
        await show("/pending-transactions");
        await press(button("Open"));
        expect(words(document.body)).toContain("ab".repeat(32));
        expect(one("arrived-by-link")).toBeNull();
        expect(all("action-arguments")).toHaveLength(2);
    });
    it("an address that carries the list's mark in its query or fragment is still a link: only the router's state is asked", async () => {
        await show("/pending-transactions/7?fromList=true#fromList");
        expect(one("arrived-by-link")).toBeTruthy();
    });
});
