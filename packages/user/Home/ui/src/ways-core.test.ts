import { describe, expect, it } from "vitest";

import fs from "node:fs";
import path from "node:path";

import { installedGains, levelName } from "./pwa-core";
import * as words from "./ways-core";
import { APP, COLUMNS, COMPARE, COMPARE_NOTE, HERE_WEB, HISTORY_WARNING, INSTALLED_NOTE, MODES, NOT_BUILT, PROVIDER, UNCHECKED_NOTE, WAYS, columnName, hereOf, installedTitle, mode, networkOf, providerOf, say, titleOf, titleOfWay, uncheckedHere, way } from "./ways-core";

const IPHONE = { userAgent: "Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Mobile/15E148 Safari/604.1", maxTouchPoints: 5 };
const MAC_SAFARI = { userAgent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Safari/605.1.15", maxTouchPoints: 0 };
const CHROME = { userAgent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36", maxTouchPoints: 0 };

const said = (claims: { what: string; goodFor: string; gets: readonly string[]; costs: readonly string[] }) => [claims.what, claims.goodFor, ...claims.gets, ...claims.costs].join(" ");
const all = (id: "web" | "installed") => said(way(id));
const built = (id: "light" | "full") => said(mode(id).built!);

describe("ways to use the network", () => {
    it("names the network", () => {
        expect(titleOf("psinet.example")).toBe("Ways to use psinet.example");
        expect(networkOf("home.psinet.example")).toBe("psinet.example");
        expect(networkOf("localhost")).toBe("localhost");
    });

    it("is three ways: the web, the installed app, and ONE desktop app in three modes", () => {
        expect(Object.keys(WAYS)).toEqual(["web", "installed"]);
        expect([way("web").title, APP.title]).toEqual(["Web", "Desktop app"]);
        // THE INSTALLED CARD IS CALLED WHAT INSTALLING IS CALLED ON THE DEVICE (pwa-core.ts, the one source), with the technical name as a note.
        expect([titleOfWay("installed", IPHONE), titleOfWay("installed", MAC_SAFARI), titleOfWay("installed", CHROME)]).toEqual(["Install to Home Screen", "Install to your Dock", "Install as an app"]);
        expect(installedTitle(IPHONE)).toBe("Install to Home Screen");
        expect(titleOfWay("web", IPHONE)).toBe("Web");
        expect(INSTALLED_NOTE).toBe("progressive web app");
        expect(MODES.map((m) => [m.id, m.title])).toEqual([
            ["light", "Light"],
            ["state", "Full State"],
            ["full", "Full Validator"],
        ]);
        expect(APP.what).toMatch(/one program on a computer, in one of three modes/);
        // The mode is a setting of the one program, and HOW IT IS SET TODAY is said: when the program is started.
        expect(APP.what).toMatch(/not a separate install/);
        expect(APP.what).toMatch(/today it is chosen when the program is started/);
    });

    // WHAT IS NOT BUILT IS NEVER SAID AS BUILT.
    it("marks Full State as not built, claims nothing of it as done, and gives no way to start it", () => {
        const state = mode("state");
        expect(state.built).toBeUndefined();
        expect(NOT_BUILT).toBe("Not built into the app yet.");
        // Every sentence of it is in the future: nothing of it runs.
        for (const sentence of state.brief.split(/(?<=[.:]) /).filter((s) => /[a-z]/.test(s))) expect(sentence, sentence).toMatch(/\bwill\b|^Private and fast:$/);
        expect(MODES.filter((m) => !m.built).map((m) => m.id)).toEqual(["state"]);
        // The two the program has are the ones a device can be at, and each says how it is started.
        expect(mode("light").built!.run).toMatch(/--mode light/);
        expect(mode("full").built!.run).toMatch(/--mode full/);
        expect(JSON.stringify(MODES)).not.toMatch(/--mode state/);
    });

    it("has a column only for a level a device can be at, named as the dock names it, and says why Full State has none", () => {
        expect(COLUMNS).toEqual(["web", "installed", "light", "full"]);
        expect(COLUMNS.map((id) => columnName(id, IPHONE))).toEqual(COLUMNS.map((id) => levelName(id, IPHONE)));
        expect(columnName("installed", IPHONE)).toBe("Installed to Home Screen");
        expect(columnName("installed", CHROME)).toBe("Installed as an app");
        for (const row of COMPARE) expect(Object.keys(row.cells).sort()).toEqual([...COLUMNS].sort());
        expect(COMPARE_NOTE).toMatch(/Full State has no column: it is not built/);
    });

    // WHAT MUST NEVER BE SOFTENED: whose word is taken.
    it("says the web trusts the provider for everything and may lose what the browser keeps", () => {
        expect(all("web")).toMatch(/trust the \{provider\} for everything/);
        expect(all("web")).toMatch(/may be lost when the browser clears its cache/);
        expect(all("web")).toMatch(/Nothing to install/);
        expect(way("web").goodFor).toMatch(/Demos and short/);
        // The sheet says the same two things to somebody on the web: whose word they take (the line that says where
        // they are), and what may be lost (the warning under it: improve-view.test.ts holds its words).
        expect(HERE_WEB).toMatch(/^You are here: Web, a browser tab\./);
        expect(HISTORY_WARNING).toMatch(/may be lost in a browser tab/);
        expect(HERE_WEB).toMatch(/the word of the \{provider\} for everything/);
        expect(hereOf("web", IPHONE)).toBe(HERE_WEB);
        expect(hereOf("installed", IPHONE)).toBe("You are here: Installed to Home Screen.");
        expect(hereOf("installed", MAC_SAFARI)).toBe("You are here: Installed to your Dock.");
        expect(hereOf("installed", CHROME)).toBe("You are here: Installed as an app.");
    });

    it("says the installed app still trusts the provider and the service worker", () => {
        expect(all("installed")).toMatch(/still trust the \{provider\} for everything, and the service worker/);
        // AFTER THE LEAD (this browser's: `keepsOf`, pwa-core.ts, tested there), the owner's order: settings, offline in his words and no more than them, speed and the window last.
        expect(way("installed").gets).toEqual(installedGains(true).map((gain) => gain.text));
        expect(way("installed").gets).toEqual(["Remembers your settings from one visit to the next.", "Opens with no network (some apps inside still need it today).", "A window of its own: apps stay inside it.", "Starts faster."]);
        // (No term of the builders' in what a person reads.)
        expect(JSON.stringify([WAYS, MODES])).not.toMatch(/wasm/i);
        expect(JSON.stringify(WAYS)).not.toMatch(/works? offline|work offline|parts work|more room|much more/i);
    });

    it("does not count sending a transaction to the network against a node of your own", () => {
        expect(mode("full").built!.costs.join(" ")).not.toMatch(/transaction/);
    });

    it("says light mode checks content without a service worker, and that queries are a provider's word", () => {
        expect(built("light")).toMatch(/checked against what the network published/);
        expect(built("light")).toMatch(/no service worker/);
        expect(built("light")).toMatch(/Queries are still answered by a \{provider\}, on its word/);
        // What is so on this head: only apps in the file store can be checked.
        expect(built("light")).toMatch(/Only an app published in the network's file store can be checked/);
        expect(built("light")).not.toMatch(/private|asks nobody/i);
        // The sheet's line of it: checked, and the same limit on queries; not "every" page (only what is published can be).
        expect(mode("light").brief).toMatch(/checked against the network/);
        expect(mode("light").brief).toMatch(/Queries are still answered on the word of a \{provider\}/);
        expect(mode("light").brief).not.toMatch(/private|asks nobody|every/i);
    });

    it("says the Full Validator runs every transaction itself, asks nobody, and what that costs", () => {
        expect(built("full")).toMatch(/asks nobody/);
        expect(built("full")).toMatch(/runs every transaction itself/);
        expect(built("full")).toMatch(/bandwidth and the disk to keep up/);
        expect(mode("full").brief).toMatch(/Runs every transaction itself.*takes nobody's word for the state/);
        expect(mode("full").brief).toMatch(/most work for your machine/);
    });

    it("promises a verified query answer nowhere but in the Full Validator", () => {
        const queries = COMPARE.find((row) => row.what === "Answers to queries")!;
        expect([queries.cells.web, queries.cells.installed, queries.cells.light]).toEqual(["The word of the {provider}", "The word of the {provider}", "The word of a {provider}"]);
        const seen = COMPARE.find((row) => row.what === "Who learns what you look at")!;
        expect(seen.cells.full).toBe("Nobody");
        expect(seen.cells.light).toBe("The {provider}");
    });

    it("says how the app is built, and names no address of any download (the list in the network's Files does: downloads-core.ts)", () => {
        expect(APP.action).toBe("Build from source");
        expect(APP.path).toBe("rust/node/psibrowser");
        expect(APP.how).toBe("How to build it");
        expect(APP.note).toBe("It has been built and run on a Mac only.");
        // A phone gets a line to read, not a press.
        expect(APP.elsewhere.lead).toBe("On a computer.");
        expect(APP.elsewhere.rest("Psinet")).toBe("Open Psinet there to download it. On a phone, installing to the Home Screen is the way.");
        expect(JSON.stringify([APP, WAYS, MODES, COMPARE])).not.toMatch(/https?:\/\/[a-z]/);
    });

    // WHO "THE PROVIDER" IS: said with the word, everywhere, by one helper.
    describe("the provider is named wherever it is said", () => {
        /** Every text this file exports, however deep. */
        const texts = (value: unknown, out: string[] = []): string[] => {
            if (typeof value === "string") out.push(value);
            else if (typeof value === "function") {
                // (A line made from the network's name: asked with one.)
                if (value.length === 1) for (const arg of ["a network", "installed"]) try { texts((value as (arg: string) => unknown)(arg), out); } catch { /* another kind of argument */ }
            } else if (value && typeof value === "object") for (const member of Object.values(value)) texts(member, out);
            return out;
        };
        const lines = texts(Object.fromEntries(Object.entries(words).filter(([name]) => !["say", "providerOf", "PROVIDER", "networkOf", "titleOf"].includes(name))));
        it("the helper: the word, and who that is", () => {
            expect(providerOf("psinet.example")).toBe("provider (psinet.example)");
            expect(say("You trust the {provider}, and a {provider} answers.", "psinet.example")).toBe("You trust the provider (psinet.example), and a provider (psinet.example) answers.");
            expect(say("Nothing of it here.", "psinet.example")).toBe("Nothing of it here.");
            expect(PROVIDER).toBe("{provider}");
        });
        it("EVERY line that says \"provider\" says it through the mark, so none is shown without who it is", () => {
            const saying = lines.filter((line) => /provider/i.test(line));
            expect(saying.length).toBeGreaterThan(12);
            for (const line of saying) {
                expect(line.replaceAll(PROVIDER, ""), line).not.toMatch(/provider/i);
                const shown = say(line, "psinet.example");
                expect(shown.match(/provider/gi)!.length, shown).toBe(shown.match(/provider \(psinet\.example\)/g)!.length);
                expect(shown).not.toContain("{");
            }
            // (Among them: where the person is, both cards, the light mode, three rows of the table, the note of an unchecked page.)
            for (const line of [HERE_WEB, way("web").costs[1], way("installed").costs[0], mode("light").brief, UNCHECKED_NOTE]) expect(saying).toContain(line);
        });
        it("no host is written in the words, and no page of the dock writes the word itself", () => {
            expect(JSON.stringify(lines)).not.toMatch(/\.example|\.localhost|psinet/i);
            const here = path.dirname(new URL(import.meta.url).pathname);
            for (const name of ["pwa.ts", "ways.ts", "how.ts", "downloads.ts", "downloads-core.ts", "pwa-core.ts", "install-core.ts", "install.ts"]) {
                const code = fs.readFileSync(path.join(here, name), "utf8").replace(/\/\/.*$/gm, "").replace(/\/\*[\s\S]*?\*\//g, "");
                // (In a string that is shown. `provider` as a name in the code is the helper's result being passed on.)
                expect(/["`“][^"`\n]*\b[Pp]roviders?\b[^"`\n]*["`”]/.test(code.replace(/\$\{[^}]*\}/g, "")), name).toBe(false);
            }
        });
    });

    it("says when this very page was shown unchecked", () => {
        expect(uncheckedHere({ light: "unverified" })).toBe(true);
        expect(uncheckedHere({ light: "verified" })).toBe(false);
        expect(uncheckedHere({ light: null })).toBe(false);
    });
});
