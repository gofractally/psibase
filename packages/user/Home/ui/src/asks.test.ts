import { readFileSync, readdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import { describe, expect, it } from "vitest";

import { dockMayAsk, isThroughHome, mayAskApps, pathThroughHome, throughHome, whoOf } from "./asks";
import { byId } from "./brand-core";
import { listAddress } from "./downloads-core";
import { type StoreCard, dockOf, keepDock, keptDock, namedOf, pictureOf } from "./store";

const WALLET: StoreCard = { account: "tokens", name: "Wallet", line: "Send and receive.", category: "money", icon: "/listing/tokens/icon?v=b1", preAdded: true };
const VISITORS = [null, undefined, ""] as const;

describe("a visitor's Home asks nothing of other apps", () => {
    it("there is an address to ask at only for an account that is signed in (fault caught: an address made for a visitor, or before it is known who is signed in)", () => {
        expect(mayAskApps("alice")).toBe(true);
        expect(throughHome("alice", "appstore", "/graphql")).toBe("/proxy/appstore/graphql");
        for (const nobody of VISITORS) {
            expect(mayAskApps(nobody), String(nobody)).toBe(false);
            for (const [app, path] of [["appstore", "/graphql"], ["appstore", "/listing/tokens/icon"], ["branding", "/graphql"], ["ipfs", "/@home/downloads/downloads.pjson"], ["tokens", "/"]])
                expect(throughHome(nobody, app, path), `${String(nobody)} ${app}${path}`).toBeUndefined();
        }
    });

    it("an address is of an app by its account name and of a path of it, and nothing else is one", () => {
        for (const [app, path] of [["", "/x"], ["App", "/x"], ["a/b", "/x"], ["..", "/x"], ["tokens-", "/x"], ["tokens", "x"], ["tokens", ""], ["x".repeat(25), "/"]])
            expect(throughHome("alice", app, path), `${app} ${path}`).toBeUndefined();
        expect(throughHome("alice", "x-admin", "/")).toBe("/proxy/x-admin/");
    });

    it("the store's list gives a visitor no picture to ask for: the app keeps its letter (fault caught: a picture's address built for a visitor)", () => {
        expect(pictureOf(WALLET.icon, "alice")).toBe("/proxy/appstore/listing/tokens/icon?v=b1");
        for (const nobody of VISITORS) {
            expect(pictureOf(WALLET.icon, nobody), String(nobody)).toBe("");
            expect(dockOf([WALLET], [], nobody)).toEqual([{ app: "tokens", name: "Wallet", about: "Send and receive." }]);
            expect(namedOf(WALLET, nobody)).toEqual({ app: "tokens", name: "Wallet", about: "Send and receive." });
        }
        expect(namedOf(WALLET, "alice")?.icon).toBe("/proxy/appstore/listing/tokens/icon?v=b1");
    });

    it("what the device kept of an account's dock gives its pictures back to that account and to nobody else", () => {
        const dock = dockOf([WALLET], [], "alice");
        const kept = keepDock(null, "alice", dock);
        expect(keptDock(kept, "alice")).toEqual(dock);
        // (A copy kept under no account's name, however it came to be there: no picture is asked for from it.)
        const stray = JSON.stringify({ "": dock });
        expect(keptDock(stray, "")?.every((app) => app.icon === undefined)).toBe(true);
        expect(isThroughHome(dock[0].icon, "appstore", "/listing/tokens/")).toBe(true);
        expect(isThroughHome("/proxy/appstore-evil/listing/tokens/icon", "appstore", "/listing/tokens/")).toBe(false);
        expect(isThroughHome("https://evil.example/proxy/appstore/listing/tokens/icon", "appstore", "/listing/tokens/")).toBe(false);
        expect(pathThroughHome(dock[0].icon!, "appstore")).toBe("/listing/tokens/icon?v=b1");
    });

    it("the network's profile and the downloads have no address for a visitor either", () => {
        for (const nobody of VISITORS) {
            expect(byId(nobody, "bafkreiabc")).toBeUndefined();
            expect(listAddress(nobody)).toBeUndefined();
        }
        expect(listAddress("alice")).toBe("/proxy/ipfs/@home/downloads/downloads.pjson");
    });

    it("who a page of Home's is open as is the node's word, and what does not say is not taken for an account", () => {
        expect(whoOf({ account: "alice" })).toBe("alice");
        expect(whoOf({ account: null })).toBe(null);
        expect(whoOf({ account: "" })).toBe(null);
        for (const not of [undefined, null, "alice", 7, {}, { account: 7 }, { account: "Not An Account" }, { account: ["alice"] }]) expect(whoOf(not), JSON.stringify(not)).toBeUndefined();
    });

    // THE RULE, HELD TO THE SOURCE: an address at Home's own host for something of another app is made in asks.ts
    // and nowhere else. A request written anywhere else would be one nobody asked "for whom?" of.
    // Planted and caught here: `fetch("/proxy/appstore/graphql", …)` in main.ts, where a visitor's dock starts.
    it("no source of Home's writes such an address itself: asks.ts makes every one (fault caught: the dock fetches the store's list by an address of its own writing)", () => {
        const src = dirname(fileURLToPath(import.meta.url));
        const written: string[] = [];
        // (Every source under `src/`, in whatever folder: `*.ts` and `*.tsx`, the tests apart.)
        for (const file of readdirSync(src, { recursive: true }) as string[]) {
            if (!/\.tsx?$/.test(file) || /\.test\.tsx?$/.test(file) || file === "asks.ts") continue;
            const code = readFileSync(join(src, file), "utf8")
                .replace(/\/\*[\s\S]*?\*\//g, (comment) => comment.replace(/[^\n]/g, ""))
                .split("\n")
                .map((line) => line.replace(/^\s*\/\/.*$/, "").replace(/\s\/\/ .*$/, ""));
            // (In a string of any kind: the door's name followed by an app's name or by a value put in there.)
            code.forEach((line, i) => /["'`]\/proxy\/(?:[a-z@]|\$\{)/.test(line) && written.push(`${file}:${i + 1}: ${line.trim().slice(0, 120)}`));
        }
        expect(written).toEqual([]);
    });
});

describe("which apps' plugins the dock's own questions may go to (`dockMayAsk`, with what the dock's page knows of the app)", () => {
    /** An app the store does not list, that is not the dock itself, and that is no auth service on the stack of roles in use. */
    const unknown = { listed: false, dock: false, onStack: false };
    it("an app the store lists", () => {
        expect(dockMayAsk("forum-hub2", { ...unknown, listed: true })).toBe(true);
    });
    it("the dock itself, whose own plugin keeps its settings file", () => {
        expect(dockMayAsk("home", { ...unknown, dock: true })).toBe(true);
    });
    it("an auth service on the stack of roles in use", () => {
        expect(dockMayAsk("auth-multi", { ...unknown, onStack: true })).toBe(true);
    });
    it("LISTED OR NOT, the four of the network's own that the dock names: the hosts registry, the key directory, the role registry and profiles", () => {
        for (const app of ["hosts", "key-roots", "roles", "profiles"]) expect(dockMayAsk(app, unknown), app).toBe(true);
    });
    it("NO OTHER APP THAT THE STORE DOES NOT LIST, WHATEVER IT IS CALLED: `invite`, `contacts`, `favor` and `www` are refused as any app is", () => {
        for (const app of ["invite", "contacts", "favor", "www", "forum-hub2", "tokens", "vserver", ""]) expect(dockMayAsk(app, unknown), app).toBe(false);
    });
});
