// The screens, drawn from a model over the fake plugin (no browser: the
// markup a first draw gives). What a press does is walked in a browser on
// a chain (demo/e2e/favor-walk.mjs).
import assert from "node:assert/strict";
import { test } from "node:test";
import { renderToStaticMarkup } from "react-dom/server";

import { App, pathOf, routeOf, sheetDrawn } from "./app";
import { Model } from "./model";
import { BTC, FakePlugin, HOUR, INVITE_SHOWN_TO_YOU, JPY, PASSED_ON, PSI, RETURN_RECORDED, SHOWN_BY_YOU, UNITS, USD, entry, settle, tie } from "./test/fake-plugin";

const UNWANTED = /\b(debt|owe[sd]?|iou|collect\w*|repay\w*|line of credit|credit\w*)\b/i;
const dock = { framed: true, open: () => undefined, onRoute: () => undefined, visible: () => true, every: () => () => undefined };
const text = (html: string) => html.replace(/<[^>]+>/g, " ").replace(/&#x27;/g, "'").replace(/\s+/g, " ");

const drawn = async (plugin: FakePlugin, path = "/", ownTab = false) => {
    // (As on a device where Profiles answered this account's Favor before: the names are read on opening.)
    const model = new Model(plugin, { get: () => true, set: () => undefined });
    const stop = model.start();
    await settle();
    (globalThis as { window?: unknown }).window = { location: { pathname: path, hash: "", origin: "http://favor.test" } };
    const html = renderToStaticMarkup(<App plugin={plugin} dock={dock} ownTab={ownTab} signIn={() => undefined} model={model} />);
    delete (globalThis as { window?: unknown }).window;
    stop();
    return html;
};

const invited = () => {
    const plugin = new FakePlugin();
    // (200 PSI is 2000000 steps of a unit of four places; 3 HOUR is 300 of one of two.)
    plugin.ties = [tie("inviter", PSI, { shown_to_you: 2000000, you_extend: 2000000, they_extend: 2000000, can_flow_to_them: 4000000 }), tie("inviter", HOUR, { you_extend: 300, can_flow_to_them: 300 })];
    plugin.entries = [entry(1, INVITE_SHOWN_TO_YOU, "inviter")];
    plugin.people = { inviter: { account: "inviter", display_name: "Ina Viter", avatar: "/avatar/inviter" } };
    return plugin;
};

test("paths and places", () => {
    assert.deepEqual(routeOf("/"), { place: "people" });
    assert.deepEqual(routeOf("/person/bob"), { place: "people", person: "bob" });
    assert.deepEqual(routeOf("/history"), { place: "history" });
    assert.deepEqual(routeOf("/requests/"), { place: "requests" });
    assert.deepEqual(routeOf("/settings"), { place: "settings" });
    assert.deepEqual(routeOf("/person/Not%20One"), { place: "people" });
    assert.equal(pathOf({ place: "people", person: "bob" }), "/person/bob");
    assert.equal(pathOf({ place: "history" }), "/history");
});

test("in the dock there is no header in the document; at its own address there is", async () => {
    assert.ok(!(await drawn(invited())).includes("<header"));
    assert.ok((await drawn(invited(), "/", true)).includes("<header"));
});

test("the home shows the inviter at once, both denominations, with Profiles' name and picture, and nothing to choose", async () => {
    const html = await drawn(invited());
    const said = text(html);
    assert.ok(!html.includes("<select"));
    assert.match(said, /Ina Viter\s+@inviter\s+Invited you/);
    assert.match(html, /src="\/proxy\/profiles\/avatar\/inviter\?v=/);
    assert.match(said, /Favors they have shown you 200 PSI Favors you have shown them 0 PSI Good will you extend 200 PSI Good will they extend 200 PSI Can flow to you 0 PSI Can flow back to @inviter 400 PSI/);
    assert.match(said, /HOUR Favors they have shown you 0 HOUR .* Good will you extend 3 HOUR .* Can flow to @inviter 3 HOUR/);
    // Each tie is marked by the person and the unit's letters.
    assert.ok(html.includes('data-testid="tie-inviter-PSI"') && html.includes('data-testid="tie-inviter-HOUR"'));
    assert.match(said, /Extend good will/);
    assert.doesNotMatch(said, UNWANTED);
});

test("every figure is written by its own unit's places, exactly, from a bare number and from digits beyond what a number holds", async () => {
    const plugin = new FakePlugin();
    plugin.ties = [
        // The same figure as a number and as its digits: 19.5 USD.
        tie("amy", USD, { shown_by_you: 1950, they_extend: "1950" }),
        // No places: the steps are the figure. And more than 2^53 - 1, which comes as digits: no digit is lost.
        tie("bob", JPY, { you_extend: 1500, can_flow_to_them: "18000000000000001" }),
        // Eight places.
        tie("cy", BTC, { they_extend: 1, can_flow_to_you: "9007199254740993" }),
    ];
    const said = text(await drawn(plugin));
    assert.match(said, /Favors you have shown them 19\.5 USD Good will you extend 0 USD Good will they extend 19\.5 USD/);
    assert.match(said, /Good will you extend 1,500 JPY .* Can flow to @bob 18,000,000,000,000,001 JPY/);
    assert.match(said, /Good will they extend 0\.00000001 BTC Can flow to you 90,071,992\.54740993 BTC/);
});

test("where the plugin's units could not be read, the page says why and offers to try again; nobody is shown without them", async () => {
    const plugin = invited();
    plugin.unitsDoes = "refuse";
    const html = await drawn(plugin);
    assert.match(text(html), /unavailable: Favor's plugin did not answer\. Try again/);
    assert.ok(!html.includes('data-testid="person-inviter"'));
});

test("a form is drawn while somebody is signed in and once the plugin's units are read, not before", () => {
    const sheet = { form: "record" };
    // (A request's link asks for the form with the page, before anything is read.)
    assert.equal(sheetDrawn({ user: "newcomer", units: [] }, sheet), null);
    assert.equal(sheetDrawn({ user: "newcomer", units: UNITS }, sheet), sheet);
    assert.equal(sheetDrawn({ user: "newcomer", units: UNITS }, null), null);
    // Nobody signed in, or not known yet: none, whatever was read before (the units are not an account's, and stay).
    assert.equal(sheetDrawn({ user: "", units: UNITS }, sheet), null);
    assert.equal(sheetDrawn({ user: undefined, units: UNITS }, sheet), null);
});

test("before Profiles answers, and where it says no: the account's name and its identicon", async () => {
    const plugin = invited();
    plugin.profilesDoes = "refuse";
    const html = await drawn(plugin);
    assert.ok(html.includes('data-testid="identicon"') && !html.includes('data-testid="picture"'));
    assert.match(text(html), /Names and pictures are not shown: Profiles has not let Favor read them\. Ask again/);
    assert.match(text(html), /@inviter\s+Invited you/);
});

test("somebody with nobody yet is told what Favor is and how to begin", async () => {
    const said = text(await drawn(new FakePlugin()));
    assert.match(said, /Nobody yet/);
    assert.match(said, /Extend good will to someone/);
    assert.doesNotMatch(said, UNWANTED);
});

test("a person's page: the figures, the actions that apply, the history with them", async () => {
    const plugin = invited();
    plugin.ties.push(tie("bob", PSI, { shown_by_you: 500000, they_extend: 1000000 }));
    plugin.entries.unshift(entry(2, SHOWN_BY_YOU, "bob", { amount: 500000, memo: "Helped move" }));
    const mine = text(await drawn(plugin, "/person/inviter"));
    assert.match(mine, /Ina Viter @inviter Invited you/);
    assert.match(mine, /Change good will Record a favor @inviter showed you End good will/);
    // A favor returned is recorded by the one in whose favor the balance stands: not offered here.
    assert.doesNotMatch(mine, /Record a favor @inviter returned/);
    assert.match(mine, /History with @inviter .*Favor @inviter showed you Invite/);
    assert.doesNotMatch(mine, /Helped move/);
    const bobs = text(await drawn(plugin, "/person/bob"));
    assert.match(bobs, /Extend good will Record a favor @bob showed you Record a favor @bob returned/);
    assert.doesNotMatch(bobs, /End good will/);
    assert.match(bobs, /Favor you showed @bob Recorded by @bob “Helped move” .* 50 PSI/);
    assert.match(bobs, /You have shown @bob 50 PSI of favors\./);
    assert.doesNotMatch(`${mine} ${bobs}`, UNWANTED);
});

test("history, requests and settings say what they hold, in favor words", async () => {
    const plugin = invited();
    plugin.entries.unshift(entry(3, PASSED_ON, "", { from: "amy", to: "bob", earned: 2000, amount: 200000 }), entry(2, RETURN_RECORDED, "bob", { unit: HOUR, amount: 350 }));
    plugin.made = [
        // One this device made, which can still be used: the plugin has its secret (bytes, as hex digits in upper case).
        { hash: "9F".repeat(32), unit: PSI, amount: 50000, expires_at: 1796864400, from: "", secret: "5B".repeat(32) },
        // One that ran out, for any amount: listed until it is withdrawn.
        { hash: "A1".repeat(32), unit: HOUR, amount: 0, expires_at: 1796860800, from: "bob", secret: null },
        // One that ran out and still came with its secret (the plugin gives none for one that ran out by ITS reading of
        // the time; the page judges by the time it was given, and shares nothing that can no longer be used).
        { hash: "B2".repeat(32), unit: USD, amount: 1950, expires_at: 1796860700, from: "", secret: "6C".repeat(32) },
    ];
    plugin.settingsNow = { request_only: true, routing_ready: false, server_time: 1796860800 };
    const historyHtml = await drawn(plugin, "/history");
    const history = text(historyHtml);
    assert.match(history, /Favor passed on from @amy to @bob It went by way of you; you kept 0\.2 PSI .* 20 PSI/);
    assert.match(history, /@bob returned a favor Recorded by you .* 3\.5 HOUR/);
    assert.match(history, /Favor @inviter showed you Invite Your invitation/);
    // An entry is marked by its kind's name and its number.
    assert.ok(historyHtml.includes('data-kind="PASSED_ON" data-id="3"') && historyHtml.includes('data-kind="RETURN_RECORDED" data-id="2"') && historyHtml.includes('data-kind="INVITE_SHOWN_TO_YOU" data-id="1"'));
    const requestsHtml = await drawn(plugin, "/requests");
    const requests = text(requestsHtml);
    assert.match(requests, /5 PSI · for whoever holds its secret Open/);
    assert.match(requests, /Share Revoke/);
    assert.match(requests, /Any amount in HOUR · for @bob Ran out Was good until/);
    assert.match(requests, /19\.5 USD · for whoever holds its secret Ran out Was good until/);
    // ROW BY ROW, what can be pressed. What ran out is not shared any more, with or without its secret, and is
    // withdrawn as an open one is (it stays listed until then): a "Revoke" that is there to press on every row.
    const rows = requestsHtml.split('data-testid="request-row"').slice(1);
    const pressed = rows.map((row) => ({
        state: /data-state="(\w+)"/.exec(row)?.[1],
        share: /<button[^>]*data-testid="request-share"[^>]*>/.exec(row)?.[0] ?? null,
        revoke: /<button[^>]*data-testid="request-revoke"[^>]*>/.exec(row)?.[0] ?? null,
    }));
    assert.deepEqual(pressed.map((row) => [row.state, row.share !== null, row.revoke !== null]), [["open", true, true], ["ended", false, true], ["ended", false, true]]);
    for (const row of pressed) assert.doesNotMatch(`${row.share ?? ""}${row.revoke}`, /\shidden\b|\sdisabled\b/);
    // A request is named on the page by its hash as hex digits in lower case.
    assert.ok(requestsHtml.includes(`data-state="open" data-hash="${"9f".repeat(32)}"`) && requestsHtml.includes(`data-state="ended" data-hash="${"a1".repeat(32)}"`));
    const settings = await drawn(plugin, "/settings");
    assert.match(text(settings), /Favors cannot be recorded on this network yet: its operator has not finished setting Favor up/);
    assert.match(settings, /role="switch" aria-checked="true"/);
    assert.match(text(settings), /Only favors I asked to be recorded/);
    assert.doesNotMatch(`${history} ${requests} ${text(settings)}`, UNWANTED);
});

test("signed out in the dock: where to sign in, and no button of the page's own", async () => {
    const plugin = new FakePlugin();
    plugin.user = null;
    const html = await drawn(plugin);
    assert.match(text(html), /Sign in at the top right\./);
    assert.doesNotMatch(text(html), /\bFavor\b/);
    assert.ok(!html.includes('data-testid="sign-in"'));
    assert.ok((await drawn(plugin, "/", true)).includes('data-testid="sign-in"'));
});
