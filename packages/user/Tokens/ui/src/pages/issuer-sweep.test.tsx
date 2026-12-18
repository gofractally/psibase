// @vitest-environment happy-dom
//
// WHAT THE ISSUER'S PAGE SHOWS AFTER ITS OWN REMOVAL of a cancelled
// token's balances, with nothing else to make it read again
// (gofractally/psibase#2583): the shared query client no longer reads on a
// return to the tab, which was the only thing that corrected this list.
// The page's own section and command run here, on the shared client, over
// a model of what the plugin answers; the window is never focused.
import { QueryClientProvider } from "@tanstack/react-query";
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { TokenInfo, Wallet } from "@/lib/schemas";

import { queryClient } from "@shared/lib/query-client";

import { WalletContext } from "@/hooks/use-wallet";

import { CancelIssuance } from "./issuer";

/** What the chain holds of the cancelled token: who still has a balance. */
const chain: { holders: string[]; asked: string[] } = { holders: [], asked: [] };

// Every call the pages make of the wallet's plugin goes through this one door (lib/plugin.ts, lib/commands.ts).
vi.mock("@psibase/common-lib", () => ({
    account: {
        callAs: async (_user: string, _app: string, method: string, args: { rows?: { trustee: string }[] }) => {
            chain.asked.push(method);
            if (method === "holders") return { holders: chain.holders.map((account) => ({ account, amount: "1", frozen: false })), next: "" };
            if (method === "sweep") {
                const gone = new Set((args.rows ?? []).map((row) => row.trustee));
                chain.holders = chain.holders.filter((account) => !gone.has(account));
                return { block: 0 };
            }
            throw new Error(`not modelled: ${method}`);
        },
    },
    clientPlugin: () => ({ call: async () => null, on: () => () => {} }),
    needsUser: () => false,
}));
vi.mock("@shared/shadcn/ui/sonner", () => ({ toast: { loading: () => 1, success: () => 1, error: () => 1, dismiss: () => {} } }));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
let root: Root | null = null;
const TOKEN = { id: 5, issuer: "alice", cancelled: 1_900_000_000, issuerSeesAll: true } as unknown as TokenInfo;
let changed = 0;
const show = async () => {
    const host = document.createElement("div");
    document.body.append(host);
    root = createRoot(host);
    await act(async () =>
        root!.render(
            <QueryClientProvider client={queryClient}>
                <WalletContext.Provider value={{ user: "alice", wallet: {} as Wallet, status: "live" as never, stamp: "" }}>
                    <CancelIssuance token={TOKEN} user="alice" onChanged={() => void changed++} />
                </WalletContext.Provider>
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
const sweep = () => document.querySelector<HTMLButtonElement>('[data-testid="sweep-holders"]');

beforeEach(() => {
    document.body.innerHTML = "";
    queryClient.clear();
    chain.holders = ["bob", "carol"];
    chain.asked = [];
    changed = 0;
});
afterEach(async () => {
    await act(async () => root?.unmount());
    root = null;
});

describe("removing a cancelled token's balances, the window never focused", () => {
    // THE FAULT: after the removal the button still offered the balances that had just been removed, until the tab was left and come back to.
    it("shows, after the removal, that no balances are listed", async () => {
        await show();
        expect(words(sweep())).toBe("Remove the balances of 2 holders");
        await act(async () => sweep()!.click());
        await settled();
        expect(chain.asked).toContain("sweep");
        expect(words(sweep())).toBe("No balances are listed");
        expect(sweep()!.disabled).toBe(true);
        // (And the issuer's page was told, as before.)
        expect(changed).toBe(1);
    });
});
