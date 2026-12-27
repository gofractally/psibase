// HOW THE DOCK'S PAGE (main.ts) USES THE OPEN APPS, THE PANEL AND THE STARS OF BEFORE. main.ts is the page itself and
// is not loaded here: it is read, as website.test.ts and own-address.test.ts read it. What open-apps.ts, net-panel.ts
// and starred.ts do is held by their own tests; here, that the page hands them what is its own and goes through them.
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const main = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
/** A function of the page's, from its name to the first line that closes it. */
const body = (name: string) => {
    const from = main.indexOf(`const ${name} = (`);
    if (from < 0) throw new Error(`main.ts has no ${name}`);
    return main.slice(from, main.indexOf("\n};", from));
};
/** What the page hands `openApps`: from its call to the line that closes it. */
const handed = main.slice(main.indexOf("const opens = openApps<"), main.indexOf("\n});", main.indexOf("const opens = openApps<")));

describe("the open apps are the dock's own frames", () => {
    it("the list is made of the dock's own records: its frames and what it keeps of each page beside them", () => {
        expect(handed).toContain("books: { frames, titles, heights, greeted, silent, slots, left },");
    });
    it("what a frame had open through the dock is closed when it goes: the dock's own `forget`", () => {
        expect(handed).toContain("forget: (frame) => forget(frame),");
    });
    it("which app is in front is said at every draw, before the bar and the panels are drawn", () => {
        const draw = body("draw");
        expect(draw).toContain("opens.seen(active);");
        expect(draw.indexOf("opens.seen(active);")).toBeLessThan(draw.indexOf("drawPanels();"));
        expect(handed).toContain("front: () => active,");
    });
    it("the panel is handed the open apps as the dock names them, and the app in front", () => {
        const panel = body("netPanel");
        expect(panel).toContain('open: opens.list().map((app) => ({ app, name: appOf(app)?.name ?? app, about: appOf(app)?.about ?? "" })),');
        expect(panel).toContain("front: active,");
        expect(panel).toContain('narrow: document.body.dataset.width === "narrow",');
    });
    it("the account changed, and every frame is taken away: the order of before is forgotten", () => {
        expect(body("unloadAll")).toContain("opens.clear();");
    });
});

describe("a close, in the page", () => {
    it("a press on a close closes that app, and no other press does", () => {
        expect(main).toContain('if (t.hasAttribute(NET_CLOSE)) return closeApp(t.getAttribute(NET_CLOSE) ?? "", event.detail === 0);');
        expect(body("closeApp")).toContain("opens.close(app)");
        expect(main.split("opens.close(").length - 1).toBe(1);
    });
    it("a press on a close is heard: the page's one listener looks for it", () => {
        expect(main).toMatch(/const t = target\.closest<HTMLElement>\(`[^`]*\[\$\{NET_CLOSE\}\][^`]*`\);/);
    });
    it("what is on top of the stage for the app goes first, as for an app that left the list: one function for both", () => {
        expect(handed).toContain("dropOnTop((other) => other === app);");
        expect(body("dropGone")).toContain("dropOnTop((app) => goes.onTop.includes(app));");
        const onTop = body("dropOnTop");
        expect(onTop).toContain("if (asking && (gone(asking.app) || gone(asking.askerApp))) endAsking(true);");
        expect(onTop).toContain("if ((wanted && gone(wanted.app)) || (outside && gone(outside.app))) closeOutside();");
        expect(onTop).toContain("if (hostWanted && gone(hostWanted.app)) dropHost();");
    });
    it("nothing is kept of where the app was: it opens at its first page the next time", () => {
        expect(handed).toMatch(/unkept: \(app\) => \{\s*closed\(desk, app\);\s*save\(\);\s*\},/);
    });
    it("THE APP IN FRONT CLOSED: the home screen, as the panel's own Home shows it", () => {
        expect(handed).toContain("home: () => goHome(),");
        expect(body("goHome")).toMatch(/storeUp = false;\s*drawDesktop\(\);\s*showDesktop\(true\);\s*$/);
        expect(main).toMatch(/case "desktop":\s*closePanel\(\);\s*(?:\/\/[^\n]*\s*)*return goHome\(\);/);
    });
    it("an app behind closed: what the dock shows is drawn again", () => {
        expect(handed).toContain("draw: () => draw(),");
    });
});

describe("an app that left the account's list", () => {
    it("its frame is taken away by the function a close uses, and the page holds no copy of it", () => {
        const gone = body("dropGone");
        expect(gone).toContain("for (const app of goes.frames) opens.drop(app);");
        expect(gone).not.toMatch(/frames\.delete|titles\.delete|heights\.delete|greeted\.delete|\.remove\(\)/);
    });
});

describe("the stars of before, in the page", () => {
    it("THE PAGE NEVER NAMES THEM: not the setting, not what a device kept of them, no star, no list of every app", () => {
        expect(main).not.toMatch(/favourite|\bfavs\b|data-star|net-all|net-main|"All apps"/i);
    });
    it("EVERY WRITE OF THE SETTINGS A PRESS CAUSES IS WITHOUT THEM", () => {
        expect(body("putSettings")).toContain("settings.set(withoutStars({ ...riding, ...values }));");
    });
    it("the settings are written nowhere else but for the one key those writes name", () => {
        const writes = [...main.matchAll(/\b(?:settings|mine|made)\??\.set\(([^\n]*)/g)].map((found) => found[1]);
        expect(writes.length).toBeGreaterThan(1);
        expect(writes.filter((write) => !write.startsWith("withoutStars(") && !write.startsWith("{ hostsRefused: "))).toEqual([]);
    });
    it("the home screen is handed the person's apps through the seeding, with the settings as they are", () => {
        expect(body("drawLauncher")).toMatch(/apps: seeded\(\[\.\.\.apps, [^\n]*\]\.map\(pictured\), settings\?\.get\(\)\),\s*kept: settings\?\.get\(\)\.launcher,/);
    });
});
