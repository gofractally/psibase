// What is taken from an app's list of files to fetch ahead, and when
// nothing is fetched at all (warm.ts).
import { describe, expect, it } from "vitest";

import { MOST_APPS, MOST_FILES, MOST_PLUGINS, connectionSaysNo, namedApps, readList, refused, thatFit } from "./warm";

describe("an app's list", () => {
    it("gives files under /assets/ with their sizes, and plugin names", () => {
        expect(
            readList({
                files: [
                    ["/assets/index-DYnuuwp3.js", 187148],
                    ["/assets/style-DOgo4VFM.css", 20614],
                ],
                plugins: ["tokens:plugin"],
            }),
        ).toEqual({
            files: [
                ["/assets/index-DYnuuwp3.js", 187148],
                ["/assets/style-DOgo4VFM.css", 20614],
            ],
            plugins: [{ service: "tokens", plugin: "plugin" }],
        });
    });

    it("takes nothing that is not a file of the app's own under /assets/", () => {
        const list = readList({
            files: [
                ["https://elsewhere.example/assets/a.js", 1],
                ["//elsewhere.example/assets/a.js", 1],
                ["/assets/../graphql", 1],
                ["/assets/a.js?x=1", 1],
                ["/common/common-lib.js", 1],
                ["/assets/sub/a.js", 1],
                ["/assets/a.js", -1],
                ["/assets/a.js", "1"],
                ["/assets/a.js"],
                "/assets/a.js",
                ["/assets/kept-1.js", 10],
            ],
            plugins: ["tokens", "Tokens:plugin", "tokens:plugin/../x", 7, "host:vault"],
        });
        expect(list.files).toEqual([["/assets/kept-1.js", 10]]);
        expect(list.plugins).toEqual([{ service: "host", plugin: "vault" }]);
    });

    it("is empty for anything that is not a list", () => {
        for (const raw of [undefined, null, "x", 3, [], { files: "x", plugins: {} }])
            expect(readList(raw)).toEqual({ files: [], plugins: [] });
    });

    it("is cut to the most files and plugins one app may name", () => {
        const list = readList({
            files: Array.from({ length: MOST_FILES + 9 }, (_, i) => [`/assets/f${i}.js`, 1]),
            plugins: Array.from({ length: MOST_PLUGINS + 9 }, (_, i) => `s${i}:plugin`),
        });
        expect(list.files.length).toBe(MOST_FILES);
        expect(list.plugins.length).toBe(MOST_PLUGINS);
    });
});

describe("the size allowed", () => {
    it("leaves out a file that does not fit, and goes on to smaller ones", () => {
        expect(
            thatFit(
                [
                    ["/assets/a.js", 60],
                    ["/assets/big.wasm", 500],
                    ["/assets/b.css", 30],
                    ["/assets/c.js", 20],
                ],
                100,
            ),
        ).toEqual([
            ["/assets/a.js", 60],
            ["/assets/b.css", 30],
        ]);
    });
    it("takes nothing when nothing is left", () => {
        expect(thatFit([["/assets/a.js", 1]], 0)).toEqual([]);
    });
});

describe("the connection", () => {
    it("is not used when it asks to save data or is slow", () => {
        expect(connectionSaysNo({ saveData: true, effectiveType: "4g" })).toMatch(/save data/);
        for (const effectiveType of ["slow-2g", "2g", "3g"]) expect(connectionSaysNo({ effectiveType })).toMatch(/slow/);
    });
    it("is used otherwise, and where the browser does not say", () => {
        expect(connectionSaysNo({ saveData: false, effectiveType: "4g" })).toBeUndefined();
        expect(connectionSaysNo(undefined)).toBeUndefined();
    });
});

describe("the apps a request names", () => {
    it("are host names, each once, and no more than a request may name", () => {
        expect(namedApps(["tokens", "tokens", "btcwallet"])).toEqual(["tokens", "btcwallet"]);
        expect(namedApps(["a.b", "A", "", "-x", "x/y", 3, null, "ok-1"])).toEqual(["ok-1"]);
        expect(namedApps("tokens")).toEqual([]);
        expect(namedApps(Array.from({ length: 20 }, (_, i) => `app${i}`)).length).toBe(MOST_APPS);
    });
    it("are each answered with the reason when nothing is done", () => {
        expect(refused(["tokens"], "nobody is signed in")).toEqual([
            { app: "tokens", files: 0, bytes: 0, plugins: 0, skipped: "nobody is signed in" },
        ]);
    });
});

// AN APP'S NAME IS WHAT THE TREE'S SHARED RULE SAYS (gofractally/psibase#2845; packages/shared-ui/lib/account-form.ts
// `appNamePattern`): 1 to 24 characters, a letter first, single hyphens only between letters and digits.
describe("an app's name, by the tree's shared rule (#2845)", () => {
    const LONGEST = "abcdefghijklmnopqrstuvwx";
    if (LONGEST.length !== 24) throw new Error("the longest name these tests use is not 24 characters");
    it("the apps a request names: what is no app's name was fetched ahead for (a digit first, a hyphen at its end, two together, more than 24 characters)", () => {
        expect(namedApps(["4you", "tokens-", "to--kens", `${LONGEST}y`, LONGEST, "tokens"])).toEqual([LONGEST, "tokens"]);
    });
    it("a plugin of a list is taken only where its service is an app's name; the plugin's own name is as it was", () => {
        const named = ["4you", "tokens-", "to--kens", `${LONGEST}y`, "", LONGEST, "tokens"].map((service) => `${service}:plugin`);
        expect(readList({ plugins: named }).plugins).toEqual([
            { service: LONGEST, plugin: "plugin" },
            { service: "tokens", plugin: "plugin" },
        ]);
        // (A plugin's own name is not an account's: it may begin with a digit, and is 1 to 32 characters.)
        expect(readList({ plugins: ["tokens:0-plugin", `tokens:${"p".repeat(32)}`, `tokens:${"p".repeat(33)}`] }).plugins).toEqual([
            { service: "tokens", plugin: "0-plugin" },
            { service: "tokens", plugin: "p".repeat(32) },
        ]);
    });
});
