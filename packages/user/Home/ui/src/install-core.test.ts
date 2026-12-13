import fs from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";

import { type Facts, diagnose, iconOf, manifestProblems } from "./install-core";
import { type Browser, ALREADY_IN_MENU } from "./pwa-core";

const CHROME_MAC: Browser = { family: "chrome", os: "mac", major: 159 };
const EDGE_WIN: Browser = { family: "edge", os: "windows", major: 131 };
const icon = (size: number, more: Partial<{ purpose: string; loaded: boolean | null }> = {}) => ({ sizes: `${size}x${size}`, type: "image/png", purpose: "any", loaded: true, ...more });
const GOOD: Facts = {
    secure: true,
    manifest: { linked: true, fetched: "ok", name: "Psinet", shortName: "Psinet", startUrl: "/", display: "standalone", icons: [icon(192), icon(512), icon(192, { purpose: "maskable" }), icon(512, { purpose: "maskable" })], preferRelated: false },
    worker: { supported: true, registered: true, controlling: true, answers: true },
};
type Change = { secure?: boolean; manifest?: Partial<Facts["manifest"]>; worker?: Partial<Facts["worker"]> };
const facts = (change: Change = {}): Facts => ({ secure: change.secure ?? GOOD.secure, manifest: { ...GOOD.manifest, ...change.manifest }, worker: { ...GOOD.worker, ...change.worker } });
const at = { browser: CHROME_MAC, network: "Psinet", provider: "provider (psinet.example)" };
const states = (change: Change, where = at) => Object.fromEntries(diagnose(facts(change), where).checks.map((check) => [check.id, check.state]));

