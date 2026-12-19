// AN ADDRESS THE DOCK WRITES IS AN ADDRESS THAT LOADS (gofractally/psibase#2740). The dock writes an app's place into
// its own address as the app reports it, `/@auth-multi/new.html`; loaded by itself (a reload, a bookmark, a link
// sent to somebody) that address goes to the node, or to the dock's worker where there is one. Both must answer it
// with the dock's page, whatever the place ends in: the dock's site says so in its `_routes` (`/@`).
//
// The node's rule is Rust (packages/user/Ipfs); test/node-site.ts mirrors it for these tests, and the walk
// e2e/address-reload.mjs asks a real node. The worker's rule is the worker's own (sw-core.ts `routeOf`).
import { describe, expect, it } from "vitest";

import listed from "../../site-settings/_routes?raw";
import { address, parse } from "./desk";
import { ROUTES, routeOf } from "./sw-core";
import { type Site, nodeAnswers, routesOf } from "./test/node-site";

const origin = "https://home.net.example";
/** The dock's site as it is installed: the shell's files, the client plugin, and its settings (site-settings/). */
const site: Site = new Set(["/index.html", "/opener.html", "/ways.html", "/sw.js", "/manifest.webmanifest", "/assets/index-AbC12345.js", "/icons/icon-192.png", "/client/client-plugin.wasm", "/_spa", "/_csp", "/_csp-paths", "/_immutable.txt", "/_routes"]);
/** What the worker keeps of it. */
const kept = new Set(["/index.html", "/opener.html", "/ways.html", "/manifest.webmanifest", "/assets/index-AbC12345.js", "/icons/icon-192.png"]);

/** What a browser asks for when the address is loaded by itself: the node is sent the path and the query. */
const asked = (at: string) => new URL(`${origin}${at}`);
const node = (at: string) => nodeAnswers(site, `${asked(at).pathname}${asked(at).search}`, listed);
const worker = (at: string) => routeOf({ method: "GET", url: asked(at).href, mode: "navigate" }, origin, kept);

/** Places as apps report them: with and without an ending, with a query and a fragment, a name with a dot in the middle of the path, another account's files. */
const PLACES = ["/", "/c/bitcoin-discussion", "/new.html", "/new.html?x=1#f", "/x.html/", "/a.b/c", "/.well-known", "/c?x=a.b#d.e", "/@alice/docs/hello.cpp", "/a/b/c.d.e", "/a b.html", "/a%2Fb.html", "/%E2%82%AC.html", "/x.html//y.js", "/welcome.html?inviter=alice&invite=1z"];
const APPS = ["auth-multi", "forum", "ipfs", "tokens"];

describe("the dock's own list of its routes", () => {
    it("is a file the node uses (whole or not at all), and lists every place of an app: `/@`", () => {
        expect(routesOf(listed)).toEqual(["/@"]);
        // (What the worker was built with is that file, line for line.)
        expect(ROUTES).toEqual(routesOf(listed));
    });
});

describe("an address the dock writes, loaded by itself", () => {
    it("is written as it always was: the app, then its place as the app has it", () => {
        expect(address("auth-multi", "/new.html")).toBe("/@auth-multi/new.html");
        for (const app of APPS) for (const place of PLACES) expect(address(app, place), `${app} ${place}`).toBe(`/@${app}${place}`);
    });
    it("is the dock's page at the node and at the worker alike, WHATEVER THE PLACE ENDS IN", () => {
        for (const app of APPS)
            for (const place of PLACES) {
                const at = address(app, place);
                expect(node(at), `the node, ${at}`).toBe("page");
                expect(worker(at), `the worker, ${at}`).toBe("shell");
            }
    });
    it("and names the same app and place again when it is read", () => {
        for (const app of APPS)
            for (const place of PLACES) {
                const url = asked(address(app, place));
                // (As a browser writes the place: a space as `%20`.)
                const written = new URL(`https://${app}.net.example${place}`);
                expect(parse(url.pathname, url.search, url.hash), `${app} ${place}`).toEqual({ app, path: `${written.pathname}${written.search}${written.hash}` });
            }
    });
    it("every spelling of such an address is that address, at both: names once, decoded as the node decodes", () => {
        for (const at of ["//@forum//new.html", "/%40forum/new.html", "/%40forum/new%2Ehtml", "/@forum/%ff.html", "/%40forum/%ff.html", "/@x.js", "/@"]) {
            expect(node(at), `the node, ${at}`).toBe("page");
            expect(worker(at), `the worker, ${at}`).toBe("shell");
        }
    });
});

describe("what is not an app's place is answered as it was", () => {
    it("a file of the shell is the file, at both", () => {
        for (const at of ["/opener.html", "/ways.html", "/assets/index-AbC12345.js", "/icons/icon-192.png"]) {
            expect(node(at), `the node, ${at}`).toBe("file");
            expect(worker(at), `the worker, ${at}`).toBe("file");
        }
    });
    it("a file's name that names nothing is the dock's page at neither: the worker leaves it to the node, which says not found", () => {
        for (const at of ["/assets/nothing.js", "/nothing.html", "/x/@forum/new.html", "/a@.js", "/assets/@forum.js", "/_immutable.txt"]) {
            expect(node(at), `the node, ${at}`).toBe("not-found");
            expect(worker(at), `the worker, ${at}`).toBe("pass");
        }
    });
    it("the dock's own page and a path with no ending are the page, as before", () => {
        for (const at of ["/", "/?welcome=alice&invite=1z", "/some/route", "/#settings"]) {
            expect(node(at), `the node, ${at}`).toBe("page");
            expect(worker(at), `the worker, ${at}`).toBe("shell");
        }
    });
});
