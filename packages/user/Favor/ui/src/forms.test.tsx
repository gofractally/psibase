// The forms: what each sends for what a person typed (a unit by its code,
// an amount in whole steps of it, by the unit's own places), and what each
// opens on (the markup a first draw gives; no browser). What a press does
// is walked in a browser on a chain.
import assert from "node:assert/strict";
import { test } from "node:test";
import type { ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";

import { EndForm, ExtendForm, RecordForm, RequestForm, ReturnForm, Share, extendTyped, recordTyped, requestTyped, returnTyped } from "./forms";
import { readRequestLink } from "./links";
import { Model, type Snapshot } from "./model";
import { NotASecret } from "./secret";
import { BTC, FakePlugin, HOUR, JPY, PSI, UNITS, USD, heldTie, settle, tie } from "./test/fake-plugin";

const UNWANTED = /\b(debt|owe[sd]?|iou|collect\w*|repay\w*|line of credit|credit\w*|scor\w*|rank\w*)\b/i;
const said = (fn: () => unknown): string => {
    try {
        fn();
    } catch (error) {
        return (error as Error).message;
    }
    return "(nothing was refused)";
};
// The 32 bytes 5b...5b as a person has a request's secret (secret.ts; worked out apart from it), and the same bytes
// as a private key in Bitcoin's wallet import format. Neither opens anything anywhere.
const SECRET = "3MmLwMwuXQDUHckDB5xd6jce19XADVqMRSUtW6YrrfnUwgaQHsA";
const A_KEY = "5JWXAoykx5Sc7CT7khxaRLPZ7mEovLi94Wb8enSrWgAyZnMfZEG";
const refusal = (fn: () => unknown): unknown => {
    try {
        fn();
    } catch (error) {
        return error;
    }
    return null;
};
const NO_UNIT = (letters: string) => `Favor has no unit written ${letters}. Enter one by its letters, such as PSI, USD or HOUR.`;

test("good will typed as a person writes it is sent as the unit's code, whole steps of the unit and millionths kept", () => {
    assert.deepEqual(extendTyped(UNITS, "me", "bob", "PSI", "250", "0"), { unit: 1002, amount: 2500000n, kept: 0 });
    // The letters as typed, whatever their case and the space around; the amount by THAT unit's places.
    assert.deepEqual(extendTyped(UNITS, "me", "bob", " usd ", "19.5", "0.25"), { unit: 840, amount: 1950n, kept: 2500 });
    assert.deepEqual(extendTyped(UNITS, "me", "bob", "BTC", "0.00000001", "1"), { unit: 1000, amount: 1n, kept: 10000 });
    assert.deepEqual(extendTyped(UNITS, "me", "bob", "JPY", "1500", "0"), { unit: 392, amount: 1500n, kept: 0 });
    // The same text is another amount in another unit.
    assert.deepEqual([extendTyped(UNITS, "me", "bob", "USD", "5", "0").amount, extendTyped(UNITS, "me", "bob", "BTC", "5", "0").amount, extendTyped(UNITS, "me", "bob", "JPY", "5", "0").amount], [500n, 500000000n, 5n]);
    // 0 ends good will: it is an amount.
    assert.equal(extendTyped(UNITS, "me", "bob", "HOUR", "0", "0").amount, 0n);
    // The most.
    assert.equal(extendTyped(UNITS, "me", "bob", "USD", "90000000000000", "0").amount, 9000000000000000n);
    assert.equal(said(() => extendTyped(UNITS, "me", "bob", "USD", "90000000000000.01", "0")), "The most is 90,000,000,000,000 USD.");
    // The first thing wrong, in words.
    assert.equal(said(() => extendTyped(UNITS, "me", "not one", "PSI", "1", "0")), "Enter the person's account name, such as alice.");
    assert.equal(said(() => extendTyped(UNITS, "me", "me", "PSI", "1", "0")), "Choose somebody other than yourself.");
    assert.equal(said(() => extendTyped(UNITS, "me", "bob", "HOURS", "1", "0")), NO_UNIT("HOURS"));
    assert.equal(said(() => extendTyped(UNITS, "me", "bob", "", "1", "0")), "Enter a unit by its letters, such as PSI, USD or HOUR.");
    assert.equal(said(() => extendTyped(UNITS, "me", "bob", "JPY", "1.5", "0")), "An amount in JPY is a whole number.");
    assert.equal(said(() => extendTyped(UNITS, "me", "bob", "USD", "1.505", "0")), "An amount in USD has at most 2 decimal places.");
    assert.equal(said(() => extendTyped(UNITS, "me", "bob", "BTC", "0.000000001", "0")), "An amount in BTC has at most 8 decimal places.");
    assert.equal(said(() => extendTyped(UNITS, "me", "bob", "USD", "", "0")), "Enter an amount in digits, such as 5 or 2.5.");
    assert.equal(said(() => extendTyped(UNITS, "me", "bob", "USD", "1", "101")), "The part you keep is between 0% and 100%.");
});

test("a favor to record is sent as the unit's code and whole steps, with the request's secret or null for none", () => {
    assert.deepEqual(recordTyped(UNITS, "me", "bob", "USD", "19.50", "", ""), { unit: 840, amount: 1950n, secret: null });
    // (Space alone is no secret.)
    assert.deepEqual(recordTyped(UNITS, "me", "bob", "JPY", "1500", "", "  "), { unit: 392, amount: 1500n, secret: null });
    // A secret is typed or pasted in its written form, and sent as the bytes it says (hex digits in lower case, for the host).
    assert.deepEqual(recordTyped(UNITS, "me", "bob", "HOUR", "3", "Helped me move", ` ${SECRET}\n`), { unit: 1003, amount: 300n, secret: "5b".repeat(32) });
    assert.equal(recordTyped(UNITS, "me", "bob", "BTC", "90000000", "", "").amount, 9000000000000000n);
    assert.equal(said(() => recordTyped(UNITS, "me", "bob", "BTC", "90000000.00000001", "", "")), "The most is 90,000,000 BTC.");
    // Nothing is no favor, however it is written.
    assert.equal(said(() => recordTyped(UNITS, "me", "bob", "USD", "0", "", "")), "Enter an amount greater than zero.");
    assert.equal(said(() => recordTyped(UNITS, "me", "bob", "USD", "0.00", "", "")), "Enter an amount greater than zero.");
    assert.equal(recordTyped(UNITS, "me", "bob", "USD", "0.01", "x".repeat(256), "").amount, 1n);
    assert.equal(said(() => recordTyped(UNITS, "me", "bob", "USD", "1", "x".repeat(257), "")), "A note is at most 256 bytes.");
    // In no other form: its bytes as 64 hex digits (what this page showed before) are not a secret, nor is anything
    // of another length or with a character the form never has (here "0").
    const NOT_THE_FORM = "That is not a request's secret: one is 51 letters and digits and begins with 3.";
    assert.equal(said(() => recordTyped(UNITS, "me", "bob", "USD", "1", "", "5b".repeat(32))), NOT_THE_FORM);
    assert.equal(said(() => recordTyped(UNITS, "me", "bob", "USD", "1", "", "5b5b")), NOT_THE_FORM);
    assert.equal(said(() => recordTyped(UNITS, "me", "bob", "USD", "1", "", SECRET.replace("M", "0"))), NOT_THE_FORM);
    // One character mistyped, and a whole code that is not Favor's.
    assert.equal(said(() => recordTyped(UNITS, "me", "bob", "USD", "1", "", `${SECRET.slice(0, -1)}B`)), "That is not a request's secret: a character in it is wrong or missing.");
    assert.equal(said(() => recordTyped(UNITS, "me", "bob", "USD", "1", "", "3PjbeSrobSCvoKZQA2enSPv1EttRCYCa1m3XPp7Q92QUX5YoWSH")), "That is not a request's secret: it is a code of some other kind.");
    assert.equal(said(() => recordTyped(UNITS, "me", "bob", "DOLLARS", "1", "", "")), NO_UNIT("DOLLARS"));
    assert.equal(said(() => recordTyped(UNITS, "me", "me", "USD", "1", "", "")), "Choose somebody other than yourself.");
});

test("a private key where a request's secret belongs is said to be one, before anything else the form holds is read", () => {
    // Everything else in this form is wrong too: what is said is the key, so that it is taken out of its box (the
    // form empties the box of a refusal that is `privateKey`).
    const key = refusal(() => recordTyped(UNITS, "me", "me", "DOLLARS", "", "x".repeat(257), ` ${A_KEY} `));
    assert.ok(key instanceof NotASecret);
    assert.deepEqual([key.message, key.privateKey], ["That looks like a private key, not a request's secret. It was not sent anywhere; keep it to yourself.", true]);
    // What is not a secret for another reason is no key: it stays in its box, to be mended.
    const mistyped = refusal(() => recordTyped(UNITS, "me", "bob", "USD", "1", "", `${SECRET.slice(0, -1)}B`));
    assert.ok(mistyped instanceof NotASecret);
    assert.equal(mistyped.privateKey, false);
    // And a refusal of anything else is not about the secret at all.
    assert.ok(!(refusal(() => recordTyped(UNITS, "me", "me", "USD", "1", "", SECRET)) instanceof NotASecret));
    assert.equal(said(() => recordTyped(UNITS, "me", "me", "USD", "1", "", SECRET)), "Choose somebody other than yourself.");
});

test("a favor returned is read by the tie's own unit: more than nothing, and no more than the favors shown", () => {
    const hours = heldTie("bob", HOUR, { shown_by_you: 350 });
    assert.equal(returnTyped(hours, "3.5"), 350n);
    assert.equal(returnTyped(hours, "0.01"), 1n);
    assert.equal(said(() => returnTyped(hours, "3.51")), "That is more than the favors you have shown @bob (3.5 HOUR).");
    assert.equal(said(() => returnTyped(hours, "0")), "Enter an amount greater than zero.");
    assert.equal(said(() => returnTyped(hours, "3.505")), "An amount in HOUR has at most 2 decimal places.");
    // The same 350 steps of a unit of no places are 350 of it.
    const yen = heldTie("bob", JPY, { shown_by_you: 350 });
    assert.equal(returnTyped(yen, "350"), 350n);
    assert.equal(said(() => returnTyped(yen, "3.5")), "An amount in JPY is a whole number.");
    assert.equal(said(() => returnTyped(yen, "351")), "That is more than the favors you have shown @bob (350 JPY).");
});

test("a request is asked for in the unit's code, for an amount in whole steps or 0 for any", () => {
    assert.deepEqual(requestTyped(UNITS, "me", "", "PSI", ""), { unit: 1002, amount: 0n });
    assert.deepEqual(requestTyped(UNITS, "me", "bob", "usd", "19.5"), { unit: 840, amount: 1950n });
    assert.deepEqual(requestTyped(UNITS, "me", "", "BTC", "0.5"), { unit: 1000, amount: 50000000n });
    assert.equal(said(() => requestTyped(UNITS, "me", "me", "USD", "")), "Choose somebody other than yourself.");
    assert.equal(said(() => requestTyped(UNITS, "me", "", "XYZ", "")), NO_UNIT("XYZ"));
    assert.equal(said(() => requestTyped(UNITS, "me", "", "JPY", "0.5")), "An amount in JPY is a whole number.");
});

// ---- what a form opens on ----

/** A form's first draw, over a model that has read `plugin`. */
const drawn = async (plugin: FakePlugin, form: (props: { model: Model; snapshot: Snapshot; onClose: () => void; onDone: () => void }) => ReactNode) => {
    const model = new Model(plugin);
    const stop = model.start();
    await settle();
    const html = renderToStaticMarkup(form({ model, snapshot: model.get(), onClose: () => undefined, onDone: () => undefined }));
    stop();
    return html;
};
const text = (html: string) => html.replace(/<[^>]+>/g, " ").replace(/&#x27;/g, "'").replace(/\s+/g, " ");
/** What the field marked `testid` holds; undefined: there is no such field. */
const held = (html: string, testid: string) => /\svalue="([^"]*)"/.exec(new RegExp(`<input[^>]*data-testid="${testid}"[^>]*>`).exec(html)?.[0] ?? "")?.[1];

