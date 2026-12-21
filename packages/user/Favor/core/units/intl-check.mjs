// Checks the ISO part of Favor's units table against what a JavaScript
// engine knows of currencies (`Intl`, which is ICU's data): the letters,
// and the number of places. It changes nothing: the table is ISO's, and
// this prints where the engine disagrees, for a person to read.
//
//   node packages/user/Favor/core/units/intl-check.mjs \
//       packages/user/Favor/core/src/units_table.rs
//
// A page formats with `Intl`, so each line this prints is a unit a page
// must format with the table's places and not with the engine's default.
//
// The disagreements that are known and KEPT AS ISO HAS THEM are listed in
// `generate.py`, with the reasons. This script fixes nothing and nothing
// it prints is a reason to change a row.

import { readFileSync } from "node:fs";

const path = process.argv[2];
if (!path) {
    console.error("usage: intl-check.mjs <units_table.rs>");
    process.exit(2);
}
const rows = [];
for (const line of readFileSync(path, "utf8").split("\n")) {
    const row = /^ {4}(\d+), "([A-Z]+)", "([^"]+)", (\d);$/.exec(line);
    if (row) rows.push({ code: Number(row[1]), letters: row[2], name: row[3], places: Number(row[4]) });
}
if (rows.length < 100) {
    console.error(`${path}: only ${rows.length} rows read`);
    process.exit(2);
}
const known = new Set(Intl.supportedValuesOf("currency"));
// ISO's own (three digits). Gold and silver have no minor unit in ISO: the
// table's places for them are this app's choice, and are not compared.
const iso = rows.filter((row) => row.code < 1000);
const metals = new Set(["XAU", "XAG"]);
let disagreements = 0;
for (const row of iso) {
    if (!known.has(row.letters)) {
        console.log(`${row.letters} ${row.code} "${row.name}": not a currency this engine knows`);
        disagreements += 1;
        continue;
    }
    if (metals.has(row.letters)) continue;
    const places = new Intl.NumberFormat("en", { style: "currency", currency: row.letters }).resolvedOptions()
        .maximumFractionDigits;
    if (places !== row.places) {
        console.log(`${row.letters} ${row.code} "${row.name}": ISO ${row.places} places, this engine ${places}`);
        disagreements += 1;
    }
}
const ours = new Set(iso.map((row) => row.letters));
const own = rows.filter((row) => row.code >= 1000).map((row) => row.letters);
const taken = own.filter((letters) => known.has(letters));
if (taken.length) {
    console.log(`letters of our own units that this engine has as a currency: ${taken.join(" ")}`);
    disagreements += 1;
}
console.log(
    `${iso.length} ISO units checked with Node ${process.versions.node} (ICU ${process.versions.icu}, CLDR ${process.versions.cldr}): ${disagreements} disagreement(s); the engine lists ${known.size} codes, ${[...known].filter((letters) => !ours.has(letters)).length} of them not in the table (historic codes, funds and the codes left out)`,
);
