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
                plugins: ["tokens2:plugin"],
            }),
        ).toEqual({
            files: [
                ["/assets/index-DYnuuwp3.js", 187148],
                ["/assets/style-DOgo4VFM.css", 20614],
            ],
            plugins: [{ service: "tokens2", plugin: "plugin" }],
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
            plugins: ["tokens2", "Tokens2:plugin", "tokens2:plugin/../x", 7, "host:vault"],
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
        expect(namedApps(["tokens2", "tokens2", "btcwallet"])).toEqual(["tokens2", "btcwallet"]);
        expect(namedApps(["a.b", "A", "", "-x", "x/y", 3, null, "ok-1"])).toEqual(["ok-1"]);
        expect(namedApps("tokens2")).toEqual([]);
        expect(namedApps(Array.from({ length: 20 }, (_, i) => `app${i}`)).length).toBe(MOST_APPS);
    });
    it("are each answered with the reason when nothing is done", () => {
        expect(refused(["tokens2"], "nobody is signed in")).toEqual([
            { app: "tokens2", files: 0, bytes: 0, plugins: 0, skipped: "nobody is signed in" },
        ]);
    });
});
