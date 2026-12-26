// THIS HOST IS NEVER THE APP ENTERED BECAUSE ANOTHER NAME'S HOST ANSWERED FROM IT (destination.ts `resolveAppOrigin`;
// gofractally/psibase#2801). Any account may have the node redirect its own host to any other, the supervisor's
// among them, and a link names the app a sign-in page is opened for. Asked `supervisor`: `supervisor`. Asked
// anything else: never `supervisor`, wherever that name's host answered from.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { readDestination, resolveAppOrigin } from "./destination";

const ROOT = "net.test:8443";
const at = (app: string) => `https://${app}.${ROOT}`;
/** The app a sign-in page takes the destination for, from the origin that serves it (main.ts `start`: `served`). */
const servedBy = (origin: string) => new URL(origin).host.split(".")[0];

describe("the host that serves an app, for a page that sends a visitor and a session there", () => {
    /** Where the node's answer for each asked host comes from, after its redirects. */
    let lands: Record<string, string>;
    const asked: string[] = [];
    beforeEach(() => {
        (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(`${at("supervisor")}/sign-in.html`);
        lands = {};
        asked.length = 0;
        vi.stubGlobal("fetch", async (url: string) => {
            asked.push(url);
            return { url: lands[new URL(url).origin] ?? url };
        });
    });

    it("ASKED ANY OTHER NAME, WHOSE HOST ANSWERS FROM THIS ONE: the answer is the name that was asked, and the app is never `supervisor`", async () => {
        // (As a link gives it: the word `supervisor` itself is refused where the address is read; this name is not.)
        const { app } = readDestination(new URLSearchParams("app=evil1app&path=/"));
        expect(app).toBe("evil1app");
        for (const landing of [`${at("supervisor")}/common/rootdomain`, `${at("supervisor")}/`, `${at("supervisor")}/sign-in.html?app=home`]) {
            lands[at("evil1app")] = landing;
            const origin = await resolveAppOrigin(app);
            expect(origin, landing).toBe(at("evil1app"));
            expect(servedBy(origin), landing).not.toBe("supervisor");
        }
        expect(asked).toEqual(Array(3).fill(`${at("evil1app")}/common/rootdomain`));
        // (The network's own names are no exception.)
        lands[at("www")] = `${at("supervisor")}/common/rootdomain`;
        expect(await resolveAppOrigin("www")).toBe(at("www"));
    });

    it("ASKED `supervisor`: `supervisor`, its own origin (the host of this page; what a sign-in page ends this host's own session at)", async () => {
        expect(await resolveAppOrigin("supervisor")).toBe(at("supervisor"));
        expect(asked).toEqual([`${at("supervisor")}/common/rootdomain`]);
    });

    it("A NAME WHOSE HOST ANSWERS FROM ANOTHER APP'S HOST is followed to it, as before: an old name to the new one, the network's name to its front page", async () => {
        lands[at("oldname")] = `${at("newname")}/common/rootdomain`;
        expect(await resolveAppOrigin("oldname")).toBe(at("newname"));
        expect(servedBy(await resolveAppOrigin("oldname"))).toBe("newname");
        // (A host whose name only begins as this one's does is another app's.)
        lands[at("oldname")] = `${at("supervisor2")}/common/rootdomain`;
        expect(await resolveAppOrigin("oldname")).toBe(at("supervisor2"));
    });

    it("the sign-in page takes the app from this answer and from nothing else, and the switching page takes no name but the one asked (main.ts, switch.ts)", () => {
        const main = readFileSync(resolve(import.meta.dirname, "main.ts"), "utf8");
        expect(main).toMatch(/const served = new URL\(await resolveAppOrigin\(destination\.app\)\)\.host\.split\("\."\)\[0\];\s*if \(APP_NAME\.test\(served\)\) \{\s*servedAt = served;\s*destination\.app = served;/);
        // (Nothing else writes the destination's app but the name the plugins know the same host by; and, in a tab
        // that is back from the vault's own page, the name its own record of that round has, which is one of these
        // two, written when the round set out from this very address: `resumeHandOver`, enter.ts `returnsTo`.)
        expect(main.match(/destination\.app = [^;]+;/g)).toEqual([
            "destination.app = kept.app;",
            "destination.app = servedAt === network ? \"www\" : servedAt;",
            "destination.app = served;",
        ]);
        const page = readFileSync(resolve(import.meta.dirname, "switch.ts"), "utf8");
        expect(page).toMatch(/const appOrigin = await resolveAppOrigin\(app\);\s*if \(new URL\(appOrigin\)\.host\.split\("\."\)\[0\] !== app\) return toSignIn\(\);/);
    });
});
