// What the page's tests share: the page's own markup (../index.html), a page mounted in a piece of the document of
// its own (so that two can be open at once) and pressed as a person presses it, and the bytes the plugin's own test
// wrote (fixtures/, kept by ../../client-plugin/tests/page_queries.rs).
import fs from "node:fs";
import path from "node:path";

import type { NftHooks } from "./hooks";
import { mount } from "./page";

const MARKUP = fs.readFileSync(path.resolve(__dirname, "../index.html"), "utf8");
const BODY = MARKUP.slice(MARKUP.indexOf("<body>") + 6, MARKUP.indexOf("</body>")).replace(/<script[\s\S]*?<\/script>/g, "");

export const fixture = (name: string) => new Uint8Array(fs.readFileSync(path.resolve(__dirname, "fixtures", `${name}.bin`)));

const text = (node: Element | null | undefined) => (node?.textContent ?? "").replace(/\s+/g, " ").trim();
/** Drawn: neither it nor anything it is in is hidden. */
const seen = (node: Element | null | undefined): node is HTMLElement => !!node && !node.closest("[hidden]");

/** A row of a list, as a person reads and presses it. */
const rowOf = (row: HTMLElement) => ({
    row,
    /** Its words, without its buttons' and without what is typed. */
    words: text(row.querySelector(".what")),
    /** The buttons it offers, by their words. */
    buttons: [...row.querySelectorAll<HTMLButtonElement>("button")].filter((b) => !b.classList.contains("info")).map((b) => text(b)),
    at: <T extends HTMLElement = HTMLElement>(testid: string) => row.querySelector<T>(`[data-testid="${testid}"]`),
    /** What the plugin said beside it; "": nothing. */
    said: text(row.querySelector('[data-testid="said"]')),
});

/** A page: its own piece of the document. */
export const page = (hooks: NftHooks) => {
    const root = document.createElement("div");
    root.innerHTML = BODY;
    document.body.append(root);
    const mounted = mount(root, hooks);
    const at = <T extends HTMLElement = HTMLElement>(testid: string) => root.querySelector<T>(`[data-testid="${testid}"]`)!;
    const all = (testid: string) => [...root.querySelectorAll<HTMLElement>(`[data-testid="${testid}"]`)];
    const rows = (testid: string) => all(testid).filter(seen).map(rowOf);
    const pressed = (target: HTMLElement | null | undefined, what: string) => {
        if (!target) throw new Error(`nothing to press: ${what}`);
        if ((target as HTMLButtonElement).disabled || !seen(target)) throw new Error(`not to be pressed: ${what}`);
        target.click();
    };
    return {
        root,
        stop: mounted.stop,
        at,
        all,
        /** Whether it is drawn. */
        seen: (testid: string) => seen(root.querySelector(`[data-testid="${testid}"]`)),
        /** Its words where it is drawn; "" where it is not. */
        words: (testid: string) => (seen(root.querySelector(`[data-testid="${testid}"]`)) ? text(at(testid)) : ""),
        owned: () => rows("owned-row"),
        incoming: () => rows("incoming-row"),
        issuers: () => rows("issuer-row"),
        /** The row of the NFT `id` under Yours (or, `offered`, under Offered to you). */
        nft: (id: number, offered = false) => {
            const row = rows(offered ? "incoming-row" : "owned-row").find((r) => r.row.dataset.id === String(id));
            if (!row) throw new Error(`no row of #${id}`);
            return row;
        },
        type: (testid: string, typed: string) => {
            const field = at<HTMLInputElement>(testid);
            if (!field || field.disabled || !seen(field)) throw new Error(`not to be typed in: ${testid}`);
            field.value = typed;
            field.dispatchEvent(new Event("input", { bubbles: true }));
        },
        value: (testid: string) => at<HTMLInputElement>(testid).value,
        /** Presses the first thing of that name on the page, or in `within`. */
        press: (testid: string, within?: HTMLElement) => pressed((within ?? root).querySelector<HTMLElement>(`[data-testid="${testid}"]`), testid),
        can: (testid: string, within?: HTMLElement) => {
            const target = (within ?? root).querySelector<HTMLButtonElement>(`[data-testid="${testid}"]`);
            return !!target && !target.disabled && seen(target);
        },
        /** Sends the form the field or button `testid` is in, as Enter does. */
        submit: (testid: string) => at(testid).closest("form")!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true })),
        /** Every account name drawn as one, in the order of the page: what it says and the account it is of. */
        names: () => [...root.querySelectorAll<HTMLElement>(".acct")].filter(seen).map((name) => [text(name), name.dataset.account ?? ""]),
    };
};

/** Lets what was asked for settle (promises), without any timer. */
export const settled = async () => {
    for (let i = 0; i < 8; i++) await Promise.resolve();
};
