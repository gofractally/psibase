// THE NETWORK'S PANEL AS IT IS DRAWN (net-panel.ts): read from what it hands back, with an `el` that makes plain
// records in place of elements.
import { describe, expect, it } from "vitest";

import { NET_CLOSE, type NetPanel, type PanelApp, closeLabel, netPanel } from "./net-panel";

type Made = { tag: string; attrs: Record<string, string>; kids: (Made | string)[] };
const el = ((tag: string, attrs: Record<string, string> = {}, ...kids: (Made | string)[]) => ({ tag, attrs, kids })) as unknown as Parameters<typeof netPanel>[0];
/** An app's mark, as a record that says whose it is. */
const mark = ((app: string, name: string) => ({ tag: "mark", attrs: { of: app, letter: name.charAt(0) }, kids: [] })) as unknown as Parameters<typeof netPanel>[1];

const MAIL: PanelApp = { app: "mail-box1", name: "Letters", about: "Letters to people on this network." };
const FORUM: PanelApp = { app: "forum-hub2", name: "Meeting Hall", about: "Topics and replies." };
const WALLET: PanelApp = { app: "wallet-app3", name: "Purse", about: "" };
const WEBSITE = { label: "Lab website", href: "https://www.lab.example/" };

const drawn = (panel: Partial<NetPanel> = {}) => netPanel(el, mark, { narrow: false, first: [], open: [], front: undefined, website: WEBSITE, ...panel }) as unknown as (Made | string)[];
/** Every record under `nodes`, itself included, in the document's order. */
const all = (nodes: (Made | string)[]): Made[] => nodes.flatMap((node) => (typeof node === "string" ? [] : [node, ...all(node.kids)]));
const text = (node: Made | string): string => (typeof node === "string" ? node : node.kids.map(text).join(""));
const cls = (node: Made) => (node.attrs.class ?? "").split(" ");
/** The presses that bring an app to the front, and the closes, in the document's order. */
const opens = (nodes: (Made | string)[]) => all(nodes).filter((node) => node.attrs["data-open"] !== undefined);
const closes = (nodes: (Made | string)[]) => all(nodes).filter((node) => node.attrs[NET_CLOSE] !== undefined);
const home = (nodes: (Made | string)[]) => all(nodes).filter((node) => node.attrs["data-do"] === "desktop");

