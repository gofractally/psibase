// What a person sees of who bills on the two configuration tabs, drawn: the
// parts of src/configuration/billing-parts.tsx, as the markup a first draw
// gives (by the page's own bundler: no browser). A tab itself is not drawn
// here, since it asks the node; that each tab hands these parts what its
// hook read, the error among it, is read from the tab's source.
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { after, before, test } from "node:test";
import { fileURLToPath } from "node:url";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { createServer } from "vite";

const ui = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
const packages = path.resolve(ui, "../../..");
const source = (file) => readFileSync(path.join(ui, file), "utf8");
let server;
let parts;

before(async () => {
    server = await createServer({
        root: ui,
        configFile: false,
        logLevel: "error",
        appType: "custom",
        cacheDir: path.join(os.tmpdir(), "x-admin-billing-shown-test"),
        server: { middlewareMode: true, hmr: false, watch: null, ws: false },
        optimizeDeps: { noDiscovery: true, include: [] },
        esbuild: { jsx: "automatic" },
        resolve: {
            alias: [
                { find: /^@\//, replacement: `${ui}/src/` },
                { find: /^@shared\//, replacement: `${packages}/shared-ui/` },
            ],
        },
    });
    parts = await server.ssrLoadModule("/src/configuration/billing-parts.tsx");
});
after(() => server?.close());

/** The markup of one part, drawn with `props`. */
const drawn = (part, props) => renderToStaticMarkup(createElement(parts[part], props));
/** What a person reads in `html`: its text, without the tags. */
const read = (html) =>
    html
        .replace(/<[^>]*>/g, " ")
        .replace(/&#x27;/g, "'")
        .replace(/&quot;/g, '"')
        .replace(/&amp;/g, "&")
        .replace(/\s+/g, " ")
        .trim();
/** The text of the element with `data-testid="id"` in `html`; undefined where there is none. */
const shown = (html, id) => {
    const found = html.match(new RegExp(`<(\\w+)[^>]*data-testid="${id}"[^>]*>(.*?)</\\1>`, "s"));
    return found ? read(found[2]) : undefined;
};

const NOT_UNDERSTOOD = new Error("The node's answer was not understood (biller, getServerSpecs).");
const FIGURES = { billing: "biller", bandwidthBps: 1e9, storageBytes: 2e12, recommendedMinMemoryBytes: 64e9 };

// THE FAULT: the Node Specs tab took the answer and dropped the error, and drew "N/A" three times where the
// billing service had not answered.
test("Node Specs: an ask that failed is said in words, and no figure is drawn as N/A in its place", () => {
    const html = drawn("NodeSpecsBody", { chainReady: true, loading: false, answered: undefined, error: NOT_UNDERSTOOD });
    assert.equal(
        shown(html, "node-specs-error"),
        "What a node of this network needs could not be read: The node's answer was not understood (biller, getServerSpecs).",
    );
    assert.match(html, /<p[^>]*role="alert"[^>]*data-testid="node-specs-error"/);
    assert.doesNotMatch(read(html), /N\/A|Bandwidth|Storage|RAM/);
    // A failed ask after one that was answered: the words, and the figures that were read.
    const stale = drawn("NodeSpecsBody", { chainReady: true, loading: false, answered: FIGURES, error: NOT_UNDERSTOOD });
    assert.ok(shown(stale, "node-specs-error"));
    assert.match(read(stale), /Bandwidth: 1\.0 Gbps Storage: 2 TB RAM: 64 GB/);
});

test("Node Specs: with no error nothing is said of one, and the answer is drawn", () => {
    const figures = drawn("NodeSpecsBody", { chainReady: true, loading: false, answered: FIGURES, error: null });
    assert.equal(shown(figures, "node-specs-error"), undefined);
    assert.doesNotMatch(figures, /role="alert"/);
    assert.equal(read(figures), "Bandwidth: 1.0 Gbps Storage: 2 TB RAM: 64 GB");
    const nobody = drawn("NodeSpecsBody", { chainReady: true, loading: false, answered: { billing: null }, error: null });
    assert.equal(read(nobody), "This network has no billing service, so it states no specs for a node.");
    assert.equal(shown(nobody, "node-specs-no-billing"), read(nobody));
    // Before the node is part of a network nothing was asked, and no error is said.
    const early = drawn("NodeSpecsBody", { chainReady: false, loading: false, answered: undefined, error: NOT_UNDERSTOOD });
    assert.equal(read(early), "Required specs depend on the network. They appear after this node is part of one.");
});

const INVITER = {
    account: "signup",
    key: "-----BEGIN PUBLIC KEY-----",
    exists: true,
    ready: true,
    made_today: 1,
    made_total: "4",
    balance: "5.0000",
    unit: "TOK",
    fuel: "3",
    covers: 2,
};

// THE FAULT: the Sign-up tab took who bills and dropped the error: where Transact's query side did not answer,
// the panel that makes the account was simply absent and the operator was told nothing.
test("Sign-up: where the chain did not say who bills, the tab says so in words", () => {
    const error = new Error("The node's answer was not understood (transact, billingService).");
    const html = drawn("SignupBillingLines", { inviter: { ...INVITER, ready: false }, bills: undefined, error });
    assert.equal(
        shown(html, "signup-billing-error"),
        "Who bills on this network could not be read, so this tab cannot say what the sign-up account needs: " +
            "The node's answer was not understood (transact, billingService).",
    );
    assert.match(html, /<p[^>]*role="alert"[^>]*data-testid="signup-billing-error"/);
    // and with no error, no such paragraph
    const quiet = drawn("SignupBillingLines", { inviter: { ...INVITER, ready: false }, bills: null, error: null });
    assert.equal(quiet, "");
});

// THE FAULT, either tab: the part says an error, and the tab does not hand it the error its hook read.
test("each tab hands the part the error its hook read", () => {
    const signup = source("src/configuration/signup-settings.tsx");
    assert.match(signup, /const \{ data: bills, error: billsError \} = useBillingService\(\);/);
    assert.match(signup, /<SignupBillingLines\s+inviter=\{inviter\}\s+bills=\{bills\}\s+error=\{billsError\}\s*\/>/);
    const specs = source("src/configuration/configuration-page.tsx");
    assert.match(specs, /error: specsError,\s*\} = useServerSpecs\(\);/);
    assert.match(specs, /<NodeSpecsBody\s[^>]*error=\{specsError\}\s*\/>/);
});

// THE FAULT: on a chain that names no billing service the tab said of the sign-up account "It holds nothing that
// this node can read yet." and offered "Accept the network's token", which the sign-up service then refuses.
test("Sign-up: what the account holds, and the button that accepts a token, only where a billing service is named", () => {
    const line = (bills, inviter = INVITER) => shown(drawn("SignupBillingLines", { inviter, bills, error: null }), "signup-funds");
    assert.equal(line("biller"), "It holds 5.0000 TOK and 3 of fuel: enough for 2 more invitations. 1 made today, 4 in all.");
    assert.equal(line("biller", { ...INVITER, balance: null }), "It holds nothing that this node can read yet. 1 made today, 4 in all.");
    // Nobody bills, or the chain has not said: the count of invitations alone.
    assert.equal(line(null), "1 made today, 4 in all.");
    assert.equal(line(null, { ...INVITER, balance: null }), "1 made today, 4 in all.");
    assert.equal(line(undefined), "1 made today, 4 in all.");
    // (and no line at all before the account is made)
    assert.equal(line("biller", { ...INVITER, ready: false }), undefined);

    const button = (bills) => drawn("AcceptToken", { bills, busy: false, onAccept: () => {} });
    assert.equal(shown(button("biller"), "signup-accept"), "Accept the network's token");
    assert.match(button("biller"), /^<div><button\b/);
    assert.equal(button(null), "");
    assert.equal(button(undefined), "");

    // The tab draws both through these parts, and has neither text of its own.
    const signup = source("src/configuration/signup-settings.tsx");
    assert.match(signup, /<AcceptToken\s+bills=\{bills\}/);
    assert.doesNotMatch(signup, /It holds|Accept the network/);
});

// THE FAULT: with nobody billing the tab's first sentence still said that the node "pays for the invitation out
// of that account's balance".
test("Sign-up: the first sentence says who pays only as the chain says it", () => {
    const intro = (bills) => shown(drawn("SignupIntro", { bills }), "signup-intro");
    assert.equal(
        intro(null),
        "This node invites each new person as one account of the chain. This network has no billing service: " +
            "an invitation costs that account nothing and carries no gift.",
    );
    assert.equal(intro("biller"), "This node invites each new person as one account of the chain and pays for the invitation out of that account's balance.");
    assert.equal(intro(undefined), "This node invites each new person as one account of the chain.");
    const signup = source("src/configuration/signup-settings.tsx");
    assert.match(signup, /<SignupIntro bills=\{bills\} \/>/);
    assert.doesNotMatch(signup, /pays for the\s+invitation/);
});
