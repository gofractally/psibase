// THE PAGE AS IT IS BUILT. Both builds of the page are made here, in memory (nothing is written, and the mock that is
// shown to people is not touched), by the page's own two configurations; what is read is the document each one
// WRITES, not index.html as it is typed.
//
// ON A NETWORK THE DOCUMENT ASKS A NODE FOR NOTHING BY A FIXED NAME. `/common/preferences.js` (the person's scheme,
// set before the first picture) is such a name: a browser asks about it at every load, and does not draw the page
// until it is answered. The shared build (packages/vite.shared.ts) gives a page ITS OWN COPY of that script, under a
// name made of its content and kept for good, where the page names the script by the rule's exact text; a tag written
// any other way is left asking the node, and nothing says so. That is held here, on what the build writes.
//
// THE COPY IS MADE FROM THE LIBRARY'S BUILT FILE (common-lib's dist/preferences.js: the project's build makes the
// library before this page, CMakeLists.txt `Ex_js`). Where the library has not been built the document cannot be
// made, and the build stops in the shared rule's own words; it says them only for a page whose tag it took, so that
// is what is held there. One of the two tests of the network's build runs, by which of the two this tree is.
//
// THE MOCK is one file that asks for nothing at all.
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { build } from "vite";
import { describe, expect, it } from "vitest";

const ui = path.resolve(fileURLToPath(new URL("..", import.meta.url)));
const LIBRARY = path.resolve(ui, "../../CommonApi/common/packages/common-lib/dist/preferences.js");
const libraryBuilt = fs.existsSync(LIBRARY);

/** The files a build of the page writes, by name: made in memory, as a build for a network is made (production). */
async function built(config: string): Promise<Map<string, string | Uint8Array>> {
    const was = process.env.NODE_ENV;
    process.env.NODE_ENV = "production";
    try {
        const made = await build({ root: ui, configFile: path.join(ui, config), logLevel: "silent", build: { write: false } });
        const files = new Map<string, string | Uint8Array>();
        for (const one of Array.isArray(made) ? made : [made]) {
            if (!("output" in one)) throw new Error("the build wrote nothing");
            for (const file of one.output) files.set(file.fileName, file.type === "chunk" ? file.code : file.source);
        }
        return files;
    } finally {
        if (was === undefined) delete process.env.NODE_ENV;
        else process.env.NODE_ENV = was;
    }
}

/** A document's tags alone: what is written INSIDE a script or a style sheet of its own, and its comments, are not tags. */
const tagsOf = (html: string): string => html.replace(/<!--[\s\S]*?-->/g, "").replace(/<(script|style)\b([^>]*)>[\s\S]*?<\/\1>/g, "<$1$2></$1>");
/** What a document asks for: every address one of its tags names. */
const asked = (html: string) => [...tagsOf(html).matchAll(/<([a-z]+)\b[^>]*?\s(?:src|href)="([^"]*)"[^>]*>/g)].map((m) => ({ tag: m[0], kind: m[1], address: m[2] }));
/** A file of the build named by its content, as the page's own files are. */
const OWN = /^\/assets\/[^/]+-[A-Za-z0-9_-]{8}\.(js|css)$/;

describe("the page as a network's build writes it", () => {
    it.skipIf(!libraryBuilt)("the document asks a node for nothing by a fixed name: every file it names is the page's own, named by its content, and the first of them is its own copy of the person's scheme, read before anything else of the page", async () => {
        const files = await built("vite.config.mts");
        const html = String(files.get("index.html")), asks = asked(html).filter((a) => !a.address.startsWith("data:")); // prettier-ignore
        expect(asks.length).toBeGreaterThan(2);
        expect(asks.filter((a) => !OWN.test(a.address))).toEqual([]);
        expect(tagsOf(html)).not.toContain("/common/");
        // THE PERSON'S SCHEME: a script that is not a module (a module is read after the first picture), in the head,
        // before the page's own script and its style sheet
        const scripts = asks.filter((a) => a.kind === "script"), sheet = asks.find((a) => a.address.endsWith(".css")); // prettier-ignore
        expect(scripts[0].tag).toMatch(/^<script src="\/assets\/preferences-[A-Za-z0-9_-]{8}\.js">$/);
        expect(scripts.slice(1).map((s) => /\btype="module"/.test(s.tag))).toEqual([true]);
        const at = (tag: string) => tagsOf(html).indexOf(tag);
        expect(at(scripts[0].tag)).toBeLessThan(at(scripts[1].tag));
        expect(at(scripts[0].tag)).toBeLessThan(at(sheet!.tag));
        expect(at(scripts[0].tag)).toBeLessThan(at("</head>"));
        // THE COPY IS THERE: among the build's files under the name the document asks, the library's file byte for
        // byte, and on the list of what a browser keeps without asking again
        const name = scripts[0].address.slice(1), copy = files.get(name); // prettier-ignore
        expect(copy === undefined ? null : Buffer.from(copy).equals(fs.readFileSync(LIBRARY))).toBe(true);
        expect(String(files.get("_immutable.txt")).split("\n")).toContain(name);
    }, 180_000);

    it.skipIf(libraryBuilt)("where the library has not been built the build stops and asks for it, in the shared rule's words: the rule took the page's script for a copy of its own (it says this of no page whose tag it did not take)", async () => {
        await expect(built("vite.config.mts")).rejects.toThrow(/is not built: build common-lib before a page that names \/common\/preferences\.js/);
    }, 180_000);
});

describe("the mock as it is built", () => {
    it("is one file that asks for nothing: neither of the two lines that ask a node is in it, and the one address it names is its icon's own picture", async () => {
        const files = await built("vite.mock.config.mts");
        expect([...files.keys()]).toEqual(["index.html"]);
        const html = String(files.get("index.html")), asks = asked(html); // prettier-ignore
        expect(asks.map((a) => [a.kind, a.address.slice(0, 5)])).toEqual([["link", "data:"]]);
        expect(tagsOf(html)).not.toContain("/common/");
        // (and it is the page: its one script and its one style sheet are inside it)
        expect([tagsOf(html).match(/<script\b[^>]*>/g), tagsOf(html).match(/<style\b[^>]*>/g)]).toEqual([["<script>"], ["<style>"]]);
        expect(html.length).toBeGreaterThan(500_000);
    }, 180_000);
});
