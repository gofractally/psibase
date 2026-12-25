// THE SHEET OF THE QUESTION ABOUT A LIST OF SERVERS AS IT IS DRAWN (hosts-list.tsx), read from the markup React makes
// of it when it first appears. What a press and a key do on it is walked in a browser (e2e/hosts-list-mock.mjs); the
// words are held by approvals.test.ts.
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";

import { hostListAsked } from "./approvals";
import { HostsSheet } from "./hosts-list";

const here = { host: "home.psinet.example" };
const rows = [
    { kind: "contact" as const, host: "eth.example.org", claimants: [] },
    { kind: "contact" as const, host: "beacon.example.com:8443", claimants: ["otherhost"] },
    { kind: "contact" as const, host: "1rpc.example", claimants: [] },
];
const html = (of = rows) => renderToStaticMarkup(createElement(HostsSheet, { asked: hostListAsked({ app: "wallet", rows: of }, { listed: "Pocket <b>Wallet</b>", where: here, network: "Psibase" }), mark: { label: "Pocket Wallet" }, answer: () => undefined, under: () => undefined }));
/** The markup of the element with this id, its own tag with it. */
const piece = (markup: string, id: string) => new RegExp(`<([a-z]+)[^>]* id="${id}"[^>]*>.*?</\\1>`).exec(markup)?.[0] ?? "";
const count = (markup: string, part: string) => markup.split(part).length - 1;

describe("the question about a list of servers, as it is drawn", () => {
    it("the question itself is the title bar's, and names the sheet", () => {
        const drawn = html();
        expect(piece(drawn, "hosts-ask-title")).toBe('<b id="hosts-ask-title">Let @wallet (&quot;Pocket &lt;b&gt;Wallet&lt;/b&gt;&quot;) contact these servers?</b>');
        expect(drawn.startsWith('<section id="hosts-ask" role="dialog" aria-modal="true" aria-labelledby="hosts-ask-title" aria-describedby="hosts-ask-means"><header tabindex="-1">')).toBe(true);
    });
    it("A ROW FOR EACH HOST, in order: one tick, ON AT FIRST, with the host and what is known of it in the tick's own label", () => {
        expect(piece(html(), "hosts-ask-rows")).toBe(
            '<ul id="hosts-ask-rows">' +
                '<li><label class="hosts-row"><input type="checkbox" checked=""/><span class="hosts-host">eth.example.org</span><small class="hosts-known">Nobody here vouches for it.</small></label></li>' +
                '<li><label class="hosts-row"><input type="checkbox" checked=""/><span class="hosts-host">beacon.example.com:8443</span><small class="hosts-known">beacon.example.com is registered as a host by otherhost.</small></label></li>' +
                '<li><label class="hosts-row"><input type="checkbox" checked=""/><span class="hosts-host">1rpc.example</span><small class="hosts-known">Nobody here vouches for it.</small></label></li>' +
                "</ul>",
        );
    });
    it("the line for all stands over the rows, what allowing means under them, and the two answers last", () => {
        const drawn = html();
        const at = ["hosts-ask-outside", "hosts-ask-rows", "hosts-ask-means", "hosts-ask-allow", "hosts-ask-deny"].map((id) => drawn.indexOf(` id="${id}"`));
        expect([at.every((where) => where > 0), [...at].sort((a, b) => a - b)]).toEqual([true, at]);
    });
    it("ONE PRIMARY ACTION, \"Allow\", on while a row is ticked and with no reason beside it; and \"Don't allow\"", () => {
        const drawn = html();
        expect(count(drawn, 'class="press"')).toBe(1);
        expect([piece(drawn, "hosts-ask-allow"), piece(drawn, "hosts-ask-deny"), piece(drawn, "hosts-ask-why")]).toEqual(['<button id="hosts-ask-allow" class="press" type="button">Allow</button>', '<button id="hosts-ask-deny" class="press quiet" type="button">Don&#x27;t allow</button>', ""]);
    });
    it("its close is a press of its own in the title bar, named", () => {
        expect(piece(html(), "hosts-ask-x")).toBe('<button id="hosts-ask-x" class="ask-x" type="button" aria-label="Close">×</button>');
    });
    it("a list that has no line for all draws none", () => {
        const mixed = html([{ kind: "contact", host: "rpc.psinet.example", claimants: ["hosting-co1"] }, rows[0]]);
        expect([piece(mixed, "hosts-ask-outside"), count(mixed, "Outside Psibase. ")]).toEqual(["", 1]);
    });
});
