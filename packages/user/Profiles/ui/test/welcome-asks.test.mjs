// THE WELCOME PAGE IS FOR A NAME AND A PICTURE (welcome.html, src/welcome.ts): it asks nothing about the invite that
// made the account, and says nothing of what an invite gave. Held on the page as it is written: what it reads of its
// address, what it requests, which methods of the plugin it names, and what its markup can show.
//
// yarn test (from packages/user/Profiles/ui)
import assert from "node:assert/strict";
import fs from "node:fs";
import test from "node:test";

const here = new URL("..", import.meta.url);
const code = fs
    .readFileSync(new URL("src/welcome.ts", here), "utf8")
    .replace(/\/\*[\s\S]*?\*\//g, "")
    .replace(/^\s*\/\/.*$/gm, "")
    .replace(/\s\/\/ .*$/gm, "");
const markup = fs.readFileSync(new URL("welcome.html", here), "utf8").replace(/<!--[\s\S]*?-->/g, "").replace(/\/\*[\s\S]*?\*\//g, "");

test("the page reads nothing of its address: an inviter or an invite named there is not looked at", () => {
    assert.doesNotMatch(code, /location\.search|URLSearchParams|location\.hash/);
});

test("the page requests nothing itself, least of all the invite's record: everything it knows is its own plugin's answer", () => {
    assert.doesNotMatch(code, /\bfetch\s*\(|XMLHttpRequest|\/proxy\//);
    assert.doesNotMatch(code, /invite/i);
});

test("of its plugin it calls the profile's three methods and no other", () => {
    const called = [...code.matchAll(/plugin\.call\("([a-z_]+)"/g)].map((m) => m[1]);
    assert.deepEqual([...new Set(called)].sort(), ["my_profile", "save", "set_picture"]);
    const declared = [...code.slice(code.indexOf("type Methods"), code.indexOf("\n};", code.indexOf("type Methods"))).matchAll(/^\s+([a-z_]+): \{ args/gm)].map((m) => m[1]);
    assert.deepEqual(declared.sort(), ["my_profile", "save", "set_picture"]);
});

test('the markup has no place for who the account is "From", for an amount, or for a favor', () => {
    assert.doesNotMatch(markup, /id="from/);
    assert.doesNotMatch(markup, /\b(from @|favor|gift|fuel|invit)/i);
    assert.doesNotMatch(code, /\b(favor|gift|fuel)\b/i);
});