const acquainted = () => {
    const plugin = new FakePlugin();
    plugin.ties = [tie("inviter", PSI, { shown_to_you: 2000000, you_extend: 2000000, your_fee_ppm: 2500 }), tie("bob", HOUR, { shown_by_you: 350, you_extend: 123450 })];
    return plugin;
};

test("the good will form opens on the unit asked for, by its letters, with what is extended now written by the unit's places", async () => {
    const mine = await drawn(acquainted(), (props) => <ExtendForm {...props} peer="inviter" unit={PSI} />);
    assert.deepEqual([held(mine, "field-symbol"), held(mine, "field-amount"), held(mine, "field-kept")], ["PSI", "200", "0.25"]);
    assert.match(text(mine), /Now 200 PSI\. Enter 0 to end it/);
    assert.match(text(mine), /One of Favor's units, by its letters, such as PSI, USD or HOUR\./);
    // (A field holds the amount as it is typed: no thousands' comma, which would not read back.)
    const bobs = await drawn(acquainted(), (props) => <ExtendForm {...props} peer="bob" unit={HOUR} />);
    assert.deepEqual([held(bobs, "field-symbol"), held(bobs, "field-amount")], ["HOUR", "1234.5"]);
    assert.match(text(bobs), /Now 1,234\.5 HOUR\./);
    // No unit named: the one an invite's favor is in. With somebody there is no tie with in it: nothing to change.
    const fresh = await drawn(acquainted(), (props) => <ExtendForm {...props} peer="bob" />);
    assert.deepEqual([held(fresh, "field-symbol"), held(fresh, "field-amount")], ["PSI", ""]);
    assert.doesNotMatch(text(fresh), /Now /);
    // "In another denomination": left for the person to type. And a code Favor has no unit of opens on nothing.
    assert.equal(held(await drawn(acquainted(), (props) => <ExtendForm {...props} peer="bob" unit={null} />), "field-symbol"), "");
    assert.equal(held(await drawn(acquainted(), (props) => <ExtendForm {...props} peer="bob" unit={9999} />), "field-symbol"), "");
    assert.doesNotMatch(`${text(mine)} ${text(bobs)} ${text(fresh)}`, UNWANTED);
});

test("the record form opens on what a request's link asked: the unit's letters, the amount by its places, the secret; and has no reference to type", async () => {
    const usd = await drawn(acquainted(), (props) => <RecordForm {...props} peer="alice" unit={USD} amount={1950n} secret={SECRET} />);
    assert.deepEqual([held(usd, "field-symbol"), held(usd, "field-amount"), held(usd, "field-secret")], ["USD", "19.5", SECRET]);
    assert.match(text(usd), /If they gave you the secret of a request of theirs: 51 letters and digits that begin with 3\./);
    const btc = await drawn(acquainted(), (props) => <RecordForm {...props} peer="alice" unit={BTC} amount={1n} />);
    assert.deepEqual([held(btc, "field-symbol"), held(btc, "field-amount"), held(btc, "field-secret")], ["BTC", "0.00000001", ""]);
    const jpy = await drawn(acquainted(), (props) => <RecordForm {...props} peer="alice" unit={JPY} amount={1234567n} />);
    assert.deepEqual([held(jpy, "field-symbol"), held(jpy, "field-amount")], ["JPY", "1234567"]);
    // Any amount (0): left for the person to type.
    assert.equal(held(await drawn(acquainted(), (props) => <RecordForm {...props} peer="alice" unit={USD} amount={0n} />), "field-amount"), "");
    // A unit Favor does not have: neither letters nor an amount are made up for it.
    const unknown = await drawn(acquainted(), (props) => <RecordForm {...props} peer="alice" unit={9999} amount={5n} />);
    assert.deepEqual([held(unknown, "field-symbol"), held(unknown, "field-amount")], ["", ""]);
    // Opened from the page: the unit an invite's favor is in, and nothing else.
    const plain = await drawn(acquainted(), (props) => <RecordForm {...props} />);
    assert.deepEqual([held(plain, "field-symbol"), held(plain, "field-amount"), held(plain, "field-account")], ["PSI", "", ""]);
    // The reference is the plugin's own: there is no field for one.
    assert.equal(held(plain, "field-reference"), undefined);
    assert.doesNotMatch(text(plain), /Reference/);
    assert.doesNotMatch(`${text(usd)} ${text(plain)}`, UNWANTED);
});

test("a request is handed over with its secret in its written form, by itself and in its link; what the link says is what the form sends", () => {
    (globalThis as { window?: unknown }).window = { location: { origin: "http://favor.test" } };
    let html: string;
    try {
        // (The plugin's bytes reach the page as hex digits; the model holds them in lower case.)
        html = renderToStaticMarkup(<Share user="alice" request={{ unit: USD, amount: 1950n, secret: "5b".repeat(32), expires_at: 1796864400 }} />);
    } finally {
        delete (globalThis as { window?: unknown }).window;
    }
    const link = held(html, "share-link")!.replace(/&amp;/g, "&");
    assert.equal(held(html, "share-secret"), SECRET);
    assert.equal(link, `http://favor.test/#record?from=alice&unit=840&amount=1950&request=${SECRET}`);
    // Hex digits of it are nowhere a person sees.
    assert.doesNotMatch(html, /5b5b/i);
    // The whole way round: the link opens the form on that text, and the form sends the bytes the plugin gave.
    const asked = readRequestLink(new URL(link).hash)!;
    assert.deepEqual(asked, { from: "alice", unit: 840, amount: 1950n, secret: SECRET });
    assert.deepEqual(recordTyped(UNITS, "me", asked.from, "USD", "19.5", "", asked.secret), { unit: 840, amount: 1950n, secret: "5b".repeat(32) });
});

test("the forms about one tie say its figures in its own unit", async () => {
    const hours = heldTie("bob", HOUR, { shown_by_you: 350, you_extend: 123450 });
    const returned = await drawn(acquainted(), (props) => <ReturnForm {...props} tie={hours} />);
    assert.match(text(returned), /the favors you have shown them, now 3\.5 HOUR\. How much \(HOUR\)/);
    assert.match(text(returned), /All of it: 3\.5 HOUR/);
    assert.equal(held(returned, "field-reference"), undefined);
    assert.doesNotMatch(text(returned), /Reference|More options/);
    const ended = await drawn(acquainted(), (props) => <EndForm {...props} tie={hours} />);
    assert.match(text(ended), /You extend @bob 1,234\.5 HOUR of good will\./);
    const asked = await drawn(acquainted(), (props) => <RequestForm {...props} />);
    assert.deepEqual([held(asked, "field-symbol"), held(asked, "field-amount")], ["PSI", ""]);
    assert.doesNotMatch(`${text(returned)} ${text(ended)} ${text(asked)}`, UNWANTED);
});
