// The sign-in page's last step where it was opened with a request of the
// vault's frame (sign-in/enter.ts; gofractally/psibase#2334, #2380).
import { describe, expect, it } from "vitest";

import { lastStep, vaultPageAddress } from "./enter";

const APP = "https://tokens.psibase.localhost";
const VAULT = "https://vault.psibase.localhost";
// A request as the vault's frame makes one: 111 characters of the URL-safe alphabet.
const REQUEST = "AQAE" + "aZ09_-".repeat(17) + "aZ09_";
const q = (params: Record<string, string>) => new URLSearchParams(params);

describe("the last step's address", () => {
    it("without `enter` is accept-session, as before: no fragment, no `again`, and a grant is sent nowhere", () => {
        expect(lastStep(APP, q({ app: "tokens", path: "/" }))).toEqual({ action: `${APP}/common/accept-session`, again: false });
        expect(lastStep(APP, q({ app: "tokens", path: "/", enterAgain: "1" }), "SEALED")).toEqual({ action: `${APP}/common/accept-session`, again: false });
        expect(lastStep(APP, q({ enter: "" }), "SEALED").action).toBe(`${APP}/common/accept-session`);
    });
    it("with `enter` is the app's entering page; the sealed grant, when there is one, is in the fragment and nowhere else", () => {
        expect(lastStep(APP, q({ enter: REQUEST }))).toEqual({ action: `${APP}/common/enter`, again: false });
        const withGrant = lastStep(APP, q({ enter: REQUEST }), "SEALED_grant-1");
        expect(withGrant.action).toBe(`${APP}/common/enter#grant=SEALED_grant-1`);
        const url = new URL(withGrant.action);
        expect(url.pathname + url.search).toBe("/common/enter");
        expect(url.hash).toBe("#grant=SEALED_grant-1");
        // The request itself is not sent back to the app.
        expect(withGrant.action).not.toContain(REQUEST);
    });
    it("says `again` on the second round, and only then", () => {
        expect(lastStep(APP, q({ enter: REQUEST, enterAgain: "1" })).again).toBe(true);
        expect(lastStep(APP, q({ enter: REQUEST, enterAgain: "0" })).again).toBe(false);
        expect(lastStep(APP, q({ enter: REQUEST })).again).toBe(false);
    });
});

describe("the address of the vault's own page", () => {
    const to = { account: "alice", app: "tokens", back: "https://supervisor.psibase.localhost/sign-in.html?app=tokens&path=%2F" };
    it("carries the request byte for byte, and what the vault's page needs besides", () => {
        const address = new URL(vaultPageAddress(VAULT, q({ app: "tokens", enter: REQUEST }), { ...to, handle: "ab".repeat(24), owner: "0", active: "3" }));
        expect(address.origin + address.pathname).toBe(`${VAULT}/grant.html`);
        expect(address.searchParams.get("enter")).toBe(REQUEST);
        expect(address.search).toContain(`enter=${REQUEST}`);
        expect(Object.fromEntries(address.searchParams)).toEqual({
            account: "alice",
            app: "tokens",
            enter: REQUEST,
            pk: "ab".repeat(24),
            owner: "0",
            active: "3",
            return: to.back,
        });
        expect(address.hash).toBe("");
    });
    it("has no request when this page was opened with none, and says when the account is one signed in from a key file", () => {
        const address = new URL(vaultPageAddress(VAULT, q({ app: "tokens" }), { ...to, keyFile: true }));
        expect(address.searchParams.has("enter")).toBe(false);
        expect(address.searchParams.get("keyfile")).toBe("1");
        expect(address.searchParams.has("pk")).toBe(false);
        expect(address.searchParams.has("owner")).toBe(false);
    });
    it("carries the mark of the vault's note where the vault was told that this page's record has the app entered as the account (`en`), as it was answered; and says nothing of a note where the vault was not told: a round a person pressed for, or one whose note was not left", () => {
        const mark = "AAECAwQFBgcICQoLDA0ODw";
        const told = new URL(vaultPageAddress(VAULT, q({ app: "tokens", enter: REQUEST }), { ...to, quiet: true, entered: mark }));
        expect(told.searchParams.get("en")).toBe(mark);
        expect(told.searchParams.get("quiet")).toBe("1");
        for (const not of [{ ...to }, { ...to, quiet: true }, { ...to, quiet: true, entered: undefined }, { ...to, entered: "" }, { ...to, handle: "ab".repeat(24), owner: "0", active: "3" }]) {
            const address = new URL(vaultPageAddress(VAULT, q({ app: "tokens", enter: REQUEST }), not));
            expect(address.searchParams.has("en"), JSON.stringify(not)).toBe(false);
        }
        // (The mark is in the address's query, not its fragment: the vault's page reads it as it reads the rest.)
        expect(told.hash).toBe("");
        expect(Object.fromEntries(told.searchParams)).toEqual({ account: "alice", app: "tokens", enter: REQUEST, quiet: "1", en: mark, return: to.back });
    });
});

