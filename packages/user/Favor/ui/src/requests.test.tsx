// The requests: the words of a row, what the sheet makes of what was typed, and the list, the sheet and a secret as
// a first draw gives them (no browser: the markup). Showing a secret, copying it, withdrawing and making a request
// are walked in a browser.
import assert from "node:assert/strict";
import { test } from "node:test";
import { renderToStaticMarkup } from "react-dom/server";

import { type Request, type Requests, type Unit, hexOf } from "./picture";
import { DAY, MOST_DAYS, RequestSheet, RequestsDrawn, SecretShown, WHAT_A_REQUEST_IS, askedOf, daysTyped, forWhom, listed, requestTyped, runsOut } from "./requests";
import { whenOf } from "./words";

const USD: Unit = { code: 840, letters: "USD", name: "US Dollar", places: 2 };
const PSI: Unit = { code: 1002, letters: "PSI", name: "PSI", places: 4 };
const JPY: Unit = { code: 392, letters: "JPY", name: "Yen", places: 0 };
const UNITS = new Map([USD, PSI, JPY].map((unit) => [unit.code, unit]));
const text = (html: string) =>
    html
        .replace(/<[^>]+>/g, " ")
        .replace(/&#x27;/g, "'")
        .replace(/\s+/g, " ")
        .trim();
const UNWANTED = /\b(debt|owe[sd]?|iou|collect\w*|repay\w*|line of credit|credit\w*|score|rank\w*)\b/i;
const tags = (html: string, testid: string) => [...html.matchAll(new RegExp(`<[a-z]+[^>]*data-testid="${testid}"[^>]*>`, "g"))].map((m) => m[0]);
const tag = (html: string, testid: string) => {
    const found = tags(html, testid);
    assert.equal(found.length, 1, `one ${testid}`);
    return found[0];
};
/** The markup of each row, whole. */
const rowsOf = (html: string) =>
    html
        .split('<li class="entry request"')
        .slice(1)
        .map((row) => row.slice(row.indexOf(">") + 1).split("</li>")[0]);
const never = { onWithdraw: () => assert.fail("nothing was withdrawn"), onCreate: () => assert.fail("nothing was made"), onClose: () => undefined };

const NOW = 1_800_000_000; // the chain's time, as an answer gives it
const bytes = (first: number) => Uint8Array.from({ length: 32 }, (_, at) => (first + at) % 256);
const request = (first: number, more: Partial<Request> = {}): Request => ({
    name: bytes(first),
    unit: 840,
    amount: 3000n,
    expiresAt: NOW + 3 * DAY,
    from: "",
    secret: new Uint8Array(0),
    pending: false,
    ...more,
});
const of = (rows: Request[], more: Partial<Requests> = {}): Requests => ({ rows, more: false, chainTime: NOW, ...more });

test("a row's words: the amount or any amount, for whom, and when it runs out", () => {
    assert.equal(askedOf({ amount: 3000n }, USD), "30.00 USD");
    assert.equal(askedOf({ amount: 0n }, USD), "Any amount in USD");
    assert.equal(askedOf({ amount: 7n }, JPY), "7 JPY");
    assert.equal(forWhom({ from: "" }), "for anybody");
    assert.equal(forWhom({ from: "bob" }), "for @bob");
    assert.equal(forWhom({ from: "carol" }, new Map([["carol", "Carol Ng"]])), "for Carol Ng");
});

test("'ran out' is said only where the chain's time is past the request's last moment; otherwise when it runs out (fault caught: the device's clock, or 'ran out' at the very second)", () => {
    const at = NOW + 3 * DAY;
    assert.equal(runsOut({ expiresAt: at }, NOW), `Runs out ${whenOf(at)}`);
    // The chain's time has reached its last moment and not passed it: it has not run out.
    assert.equal(runsOut({ expiresAt: at }, at), `Runs out ${whenOf(at)}`);
    assert.equal(runsOut({ expiresAt: at }, at + 1), `Ran out ${whenOf(at)}`);
    // The chain's time is not known yet (0): of no request is it said that it ran out, though it be from long ago.
    assert.equal(runsOut({ expiresAt: 1_000_000_000 }, 0), `Runs out ${whenOf(1_000_000_000)}`);
    // The day is written from the request's own seconds, the same whatever the chain's time is.
    assert.match(runsOut({ expiresAt: 1_800_000_000 }, NOW), /^Runs out 1[45] January 2027(,| at) \d\d:\d\d$/);
});

test("the rows are listed with those that can still be used first, the soonest to run out at the top; then those that ran out, the latest first", () => {
    const rows = [
        request(1, { expiresAt: NOW + 9 * DAY }),
        request(2, { expiresAt: NOW - 5 * DAY }),
        request(3, { expiresAt: NOW + DAY }),
        request(4, { expiresAt: NOW - DAY }),
        request(5, { expiresAt: NOW }),
    ];
    assert.deepEqual(
        listed(rows, NOW).map((row) => row.name[0]),
        [5, 3, 1, 4, 2],
    );
    // Not known yet what the chain's time is: none is put among those that ran out.
    assert.deepEqual(
        listed(rows, 0).map((row) => row.name[0]),
        [2, 4, 5, 3, 1],
    );
    assert.equal(rows[0].name[0], 1, "the picture's own rows are left as they were");
});

test("how long a request is good for: 1 to 30 whole days, as seconds (fault caught: 0 days; 31; a day and a half)", () => {
    assert.equal(daysTyped("1"), 86400);
    assert.equal(daysTyped(" 7 "), 7 * 86400);
    assert.equal(daysTyped("30"), 30 * 86400);
    assert.equal(daysTyped("07"), 7 * 86400);
    assert.equal(MOST_DAYS, 30);
    for (const not of ["", "0", "31", "1.5", "1,5", "-1", "+1", "1e1", "seven", "100", "1 day"]) assert.equal(daysTyped(not), null, not);
});

test("a request as the plugin's create_request takes it: the unit's code, the amount in steps or 0 for any, the seconds, and for whom or nobody", () => {
    const sheet = (more: Partial<Parameters<typeof requestTyped>[0]> = {}) => ({ unit: USD, amount: "", from: "", days: "7", ...more });
    assert.deepEqual(requestTyped(sheet()), { unit: 840, amount: 0n, validSeconds: 604800, from: "" });
    assert.deepEqual(requestTyped(sheet({ amount: "30", from: " @Bob ", days: "1" })), { unit: 840, amount: 3000n, validSeconds: 86400, from: "bob" });
    assert.deepEqual(requestTyped(sheet({ unit: PSI, amount: "1.2345", days: "30" })), { unit: 1002, amount: 12345n, validSeconds: 2592000, from: "" });
    assert.deepEqual(requestTyped(sheet({ unit: JPY, amount: "500" })), { unit: 392, amount: 500n, validSeconds: 604800, from: "" });
    const wrong = (...given: Parameters<typeof requestTyped>) => (requestTyped(...given) as { wrong: string }).wrong;
    assert.equal(wrong(sheet({ unit: null })), "Choose a unit.");
    // 0 typed is not "any amount": it is refused, and the way to ask for any amount is said.
    assert.equal(wrong(sheet({ amount: "0" })), "Enter an amount greater than zero, or leave it empty for any amount.");
    assert.equal(wrong(sheet({ amount: "0.00" })), "Enter an amount greater than zero, or leave it empty for any amount.");
    assert.equal(wrong(sheet({ amount: "1,5" })), "Enter an amount in USD with at most 2 decimal places, such as 150.00. Use no commas.");
    assert.equal(wrong(sheet({ unit: JPY, amount: "1.5" })), "Enter a whole amount in JPY, such as 150. Use no commas.");
    assert.equal(wrong(sheet({ from: "bob smith" })), "Enter the person's account name, such as alice.");
    assert.equal(wrong(sheet({ from: "alice" }), "alice"), "Choose somebody other than yourself.");
    assert.equal(wrong(sheet({ days: "31" })), "A request is good for 1 to 30 whole days.");
    assert.equal(wrong(sheet({ days: "" })), "A request is good for 1 to 30 whole days.");
});

test("the list: a row a request, with what it asks, for whom and when it runs out; what a request is is behind the i, with the chain's time", () => {
    const html = renderToStaticMarkup(
        <RequestsDrawn
            units={UNITS}
            names={new Map([["carol", "Carol Ng"]])}
            requests={of([request(1, { from: "carol" }), request(2, { unit: 1002, amount: 0n, expiresAt: NOW + DAY }), request(3, { expiresAt: NOW - DAY, from: "bob" })])}
            {...never}
        />,
    );
    assert.match(tag(html, "requests-drawn"), / data-chain-time="1800000000"/);
    const rows = rowsOf(html).map(text);
    assert.deepEqual(rows, [
        `Any amount in PSI for anybody Runs out ${whenOf(NOW + DAY)} Withdraw`,
        `30.00 USD for Carol Ng Runs out ${whenOf(NOW + 3 * DAY)} Withdraw`,
        `30.00 USD for @bob Ran out ${whenOf(NOW - DAY)} Withdraw`,
    ]);
    assert.deepEqual(
        tags(html, "request-row").map((row) => / data-ran-out="(\d)"/.exec(row)![1]),
        ["0", "0", "1"],
    );
    assert.deepEqual(
        tags(html, "request-row").map((row) => / data-name="([0-9a-f]+)"/.exec(row)![1]),
        [hexOf(bytes(2)), hexOf(bytes(1)), hexOf(bytes(3))],
    );
    // Short on the screen: what a request is, and the chain's time, are said to whoever asks.
    assert.match(tag(html, "info"), / aria-expanded="false"/);
    assert.match(tag(html, "info-text"), / hidden=""/);
    assert.equal(
        text(/data-testid="info-text">(.*?)<\/span>/.exec(html)![1]),
        `${WHAT_A_REQUEST_IS} One that ran out stays here until you withdraw it. A secret can be shown again only on the device that made the request. Whether one ran out is by the chain's time: ${whenOf(NOW)} when this was read.`,
    );
    // Nothing is asked before a press: no confirmation, no secret.
    assert.doesNotMatch(html, /withdraw-ask|data-testid="secret"/);
    assert.doesNotMatch(html, UNWANTED);
});

test("a secret can be shown again only on a row whose secret this device keeps; nothing of it is on the screen until asked (fault caught: Show secret on every row)", () => {
    const html = renderToStaticMarkup(<RequestsDrawn units={UNITS} requests={of([request(1, { secret: bytes(100) }), request(2, { expiresAt: NOW + 4 * DAY })])} {...never} />);
    const rows = rowsOf(html);
    assert.match(rows[0], /data-testid="request-secret"/);
    assert.doesNotMatch(rows[1], /data-testid="request-secret"/);
    assert.match(tag(html, "request-secret"), / aria-expanded="false"/);
    assert.match(text(rows[0]), /Show secret Withdraw$/);
    assert.doesNotMatch(html, new RegExp(hexOf(bytes(100))));
});

test("a request made here that the chain has not yet said waits, says so as the other screens do, and cannot be withdrawn until it has", () => {
    const html = renderToStaticMarkup(<RequestsDrawn units={UNITS} requests={of([request(1, { pending: true, secret: bytes(100) }), request(2, { expiresAt: NOW + 4 * DAY })])} {...never} />);
    assert.deepEqual(
        tags(html, "request-row").map((row) => / data-wait="(\d)"/.exec(row)![1]),
        ["1", "0"],
    );
    const [waiting, settled] = rowsOf(html);
    assert.match(text(waiting), /Waiting for the chain Show secret Withdraw$/);
    assert.match(tags(waiting, "request-withdraw")[0], / disabled=""/);
    // Its secret can be shown at once: it is what the person came for.
    assert.doesNotMatch(tags(waiting, "request-secret")[0], / disabled=""/);
    assert.doesNotMatch(settled, /Waiting for the chain| disabled=""/);
});

test("more requests than are given is said; a chain time not known yet says nothing of the chain's time and of none that it ran out", () => {
    const html = renderToStaticMarkup(<RequestsDrawn units={UNITS} requests={of([request(1, { expiresAt: 1_000_000_000 })], { more: true, chainTime: 0 })} {...never} />);
    assert.match(text(html), /You made more requests than are shown here\.$/);
    assert.match(tag(html, "request-row"), / data-ran-out="0"/);
    assert.match(text(rowsOf(html)[0]), new RegExp(`^30\\.00 USD for anybody Runs out ${whenOf(1_000_000_000)} Withdraw`));
    // (The words as a person reads them: in the markup the apostrophe is written another way.)
    assert.doesNotMatch(text(html), /chain's time|1970/);
    const all = renderToStaticMarkup(<RequestsDrawn units={UNITS} requests={of([request(1)])} {...never} />);
    assert.doesNotMatch(all, /requests-more/);
});

test("a secret is shown in full: all 64 digits, a button that copies it, and one short sentence that it is for the person it is for", () => {
    const html = renderToStaticMarkup(<SecretShown secret={bytes(250)} />);
    assert.equal(/data-testid="secret-text">(.*?)<\/code>/.exec(html)![1], "fafbfcfdfeff000102030405060708090a0b0c0d0e0f10111213141516171819");
    assert.equal(text(html), "Give this secret to the person it is for. fafbfcfdfeff000102030405060708090a0b0c0d0e0f10111213141516171819 Copy");
    assert.match(tag(html, "secret-copy"), /^<button type="button"/);
    assert.doesNotMatch(html, UNWANTED);
});

test("the sheet that makes one: how much or nothing, the unit picker, for whom or nobody, good for 7 days until changed", () => {
    const html = renderToStaticMarkup(<RequestSheet units={UNITS} ties={[{ unit: 840 }]} {...never} />);
    assert.match(tag(html, "sheet-request"), / aria-label="Make a request"/);
    assert.match(
        text(html),
        /What a request is i .* How much, in PSI Leave empty for any amount\. Unit PSI · PSI USD US Dollar PSI PSI 1 more: type to find one\. For whom Leave empty for anybody who holds its secret\. Good for \(days\) 1 to 30\. Make request$/,
    );
    assert.match(tag(html, "field-amount"), / value=""/);
    assert.match(tag(html, "field-amount"), / placeholder="Any amount"/);
    assert.match(tag(html, "field-days"), / value="7"/);
    assert.match(tag(html, "field-days"), / inputMode="numeric"/i);
    assert.match(tag(html, "unit-picker"), / data-unit="1002"/);
    const from = tag(html, "field-from");
    assert.match(from, / placeholder="alice"/);
    assert.match(from, / autoComplete="off"/i);
    assert.doesNotMatch(from, / name=| id=| aria-label=/);
    // No secret is on the sheet before a request is made.
    assert.doesNotMatch(html, /data-testid="secret"/);
    assert.equal(text(/data-testid="info-text">(.*?)<\/span>/.exec(html)![1]), WHAT_A_REQUEST_IS);
    assert.doesNotMatch(html, UNWANTED);
});