describe("why the browser has not offered to install it", () => {
    // THE MATRIX: what the page found, the verdict, and the state of each check.
    const matrix: [string, Change, "ours" | "clear", Record<string, string>][] = [
        ["everything in order, and no offer", {}, "clear", { secure: "pass", manifest: "pass", worker: "pass" }],
        ["the address is not secure", { secure: false }, "ours", { secure: "fail", manifest: "pass", worker: "pass" }],
        ["the page names no manifest", { manifest: { linked: false } }, "ours", { secure: "pass", manifest: "fail", worker: "pass" }],
        ["the manifest did not come", { manifest: { fetched: "failed", status: 404 } }, "ours", { secure: "pass", manifest: "fail", worker: "pass" }],
        ["the manifest is not JSON", { manifest: { fetched: "not-json" } }, "ours", { secure: "pass", manifest: "fail", worker: "pass" }],
        ["the manifest has no name of either kind", { manifest: { name: "", shortName: undefined } }, "ours", { secure: "pass", manifest: "fail", worker: "pass" }],
        ["a short name alone is a name", { manifest: { name: undefined } }, "clear", { secure: "pass", manifest: "pass", worker: "pass" }],
        ["no start address", { manifest: { startUrl: undefined } }, "ours", { secure: "pass", manifest: "fail", worker: "pass" }],
        ["a display that opens no window", { manifest: { display: "browser" } }, "ours", { secure: "pass", manifest: "fail", worker: "pass" }],
        ["a display that does, by its override", { manifest: { display: "browser", displayOverride: ["window-controls-overlay"] } }, "clear", { secure: "pass", manifest: "pass", worker: "pass" }],
        ["no 512 px icon", { manifest: { icons: [icon(192)] } }, "ours", { secure: "pass", manifest: "fail", worker: "pass" }],
        ["a 192 px icon that is only maskable does not count", { manifest: { icons: [icon(192, { purpose: "maskable" }), icon(512)] } }, "ours", { secure: "pass", manifest: "fail", worker: "pass" }],
        ["an icon whose file did not come", { manifest: { icons: [icon(192), icon(512, { loaded: false })] } }, "ours", { secure: "pass", manifest: "fail", worker: "pass" }],
        ["an icon that was not asked for is not held against it", { manifest: { icons: [icon(192, { loaded: null }), icon(512, { loaded: null })] } }, "clear", { secure: "pass", manifest: "pass", worker: "pass" }],
        ["the manifest prefers another app", { manifest: { preferRelated: true } }, "ours", { secure: "pass", manifest: "fail", worker: "pass" }],
        ["no worker is registered", { worker: { registered: false, controlling: false, answers: null } }, "ours", { secure: "pass", manifest: "pass", worker: "fail" }],
        ["a worker that controls and answers nothing", { worker: { answers: false } }, "ours", { secure: "pass", manifest: "pass", worker: "fail" }],
        ["a worker registered, not in control (a forced reload): nobody's fault", { worker: { controlling: false, answers: null } }, "clear", { secure: "pass", manifest: "pass", worker: "unknown" }],
        ["a worker in control, whose answering could not be timed", { worker: { answers: null } }, "clear", { secure: "pass", manifest: "pass", worker: "pass" }],
        ["a window with no service workers at all (a private one): not said to be ours", { worker: { supported: false, registered: false, controlling: false, answers: null } }, "clear", { secure: "pass", manifest: "pass", worker: "unknown" }],
        ["two things of ours broken", { secure: false, worker: { registered: false, controlling: false, answers: null } }, "ours", { secure: "fail", manifest: "pass", worker: "fail" }],
    ];
    for (const [what, change, verdict, checks] of matrix)
        it(what, () => {
            const found = diagnose(facts(change), at);
            expect(found.verdict).toBe(verdict);
            expect(states(change)).toEqual(checks);
            expect(found.checks.map((check) => check.id)).toEqual(["secure", "manifest", "worker"]);
            expect(found.headline.length).toBeGreaterThan(20);
            expect(found.todo.length).toBeGreaterThan(20);
        });

    it("all in order: nothing is claimed as the cause; the possible ones are named, and the menu is the way", () => {
        const found = diagnose(facts(), at);
        expect(found.headline).toBe("Everything this page can check is in order: Chrome can install Psinet. It has not offered to, which leaves causes this page cannot see:");
        expect(found.causes.join(" ")).toMatch(/closed its offer before: Chrome then holds the offer back/);
        // A PRIVATE WINDOW IS NAMED AS POSSIBLE, never detected.
        expect(found.causes.join(" ")).toMatch(/private window.*A page cannot tell that it is in one/);
        // INSTALLED ALREADY IS THE FIRST POSSIBLE CAUSE, ALWAYS: an empty answer of the browser is no word that it is not
        // (a private window, a Chrome before 140, a manifest without the app's id), and the person is told what the
        // menu then says, in the same words as under the steps.
        expect(found.causes[0]).toBe("It is installed already, and Chrome did not tell this page: if the menu says “Open in …” instead of “Install …”, it is already installed: choose that.");
        expect(found.causes[0]).toContain(ALREADY_IN_MENU.slice(1));
        expect(found.causes).toHaveLength(4);
        // (No check claims that it is not installed.)
        expect(found.checks.map((check) => check.text).join(" ")).not.toMatch(/installed/i);
        expect(found.todo).toBe("What to do: install it from the menu, as shown above. That works whenever these checks pass, except in a private window.");
    });

    it("a failure of ours is said as ours, with what failed, and who puts it right", () => {
        const found = diagnose(facts({ manifest: { fetched: "failed", status: 404 } }), at);
        expect(found.headline).toBe("This is our fault, not yours. Psinet is not set up as it must be for a browser to install it, so Chrome does not offer it.");
        expect(found.checks.find((check) => check.id === "manifest")!.text).toBe("App manifest: the manifest did not come (the answer was 404)");
        expect(found.todo).toMatch(/^It is for the provider \(psinet\.example\) to put right, and nothing on your device is wrong\./);
        // (Chrome on a computer installs any page from its menu: said, with the label of its version.)
        expect(found.todo).toMatch(/Chrome installs any page with “Install page as app…”/);
        expect(diagnose(facts({ worker: { registered: false, controlling: false, answers: null } }), { ...at, browser: EDGE_WIN }).todo).not.toMatch(/any page/);
        expect(found.causes).toEqual([]);
    });

    it("what is wrong with a manifest is said piece by piece", () => {
        expect(manifestProblems(GOOD.manifest)).toEqual([]);
        expect(manifestProblems({ ...GOOD.manifest, name: undefined, shortName: " ", startUrl: "", display: undefined, icons: [] })).toEqual(["it has no name", "it has no start address", "it names no display", "it has no 192 px icon", "it has no 512 px icon"]);
        expect(manifestProblems({ ...GOOD.manifest, display: "browser" })).toEqual(["its display is “browser”, which opens no window of its own"]);
        expect(manifestProblems({ ...GOOD.manifest, fetched: "failed", status: 0 })).toEqual(["the manifest did not come"]);
        expect(iconOf([icon(192, { purpose: "any maskable" })], 192)).toBeDefined();
        expect(iconOf([{ sizes: "192x192 512x512", loaded: null }], 512)).toBeDefined();
    });

    it("the browser is called what it is", () => {
        expect(diagnose(facts(), { ...at, browser: EDGE_WIN }).headline).toMatch(/Edge can install Psinet/);
        expect(diagnose(facts(), { ...at, browser: { family: "chromium", os: "linux", major: 131 } }).headline).toMatch(/this browser can install Psinet/);
        expect(diagnose(facts(), { ...at, browser: { family: "chromium", os: "linux", major: 131 } }).causes[1]).toMatch(/^You closed its offer before: This browser then holds/);
        expect(diagnose(facts(), { ...at, browser: EDGE_WIN }).causes[0]).toMatch(/^It is installed already, and Edge did not tell this page: if the menu says “Open in …”/);
    });

    it("THE DOCK'S OWN MANIFEST, as built, passes every check this page makes of one, and names itself as the related web app, never preferred", () => {
        const file = JSON.parse(fs.readFileSync(path.join(path.dirname(new URL(import.meta.url).pathname), "../public/manifest.webmanifest"), "utf8"));
        expect(manifestProblems({ linked: true, fetched: "ok", name: file.name, shortName: file.short_name, startUrl: file.start_url, display: file.display, icons: file.icons.map((icon: { sizes: string; type: string; purpose: string }) => ({ ...icon, loaded: true })), preferRelated: file.prefer_related_applications === true })).toEqual([]);
        // (The app's id, without which a browser on a computer does not answer, is the worker's to write in: sw-core.test.ts.)
        expect(file.related_applications).toEqual([{ platform: "webapp", url: "/manifest.webmanifest" }]);
        expect(file.id).toBe("/");
        expect(file.prefer_related_applications).toBe(false);
    });
});
