// @vitest-environment happy-dom
//
// The page of one pending transaction, and the list that leads to it, over their hooks mocked at their API: what is
// shown, and what the buttons ask.
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { PublishedSchema } from "@shared/lib/action-arguments";
import tokens from "@/lib/fixtures/tokens.schema.json";
import { LONG_ADDRESS_TRANSFER, TRANSFER } from "@/lib/fixtures/transfer";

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
// A proposal whose first action is a packed transfer (lib/fixtures/transfer.ts).
const READABLE = {
    ...DETAILS,
    id: 8,
    actionList: {
        actions: [
            { sender: "prod", service: "tokens", method: "transfer", rawData: TRANSFER },
            { sender: "prod", service: "notes", method: "write", rawData: "0a0b0c" },
            { sender: "prod", service: "tokens", method: "transfer", rawData: "0a0b0c" },
        ],
    },
};
vi.mock("@/hooks/use-staged-transaction", () => ({ useStagedTransaction: (id: number) => ({ data: { details: id === 8 ? READABLE : DETAILS, responses: { nodes: [] } }, error: null, isLoading: false, isError: false }) }));
// What `packages` publishes: the tokens service's schema (as its build writes it) on the page of proposal 8, and none for any other service.
const schemas: Record<string, PublishedSchema> = {};
vi.mock("@/hooks/use-published-schemas", () => ({ usePublishedSchemas: (services: string[]) => Object.fromEntries(services.map((service) => [service, schemas[service] ?? { state: "none" }])) }));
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
    for (const service of Object.keys(schemas)) delete schemas[service];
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
    // THE FAULT: a person asked to accept a proposal could not read what it does: every action's arguments were "N packed bytes, could not be shown".
    it("shows an action's arguments by name and value where its service publishes a schema: accounts by name, a byte string by its length and first bytes", async () => {
        schemas.tokens = { state: "published", text: JSON.stringify(tokens) };
        await show("/pending-transactions/8");
        const [transfer] = all("action-arguments");
        expect(Array.from(transfer.querySelectorAll('[data-testid="argument"]')).map(words)).toEqual([
            "token_id 1",
            'from trustee: alice, beneficiary: alice, kind: 0, tag: 0',
            'to trustee: bob, beneficiary: bob, kind: 0, tag: 0',
            "amount 18446744073709551615",
            "memo rent for December",
            "data 18 bytes: 00112233445566778899aabbccddeeff…",
            "flags 0",
            "terms 0",
        ]);
        expect(words(transfer)).not.toContain("could not be shown");
    });
    it("keeps the packed-bytes words, with the reason as the cell's title, for a service with no schema and for bytes its schema does not read", async () => {
        schemas.tokens = { state: "published", text: JSON.stringify(tokens) };
        await show("/pending-transactions/8");
        const [, noSchema, notATransfer] = all("action-arguments");
        expect(words(noSchema)).toBe("3 packed bytes, could not be shown");
        expect(noSchema.querySelector("[title]")?.getAttribute("title")).toBe("The service publishes no schema, so its arguments cannot be read.");
        expect(words(notATransfer)).toBe("3 packed bytes, could not be shown");
        expect(notATransfer.querySelector("[title]")?.getAttribute("title")).toMatch(/^The arguments do not read as the schema's "transfer": /);
        expect(notATransfer.querySelector('[data-testid="argument"]')).toBeNull();
    });
    it("cuts a long value and shows all of it when Show all is pressed, and cuts it again on Show less", async () => {
        schemas.tokens = { state: "published", text: JSON.stringify(tokens) };
        READABLE.actionList.actions[0].rawData = LONG_ADDRESS_TRANSFER;
        try {
            await show("/pending-transactions/8");
            const to = () => Array.from(all("action-arguments")[0].querySelectorAll<HTMLElement>('[data-testid="argument"]')).find((row) => words(row).startsWith("to "))!;
            // (82 characters: an address of two ten-letter accounts, the largest kind and the largest tag.)
            const whole = "trustee: alice-bank, beneficiary: bob-saving, kind: 255, tag: 18446744073709551615";
            expect(words(to())).toBe(`to ${whole.slice(0, 80)}… Show all`);
            await press(to().querySelector("button"));
            expect(words(to())).toBe(`to ${whole} Show less`);
            await press(to().querySelector("button"));
            expect(words(to())).toBe(`to ${whole.slice(0, 80)}… Show all`);
            // Reading asks nothing of the chain.
            expect(asked).toEqual({ accept: [], reject: [], execute: [], remove: [] });
        } finally {
            READABLE.actionList.actions[0].rawData = TRANSFER;
        }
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