for (const narrow of [false, true]) {
    const at = narrow ? "on a phone" : "wide";
    describe(`the open apps, ${at}`, () => {
        it("each open app is drawn once, in the order given", () => {
            expect(opens(drawn({ narrow, open: [WALLET, MAIL, FORUM], front: WALLET.app })).map((node) => node.attrs["data-open"])).toEqual([WALLET.app, MAIL.app, FORUM.app]);
        });
        it("an app is its own mark and then its name, as the dock says them", () => {
            const rows = opens(drawn({ narrow, open: [MAIL, FORUM] }));
            expect(rows.map((row) => row.tag)).toEqual(["button", "button"]);
            expect(rows.map((row) => row.kids[0])).toEqual([
                { tag: "mark", attrs: { of: MAIL.app, letter: "L" }, kids: [] },
                { tag: "mark", attrs: { of: FORUM.app, letter: "M" }, kids: [] },
            ]);
            expect(rows.map((row) => row.kids.slice(1).map(text))).toEqual([["Letters"], ["Meeting Hall"]]);
        });
        it("EVERY OPEN APP HAS ITS CLOSE, a button of its own after the app's, named for the app", () => {
            const nodes = drawn({ narrow, open: [MAIL, FORUM] });
            expect(closes(nodes).map((node) => [node.tag, node.attrs.type, node.attrs[NET_CLOSE], node.attrs["aria-label"]])).toEqual([
                ["button", "button", MAIL.app, "Close Letters"],
                ["button", "button", FORUM.app, "Close Meeting Hall"],
            ]);
            // (Beside the app's own button, never inside it: each pair is the two children of one box.)
            const boxes = all(nodes).filter((node) => node.kids.some((kid) => typeof kid !== "string" && kid.attrs[NET_CLOSE] !== undefined));
            expect(boxes.map((box) => box.kids.map((kid) => (typeof kid === "string" ? kid : (kid.attrs["data-open"] ?? `close ${kid.attrs[NET_CLOSE]}`))))).toEqual([
                [MAIL.app, `close ${MAIL.app}`],
                [FORUM.app, `close ${FORUM.app}`],
            ]);
        });
        it("the close is drawn as a ×, which is not what it is called", () => {
            const [close] = closes(drawn({ narrow, open: [MAIL] }));
            expect(text(close)).toBe("×");
            expect(all(close.kids).map((kid) => kid.attrs["aria-hidden"])).toEqual(["true"]);
            expect(closeLabel("Letters")).toBe("Close Letters");
        });
        it("THE APP IN FRONT IS MARKED, and no other; Home is not", () => {
            const nodes = drawn({ narrow, open: [FORUM, MAIL, WALLET], front: FORUM.app });
            expect(opens(nodes).map((node) => [cls(node).includes("on"), node.attrs["aria-current"]])).toEqual([[true, "true"], [false, undefined], [false, undefined]]);
            expect(home(nodes).map((node) => cls(node).includes("on"))).toEqual([false]);
        });
        it("with the dock's own page in front, Home is marked and no app is", () => {
            const nodes = drawn({ narrow, open: [FORUM, MAIL], front: undefined });
            expect(opens(nodes).map((node) => cls(node).includes("on") || node.attrs["aria-current"] !== undefined)).toEqual([false, false]);
            expect(home(nodes).map((node) => cls(node).includes("on"))).toEqual([true]);
        });
        it("WITH NO APP OPEN that part is not there: Home, the store, a rule and the website, and not a word more", () => {
            const nodes = drawn({ narrow });
            expect(nodes.map((node) => (typeof node === "string" ? node : `${node.tag}${node.attrs.id ? `#${node.attrs.id}` : ""}.${cls(node).join(".")}`))).toEqual(["button.item.on", "button#net-store.item", "div.rule", "a#net-website.item.dim"]);
            expect(nodes.map(text)).toEqual(["⌂Home", "＋Get more apps", "", "Lab website"]);
            expect(all(nodes).filter((node) => node.attrs.id === "net-open" || node.tag === "p")).toEqual([]);
        });
        it("Home, the store and the website are there with apps open too, each once, the website last", () => {
            const nodes = drawn({ narrow, open: [MAIL] });
            expect(home(nodes)).toHaveLength(1);
            expect(all(nodes).filter((node) => node.attrs["data-do"] === "net-store").map((node) => [node.tag, node.attrs.id, text(node)])).toEqual([["button", "net-store", "＋Get more apps"]]);
            expect(nodes.at(-1)).toEqual({ tag: "a", attrs: { class: "item dim", id: "net-website", href: WEBSITE.href, target: "_top" }, kids: ["Lab website"] });
        });
        it("the rows of the installed app come before everything else", () => {
            const offer = { tag: "button", attrs: { id: "pwa-improve" }, kids: ["Improve your experience"] } as unknown as Node;
            const nodes = drawn({ narrow, open: [MAIL], first: [offer] });
            expect(nodes[0]).toBe(offer);
        });
    });
}

describe("the two layouts", () => {
    it("wide: the open apps are a list of rows, then a rule, then Home's row", () => {
        const nodes = drawn({ open: [MAIL, FORUM], front: MAIL.app });
        const list = nodes[0] as Made;
        expect([list.tag, list.attrs.class, list.attrs.id]).toEqual(["div", "rows", "net-open"]);
        expect(list.kids.map((row) => cls(row as Made))).toEqual([["open-row"], ["open-row"]]);
        expect(opens([list]).map((node) => cls(node)[0])).toEqual(["item", "item"]);
        expect([(nodes[1] as Made).attrs.class, (nodes[2] as Made).attrs["data-do"], cls(nodes[2] as Made)[0]]).toEqual(["rule", "desktop", "item"]);
    });
    it("a phone: a grid, Home its first cell, then a cell for each open app with its close", () => {
        const nodes = drawn({ narrow: true, open: [MAIL, FORUM], front: MAIL.app });
        const grid = nodes[0] as Made;
        expect([grid.tag, grid.attrs.class, grid.attrs.id]).toEqual(["div", "grid", "net-open"]);
        expect(grid.kids.map((kid) => (kid as Made).attrs["data-do"] ?? cls(kid as Made).join("."))).toEqual(["desktop", "open-cell", "open-cell"]);
        expect(cls(grid.kids[0] as Made)[0]).toBe("cell");
        expect(opens([grid]).map((node) => cls(node)[0])).toEqual(["cell", "cell"]);
        expect(closes([grid])).toHaveLength(2);
        // (Home stands in the grid there, and has no second row under it.)
        expect(home(nodes)).toHaveLength(1);
    });
});
