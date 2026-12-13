import { describe, expect, it } from "vitest";

import { BAR, cleanMeta, ofABuild, personalise, routeOf, shellCache, stale } from "./sw-core";

const origin = "https://home.net.example";
const kept = new Set(["/index.html", "/opener.html", "/assets/index-AbC12345.js", "/icons/icon-192.png", "/manifest.webmanifest"]);
const get = (path: string, mode?: string, method = "GET") => routeOf({ method, url: `${origin}${path}`, mode }, origin, kept);

describe("what the worker answers, and from where", () => {
    it("every address of the dock is the kept page", () => {
        for (const path of ["/", "/@forum/", "/@forum/c/bitcoin-discussion", "/@vserver/#get", "/?welcome=alice&invite=1z", "/index.html"]) expect(get(path, "navigate"), path).toBe("shell");
    });
    it("the shell's own files are the kept ones, by their plain names", () => {
        expect(get("/assets/index-AbC12345.js")).toBe("file");
        expect(get("/icons/icon-192.png")).toBe("file");
        expect(get("/opener.html", "navigate")).toBe("file");
        expect(get("/assets/index-AbC12345.js?x=1")).toBe("pass");
        expect(get("/assets/other-ZzZ99999.js")).toBe("pass");
    });
    it("the manifest is the worker's to write", () => {
        expect(get("/manifest.webmanifest")).toBe("manifest");
        expect(get("/manifest.webmanifest?m=abc")).toBe("manifest");
    });
    it("the network's shared scripts are asked of the network first", () => {
        for (const path of ["/common/account.js", "/common/common-lib.js", "/common/rootdomain.mjs"]) expect(get(path), path).toBe("library");
    });
    it("but not the script of one person's preferences or settings: by the cookie, never kept", () => {
        for (const path of ["/common/preferences.js", "/common/settings.js", "/common/user-settings.mjs"]) expect(get(path), path).toBe("pass");
    });
    it("NOTHING of an account, a query or a transaction is touched", () => {
        for (const path of ["/common/whoami", "/common/rootdomain", "/common/tapos/head", "/proxy/www/graphql", "/proxy/invite/graphql?query=x", "/proxy/profiles/avatar/alice", "/common/account.js?as=alice", "/sw.js", "/graphql"]) expect(get(path), path).toBe("pass");
        expect(get("/common/whoami", "navigate")).toBe("pass");
        expect(get("/proxy/x/y", "navigate")).toBe("pass");
        expect(get("/@profiles/welcome.html", "navigate")).toBe("pass");
        expect(get("/", "navigate", "POST")).toBe("pass");
        expect(get("/proxy/transact/push_transaction", undefined, "POST")).toBe("pass");
        expect(get("/assets/index-AbC12345.js", undefined, "HEAD")).toBe("pass");
    });
    it("nothing of another origin is touched", () => {
        expect(routeOf({ method: "GET", url: "https://forum.net.example/", mode: "navigate" }, origin, kept)).toBe("pass");
        expect(routeOf({ method: "GET", url: "https://supervisor.net.example/common/account.js" }, origin, kept)).toBe("pass");
        expect(routeOf({ method: "GET", url: "not an address" }, origin, kept)).toBe("pass");
    });
});

