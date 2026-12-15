// A screen of the passkey page that does nothing always has a way on (way-on.ts).
import { describe, expect, it } from "vitest";

import { wayOn } from "./way-on";

const ROOT = "net.test:8443";

describe("the way on from a screen that does nothing", () => {
    it("goes back to the sign-in page as a visitor's own Cancel does, carrying no handle and no fragment", () => {
        const back = new URL("https://supervisor.net.test:8443/sign-in.html?app=tokens&pk_state=0123&pk=stale&pk_message=old#pkg=AAAA");
        const on = wayOn(back, "get", ROOT, "https:");
        const to = new URL(on.href);
        expect(on.label).toBe("Back to sign in");
        expect(to.origin + to.pathname).toBe("https://supervisor.net.test:8443/sign-in.html");
        expect(to.searchParams.get("pk_error")).toBe("cancelled");
        // What the sign-in page needs to know this is the round it began.
        expect(to.searchParams.get("pk_state")).toBe("0123");
        expect(to.searchParams.get("app")).toBe("tokens");
        expect(to.searchParams.has("pk")).toBe(false);
        expect(to.searchParams.has("pk_message")).toBe(false);
        expect(to.hash).toBe("");
        // (The address it was given is not changed under the page that holds it.)
        expect(back.searchParams.get("pk")).toBe("stale");
    });

    it("goes to the network's own address where the page accepted no way back", () => {
        expect(wayOn(undefined, "create", ROOT, "https:")).toEqual({ label: "Go to net.test", href: "https://net.test:8443/" });
        expect(wayOn(undefined, null, ROOT, "https:")).toEqual({ label: "Go to net.test", href: "https://net.test:8443/" });
    });

    it("goes back to the invitation, or to the page of the network that asked for the vault, as they were given", () => {
        const invite = new URL("https://invite.net.test:8443/?token=abc");
        expect(wayOn(invite, "invite", ROOT, "https:")).toEqual({ label: "Back to your invitation", href: invite.href });
        const app = new URL("https://tokens.net.test:8443/wallet");
        expect(wayOn(app, "vault", ROOT, "https:")).toEqual({ label: "Back to tokens.net.test", href: app.href });
    });
});
