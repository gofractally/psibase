// A screen of the passkey page that does nothing always has a way on (way-on.ts).
import { describe, expect, it } from "vitest";

import { toSignIn, toVaultPage, wayOn } from "./way-on";

const ROOT = "net.test:8443";
/** The vault's own origin, where its pages are. */
const VAULT = "https://vault.net.test:8443";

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

describe("the way on to signing in, from a screen that says this browser is not signed in to the network", () => {
    it("THE SIGN-IN PAGE AND NOTHING ELSE: its address carries no word, no step and no way back, so nothing sends the person on from there by itself; the control names the account", () => {
        expect(toSignIn("alice", ROOT, "https:")).toEqual({ label: "Sign in to alice", href: "https://supervisor.net.test:8443/sign-in.html" });
    });
});

describe("the way on to the vault's own page for the account, from a screen that could not open its vault (its backup file is given there)", () => {
    const LABEL = "Open it with its backup file";
    /** What the vault's page is told in the address of the way on. */
    const told = (back: URL | undefined) => {
        const on = toVaultPage(LABEL, "alice", back, VAULT);
        const to = new URL(on.href);
        return { label: on.label, page: to.origin + to.pathname, says: [...to.searchParams], fragment: to.hash };
    };

    it("CARRIES THE WAY BACK THIS PAGE ACCEPTED, whole, for the vault's page to check and offer in its turn", () => {
        const app = new URL("https://tokens.net.test:8443/wallet?tab=2");
        expect(told(app)).toEqual({ label: LABEL, page: `${VAULT}/`, says: [["account", "alice"], ["return", app.href]], fragment: "" });
        const signIn = new URL("https://supervisor.net.test:8443/sign-in.html?app=tokens&enter=abc");
        expect(told(signIn).says).toEqual([["account", "alice"], ["return", signIn.href]]);
    });

    it("names the account alone where this page accepted no way back", () => {
        expect(toVaultPage(LABEL, "alice", undefined, VAULT)).toEqual({ label: LABEL, href: `${VAULT}/?account=alice` });
    });

    it("WHERE THE WAY BACK IS THE VAULT'S OWN PAGE, which sent the person to the passkey: that page for the account with the way back IT was given, and nothing else of its address: no request of an app's, nothing to carry on with", () => {
        const asked = new URL(`${VAULT}/?account=alice&destroy=ticket-1&go=destroy&return=${encodeURIComponent("https://tokens.net.test:8443/wallet")}`);
        expect(told(asked).says).toEqual([["account", "alice"], ["return", "https://tokens.net.test:8443/wallet"]]);
        expect(told(new URL(`${VAULT}/?account=alice&go=backup`)).says).toEqual([["account", "alice"]]);
    });

    it("only the vault's own page is read so: the same path on another host of the network, and another page of the vault's, are ways back like any other", () => {
        const home = new URL("https://net.test:8443/?account=alice&return=https%3A%2F%2Ftokens.net.test%3A8443%2F");
        const other = new URL(`${VAULT}/grant.html?account=alice&return=https%3A%2F%2Ftokens.net.test%3A8443%2F`);
        expect([told(home).says, told(other).says]).toEqual([
            [["account", "alice"], ["return", home.href]],
            [["account", "alice"], ["return", other.href]],
        ]);
    });
});
