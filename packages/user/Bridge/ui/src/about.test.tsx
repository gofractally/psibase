// @vitest-environment happy-dom
//
// What the bridge says of a token, at the address the wallet links as
// "the issuer's terms for this token": drawn from the plugin's `about`
// alone, and "not known here" for what this chain does not hold.
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it } from "vitest";

import { FakePlugin, THERE } from "@/test/fake-plugin";

import { AboutPage, aboutToken } from "./about";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let root: Root | null = null;
const show = async (plugin: FakePlugin, token: string) => {
    const host = document.createElement("div");
    document.body.append(host);
    root = createRoot(host);
    await act(async () => root!.render(<AboutPage plugin={plugin} token={token} />));
    for (let i = 0; i < 10; i++) await act(async () => { await new Promise((done) => setTimeout(done, 0)); });
};
const words = (testid: string) => (document.querySelector(`[data-testid="${testid}"]`)?.textContent ?? "").replace(/\s+/g, " ").trim();
const there = (testid: string) => !!document.querySelector(`[data-testid="${testid}"]`);

beforeEach(() => {
    document.body.innerHTML = "";
});
afterEach(async () => {
    await act(async () => root?.unmount());
    root = null;
});

describe("the address the wallet links", () => {
    it("names the token by its number or its name, and no other address is this page", () => {
        expect(aboutToken("/token/12/terms")).toBe("12");
        expect(aboutToken("/token/cfe/terms")).toBe("cfe");
        expect(aboutToken("/token/12/terms/")).toBe("12");
        for (const other of ["/", "/receive", "/token/12", "/token//terms", "/token/12/terms/more", "/x/token/12/terms", "/token/a%2Fb/x/terms", "/token/%E0%A4%A/terms"]) expect(aboutToken(other), other).toBeNull();
    });
});

describe("what the bridge says of a token", () => {
    it("a bridge token: what it stands for, the chain by its proven name and provider, and what is not known here said so", async () => {
        const plugin = new FakePlugin("");
        plugin.names[THERE] = { name: "alphanet", name_time: 1_797_000_000 };
        plugin.providers[THERE] = "chain-b.example";
        await show(plugin, "12");
        expect(plugin.made("about")).toEqual([{ token: "12" }]);
        expect(words("about-title")).toBe("#12 is a bridge token");
        expect(words("about-stands-for")).toBe("It stands for token #7 of this network:calls itself alphanet, as of 2026-12-11·chain-b.exampledetails");
        expect(words("about-name-there")).toBe("Its name there: not known here.");
        expect(words("about-issuer-there")).toBe("Its issuer there: not known here.");
        expect(words("about-here")).toBe("On this network it is issued by @bridge. #12 is given out here only for the same amount of the original held on that network.");
        expect(words("about-back")).toBe("You can send #12 back through the bridge and get the original token on that network, if you have an account there or name somebody who has.");
        expect(words("about-powers")).toBe("Its issuer here can neither take it back from you nor freeze what you hold.");
        // The chain is never shown by its id.
        expect(document.body.textContent).not.toContain(THERE.slice(0, 8));
        // One link, to the bridge itself; nobody is signed in and nothing else is asked of the plugin.
        expect((document.querySelector('[data-testid="about-open"]') as HTMLAnchorElement).getAttribute("href")).toBe("/");
        expect(plugin.calls.map((call) => call.method)).toEqual(["about"]);
    });
    it("with its name and issuer there known, says them; with no name proven and no provider, says that", async () => {
        const plugin = new FakePlugin("alice");
        plugin.aboutMore = { home_name: "psi", home_issuer: "psi", unfreezable: false };
        await show(plugin, "12");
        expect(words("about-stands-for")).toBe("It stands for psi (token #7) of this network:name not confirmed yet·address not knowndetails");
        expect(words("about-name-there")).toBe("Its name there: psi.");
        expect(words("about-issuer-there")).toBe("Its issuer there: @psi.");
        expect(words("about-back")).toContain("and get psi on that network");
        expect(words("about-powers")).toBe("Its issuer here can freeze what you hold.");
        // (It has its name here: nothing is said of another token.)
        expect(there("about-same-name")).toBe(false);
    });
    it("LEFT WITHOUT A NAME because every name it could have is another token's: says so, names the token that has the first of them, and that the two differ", async () => {
        const plugin = new FakePlugin("alice");
        plugin.aboutMore = { home_name: "gold", home_issuer: "issuer", same_name: "bridge.open-gold" };
        await show(plugin, "12");
        expect(words("about-same-name")).toBe(
            "It has no name of its own here: every name it could have is taken, the first of them by bridge.open-gold, which stands for another token. The two are different tokens: check the number above before you send or accept it.",
        );
    });
    it("a token of this chain is said not to be one, and a name that is no token is said so", async () => {
        const plugin = new FakePlugin("");
        await show(plugin, "cfe");
        expect(words("about-title")).toBe("cfe is not a bridge token");
        expect(words("about-not-bridged")).toBe("The bridge did not issue cfe: it is a token of this network. What the bridge holds of it is held here for what was sent to other networks.");
        expect(there("about-stands-for")).toBe(false);
        await act(async () => root?.unmount());
        document.body.innerHTML = "";
        await show(plugin, "nosuch");
        expect(words("about-none")).toBe("There is no such token on this network.");
        expect(there("about-title")).toBe(false);
    });
    it("where the plugin cannot be asked, says so and invents nothing", async () => {
        const plugin = new FakePlugin("");
        plugin.refuse.about = "the wallet could not be asked";
        await show(plugin, "12");
        expect(words("about-failed")).toBe("What the bridge knows of this token could not be read. Try again.");
        expect(there("about-title")).toBe(false);
    });
});
