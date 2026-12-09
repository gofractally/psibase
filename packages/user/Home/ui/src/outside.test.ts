import { describe, expect, it } from "vitest";

import { outsideAddress } from "./outside";

const here = { protocol: "https:", host: "home.open.localhost:8080" };

describe("the address of a page of another network that an app may ask the dock to open", () => {
    it("is an https address of another host: its origin is what messages are posted to and taken from", () => {
        expect(outsideAddress("https://bridge.close.localhost:8090/embed?x=1#y", here)).toEqual({
            href: "https://bridge.close.localhost:8090/embed?x=1#y",
            origin: "https://bridge.close.localhost:8090",
            host: "bridge.close.localhost:8090",
        });
    });
    it("is never a host of this network: an app here is opened as itself", () => {
        for (const href of ["https://tokens.open.localhost:8080/", "https://open.localhost:8080/", "https://a.b.open.localhost:8080/x"]) expect(outsideAddress(href, here)).toBeUndefined();
        // (The same name on another port is another network's node.)
        expect(outsideAddress("https://tokens.open.localhost:9000/", here)?.origin).toBe("https://tokens.open.localhost:9000");
    });
    it("is nothing else: another scheme, a name and password, what is not an address, what is too long", () => {
        for (const href of ["http://bridge.close.localhost/", "javascript:alert(1)", "data:text/html,x", "https://user:pw@close.localhost/", "/embed", "", 7, null, `https://close.localhost/${"a".repeat(2000)}`])
            expect(outsideAddress(href, here)).toBeUndefined();
    });
});
