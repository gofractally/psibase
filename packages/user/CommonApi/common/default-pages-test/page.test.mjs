// The "nothing here yet" page (../default-pages), run with a stand-in for
// the browser: its links are made from the page's own address and nothing
// else, and "publish one here" leads to the account's site folder in the
// Files app. And what the page says of publishing, word for word.
//
//   node --test packages/user/CommonApi/common/default-pages-test/page.test.mjs
//
// (Beside the page's folder, not in it: that folder is served as it is.)
import assert from "node:assert/strict";
import fs from "node:fs";
import { test } from "node:test";
import vm from "node:vm";

const source = fs.readFileSync(new URL("../default-pages/page.js", import.meta.url), "utf8");

// What page.js touches of a document: elements found by their data
// attributes, as index.html has them.
const load = async (href, installed) => {
    const url = new URL(href);
    const element = (dataset) => ({ dataset, hidden: dataset.hiddenAtFirst ?? false, textContent: "", href: undefined });
    const elements = [
        element({ link: "home", network: "", hiddenAtFirst: true }),
        element({ account: "" }),
        element({ link: "files" }),
        element({ files: "", hiddenAtFirst: true }),
        element({ link: "docs" }),
    ];
    const matches = (el, selector) => {
        const m = /^\[data-([a-z]+)(?:="([^"]*)")?\]$/.exec(selector);
        assert.ok(m, `a selector this stand-in knows: ${selector}`);
        return m[1] in el.dataset && (m[2] === undefined || el.dataset[m[1]] === m[2]);
    };
    const asked = [];
    const context = {
        location: { hostname: url.hostname, port: url.port, protocol: url.protocol },
        document: { title: "Nothing here yet", querySelectorAll: (selector) => elements.filter((el) => matches(el, selector)) },
        console: { warn() {} },
        fetch: async (target, init) => {
            asked.push(target);
            const query = JSON.parse(init.body).query;
            const data = query.includes("networkName") ? { networkName: "A network" } : { installed: { edges: installed.map((name) => ({ node: { name } })) } };
            return { ok: true, json: async () => ({ data }) };
        },
    };
    vm.runInNewContext(source, context);
    await new Promise((done) => setTimeout(done, 10));
    return { home: elements[0], files: elements[2], sentence: elements[3], docs: elements[4], account: elements[1], asked };
};

test("the link leads to the site folder, in Files, of the account in the address", async () => {
    for (const [href, to] of [
        ["https://demo.files.lvh.me:8741/", "https://ipfs.files.lvh.me:8741/@demo/site/"],
        ["https://alice.example.org/some/page?x=1#y", "https://ipfs.example.org/@alice/site/"],
        ["http://bob-2.psibase.localhost:8080/", "http://ipfs.psibase.localhost:8080/@bob-2/site/"],
    ]) {
        const page = await load(href, ["Ipfs"]);
        assert.equal(page.files.href, to);
        assert.equal(page.sentence.hidden, false, "the sentence about the site folder is shown");
        assert.equal(page.account.textContent, new URL(href).hostname.split(".")[0]);
        assert.ok(page.docs.href.startsWith(`${new URL(href).protocol}//docs.`), "the developer documentation line stays");
        // Everything it asks, it asks of its own host.
        assert.ok(page.asked.every((target) => target.startsWith("/proxy/")), page.asked.join(" "));
    }
});

// The network's name, at the top of the page, leads to the network's front
// page. On the base system that is the dock, `home`: the address the page
// library gives as the way back (`links.home()`), and where the network's
// bare name leads (the http service's `frontPageDefault`). (The fault: it
// led to an app, `www`, that no network of the base system has.)
test("the network's name leads to the network's front page, the dock", async () => {
    for (const [href, to] of [
        ["https://demo.files.lvh.me:8741/", "https://home.files.lvh.me:8741/"],
        ["https://alice.example.org/some/page?x=1#y", "https://home.example.org/"],
        ["http://bob-2.psibase.localhost:8080/", "http://home.psibase.localhost:8080/"],
    ]) {
        const page = await load(href, ["Ipfs"]);
        assert.equal(page.home.href, to);
        assert.deepEqual([page.home.textContent, page.home.hidden], ["A network", false], "it is shown by the network's name");
    }
});

// What a person reads in the paragraph that is shown where the network has
// the Files app: where the files are kept, then the two ways to publish
// them, the Files app's button first and the command line second, one
// sentence each.
test("the page says to press Publish in Files first, and names the command line second", () => {
    const html = fs.readFileSync(new URL("../default-pages/index.html", import.meta.url), "utf8");
    const paragraph = /<p data-files hidden>([\s\S]*?)<\/p>/.exec(html);
    assert.ok(paragraph, "the paragraph that the page's script shows where there is a Files app");
    const said = paragraph[1].replace(/<[^>]*>/g, "").replace(/\s+/g, " ").trim();
    assert.equal(
        said,
        "Keep its files in your site folder in Files: the address opens the folder's index.html. " +
            "The folder is shown at this address once you press Publish there. " +
            "From a command line, psibase files upload --to site or psibase files deploy publishes it too.",
    );
    // The commands are set as code, each whole.
    assert.deepEqual(
        [...paragraph[1].matchAll(/<code>([^<]*)<\/code>/g)].map((m) => m[1]),
        ["psibase files upload --to site", "psibase files deploy"],
    );
    // A person is not told that a folder kept there is shown: only that it is once published.
    assert.ok(!/\blive\b/.test(said));
});

test("on a network without the Files app there is no link to it", async () => {
    for (const installed of [[], ["Kdf"]]) {
        const page = await load("https://demo.files.lvh.me:8741/", installed);
        assert.equal(page.files.href, undefined, "a link without an address is plain text");
        assert.equal(page.sentence.hidden, true);
    }
});
