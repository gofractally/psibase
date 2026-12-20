import { renderToStaticMarkup } from "react-dom/server";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { WalletContext } from "../hooks/use-wallet";
import type { PendingTransfer, Wallet } from "../lib/schemas";
import { noteTokens } from "../lib/wallet";
import { WAITING_ROUTE, waitingPlace } from "../lib/waiting-place";
import { WaitingPage } from "./waiting";

// THE PLACE OF ONE WAITING TRANSFER (/waiting/<its number>): what a press on
// a notice of the wallet's badge opens. Drawn to markup without a browser,
// a plugin or a chain, from a wallet as the page holds one.
//
// The fault each test was seen to fail with is named above it.

// Every command the page gave the plugin, in order: [method, parameters].
const given: [string, unknown[]][] = [];

vi.mock("@psibase/common-lib", () => ({ account: {}, needsUser: () => false }));
// A command that is given is recorded, and nothing is sent anywhere.
vi.mock("../hooks/use-command", () => ({
    useAccountChanged: () => () => false,
    useCommand: (command: { method: string }) => ({
        isPending: false,
        mutate: (params: unknown[]) => void given.push([command.method, params]),
    }),
}));
// Markup is drawn without effects, and what a page does "by being opened" is
// what its effects do: here an effect of the page's own code runs as it is
// drawn, so one that gave a command would be seen.
vi.mock("react", async (original) => {
    const real = await original<typeof import("react")>();
    const now = (effect: () => unknown) => void effect();
    return { ...real, default: real, useEffect: now, useLayoutEffect: now };
});

const PSI = {
    id: 1,
    precision: 4,
    name: "psi",
    label: "psi",
    issuer: "psi",
    unrecallable: false,
    unfreezable: false,
    approvesHolders: false,
    openToAll: true,
    issuerSeesAll: false,
    keepsHistory: false,
    uncancellable: false,
    proxies: 0,
    mayProxy: 0,
    cancelled: 0,
    issued: "0",
    retired: "0",
    maxIssued: "1",
    icon: "",
};

// A transfer's number is 64 bits (its block's seconds, and a count within):
// past what a JavaScript number holds, so the page holds its digits.
const FROM_BOB = "7730941132810000001";
const FROM_CAROL = "7730941390508000001";
const TO_DAVE = "7730941132810000002";

const transfer = (tag: string, creditor: string, debitor: string, amount: string): PendingTransfer => ({
    tokenId: 1,
    creditor,
    debitor,
    amount,
    memo: "",
    tag,
    frozen: false,
    settling: false,
});

/** alice's wallet: she has accepted psi; two transfers wait for her, one she sent waits for dave. */
const wallet = (pending: PendingTransfer[]): Wallet =>
    ({
        user: "alice",
        block: 42,
        tokens: [PSI],
        balances: [{ tokenId: 1, amount: "100.0000", state: "ask", accepted: true, frozen: false }],
        pending,
        heldForMe: [],
        moreBalances: false,
        morePending: false,
        moreHeld: false,
    }) as unknown as Wallet;

const THREE = [
    transfer(FROM_BOB, "bob", "alice", "2.5000"),
    transfer(TO_DAVE, "alice", "dave", "1.0000"),
    transfer(FROM_CAROL, "carol", "alice", "0.0001"),
];

/** What a person reads of some markup: its text, spaces as one space. */
const words = (markup: string) =>
    markup
        .replace(/<[^>]*>/g, " ")
        .replace(/&#x27;/g, "'")
        .replace(/\s+/g, " ")
        .trim();

/** The wallet's page opened at `address`, signed in as alice. */
const opened = (address: string, pending: PendingTransfer[] = THREE) =>
    renderToStaticMarkup(
        <MemoryRouter initialEntries={[address]}>
            <WalletContext.Provider value={{ user: "alice", wallet: wallet(pending), status: "live" as never }}>
                <Routes>
                    <Route path={WAITING_ROUTE} element={<WaitingPage />} />
                    <Route path="*" element={<p>the wallet's front</p>} />
                </Routes>
            </WalletContext.Provider>
        </MemoryRouter>,
    );

describe("the place of one waiting transfer", () => {
    noteTokens([PSI]);
    beforeEach(() => void (given.length = 0));

    // FAULT SEEN RED: no such route (the address drew the wallet's front).
    it("is /waiting/<the transfer's number>, a place of the page's own", () => {
        expect(waitingPlace(FROM_BOB)).toBe(`/waiting/${FROM_BOB}`);
        expect(words(opened(waitingPlace(FROM_BOB)))).not.toContain("the wallet's front");
    });

    // FAULTS SEEN RED: the place shows every transfer that waits; it shows
    // the first that waits whatever the address names.
    it("shows the transfer it names, with what can be done about it, and no other", () => {
        const bob = opened(waitingPlace(FROM_BOB));
        expect(words(bob)).toContain("bob sent you 2.5000 psi");
        expect(words(bob)).toMatch(/\bAccept\b/);
        expect(words(bob)).toContain("Decline");
        expect(words(bob)).not.toContain("carol");
        expect(words(bob)).not.toContain("dave");
        expect(bob.split('data-testid="waiting"').length - 1).toBe(1);
        // (One transfer: nothing here accepts several.)
        expect(words(bob)).not.toContain("Accept all");

        const carol = opened(waitingPlace(FROM_CAROL));
        expect(words(carol)).toContain("carol sent you 0.0001 psi");
        expect(words(carol)).not.toContain("bob");
        expect(carol.split('data-testid="waiting"').length - 1).toBe(1);
    });

    // FAULT SEEN RED: the place accepts the transfer as it is opened.
    it("gives the plugin no command by being opened", () => {
        opened(waitingPlace(FROM_BOB));
        opened(waitingPlace(TO_DAVE));
        opened("/waiting/12345");
        expect(given).toEqual([]);
    });

    it("shows a transfer the person sent, which they can cancel", () => {
        const dave = opened(waitingPlace(TO_DAVE));
        expect(words(dave)).toContain("You sent dave 1.0000 psi");
        expect(words(dave)).toContain("Cancel");
        expect(words(dave)).not.toContain("bob");
        expect(dave.split('data-testid="waiting"').length - 1).toBe(1);
    });

    // FAULTS SEEN RED: a transfer that is gone draws nothing; it draws the
    // list's first transfer instead.
    it.each([
        ["a number nothing waits under", "/waiting/12345"],
        ["a transfer that was accepted since", waitingPlace(FROM_BOB)],
        ["what is not a number", "/waiting/soon"],
        ["a number written another way", `/waiting/0${FROM_CAROL}`],
        ["no transfer at all", "/waiting/0"],
    ])("says that the transfer no longer waits, and offers the list: %s", (_, address) => {
        const gone = opened(address, [THREE[1], THREE[2]]);
        expect(words(gone)).toContain("This transfer is no longer waiting");
        expect(gone).toContain('href="/history"');
        expect(words(gone)).not.toContain("sent you");
        expect(words(gone)).not.toContain("You sent");
        expect(gone).not.toContain('data-testid="waiting"');
        expect(given).toEqual([]);
    });
});
