// Choosing a unit: what is offered first, what typing finds, and the picker as a first draw gives it (no browser:
// the markup). The keys, a press and a tap are walked in a browser.
import assert from "node:assert/strict";
import { test } from "node:test";
import { renderToStaticMarkup } from "react-dom/server";

import { type Unit } from "./picture";
import { COMMON_UNITS, MOST_FOUND, UnitPicker, firstUnits, unitsFound, unitsShown } from "./units";

// Rows of the built-in table (core/src/units_table.rs), by code.
const ROWS: [number, string, string, number][] = [
    [36, "AUD", "Australian Dollar", 2],
    [124, "CAD", "Canadian Dollar", 2],
    [392, "JPY", "Yen", 0],
    [756, "CHF", "Swiss Franc", 2],
    [826, "GBP", "Pound Sterling", 2],
    [840, "USD", "US Dollar", 2],
    [959, "XAU", "Gold", 4],
    [961, "XAG", "Silver", 4],
    [978, "EUR", "Euro", 2],
    [986, "BRL", "Brazilian Real", 2],
    [1000, "BTC", "Bitcoin", 8],
    [1001, "ETH", "Ether", 9],
    [1002, "PSI", "PSI", 4],
    [1003, "HOUR", "hour", 2],
];
const UNITS = new Map<number, Unit>(ROWS.map(([code, letters, name, places]) => [code, { code, letters, name, places }]));
const letters = (units: Unit[]) => units.map((unit) => unit.letters);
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
const never = () => assert.fail("nothing was picked");

test("offered first: the units the account has ties in, then USD, EUR, PSI, BTC, ETH, gold, silver, the hour; none twice", () => {
    assert.deepEqual(COMMON_UNITS, [840, 978, 1002, 1000, 1001, 959, 961, 1003]);
    assert.deepEqual(letters(firstUnits(UNITS)), ["USD", "EUR", "PSI", "BTC", "ETH", "XAU", "XAG", "HOUR"]);
    // Ties in JPY, PSI and CHF (two of them in JPY): those three first, by letters; PSI is not offered again.
    const ties = [{ unit: 392 }, { unit: 1002 }, { unit: 392 }, { unit: 756 }];
    assert.deepEqual(letters(firstUnits(UNITS, ties)), ["CHF", "JPY", "PSI", "USD", "EUR", "BTC", "ETH", "XAU", "XAG", "HOUR"]);
    // A tie in a unit the table does not have offers no row: what is picked is a row of the table.
    assert.deepEqual(letters(firstUnits(UNITS, [{ unit: 4242 }])), ["USD", "EUR", "PSI", "BTC", "ETH", "XAU", "XAG", "HOUR"]);
    // A table without some of the common ones offers the ones it has.
    assert.deepEqual(letters(firstUnits(new Map([...UNITS].filter(([code]) => code < 900)))), ["USD"]);
});

test("typing only filters, by letters or name, the nearest first; it is never read as a unit (fault caught: 840 typed taken for USD)", () => {
    const first = firstUnits(UNITS);
    const found = (typed: string) => letters(unitsFound(UNITS, first, typed));
    assert.deepEqual(found(""), letters(first));
    assert.deepEqual(found("   "), letters(first));
    // The letters, in either case; exactly them before what only begins with them or has them inside.
    assert.deepEqual(found("usd"), ["USD"]);
    assert.deepEqual(found("Eu"), ["EUR"]);
    assert.deepEqual(found("b"), ["BTC", "BRL", "GBP"]);
    // By a word of the name: the dollars, the one offered first ahead of the others, then by letters.
    assert.deepEqual(found("dol"), ["USD", "AUD", "CAD"]);
    assert.deepEqual(found("GOLD"), ["XAU"]);
    assert.deepEqual(found("hour"), ["HOUR"]);
    // Anywhere in the letters or the name, last.
    assert.deepEqual(found("ster"), ["GBP"]);
    // (EUR, XAU and HOUR are offered first, so they come before AUD and GBP.)
    assert.deepEqual(found("u"), ["USD", "EUR", "XAU", "HOUR", "AUD", "GBP"]);
    // A CODE IS NOT TYPED: digits find only what has them in its letters or name, which is nothing.
    assert.deepEqual(found("840"), []);
    assert.deepEqual(found("1002"), []);
    assert.deepEqual(found("zzz"), []);
});

