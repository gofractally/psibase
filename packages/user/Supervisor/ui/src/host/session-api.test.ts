// @vitest-environment node
// What a page's own chrome is given besides its plugin (the account menu):
// the network's name, asked by the host, and the addresses of the sign-in
// pages. (`session` itself: session-reader.test.ts; the frame's listener:
// e2e/client-host.mjs, in a browser.)
import { afterEach, describe, expect, it, vi } from "vitest";

import { account } from "@psibase/common-lib/account";

import { ClientHost, type HostDeps, type Payload } from "./host";
import { channelOf } from "../test/named";

const page = (app = "tokens") => {
    const got: Payload[] = [];
    return { channel: channelOf({ app, send: (p: Payload) => void got.push(p) }), got };
};
const turns = () => new Promise((r) => setTimeout(r, 5));
const answer = (value: unknown) => new TextEncoder().encode(JSON.stringify(value));

describe("the network's name", () => {
    const host = (stamped: HostDeps["stamped"]) => new ClientHost({ stamped } as unknown as HostDeps);
    it("is one query of the branding service by the host, kept with its block: a second page is answered from it", async () => {
        const asked: [string, string, string][] = [];
        const h = host(async (app, contentType, body) => {
            asked.push([app, contentType, new TextDecoder().decode(body)]);
            return { body: answer({ data: { networkName: "psibase" } }), block: 41 };
        });
        const [a, b] = [page(), page("symbol")];
        h.networkName(a.channel, 1);
        h.networkName(b.channel, 9);
        await turns();
        h.networkName(a.channel, 2);
        await turns();
        expect(asked).toEqual([["branding", "application/graphql", "{ networkName }"]]);
        expect(a.got).toEqual([
            { kind: "network-name", id: 1, ok: true, name: "psibase", block: 41 },
            { kind: "network-name", id: 2, ok: true, name: "psibase", block: 41 },
        ]);
        expect(b.got).toEqual([{ kind: "network-name", id: 9, ok: true, name: "psibase", block: 41 }]);
    });
    it("a query that failed is said, and not kept: the next one asks again", async () => {
        let n = 0;
        const h = host(async () => {
            if (++n === 1) throw new Error("refused: the node refused the query (500)");
            return { body: answer({ data: { networkName: "psibase" } }), block: 0 };
        });
        const a = page();
        h.networkName(a.channel, 1);
        await turns();
        h.networkName(a.channel, 2);
        await turns();
        expect(a.got).toEqual([
            { kind: "network-name", id: 1, ok: false, message: "refused: the node refused the query (500)" },
            { kind: "network-name", id: 2, ok: true, name: "psibase", block: 0 },
        ]);
    });
    it("an answer that is not a name is a failure, not a name", async () => {
        for (const body of [answer({ data: { networkName: 7 } }), answer({ errors: [{ message: "no" }] }), new TextEncoder().encode("<html>")]) {
            const a = page();
            host(async () => ({ body, block: 3 })).networkName(a.channel, 1);
            await turns();
            expect(a.got).toMatchObject([{ kind: "network-name", id: 1, ok: false }]);
        }
    });
});

describe("the addresses of the sign-in pages", () => {
    const at = (href: string) => vi.stubGlobal("window", { location: new URL(href) });
    afterEach(() => vi.unstubAllGlobals());
    const SIGN_IN = "https://supervisor.psibase.example:8443/sign-in.html";

    it("are these eight, each spelled once", () => {
        at("https://tokens.psibase.example:8443/history?tab=2#row-5");
        const back = encodeURIComponent("/history?tab=2#row-5");
        // (Each address of the sign-in page that a press leads to says so, `asked=1`: sign-in/quiet.ts.)
        expect(account.links.switchTo("bob")).toBe(`${SIGN_IN}?step=account&switch=bob&app=tokens&path=${back}&asked=1`);
        expect(account.links.switchTo()).toBe(`${SIGN_IN}?step=account&app=tokens&path=${back}&asked=1`);
        expect(account.links.signIn()).toBe(`${SIGN_IN}?app=tokens&path=${back}&asked=1`);
        expect(account.links.signOut()).toBe(`${SIGN_IN}?step=account&intent=guest&app=tokens&path=%2F&asked=1`);
        expect(account.links.manage()).toBe(`${SIGN_IN}?step=manage&app=tokens&path=${back}&asked=1`);
        expect(account.links.profile()).toBe("https://profiles.psibase.example:8443/");
        // The way back to the network's front page (gofractally/psibase#2438): on the base system, the dock.
        expect(account.links.home()).toBe("https://home.psibase.example:8443/");
        // The dock, on a network that has it (gofractally/psibase#2444, an experiment).
        expect(account.links.desktop()).toBe("https://home.psibase.example:8443/");
        expect(Object.keys(account.links).sort()).toEqual(["desktop", "home", "manage", "profile", "signIn", "signOut", "switchTo"]);
    });
    it("come back to the path given, and logging out always to the app's first page", () => {
        at("https://tokens.psibase.example:8443/history");
        expect(new URL(account.links.switchTo("bob", "/")).searchParams.get("path")).toBe("/");
        expect(new URL(account.links.switchTo(undefined, "/a?b=c")).searchParams.get("path")).toBe("/a?b=c");
        expect(new URL(account.links.manage("/keys")).searchParams.get("path")).toBe("/keys");
        expect(account.links.signOut.length).toBe(0);
        expect(new URL(account.links.signOut()).searchParams.get("path")).toBe("/");
    });
    it("name THIS page's app and no other: nothing a caller passes becomes the app", () => {
        at("https://symbol.psibase.example:8443/");
        for (const url of [account.links.switchTo("bob&app=tokens"), account.links.switchTo(undefined, "/?app=tokens"), account.links.signIn("/?app=tokens"), account.links.manage("/&app=tokens"), account.links.signOut()]) {
            const params = new URL(url).searchParams;
            expect(params.getAll("app")).toEqual(["symbol"]);
            expect(new URL(url).origin + new URL(url).pathname).toBe(SIGN_IN);
        }
        // An account's name is a value, whatever is in it.
        expect(new URL(account.links.switchTo("bob&app=tokens")).searchParams.get("switch")).toBe("bob&app=tokens");
    });
});
