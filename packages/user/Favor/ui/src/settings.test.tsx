// The settings as a first draw gives them (no browser: the markup). The press of the switch is walked in a browser.
import assert from "node:assert/strict";
import { test } from "node:test";
import { renderToStaticMarkup } from "react-dom/server";

import { type Settings } from "./picture";
import { REQUESTS_ONLY, SettingsDrawn } from "./settings";

const text = (html: string) =>
    html
        .replace(/<[^>]+>/g, " ")
        .replace(/&#x27;/g, "'")
        .replace(/\s+/g, " ")
        .trim();
const UNWANTED = /\b(debt|owe[sd]?|iou|collect\w*|repay\w*|line of credit|credit\w*|score|rank\w*)\b/i;
const tag = (html: string, testid: string) => {
    const found = [...html.matchAll(new RegExp(`<[a-z]+[^>]*data-testid="${testid}"[^>]*>`, "g"))].map((m) => m[0]);
    assert.equal(found.length, 1, `one ${testid}`);
    return found[0];
};
const drawn = (settings: Settings) => renderToStaticMarkup(<SettingsDrawn settings={settings} onSetReceiving={() => assert.fail("nothing was asked for")} />);

test("requests only: a switch that shows the setting, with what it means in one sentence", () => {
    const off = drawn({ requestOnly: false, routingReady: true, pending: false });
    assert.match(tag(off, "field-requests-only"), / role="switch"/);
    assert.match(tag(off, "field-requests-only"), / aria-checked="false"/);
    assert.doesNotMatch(tag(off, "field-requests-only"), / disabled=""/);
    assert.equal(text(off), `Requests only ${REQUESTS_ONLY}`);
    assert.equal(REQUESTS_ONLY, "A favor you showed somebody is recorded only against a request of yours.");
    assert.equal(REQUESTS_ONLY.match(/[.!?]/g)!.length, 1, "one sentence");
    const on = drawn({ requestOnly: true, routingReady: true, pending: false });
    assert.match(tag(on, "field-requests-only"), / aria-checked="true"/);
    assert.doesNotMatch(off + on, UNWANTED);
});

test("a change the chain has not yet said: marked as waiting, and the switch rests (fault caught: a second press while the first waits)", () => {
    const html = drawn({ requestOnly: true, routingReady: true, pending: true });
    assert.match(tag(html, "setting-requests-only"), / data-wait="1"/);
    assert.match(tag(html, "field-requests-only"), / disabled=""/);
    assert.match(tag(html, "field-requests-only"), / aria-checked="true"/);
    assert.match(text(html), /Waiting for the chain$/);
    const settled = drawn({ requestOnly: true, routingReady: true, pending: false });
    assert.match(tag(settled, "setting-requests-only"), / data-wait="0"/);
    assert.doesNotMatch(settled, /Waiting for the chain/);
});

test("whether favors can be recorded on this network is said only where they cannot (fault caught: 'ready' said on every network)", () => {
    const ready = drawn({ requestOnly: false, routingReady: true, pending: false });
    assert.doesNotMatch(ready, /not-ready|network/);
    const not = drawn({ requestOnly: false, routingReady: false, pending: false });
    assert.match(text(not), /Favors cannot be recorded on this network yet: its operator has not finished setting Favor up\./);
    // What still works is behind the i.
    assert.match(tag(not, "info-text"), / hidden=""/);
    assert.equal(text(/data-testid="info-text">(.*?)<\/span>/.exec(not)![1]), "Good will, favors returned and requests work.");
    assert.doesNotMatch(not, UNWANTED);
});
