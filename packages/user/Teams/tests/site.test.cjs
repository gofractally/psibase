// What the package and its pages say of themselves, held together: the store's listing, the site's policy, the
// document, and the words of the fields that take somebody's account.
//   node --test tests/site.test.cjs      (./build.sh test runs it)
const test = require("node:test");
const assert = require("node:assert/strict");
const { existsSync, readFileSync } = require("node:fs");
const { join } = require("node:path");
const at = (...path) => join(__dirname, "..", ...path);
const read = (...path) => readFileSync(at(...path), "utf8");

test("the package lists itself, at install and at boot, in the words of its listing", () => {
    const profile = JSON.parse(read("listing", "profile.json"));
    const manifest = read("service", "Cargo.toml");
    const said = (script) => {
        const line = manifest.slice(manifest.indexOf(`${script} = [`)).split("\n")[1];
        const word = (name) => (line.match(new RegExp(`\\b${name} = "([^"]*)"`)) || [])[1];
        return { sender: word("sender"), service: word("service"), method: word("method"), folder: word("folder"), name: word("name"), summary: word("line"), category: word("category") };
    };
    const listed = { sender: "teams", service: "appstore", method: "listIfReady", folder: "/site", name: profile.name, summary: profile.summary, category: profile.category };
    assert.deepEqual(said("postinstall"), listed);
    assert.deepEqual(said("postboot"), listed);
    // What the store draws: the description and the icon ride in the site.
    for (const file of [["listing", "appstore", "listing.md"], ["listing", "appstore", "img", "icon.svg"]]) assert.ok(existsSync(at(...file)), file.join("/"));
    assert.match(manifest, /^site-store = "files"$/m);
    for (const folder of ["../site", "../client-plugin/dist", "../site-settings", "../listing"]) assert.ok(manifest.includes(`{ src = "${folder}", dst = "/" }`), folder);
});

test("the site's policy: Home may frame the pages, and the pages frame nothing", () => {
    const policy = Object.fromEntries(
        read("site-settings", "_csp")
            .trim()
            .split(";")
            .filter(Boolean)
            .map((part) => [part.split(" ")[0], part.split(" ").slice(1)]),
    );
    assert.deepEqual(policy["frame-src"], ["'none'"]);
    assert.deepEqual(policy["frame-ancestors"], ["'self'", "home.{{root}}"]);
    assert.deepEqual(policy["script-src"], ["'self'"]);
});

test("the document says host-only, and every file it names is in the site", () => {
    const html = read("site", "index.html");
    assert.match(html, /<meta name="psibase-plugins" content="host-only" \/>/);
    const named = [...html.matchAll(/(?:src|href)="([^"]+)"/g)].map((m) => m[1]);
    const own = named.filter((name) => !name.startsWith("/common/"));
    assert.deepEqual(named.filter((name) => name.startsWith("/common/")).sort(), ["/common/common-lib.js", "/common/preferences.js"]);
    for (const name of own) assert.ok(existsSync(at("site", name)), name);
    // The order the page needs: the decisions, then the layer that acts on them, then the page.
    const scripts = [...html.matchAll(/<script[^>]* src="(js\/[^"]+)"/g)].map((m) => m[1]);
    assert.deepEqual(scripts, ["js/typed.js", "js/ways.js", "js/rows.js", "js/data.js", "js/app.js"]);
});

test("no field of the page says a word a password manager reads as a sign-in's", () => {
    const helper = readFileSync(at("..", "CommonApi", "common", "packages", "common-lib", "src", "quiet-field.ts"), "utf8");
    const words = new RegExp(helper.match(/WORDS_A_MANAGER_READS = \/(.+)\/i;/)[1], "i");
    const { FIELDS } = require("../site/js/ways.js");
    for (const [which, said] of Object.entries(FIELDS)) for (const word of Object.values(said)) assert.ok(!words.test(word), `${which}: ${word}`);
    const page = read("site", "js", "app.js");
    const fields = [...page.matchAll(/fieldOf\("([^"]*)", "[^"]*", \{([^}]*)\}/g)];
    assert.ok(fields.length >= 3);
    for (const [, name, attrs] of fields) {
        assert.ok(!words.test(name), `a field named ${name}`);
        const example = (attrs.match(/placeholder: "([^"]*)"/) || [])[1];
        if (example !== undefined) assert.ok(!words.test(example) && !/example|:/i.test(example), `a placeholder that is not an example: ${example}`);
    }
    // A teammate's account is typed into the library's quiet field, and into no other.
    assert.equal((page.match(/data\.field\(/g) || []).length, 1);
    assert.ok(!/placeholder: "[^"]*alice/.test(page));
});