test("what the picker shows: the first rows and how many more there are; what typing found, at most twelve; or that nothing has it", () => {
    const first = firstUnits(UNITS);
    assert.deepEqual(unitsShown(UNITS, first, ""), { rows: first, said: "6 more: type to find one." });
    assert.deepEqual(unitsShown(UNITS, first, "eur"), { rows: [UNITS.get(978)!], said: "" });
    assert.deepEqual(unitsShown(UNITS, first, " zz "), { rows: [], said: "No unit has “zz” in its letters or name." });
    // A table as long as the real one: one letter finds more than are shown.
    const many = new Map<number, Unit>(Array.from({ length: 40 }, (_, at) => [at + 1, { code: at + 1, letters: `Q${String(at).padStart(2, "0")}`, name: `Unit ${at}`, places: 2 }]));
    const shown = unitsShown(many, [], "q");
    assert.equal(MOST_FOUND, 12);
    assert.equal(shown.rows.length, 12);
    assert.equal(shown.said, "28 more match: type more.");
    // Where the whole table is offered first there is nothing more to find.
    assert.equal(unitsShown(new Map([[840, UNITS.get(840)!]]), [UNITS.get(840)!], "").said, "");
});

test("the picker: a field that filters and a list to pick from; the unit chosen is named and marked", () => {
    const html = renderToStaticMarkup(<UnitPicker units={UNITS} ties={[{ unit: 392 }]} value={1002} onPick={never} />);
    assert.match(tag(html, "unit-picker"), / data-unit="1002"/);
    assert.equal(text(/data-testid="unit-chosen">(.*?)<\/b>/.exec(html)![1]), "PSI · PSI");
    // The rows, in the order offered: the account's own unit first.
    assert.deepEqual(
        tags(html, "unit-option").map((row) => / data-code="(\d+)"/.exec(row)![1]),
        ["392", "840", "978", "1002", "1000", "1001", "959", "961", "1003"],
    );
    assert.deepEqual(
        tags(html, "unit-option").map((row) => / aria-selected="(\w+)"/.exec(row)![1]),
        ["false", "false", "false", "true", "false", "false", "false", "false", "false"],
    );
    for (const row of tags(html, "unit-option")) assert.match(row, / role="option"/);
    assert.match(html, /<ul class="fs-unit-list" role="listbox"[^>]* aria-label="Unit"/);
    assert.match(text(html), /JPY Yen USD US Dollar EUR Euro PSI PSI BTC Bitcoin ETH Ether XAU Gold XAG Silver HOUR hour 5 more: type to find one\.$/);
    // The field: a combobox over that list, its mark on the unit chosen.
    const field = tag(html, "unit-filter");
    assert.match(field, / role="combobox"/);
    assert.match(field, / aria-expanded="true"/);
    const list = / aria-controls="([^"]+)"/.exec(field)![1];
    assert.match(html, new RegExp(`<ul[^>]* id="${list}"`));
    const marked = / aria-activedescendant="([^"]+)"/.exec(field)![1];
    assert.match(tags(html, "unit-option")[3], new RegExp(` id="${marked}"`));
    assert.match(tags(html, "unit-option")[3], / class="fs-unit-row fs-at"/);
    assert.match(field, / value=""/);
    // What the field is called is read from its label's text as it stands: the label's word and the unit are apart.
    assert.match(html, /<span class="field-label">Unit <b[^>]*>PSI · PSI<\/b><\/span>/);
    assert.doesNotMatch(html, UNWANTED);
});

test("the filter says nothing a password manager takes for a sign-in: an example for a placeholder, no name, nothing completed", () => {
    const field = tag(renderToStaticMarkup(<UnitPicker units={UNITS} value={null} onPick={never} />), "unit-filter");
    assert.match(field, / placeholder="USD, euro, gold"/);
    assert.match(field, / autoComplete="off"/i);
    assert.match(field, / data-form-type="other"/);
    assert.doesNotMatch(field, / name=| id=/);
    assert.doesNotMatch(/ placeholder="([^"]*)"/.exec(field)![1], /user|name|account|login|log-in|sign-?in|e-?mail|password|passkey/i);
});

test("none chosen yet says so and marks none; a unit that is not among the first rows stands at their head once chosen (fault caught: the choice not on the screen)", () => {
    const none = renderToStaticMarkup(<UnitPicker units={UNITS} value={null} onPick={never} />);
    assert.match(tag(none, "unit-picker"), / data-unit=""/);
    assert.equal(text(/data-testid="unit-chosen">(.*?)<\/b>/.exec(none)![1]), "none chosen");
    assert.doesNotMatch(none, / aria-selected="true"/);
    const gbp = renderToStaticMarkup(<UnitPicker units={UNITS} value={826} onPick={never} />);
    assert.equal(text(/data-testid="unit-chosen">(.*?)<\/b>/.exec(gbp)![1]), "GBP · Pound Sterling");
    assert.match(tags(gbp, "unit-option")[0], / data-code="826"/);
    assert.match(tags(gbp, "unit-option")[0], / aria-selected="true"/);
    assert.equal(tags(gbp, "unit-option").length, 9);
    // A code the table does not have is no unit chosen: nothing is made up for it.
    const unknown = renderToStaticMarkup(<UnitPicker units={UNITS} value={4242} onPick={never} />);
    assert.equal(text(/data-testid="unit-chosen">(.*?)<\/b>/.exec(unknown)![1]), "none chosen");
});
