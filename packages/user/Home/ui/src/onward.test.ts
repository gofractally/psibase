import { describe, expect, it } from "vitest";

import { onward } from "./onward";

const at = (pathname: string, search = "", hash = "") => ({ protocol: "https:", host: "home.net.example:8443", pathname, search, hash });
const DOCK = "https://supervisor.net.example:8443/dock/";

describe("where an address of `home` goes on to", () => {
    it("the first page goes to the dock's first page, on the supervisor's host, in this page's scheme and port", () => {
        expect(onward(at("/"))).toBe(DOCK);
        expect(onward(at("/index.html"))).toBe(DOCK);
    });
    it("an old address of an app in the dock keeps its app, route, query and fragment, in the dock's fragment", () => {
        expect(onward(at("/@tokens/"))).toBe(`${DOCK}#/@tokens/`);
        expect(onward(at("/@tokens/send", "?to=bob", "#memo"))).toBe(`${DOCK}#/@tokens/send?to=bob#memo`);
        expect(onward(at("/@ipfs"))).toBe(`${DOCK}#/@ipfs`);
    });
    it("anything else goes to the dock's first page: nothing is made of an address that is not one of the old dock's", () => {
        for (const path of ["/x", "/@", "/@Tokens/", "/@a.b/", "//evil.example/@tokens/", "/@tokens/../x".replace("/@tokens", "/@")]) expect(onward(at(path)), path).toBe(DOCK);
    });
    it("never leaves this network: the host is this page's own less its first label", () => {
        expect(new URL(onward(at("/@tokens/", "?next=https://evil.example"))).host).toBe("supervisor.net.example:8443");
    });
});