describe("what is taken from an address", () => {
    it("a grant's text only in a grant's form", async () => {
        const { grantText } = await import("./enter");
        expect(grantText("AbC-_09.s1")).toBe("AbC-_09.s1");
        for (const bad of [null, undefined, "", "a b", "a#b", "a&mode=switch", "a%20", "<x>", "x".repeat(16385)]) expect(grantText(bad)).toBeUndefined();
    });
    it("a log-out only from a page of the app itself", async () => {
        const { sentByApp } = await import("./enter");
        expect(sentByApp("https://tokens.net.example/issuer", "https://tokens.net.example")).toBe(true);
        for (const from of ["", "https://evil.test/", "https://other.net.example/", "http://tokens.net.example/", "https://tokens.net.example.evil.test/", "not a url"]) expect(sentByApp(from, "https://tokens.net.example")).toBe(false);
    });
});

// THE VAULT'S FRAME IN THIS PAGE HAS NO KEY OF THE ACCOUNT'S (gofractally/psibase#3252): a sign-up makes the passkey
// on the vault's own page and never passes this one. The passkey is not asked for that: the frame's request goes with
// the visitor to the vault's own page, and what that page seals for the frame comes back in the fragment.
describe("the vault's frame under the sign-in page is handed the account's signing key by the vault's own page", () => {
    const to = { account: "alice", app: "tokens", back: "https://supervisor.psibase.localhost/sign-in.html?app=tokens&path=%2F" };
    const SIGNER = "AQAE" + "zY98-_".repeat(17) + "zY98-";
    const noKey = new Error("No key for this account is kept in this browser (0344a1b2c3d4e5f6…). Sign in again.");
    const pressed = { quiet: false, apart: true, keyFile: false, cameBackWithout: false };

    it("the frame's request goes in the address of the vault's page byte for byte, beside the app's own, and is not there where the frame gave none", async () => {
        const { vaultPageAddress: address } = await import("./enter");
        const told = new URL(address(VAULT, q({ app: "tokens", enter: REQUEST }), { ...to, signer: SIGNER }));
        expect(told.search).toContain(`signer=${SIGNER}`);
        expect(Object.fromEntries(told.searchParams)).toEqual({ account: "alice", app: "tokens", enter: REQUEST, signer: SIGNER, return: to.back });
        expect(told.hash).toBe("");
        for (const not of [{ ...to }, { ...to, signer: undefined }, { ...to, signer: "" }]) expect(new URL(address(VAULT, q({ app: "tokens", enter: REQUEST }), not)).searchParams.has("signer"), JSON.stringify(not)).toBe(false);
    });

    it("THE APP'S LOGIN IS OWED where it failed for want of the key, in a round a person pressed for, with a vault's own page to go by, for an account that has a passkey", async () => {
        const { owesLogin } = await import("./enter");
        expect(owesLogin(pressed, noKey)).toBe(true);
        expect(owesLogin(pressed, noKey.message)).toBe(true);
    });

    it("NOT OWED, each for its own reason: another failure; no vault's own page to go by; a round nobody pressed for; an account from a key file; a return from the vault's page a moment ago that brought no key", async () => {
        const { owesLogin } = await import("./enter");
        for (const failure of [new Error("alice is frozen"), new Error("alice's vault is locked. Use your passkey to unlock it, then try again."), new Error("Account not found"), undefined]) expect(owesLogin(pressed, failure), String(failure)).toBe(false);
        expect(owesLogin({ ...pressed, apart: false }, noKey)).toBe(false);
        expect(owesLogin({ ...pressed, quiet: true }, noKey)).toBe(false);
        expect(owesLogin({ ...pressed, keyFile: true }, noKey)).toBe(false);
        expect(owesLogin({ ...pressed, cameBackWithout: true }, noKey)).toBe(false);
    });

    it("what came back for the frame is taken from the fragment only in a sealed key's form: the URL-safe alphabet alone, at most 1,024 characters", async () => {
        const { carriedKeyText } = await import("./enter");
        const sealed = "AbC-_09" + "x".repeat(140);
        expect(carriedKeyText(sealed)).toBe(sealed);
        expect(carriedKeyText("x".repeat(1024))).toBe("x".repeat(1024));
        for (const bad of [null, undefined, "", "a b", "a.b", "a#b", "a&vg=b", "a%20", "<x>", "x".repeat(1025)]) expect(carriedKeyText(bad), String(bad).slice(0, 12)).toBeUndefined();
    });

    it("THE SESSION IS NOT POSTED AT ONCE on the way back where the frame is to be handed a key first, or the app's login is still to be made: both are the page's to finish. A visit with neither is finished at once, as before", async () => {
        const { finishedByThePage } = await import("./enter");
        expect(finishedByThePage({ keyAsked: true })).toBe(true);
        expect(finishedByThePage({ loginOwed: true })).toBe(true);
        expect(finishedByThePage({ keyAsked: true, loginOwed: true })).toBe(true);
        expect(finishedByThePage({})).toBe(false);
        expect(finishedByThePage({ keyAsked: false, loginOwed: undefined })).toBe(false);
    });
});

