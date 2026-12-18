// THE WELCOME PAGE IS FOR A NAME AND A PICTURE (welcome.html, src/welcome.ts): it asks nothing about the invite that
// made the account, and says nothing of what an invite gave. Held on the page as it is written: what it reads of its
// address, what it requests, which methods of the plugin it names, and what its markup can show.
import fs from "node:fs";
import path from "node:path";
import { expect, it } from "vitest";

const read = (file: string) => fs.readFileSync(path.resolve(__dirname, "..", file), "utf8");
const code = read("src/welcome.ts")
    .replace(/\/\*[\s\S]*?\*\//g, "")
    .replace(/^\s*\/\/.*$/gm, "")
    .replace(/\s\/\/ .*$/gm, "");
const markup = read("welcome.html")
    .replace(/<!--[\s\S]*?-->/g, "")
    .replace(/\/\*[\s\S]*?\*\//g, "");

it("the page reads nothing of its address: an inviter or an invite named there is not looked at", () => {
    expect(code).not.toMatch(/location\.search|URLSearchParams|location\.hash/);
});

it("the page requests nothing itself, least of all the invite's record: everything it knows is its own plugin's answer", () => {
    expect(code).not.toMatch(/\bfetch\s*\(|XMLHttpRequest|\/proxy\//);
    expect(code).not.toMatch(/invite/i);
});

it("of its plugin it calls the two methods that save a profile and no other, and what it reads is the one watched profile", () => {
    const called = [...code.matchAll(/plugin\.call\("([a-z_]+)"/g)].map((m) => m[1]);
    expect([...new Set(called)].sort()).toEqual(["save", "set_picture"]);
    expect([...code.matchAll(/\b(watch[A-Za-z]+)\(/g)].map((m) => m[1])).toEqual(["watchMine"]);
    expect(code).not.toMatch(/plugin\.(on|live|attempt)\(/);
});

it("the picture leaves as its bytes: no text form of it is made", () => {
    expect(code).not.toMatch(/base64|toDataURL|btoa\(|data:image/);
    // (Nor a list of numbers: the call is handed the bytes.)
    expect(code).not.toMatch(/Array\.from\(|\[\.\.\.chosen/);
    expect(code).toMatch(/plugin\.call\("set_picture", \{ image: chosen\.image, /);
});

it('the markup has no place for who the account is "From", for an amount, or for a favor', () => {
    expect(markup).not.toMatch(/id="from/);
    expect(markup).not.toMatch(/\b(from @|favor|gift|fuel|invit)/i);
    expect(code).not.toMatch(/\b(favor|gift|fuel)\b/i);
});
