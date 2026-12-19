import { describe, expect, it } from "vitest";

import { BAR, cleanMeta, ofABuild, personalise, routeOf, shellCache, stale } from "./sw-core";

const origin = "https://home.net.example";
const kept = new Set(["/index.html", "/opener.html", "/assets/index-AbC12345.js", "/icons/icon-192.png", "/manifest.webmanifest"]);
const get = (path: string, mode?: string, method = "GET") => routeOf({ method, url: `${origin}${path}`, mode }, origin, kept);

describe("what the worker answers, and from where", () => {
    it("every address of the dock is the kept page", () => {
        for (const path of ["/", "/@forum/", "/@forum/c/bitcoin-discussion", "/@vserver/#get", "/?welcome=alice&invite=1z", "/index.html"]) expect(get(path, "navigate"), path).toBe("shell");
    });
    it("an app's place in the dock that ENDS LIKE A FILE too: the site lists `/@` as its routes, and the node answers the same (#2740)", () => {
        for (const path of ["/@auth-multi/new.html", "/@profiles/welcome.html", "/@ipfs/@alice/docs/hello.cpp", "/@forum/a.b/c.d?x=1#f", "/@x.js"]) expect(get(path, "navigate"), path).toBe("shell");
        // (However the path is spelled: the names once, decoded as the node decodes.)
        for (const path of ["//@forum//new.html", "/%40forum/new.html", "/%40forum/%ff.html"]) expect(get(path, "navigate"), path).toBe("shell");
        // What `/@` does not begin is not the dock's page for it: a file's name that names nothing is the node's to answer.
        for (const path of ["/assets/nothing.js", "/nothing.html", "/x/@forum/new.html", "/a@.js"]) expect(get(path, "navigate"), path).toBe("pass");
        // A FILE OF THE SHELL IS STILL THE FILE, under a listed path too.
        const under = new Set([...kept, "/@x/y.js"]);
        expect(routeOf({ method: "GET", url: `${origin}/@x/y.js`, mode: "navigate" }, origin, under)).toBe("file");
        // Only a visit is answered with the page: what a page fetches there is the network's, as before.
        expect(get("/@auth-multi/new.html")).toBe("pass");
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
    it("is the file as built until the page has said anything", () => expect(personalise(file, {})).toEqual(file));
    it("carries through what the file says of itself as a related app (by which a page asks the browser whether the dock is installed): the worker adds and removes nothing of it", () => {
        const related = { ...file, related_applications: [{ platform: "webapp", url: "/manifest.webmanifest" }], prefer_related_applications: false };
        const made = personalise(related, { name: "Psinet", scheme: "light" });
        expect(made.related_applications).toEqual(related.related_applications);
        expect(made.prefer_related_applications).toBe(false);
    });
    it("carries the network's own name, and the bar's colour in the scheme in use", () => {
        const made = personalise(file, { name: "Fractally", scheme: "light" });
        expect(made).toMatchObject({ name: "Fractally", short_name: "Fractally", theme_color: BAR.light, background_color: BAR.light });
        expect([made.id, made.start_url, made.scope, made.icons]).toEqual([file.id, file.start_url, file.scope, file.icons]);
    });
    it("makes up no short form of a long name", () => {
        const made = personalise(file, { name: "psibase.localhost" });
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