// BACK FROM THE VAULT'S OWN PAGE, where the page itself finishes the round (main.ts `resumeHandOver`). The marks and
// the fragment are words in an address: a page that holds the window can write them while the visitor is on the
// vault's page. What is believed of such an address is here.
describe("back from the vault's own page: what its address is believed for", () => {
    const BACK = `https://supervisor.psibase.localhost/sign-in.html?app=tokens&path=%2F&enter=${REQUEST}&via=enter`;
    const AT = 1_700_000_000_000;
    const kept = (over: Record<string, unknown> = {}) => ({ app: "tokens", path: "/", back: BACK, at: AT, ...over });

    it("the address without the two marks and the fragment is the one the vault's page was asked to come back to; the grant and the sealed key are read from the fragment, EACH ONLY IN ITS OWN FORM", async () => {
        const { readReturn } = await import("./enter");
        expect(readReturn(`${BACK}&vg=1#vg=AbC-_09.s1&vk=AbC-_09x`)).toEqual({ here: BACK, sealed: "AbC-_09.s1", carried: "AbC-_09x", error: null });
        expect(readReturn(`${BACK}&vg=1&vg_error=declined`)).toEqual({ here: BACK, sealed: undefined, carried: undefined, error: "declined" });
        // What a page could write there to have more than a grant put in the last step's address: nothing of it is taken.
        for (const text of ["a%26again%3D1", "a%23b", "a%20b", "made~up", "%3Cx%3E", "x".repeat(16385)]) expect(readReturn(`${BACK}&vg=1#vg=${text}`).sealed, text.slice(0, 16)).toBeUndefined();
        expect(readReturn(`${BACK}&vg=1#vg=AAAA&vk=a.b`)).toMatchObject({ sealed: "AAAA", carried: undefined });
    });

    it("THE TAB'S RECORD IS THE ROUND'S ONLY FOR THE VERY ADDRESS IT WAS KEPT FOR: an address a page wrote for the same app and path, with another request in it, with something more, or with something less, is not that round coming back", async () => {
        const { returnsTo } = await import("./enter");
        expect(returnsTo(kept(), BACK, AT + 5000)).toBe(true);
        for (const here of [BACK.replace(REQUEST, REQUEST.replace("aZ", "bY")), `${BACK}&enterAgain=1`, `${BACK}&quiet=1`, BACK.replace("&via=enter", ""), BACK.replace("supervisor.", "supervisor.evil.")])
            expect(returnsTo(kept(), here, AT + 5000), here.slice(-40)).toBe(false);
    });

    it("THE NAME THE ROUND SIGNED IN UNDER NEED NOT BE THE NAME IN THE ADDRESS (the network's own name is `www` for the plugins; a name whose host is redirected is signed in under the app that serves it): the record of such a round is the round's, by its address", async () => {
        const { returnsTo } = await import("./enter");
        const asked = BACK.replace("app=tokens", "app=psibase");
        expect(returnsTo(kept({ app: "www", back: asked }), asked, AT + 5000)).toBe(true);
        // (And not another address's, though it names the app the record has.)
        expect(returnsTo(kept({ app: "www", back: asked }), BACK.replace("app=tokens", "app=www"), AT + 5000)).toBe(false);
    });

    it("nor without a record, with one that names no address, or with one older than ten minutes", async () => {
        const { returnsTo } = await import("./enter");
        for (const none of [undefined, null]) expect(returnsTo(none, BACK, AT)).toBe(false);
        expect(returnsTo(kept({ back: undefined }), BACK, AT + 5000)).toBe(false);
        expect(returnsTo(kept(), BACK, AT + 10 * 60 * 1000 - 1)).toBe(true);
        expect(returnsTo(kept(), BACK, AT + 10 * 60 * 1000)).toBe(false);
        expect(returnsTo(kept({ at: "now" }), BACK, AT + 5000)).toBe(false);
    });
});

