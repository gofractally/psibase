// Which origins a supervisor frame takes for an app of its network (origin.ts).
import { describe, expect, it } from "vitest";

import { DOCK_APP as LIBRARY_DOCK_APP } from "../../../../CommonApi/common/packages/common-lib/src/dock";
import { DOCK_APP, ofThisNetwork, serviceFromOrigin, underDock } from "./origin";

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
    it("is not, where the browser lists no ancestors", () => {
        expect(underDock(undefined, ME)).toBe(false);
        expect(underDock([], ME)).toBe(false);
    });
});