describe("the manifest as sent", () => {
    const file = { id: "/", name: "Home", short_name: "Home", start_url: "/", scope: "/", theme_color: "#151923", background_color: "#151923", icons: [{ src: "/icons/icon-192.png" }] };
    const at = "https://home.net.example";
    it("is the file as built until the page has said anything", () => expect(personalise(file, {}, at)).toEqual(file));
    // WHAT CHROMIUM ASKS OF THE ENTRY (README, decision 44): on a computer `getInstalledRelatedApps()` passes over an
    // entry of platform "webapp" that has no `id`, and takes the id only as a whole address.
    it("THE APP'S ID IS WRITTEN INTO THE ENTRY BY WHICH THE MANIFEST NAMES ITSELF, as a whole address at the host it is served from: without it a browser on a computer never says the dock is installed", () => {
        const related = { ...file, related_applications: [{ platform: "webapp", url: "/manifest.webmanifest" }], prefer_related_applications: false };
        const made = personalise(related, { name: "Psinet", scheme: "light" }, at);
        expect(made.related_applications).toEqual([{ platform: "webapp", url: "/manifest.webmanifest", id: "https://home.net.example/" }]);
        expect(made.prefer_related_applications).toBe(false);
        // (With nothing said by the page too: the id does not wait for the name.)
        expect(personalise(related, {}, "http://home.psibase.localhost:8180").related_applications).toEqual([{ platform: "webapp", url: "/manifest.webmanifest", id: "http://home.psibase.localhost:8180/" }]);
        // (The file is not changed under the worker.)
        expect(related.related_applications).toEqual([{ platform: "webapp", url: "/manifest.webmanifest" }]);
    });
    it("the id is the manifest's own id, else its start address; an entry of another platform is left as it is", () => {
        const other = { platform: "play", id: "com.example.app" };
        expect(personalise({ ...file, id: "/dock", related_applications: [{ platform: "webapp" }, other] }, {}, at).related_applications).toEqual([{ platform: "webapp", id: "https://home.net.example/dock" }, other]);
        expect(personalise({ start_url: "/start", related_applications: [{ platform: "webapp" }] }, {}, at).related_applications).toEqual([{ platform: "webapp", id: "https://home.net.example/start" }]);
        expect("related_applications" in personalise(file, {}, at)).toBe(false);
    });
    it("carries the network's own name, and the bar's colour in the scheme in use", () => {
        const made = personalise(file, { name: "Fractally", scheme: "light" }, at);
        expect(made).toMatchObject({ name: "Fractally", short_name: "Fractally", theme_color: BAR.light, background_color: BAR.light });
        expect([made.id, made.start_url, made.scope, made.icons]).toEqual([file.id, file.start_url, file.scope, file.icons]);
    });
    it("makes up no short form of a long name", () => {
        const made = personalise(file, { name: "psibase.localhost" }, at);
        expect(made.name).toBe("psibase.localhost");
        expect("short_name" in made).toBe(false);
    });
    it("takes only a short line of text and one of two schemes from the page", () => {
        expect(cleanMeta({ name: "  A\nB\u0000  ", scheme: "pink" })).toEqual({ name: "A B" });
        expect(cleanMeta({ name: "x".repeat(200), scheme: "dark" })).toEqual({ name: "x".repeat(45), scheme: "dark" });
        expect(cleanMeta({ name: 7 })).toEqual({});
        expect(cleanMeta(null)).toEqual({});
    });
});

describe("builds", () => {
    it("the caches of other builds go when one takes over; nothing else is touched", () => {
        expect(stale([shellCache("a"), shellCache("b"), "home-library", "home-meta", "somebody-else"], "b")).toEqual([shellCache("a")]);
    });
});

describe("a file of another build", () => {
    const origin = "https://home.example.org";
    it("is a hashed script or style of the dock's own origin, asked for plainly", () => {
        expect(ofABuild({ method: "GET", url: `${origin}/assets/index-AbCd1234.js` }, origin)).toBe(true);
        expect(ofABuild({ method: "GET", url: `${origin}/assets/index-AbCd1234.css` }, origin)).toBe(true);
    });
    it("is never a question, a write, the node's own, or another origin's", () => {
        expect(ofABuild({ method: "POST", url: `${origin}/assets/x.js` }, origin)).toBe(false);
        expect(ofABuild({ method: "GET", url: `${origin}/assets/x.js?who=me` }, origin)).toBe(false);
        expect(ofABuild({ method: "GET", url: `${origin}/common/whoami` }, origin)).toBe(false);
        expect(ofABuild({ method: "GET", url: `${origin}/proxy/x/assets/y.js` }, origin)).toBe(false);
        expect(ofABuild({ method: "GET", url: "https://forum.example.org/assets/x.js" }, origin)).toBe(false);
        expect(ofABuild({ method: "GET", url: "not an address" }, origin)).toBe(false);
    });
});
