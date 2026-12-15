// The landing page's "Sign in" is a round for Home, not for this app.
import { describe, expect, it } from "vitest";

import { signInForHome } from "./sign-in-home";

describe('the landing page\'s "Sign in"', () => {
    it("goes to the network's sign-in page for Home at its root, as a press, whatever this page's own name", () => {
        const to = new URL(signInForHome({ protocol: "https:", host: "www.net.example:8443" }));
        expect(`${to.origin}${to.pathname}`).toBe("https://supervisor.net.example:8443/sign-in.html");
        expect(Object.fromEntries(to.searchParams)).toEqual({ app: "home", path: "/", asked: "1" });
        // (The network's root is everything after this page's first label, not a fixed number of labels.)
        expect(new URL(signInForHome({ protocol: "https:", host: "www.a.b.lvh.me" })).host).toBe("supervisor.a.b.lvh.me");
    });
});