// THE REQUEST THE VAULT'S FRAME KEEPS WAITING (its private half, the account's name, the time) is for one round. What
// the page does about it when the visitor is back from the vault's page, whichever way the round ended.
describe("the vault frame's waiting request does not outlive the round it was made for", () => {
    const asked = { keyAsked: true, account: "4you" };
    const came = { carried: "AbC-_09x", error: null };

    it("ANSWERED where this round asked for it and a sealed key came back with no refusal: handed to the frame, which uses the request up", async () => {
        const { requestOnReturn } = await import("./enter");
        expect(requestOnReturn(asked, came)).toBe("answer");
    });

    it('DROPPED on every other return of a round that asked for it: "Not now", a round nobody was there to answer, a page that stopped, and a return with nothing sealed for the frame', async () => {
        const { requestOnReturn } = await import("./enter");
        for (const error of ["declined", "quiet", "stopped", "anything"]) {
            expect(requestOnReturn(asked, { carried: undefined, error }), error).toBe("drop");
            // (A refusal is a refusal whatever else the address carries.)
            expect(requestOnReturn(asked, { carried: "AbC-_09x", error }), error).toBe("drop");
        }
        expect(requestOnReturn(asked, { carried: undefined, error: null })).toBe("drop");
        // (A record that asked and names nobody to keep the key for: there is nothing to hand the frame.)
        for (const account of [undefined, "", 7]) expect(requestOnReturn({ keyAsked: true, account }, came), String(account)).toBe("drop");
    });

    it("DROPPED in a tab that has no record of the round (none, one for another address, an old one): what waits was not made for a round this tab can finish", async () => {
        const { requestOnReturn } = await import("./enter");
        expect(requestOnReturn(undefined, came)).toBe("drop");
        expect(requestOnReturn(undefined, { carried: undefined, error: "declined" })).toBe("drop");
    });

    it("LEFT ALONE where the record says the frame gave no request for this round (it keeps a key, or shares the vault's storage): the frame is not asked anything on the way back", async () => {
        const { requestOnReturn } = await import("./enter");
        for (const kept of [{ account: "4you" }, { keyAsked: false, account: "4you" }, { keyAsked: "yes", account: "4you" }]) {
            expect(requestOnReturn(kept, came), JSON.stringify(kept)).toBe("none");
            expect(requestOnReturn(kept, { carried: undefined, error: "declined" }), JSON.stringify(kept)).toBe("none");
        }
    });
});

