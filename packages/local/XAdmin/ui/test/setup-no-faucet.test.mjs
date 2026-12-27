// SETUP DRAWS NO FAUCET, AND NOTHING OF THE PAGE SPEAKS OF MINING (gofractally/psibase#3474).
//
// THE FAULT: Setup's Sign-up tab carried a panel, "Faucet", for the package Mining, which is not in
// this tree. For as long as the tab was open it asked an account `mining` for its rules every five
// seconds (and drew itself only where that answered), and it paid "the miner's pot" from the
// producer's account. The panel beside it told the operator to pay the miner's pot before taking
// the producer's account. A network that has a mining service brings its own panel.
//
// The configuration page is drawn by the browser's libraries and cannot be loaded here, so what its
// Sign-up tab draws is read from its source.
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const ui = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const read = (file) => fs.readFileSync(path.join(ui, file), "utf8");

test("Setup's Sign-up tab draws the visitors' gate, the sign-up settings and the producer's account, and no other panel", () => {
    const page = read("src/configuration/configuration-page.tsx");
    const from = page.indexOf('<TabsContent value="sign-up"');
    assert.ok(from > 0, "the Sign-up tab, in configuration-page.tsx");
    const tab = page.slice(from, page.indexOf("</TabsContent>", from));
    // (The fault: a panel for a service of a package this tree does not have.)
    assert.deepEqual(
        [...tab.matchAll(/<([A-Z]\w*Content)\b/g)].map((found) => found[1]).filter((name) => name !== "TabsContent"),
        ["VisitorGateContent", "SignupSettingsContent", "ProducerAccountContent"],
    );
});

test("no source of the page, and nothing of its wasm, speaks of a miner, of mining or of a faucet", () => {
    const sources = [
        ...fs.readdirSync(path.join(ui, "src"), { recursive: true }).map((file) => path.join("src", file)),
        "wasm/src/lib.rs",
        "wasm/wit/world.wit",
    ].filter((file) => /[.](ts|tsx|rs|wit|css)$/.test(file));
    assert.ok(sources.length > 50, "the page's sources");
    // (The faults: a question put to an account `mining`; words that send the operator to pay a
    // pot.)
    const found = [];
    for (const file of sources.sort()) {
        const lines = read(file).split("\n");
        const at = lines.findIndex((line) => /miner|\bmining\b|faucet/i.test(line));
        if (at >= 0) found.push(`${file}:${at + 1}: ${lines[at].trim().slice(0, 80)}`);
    }
    assert.deepEqual(found, []);
});
