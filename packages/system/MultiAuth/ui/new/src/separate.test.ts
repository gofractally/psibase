// "A separate account" (separate.ts) with the dummy hooks, drawn in happy-dom: what it says differs from an account
// the person owns, what it shows of the network's fee, and where its one action leads.
import { beforeEach, describe, expect, it } from "vitest";

import type { Amount, Live, Token } from "./hooks";
import { makeDummy } from "./hooks-dummy";
import { notAPersonsWord, wordsDrawn } from "./plain-words";
import { type SeparateHooks, mountSeparate } from "./separate";

const ME = "alice1";
const PSI: Token = { name: "psi", coin: "data:image/svg+xml,%3Csvg%20xmlns%3D%22http%3A%2F%2Fwww.w3.org%2F2000%2Fsvg%22%2F%3E" };
const psi = (amount: number, precision = 4): Amount => ({ units: Math.round(amount * 10 ** precision), precision, token: PSI });
/** Where the other page is, as the hooks say it. */
const THERE = "https://invite.example/?for=me";

/** The view as `user` sees it, with what the network takes (`fee`; null: the hooks cannot be told it). */
const open = (fee: Amount | null = psi(1.5), user = ME) => {
    const root = document.createElement("main");
    document.body.replaceChildren(root);
    const hooks = makeDummy({ user, accounts: [user], separate: { href: THERE, ...(fee ? { fee } : {}) } });
    const way = hooks.making?.separate;
    if (!way) throw new Error("the dummy has no second way");
    const mounted = mountSeparate(root, { session: hooks.session, making: { separate: way } }, { form: "#new" });
    const q = <T extends HTMLElement = HTMLElement>(selector: string) => root.querySelector<T>(selector);
    return { root, hooks, way, mounted, q };
};

beforeEach(() => document.body.replaceChildren());

describe("a separate account", () => {
    it("says what differs from an account the person owns in three lines, each with its own drawing, and names the account they are in", () => {
        const facts = (root: HTMLElement) => [...root.querySelectorAll<HTMLElement>("#separate-facts li")].map((fact) => [fact.dataset.fact, fact.textContent]);
        const page = open();
        expect.soft(page.q("h1")!.textContent).toBe("A separate account");
        expect.soft(facts(page.root)).toEqual([
            ["passkey", "Its own passkey"],
            ["signs-in", "Signs in by itself"],
            ["apart", "@alice1 cannot act for it"],
        ]);
        const drawings = [...page.root.querySelectorAll("#separate-facts li svg path")].map((drawing) => drawing.getAttribute("d") ?? "");
        expect.soft(drawings.every(Boolean) && new Set(drawings).size).toBe(3);
        // (Whoever is signed in: the line is of their account.)
        expect.soft(facts(open(psi(1.5), "bob2").root)[2]).toEqual(["apart", "@bob2 cannot act for it"]);
    });

    it("shows what the network takes as the hooks say it: the figure, the token by its coin and its name, and that what the account is given comes on top", () => {
        const page = open(psi(1234.5));
        expect.soft([...page.q("#separate-cost")!.children].map((part) => part.textContent)).toEqual(["Network fee", "1,234.5 psi"]);
        expect.soft([page.q("#separate-fee")!.getAttribute("aria-busy"), page.root.querySelectorAll("#separate-fee img.coin").length]).toEqual(["false", 1]);
        expect.soft(page.q("#separate .plus")!.textContent).toBe("Plus the fuel and gift you give it.");
    });

    it("waits while the fee is not answered, says that it is not available where it could not be read, and draws an answer in place: the person's place is kept", () => {
        const root = document.createElement("main");
        document.body.replaceChildren(root);
        let answer = (_item: Live<Amount>) => {};
        let stopped = 0;
        const hooks: SeparateHooks = {
            session: () => ({ ready: true, user: ME }),
            making: {
                separate: {
                    href: THERE,
                    watchFee: (onItem) => {
                        answer = onItem;
                        onItem({ pending: true, followed: false });
                        return () => void stopped++;
                    },
                },
            },
        };
        const mounted = mountSeparate(root, hooks, { form: "#new" });
        const fee = root.querySelector<HTMLElement>("#separate-fee")!;
        expect.soft([fee.textContent, fee.getAttribute("aria-busy")]).toEqual(["…", "true"]);
        answer({ pending: false, followed: false, error: "The network did not answer." });
        // (Never a fee of nothing, and never no line.)
        expect.soft([fee.textContent, fee.getAttribute("aria-busy")]).toEqual(["Not available", "false"]);
        const on = root.querySelector<HTMLElement>("#continue")!;
        on.focus();
        answer({ pending: false, followed: true, data: psi(2) });
        expect.soft([fee.textContent, fee.getAttribute("aria-busy")]).toEqual(["2 psi", "false"]);
        expect.soft([document.activeElement, root.querySelector("#continue")]).toEqual([on, on]);
        // (An answer that cannot be read after one that could: what was read stays.)
        answer({ pending: false, followed: false, error: "The network did not answer." });
        expect.soft(fee.textContent).toBe("2 psi");
        expect.soft(stopped).toBe(0);
        mounted.stop();
        expect.soft(stopped).toBe(1);
    });

    it("draws nothing of what it costs where the hooks cannot be told it, and still leads on", () => {
        const page = open(null);
        expect.soft([page.q("#separate-cost"), page.q("#separate-fee"), page.q("#separate .plus")]).toEqual([null, null, null]);
        expect.soft(page.q("#continue")!.getAttribute("href")).toBe(THERE);
    });

    it("has one action, a link to the other page's own address, and the way back to the form: no form of its own, and no field", () => {
        const page = open();
        const actions = [...page.root.querySelectorAll<HTMLElement>(".primary")];
        expect.soft(actions.map((one) => [one.tagName, one.id, one.textContent, one.getAttribute("href")])).toEqual([["A", "continue", "Continue", THERE]]);
        expect.soft([page.q("#back")!.textContent, page.q("#back")!.getAttribute("href")]).toEqual(["‹ New account", "#new"]);
        expect.soft(page.root.querySelectorAll("form, input, select, textarea, button").length).toBe(0);
    });

    it("watches the fee while it is up, and no longer", () => {
        const page = open();
        expect.soft(page.hooks.watching()).toBe(1);
        page.mounted.stop();
        expect.soft(page.hooks.watching()).toBe(0);
    });

    it("says it in a person's own words", () => {
        const page = open();
        expect.soft(wordsDrawn(page.root).split("\n").length).toBeGreaterThan(7);
        expect.soft(notAPersonsWord(wordsDrawn(page.root))).toBe("");
    });
});