// BACK FROM THE VAULT'S OWN PAGE AS AN ACCOUNT THE DOCK HAS SIGNED OUT SINCE THE TAB LEFT (gofractally/psibase#3409). An
// account the dock signed out is in again only by its own log-in on the sign-in page, and by nothing the vault's page
// carries back: this page cannot tell whether the passkey was asked for there. The rule says WHAT SUCH A RETURN IS READ
// AS: one that brought no key, with the app's login owed. main.ts `resumeHandOver` is handed that before it reads the
// address or the tab's record, and its own "no key came" branch does the rest: nothing is handed to the vault's frame,
// no login is made, nothing is posted, and the first screen's log-in for that name follows.
describe("back from the vault's own page as an account the dock signed out (`refusedReturn`): what the return is read as", () => {
    const BACK = `https://supervisor.psibase.localhost/sign-in.html?app=tokens&path=%2F&enter=${REQUEST}&via=enter`;
    const AT = 1_700_000_000_000;
    const kept = (over: Record<string, unknown> = {}) => ({ token: "t", exp: 1_700_000_600, visitorOnly: false, app: "tokens", path: "/", back: BACK, at: AT, account: "alice", keyAsked: true, loginOwed: true, ...over });
    /** The tab as it is back: its address with the two things the vault's page sealed in the fragment, and its record of the round. */
    const tab = (record: unknown = kept(), href = `${BACK}&vg=1#vg=AbC-_09.s1&vk=AbC-_09x`) => ({ href, kept: typeof record === "string" ? record : JSON.stringify(record), now: AT + 5000 });
    /** alice is the account the dock signed out. */
    const out = (account: string) => account === "alice";

    it("A SIGNED-OUT ACCOUNT WITH A KEY CARRIED: the address is read WITHOUT ITS FRAGMENT (no sealed key for the frame, no grant for the app's pages) and still as a return from the vault's page; the record is the round's own, with the login owed", async () => {
        const { readReturn, refusedReturn } = await import("./enter");
        const read = refusedReturn(tab(), out);
        expect({ href: read?.href, as: read && readReturn(read.href), kept: read && JSON.parse(read.kept) }).toEqual({
            href: `${BACK}&vg=1`,
            as: { here: BACK, sealed: undefined, carried: undefined, error: null },
            kept: kept(),
        });
    });

    it("A ROUND THAT ASKED FOR THE KEY AND OWED NO LOGIN (the session would be posted with nothing more asked): read as one whose login is owed, so that nothing is posted", async () => {
        const { refusedReturn } = await import("./enter");
        const asked = kept({ loginOwed: undefined });
        expect(JSON.parse(refusedReturn(tab(asked), out)!.kept)).toEqual({ ...JSON.parse(JSON.stringify(asked)), loginOwed: true });
    });

    it("AN ACCOUNT THAT IS NOT SIGNED OUT: untouched, and the rule is asked of the round's own account", async () => {
        const { refusedReturn } = await import("./enter");
        const asked: string[] = [];
        const read = refusedReturn(tab(kept({ account: "bob" })), (account) => {
            asked.push(account);
            return out(account);
        });
        expect({ read, asked }).toEqual({ read: undefined, asked: ["bob"] });
    });

    it("A REFUSAL REPORTED BY THE VAULT'S PAGE: untouched (that return is the refusal's, and posts nothing)", async () => {
        const { refusedReturn } = await import("./enter");
        expect([refusedReturn(tab(kept(), `${BACK}&vg=1&vg_error=declined`), out), refusedReturn(tab(kept(), `${BACK}&vg=1&vg_error=quiet#vk=AbC-_09x`), out)]).toEqual([undefined, undefined]);
    });

    it("A ROUND THAT IS NOT THIS TAB'S OWN: untouched. Another address than the record was kept for, a record older than ten minutes, no record, and one that cannot be read", async () => {
        const { refusedReturn } = await import("./enter");
        expect([
            refusedReturn(tab(kept(), `${BACK}&quiet=1&vg=1#vk=AbC-_09x`), out),
            refusedReturn({ ...tab(), now: AT + 10 * 60 * 1000 }, out),
            refusedReturn({ ...tab(), kept: null }, out),
            refusedReturn(tab("{not a record"), out),
        ]).toEqual([undefined, undefined, undefined, undefined]);
    });

    it("A RECORD THAT NAMES NOBODY: untouched, and nobody is asked about", async () => {
        const { refusedReturn } = await import("./enter");
        const asked: unknown[] = [];
        const anyone = (account: string) => {
            asked.push(account);
            return true;
        };
        expect({ read: [undefined, "", 7].map((account) => refusedReturn(tab(kept({ account })), anyone)), asked }).toEqual({ read: [undefined, undefined, undefined], asked: [] });
    });
});
