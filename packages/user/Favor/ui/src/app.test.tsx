// The screens, drawn from a model over the fake plugin (no browser: the
// markup a first draw gives). What a press does is walked in a browser on
// a chain (demo/e2e/favor-walk.mjs).
import assert from "node:assert/strict";
import { test } from "node:test";
import { renderToStaticMarkup } from "react-dom/server";

import { App, pathOf, routeOf } from "./app";
import { Model } from "./model";
import { FakePlugin, entry, settle, tie } from "./test/fake-plugin";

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
    plugin.ties = [tie("inviter", "PSI", { shown_to_you: "200", you_extend: "200", they_extend: "200", can_flow_to_them: "400" }), tie("inviter", "HOURS", { you_extend: "3", can_flow_to_them: "3" })];
    plugin.entries = [entry(1, "INVITE_SHOWN_TO_YOU", "inviter")];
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
    assert.match(said, /HOURS Favors they have shown you 0 HOURS .* Good will you extend 3 HOURS .* Can flow to @inviter 3 HOURS/);
    assert.match(said, /Extend good will/);
    assert.doesNotMatch(said, UNWANTED);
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
    plugin.ties.push(tie("bob", "PSI", { shown_by_you: "50", they_extend: "100" }));
    plugin.entries.unshift(entry(2, "SHOWN_BY_YOU", "bob", { amount: "50", memo: "Helped move" }));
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
    assert.match(bobs, /Favor you showed @bob Recorded by @bob “Helped move”/);
    assert.doesNotMatch(`${mine} ${bobs}`, UNWANTED);
});

test("history, requests and settings say what they hold, in favor words", async () => {
    const plugin = invited();
    plugin.entries.unshift(entry(3, "PASSED_ON", "", { from: "amy", to: "bob", earned: "0.2", amount: "20" }), entry(2, "RETURN_RECORDED", "bob", { amount: "5" }));
    plugin.made = [{ hash: "9f".repeat(32), symbol: "PSI", amount: "5", expires_at: 1796864400, from: "", used: false, revoked: false, secret: "5b".repeat(32) }];
    plugin.settingsNow = { request_only: true, routing_ready: false, server_time: 1796860800 };
    const history = text(await drawn(plugin, "/history"));
    assert.match(history, /Favor passed on from @amy to @bob It went by way of you; you kept 0\.2 PSI/);
    assert.match(history, /@bob returned a favor Recorded by you/);
    assert.match(history, /Favor @inviter showed you Invite Your invitation/);
    const requests = text(await drawn(plugin, "/requests"));
    assert.match(requests, /5 PSI · for whoever holds its secret Open/);
    assert.match(requests, /Share Revoke/);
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
    assert.ok(!html.includes('data-testid="sign-in"'));
    assert.ok((await drawn(plugin, "/", true)).includes('data-testid="sign-in"'));
});
