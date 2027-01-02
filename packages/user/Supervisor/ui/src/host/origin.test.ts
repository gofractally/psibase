// Which origins a supervisor frame takes for an app of its network (origin.ts).
import { DockEnrollRefused, type DockEnrollCause, type DockEnrollWhy, type DockEnrollment } from "@psibase/common-lib";
import { describe, expect, it } from "vitest";

import { accountName, accountNumber } from "../../../../../shared-ui/lib/account-codec.ts";
import { appNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
import { DOCK_APP as LIBRARY_DOCK_APP, DockEnrollRefused as DockModuleEnrollRefused } from "../../../../CommonApi/common/packages/common-lib/src/dock";
import { DOCK_APP, ofThisNetwork, originOfApp, serviceFromOrigin, underDock } from "./origin";

const ME = "https://supervisor.psibase.example:8443";

describe("the app of an origin", () => {
    it("is the first label, for an origin of this network", () => {
        expect(serviceFromOrigin("https://tokens.psibase.example:8443", ME)).toBe("tokens");
        expect(serviceFromOrigin("http://tokens.psibase.localhost:8080", "http://supervisor.psibase.localhost:8080")).toBe("tokens");
    });
    it("is none for another scheme: an http page of an app's host is not that app on an https network", () => {
        expect(serviceFromOrigin("http://tokens.psibase.example:8443", ME)).toBeUndefined();
        expect(serviceFromOrigin("https://tokens.psibase.localhost:8080", "http://supervisor.psibase.localhost:8080")).toBeUndefined();
    });
    it("is none for another network, another port, or what is not an origin", () => {
        expect(serviceFromOrigin("https://tokens.other.example:8443", ME)).toBeUndefined();
        expect(serviceFromOrigin("https://tokens.psibase.example", ME)).toBeUndefined();
        expect(serviceFromOrigin("https://tokens.psibase.example:8444", ME)).toBeUndefined();
        expect(serviceFromOrigin("https://tokens.evil-psibase.example:8443", ME)).toBeUndefined();
        expect(serviceFromOrigin("null", ME)).toBeUndefined();
        expect(serviceFromOrigin("", ME)).toBeUndefined();
    });
});

describe("the origin of an app's pages", () => {
    it("is this document's scheme, the app's name, and the rest of this document's host with its port: what `serviceFromOrigin` reads back", () => {
        expect(originOfApp("tokens", ME)).toBe("https://tokens.psibase.example:8443");
        expect(originOfApp("chat", "http://supervisor.psibase.localhost:8080")).toBe("http://chat.psibase.localhost:8080");
        expect(originOfApp("home", "https://supervisor.net.test")).toBe("https://home.net.test");
        for (const app of ["tokens", "home", "a", "x-admin", "a1234567890123456b"]) expect(serviceFromOrigin(originOfApp(app, ME)!, ME)).toBe(app);
    });
    it("is none for what is not an app's name: nothing in it can name another host, a path or a port", () => {
        for (const bad of ["", "Tokens", "1app", "-app", "tokens.evil.example", "evil.example/", "tokens/x", "tokens:1", "tokens@evil", "tokens#", "a b", "x".repeat(25)]) expect(originOfApp(bad, ME), bad).toBeUndefined();
    });
    // LONG NAMES (gofractally/psibase#2608, #2718 item 8): an app's name has up to 24 characters, by the one rule of
    // an app's name (shared-ui `appNamePattern`). Its origin is made of the NAME, whether or not the account's number
    // gives the name back.
    const LONGEST = "abcdefghijklmnopqrstuvwx";
    const HASHED = "tkbznonku";
    it("is given to an app whose name has up to 24 characters, and read back as that app", () => {
        expect(originOfApp(LONGEST, ME)).toBe(`https://${LONGEST}.psibase.example:8443`);
        for (const app of ["a".repeat(19), "a".repeat(24), LONGEST, "my-long-named-app-2026", "a-1-b"]) expect(serviceFromOrigin(originOfApp(app, ME)!, ME), app).toBe(app);
        expect(originOfApp(LONGEST + "y", ME)).toBeUndefined();
        expect(originOfApp("a".repeat(24) + "-", ME)).toBeUndefined();
    });
    it("is given by the name of an app whose number does not give its name back, never by the text of its number", () => {
        // (Which name is hashed is the coder's word.)
        expect(accountNumber(HASHED) >> 63n).toBe(1n);
        expect(accountName(accountNumber(HASHED))).toMatch(/^#[a-z2-7]{13}$/);
        expect(originOfApp(HASHED, ME)).toBe(`https://${HASHED}.psibase.example:8443`);
        expect(serviceFromOrigin(originOfApp(HASHED, ME)!, ME)).toBe(HASHED);
        expect(originOfApp(accountName(accountNumber(HASHED)), ME)).toBeUndefined();
    });
    it("is none for a hyphen where a name has none: last, or two in a row", () => {
        for (const bad of ["a-", "a--b", "tokens-", "my--app", "a-b-"]) expect(originOfApp(bad, ME), bad).toBeUndefined();
    });
    it("is given to exactly the names the shared rule of an app's name admits", () => {
        const names = ["a", "a1", "x-admin", "tokens", "auth-multi", "a".repeat(18), "a".repeat(19), "a".repeat(24), "a".repeat(25), "a-", "a--b", "-a", "1a", "a_b", "A", "", "a.b", "a+1", "é", "a\n", "a".repeat(23) + "-", "a-" + "b".repeat(22), "a-" + "b".repeat(23)];
        for (const name of names) expect(originOfApp(name, ME) !== undefined, JSON.stringify(name)).toBe(appNamePattern.test(name));
    });
    it("is none where this document's origin is none, or is no host under a network", () => {
        expect(originOfApp("tokens", "null")).toBeUndefined();
        expect(originOfApp("tokens", "")).toBeUndefined();
        expect(originOfApp("tokens", "https://localhost")).toBeUndefined();
    });
});

describe("the origins a frame takes messages from", () => {
    it("are this network's root and its apps, in this scheme and port", () => {
        expect(ofThisNetwork("https://tokens.psibase.example:8443", ME)).toBe(true);
        expect(ofThisNetwork("https://psibase.example:8443", ME)).toBe(true);
    });
    it("are not those of another scheme, port or network, nor a host that only ends alike", () => {
        expect(ofThisNetwork("http://tokens.psibase.example:8443", ME)).toBe(false);
        expect(ofThisNetwork("https://tokens.psibase.example:9000", ME)).toBe(false);
        expect(ofThisNetwork("https://tokens.other.example:8443", ME)).toBe(false);
        expect(ofThisNetwork("https://evilpsibase.example:8443", ME)).toBe(false);
        expect(ofThisNetwork("null", ME)).toBe(false);
    });
});

describe("an app's page shown by the dock", () => {
    const DOCK = `https://${DOCK_APP}.psibase.example:8443`;
    const APP = "https://tokens.psibase.example:8443";
    it("has the dock's one name, as the shared library says it", () => {
        expect(DOCK_APP).toBe(LIBRARY_DOCK_APP);
    });
    it("is the frame's page when the browser lists exactly the app's page and, at the top, the dock's", () => {
        expect(underDock([APP, DOCK], ME)).toBe(true);
    });
    it("is not: a page at the top by itself, the dock's own page, a page under any other page", () => {
        expect(underDock([APP], ME)).toBe(false);
        expect(underDock([DOCK], ME)).toBe(false);
        expect(underDock([APP, "https://www.psibase.example:8443"], ME)).toBe(false);
        expect(underDock([APP, "https://evil.example"], ME)).toBe(false);
        // The dock's host on another scheme, port or network is not the dock.
        expect(underDock([APP, `http://${DOCK_APP}.psibase.example:8443`], ME)).toBe(false);
        expect(underDock([APP, `https://${DOCK_APP}.psibase.example`], ME)).toBe(false);
        expect(underDock([APP, `https://${DOCK_APP}.other.example:8443`], ME)).toBe(false);
    });
    it("is not: the dock framed by another page, a page between the dock and the app's, or a page of another network under the dock", () => {
        expect(underDock([APP, DOCK, "https://evil.example"], ME)).toBe(false);
        expect(underDock([APP, "https://evil.example", DOCK], ME)).toBe(false);
        expect(underDock(["https://evil.example", DOCK], ME)).toBe(false);
        expect(underDock([DOCK, DOCK], ME)).toBe(false);
    });
    // THE DOCUMENT OF A FRAME THAT SHOWS ONE STORED ACTION stands under a frame of the dock's own origin, below the
    // dock's top page (common-lib dock.ts `framedByDock` takes the dock's origin twice for it). A supervisor frame
    // inside that document counts THREE ancestors, and that count is what keeps the document from a host channel
    // of its own: this case is red for whoever loosens it.
    it("is not: the document of a frame that shows one stored action, whose three ancestors are its own app's and, above it, the dock's twice", () => {
        expect(underDock([APP, DOCK, DOCK], ME)).toBe(false);
    });
    it("is not, where the browser lists no ancestors", () => {
        expect(underDock(undefined, ME)).toBe(false);
        expect(underDock([], ME)).toBe(false);
    });
});

describe("what the shared library's entry hands an app's page for a new account's round", () => {
    it("is the dock module's own refusal, with the names of its reasons, of what became of the round, and of why a round made no vault", () => {
        const why: DockEnrollWhy = "busy";
        const became: DockEnrollment = { state: "none" };
        const cause: DockEnrollCause = "kept-apart";
        expect([DockEnrollRefused, new DockEnrollRefused(why, "").why, became.state, cause]).toEqual([DockModuleEnrollRefused, "busy", "none", "kept-apart"]);
    });
});
