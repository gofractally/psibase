// The network's menu ends with the network's website (website.ts; the row is drawn by net-panel.ts, as main.ts `netPanel` hands it).
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

import { websiteRow } from "./website";

describe("the network's website, from the network's menu", () => {
    it("is named by the network's name, and leads to the network's front page on this network", () => {
        expect(websiteRow("psiber.net", { protocol: "https:", host: "home.psiber.net" })).toEqual({ label: "psiber.net website", href: "https://www.psiber.net/" });
        // (The network's root is everything after Home's own label, port and all.)
        expect(websiteRow("Lab", { protocol: "https:", host: "home.a.b.lvh.me:8443" }).href).toBe("https://www.a.b.lvh.me:8443/");
    });
    const main = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
    const panel = main.slice(main.indexOf("const netPanel = ()"), main.indexOf("\n};", main.indexOf("const netPanel = ()")));
    it("THE ROW (the menu's last, a link in this tab: net-panel.test.ts) is handed that name and that address by the dock", () => {
        expect(panel).toMatch(/const website = websiteRow\(networkLabel\(\), here\);/);
        expect(panel).toMatch(/\bwebsite,\s*\}\);\s*$/);
    });
    it('IN PLACE OF "About this network": there is no such row and no such view', () => {
        expect(main).not.toMatch(/net-about|"about"|About this network/);
    });
});
