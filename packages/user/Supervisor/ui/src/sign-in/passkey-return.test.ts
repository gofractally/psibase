// Coming back from the vault's passkey page (sign-in/passkey.ts `takeReturn`;
// gofractally/psibase#2390): a handle in the address that this tab did not
// ask for is taken out of the address and what it names is released at
// once, whether or not the address also carries a `pk_state`.
import { beforeEach, describe, expect, it, vi } from "vitest";

import { pressedLogIn, renewedLogIn } from "./once-more";

const asked: { op: string; handle?: string }[] = [];
vi.mock("../vault-client", () => ({
    shareVaultFrame: () => undefined,
    warmVault: () => undefined,
    vaultRequest: async (_service: string, _account: string, request: { op: string; handle?: string }) => {
        asked.push(request);
        // (`pk/describe`: what the vault keeps under the handle, as far as this page reads it.)
        return { ok: true, value: request.op === "pk/describe" ? { handle: request.handle, chainId: "00", guestPublicKey: "PUB", credentialId: "CRED" } : {} };
    },
}));

const HOP_KEY = "psibase.sign-in.passkey-hop.v1";
const at = (address: string) => (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(address);
const PAGE = "https://supervisor.net.test/sign-in.html";

describe("a handle in the sign-in page's address", () => {
    beforeEach(() => {
        asked.length = 0;
        window.sessionStorage.clear();
    });

    it("with no pk_state (the vault's page was reached by an address this tab did not write): stripped, and released", async () => {
        const { takeReturn } = await import("./passkey");
        at(`${PAGE}?app=tokens&path=%2F&pk=HANDLE-1#pkg=SEALED`);
        expect(await takeReturn()).toBeUndefined();
        const now = new URL(window.location.href);
        expect(now.searchParams.get("pk")).toBeNull();
        expect(now.hash).toBe("");
        expect(now.searchParams.get("app")).toBe("tokens");
        await Promise.resolve();
        expect(asked).toEqual([{ op: "pk/release", handle: "HANDLE-1" }]);
    });

    it("with a pk_state this tab did not leave: stripped, and released", async () => {
        const { takeReturn } = await import("./passkey");
        at(`${PAGE}?app=tokens&pk=HANDLE-2&pk_state=abcd`);
        expect(await takeReturn()).toBeUndefined();
        expect(new URL(window.location.href).search).toBe("?app=tokens");
        await Promise.resolve();
        expect(asked).toEqual([{ op: "pk/release", handle: "HANDLE-2" }]);
    });

    it("a failure with no pk_state is taken out of the address too, and nothing is asked of the vault", async () => {
        const { takeReturn } = await import("./passkey");
        at(`${PAGE}?app=tokens&pk_error=failed&pk_message=anything`);
        expect(await takeReturn()).toBeUndefined();
        expect(new URL(window.location.href).search).toBe("?app=tokens");
        expect(asked).toEqual([]);
    });

    it("with the pk_state this tab left: what was begun carries on, and nothing is released", async () => {
        const { takeReturn } = await import("./passkey");
        window.sessionStorage.setItem(HOP_KEY, JSON.stringify({ state: "s1", resume: { kind: "signin", name: "alice" } }));
        at(`${PAGE}?app=tokens&pk_error=cancelled&pk_state=s1`);
        const back = await takeReturn();
        expect(back?.resume).toEqual({ kind: "signin", name: "alice" });
        expect(back?.error?.constructor.name).toBe("Cancelled");
        expect(asked).toEqual([]);
        expect(window.sessionStorage.getItem(HOP_KEY)).toBeNull();
    });

    // THE VAULT'S PAGE MADE NO PASSKEY because this network cannot check a new account's key (Vault ui passkey/signing.ts
    // `noNewPasskey`): it comes back with the code alone, and the sentence is this page's own, by the code.
    for (const [code, sentence] of [
        ["network-cannot", "This network cannot create accounts yet. No passkey was made."],
        ["no-answer", "The network did not answer. No passkey was made: try again."],
    ])
        it(`back with pk_error=${code}: what was begun carries on with that code's own sentence, whatever message the address carries beside it`, async () => {
            const { takeReturn } = await import("./passkey");
            const said: (string | undefined)[] = [];
            for (const beside of ["", "&pk_message=anything+else"]) {
                window.sessionStorage.setItem(HOP_KEY, JSON.stringify({ state: "s1", resume: { kind: "signin", name: "alice" } }));
                at(`${PAGE}?app=tokens&pk_error=${code}${beside}&pk_state=s1`);
                said.push((await takeReturn())?.error?.message);
            }
            expect(said).toEqual([sentence, sentence]);
        });

    it("a code this page has no sentence for is said in the vault's page's words, or in the general ones; a member every object has is no code", async () => {
        const { takeReturn } = await import("./passkey");
        const said: (string | undefined)[] = [];
        for (const marks of ["pk_error=failed&pk_message=The+passkey+was+not+made.", "pk_error=failed", "pk_error=constructor"]) {
            window.sessionStorage.setItem(HOP_KEY, JSON.stringify({ state: "s1", resume: { kind: "signin", name: "alice" } }));
            at(`${PAGE}?app=tokens&${marks}&pk_state=s1`);
            said.push((await takeReturn())?.error?.message);
        }
        expect(said).toEqual(["The passkey was not made.", "Something went wrong. Try again.", "Something went wrong. Try again."]);
    });

    // WHY THE VAULT'S PAGE MADE NO PASSKEY FOR A NEW NAME, where it says one word of it beside the failure (`pk_cause`;
    // Vault ui passkey/page.ts `create`): the word comes back with what was begun, as it came, and is out of the
    // address with the vault's other marks.
    it("back with a failure and the vault's page's word of why (`pk_cause`): the word comes back beside the failure, as it came, and the address keeps none of the vault's marks", async () => {
        const { takeReturn } = await import("./passkey");
        window.sessionStorage.setItem(HOP_KEY, JSON.stringify({ state: "s1", resume: { kind: "enroll", name: "alice", word: "a".repeat(32), app: "shop" } }));
        at(`${PAGE}?app=home&pk_error=failed&pk_cause=taken&pk_message=alice+is+already+an+account.&pk_state=s1`);
        const back = await takeReturn();
        expect({ resume: back?.resume, cause: back?.cause, said: back?.error?.message, address: new URL(window.location.href).search }).toEqual({
            resume: { kind: "enroll", name: "alice", word: "a".repeat(32), app: "shop" },
            cause: "taken",
            said: "alice is already an account.",
            address: "?app=home",
        });
    });

    it("a failure that says no such word comes back with none; and the word beside a failure this tab did not ask for (no pk_state) is taken out with the rest and comes back to nobody", async () => {
        const { takeReturn } = await import("./passkey");
        window.sessionStorage.setItem(HOP_KEY, JSON.stringify({ state: "s1", resume: { kind: "signin", name: "alice" } }));
        at(`${PAGE}?app=tokens&pk_error=failed&pk_state=s1`);
        const back = await takeReturn();
        expect([back !== undefined, back && "cause" in back]).toEqual([true, false]);
        at(`${PAGE}?app=tokens&pk_error=failed&pk_cause=taken`);
        expect([await takeReturn(), new URL(window.location.href).search]).toEqual([undefined, "?app=tokens"]);
    });

    // A FIELD IN THE FRAGMENT THAT THIS PAGE DOES NOT KNOW. The vault's passkey page of before could write one more
    // field beside what it sealed for the frame here (`vg`: a new account's keys for an app, on a road that left; no
    // page of this tree ever asked it to). A browser may still hold that page across an update. Nothing reads the
    // field now, and THE RETURN IS TAKEN AS THE ONE IT IS WITHOUT IT: a log-in begun before the update is not stranded.
    it("with the pk_state this tab left and a field in the fragment this page does not know (`vg`, as the vault's page of before wrote it): taken as the return it is without it", async () => {
        const { takeReturn } = await import("./passkey");
        window.sessionStorage.setItem(HOP_KEY, JSON.stringify({ state: "s1", resume: { kind: "signup", name: "alice" } }));
        at(`${PAGE}?app=tokens&pk=HANDLE-3&pk_state=s1#pkg=SEALED&vg=GRANT`);
        const back = await takeReturn();
        // FAULT (a return whose fragment carries a field this page does not know is refused): red here.
        expect({ resume: back?.resume, handle: back?.unlocked?.handle, error: back?.error }).toEqual({ resume: { kind: "signup", name: "alice" }, handle: "HANDLE-3", error: undefined });
        // FAULT (what was sealed for the frame here is lost where another field stands beside it): red here.
        expect(asked).toEqual([
            { op: "pk/hop-finish", handle: "HANDLE-3", sealed: "SEALED" },
            { op: "pk/describe", handle: "HANDLE-3" },
        ]);
    });

    it("an address with none of it is left as it is", async () => {
        const { takeReturn } = await import("./passkey");
        at(`${PAGE}?app=tokens&path=%2F`);
        expect(await takeReturn()).toBeUndefined();
        expect(window.location.href).toBe(`${PAGE}?app=tokens&path=%2F`);
        expect(asked).toEqual([]);
    });
});

// THE WORD OF A LOG-IN PRESSED ON THE SCREEN THAT SAYS THE ACCOUNT'S KEYS WERE REPLACED (`Resume.renewed`; once-more.ts
// `renewedLogIn`, gofractally/psibase#3369): after such a log-in the app's kept login is given up. Where the passkey
// was asked for on the vault's own page the word comes back as the name does: in what this tab left for that visit,
// for the visit's own state, once. Nothing else says it.
describe("the word that a log-in was pressed on the replaced-keys screen, back from the vault's page", () => {
    beforeEach(() => {
        asked.length = 0;
        window.sessionStorage.clear();
    });

    it("WHAT THIS TAB LEFT FOR THE VISIT comes back with it, the word beside the name: that log-in gives up the app's kept login", async () => {
        const { takeReturn } = await import("./passkey");
        window.sessionStorage.setItem(HOP_KEY, JSON.stringify({ state: "s2", resume: { kind: "signin", name: "alice", renewed: true } }));
        at(`${PAGE}?app=tokens&pk_error=cancelled&pk_state=s2`);
        const back = await takeReturn();
        expect(back?.resume).toEqual({ kind: "signin", name: "alice", renewed: true });
        expect(renewedLogIn("alice", undefined, back?.resume)).toBe(true);
    });

    it("TAKEN ONCE: the same address loaded again carries nothing on, and so gives up no login", async () => {
        const { takeReturn } = await import("./passkey");
        window.sessionStorage.setItem(HOP_KEY, JSON.stringify({ state: "s2", resume: { kind: "signin", name: "alice", renewed: true } }));
        at(`${PAGE}?app=tokens&pk_error=cancelled&pk_state=s2`);
        await takeReturn();
        at(`${PAGE}?app=tokens&pk_error=cancelled&pk_state=s2`);
        expect(await takeReturn()).toBeUndefined();
    });

    it("NOT THIS TAB'S OWN (the address carries another state than the tab left): nothing carries on, whatever word was kept, and what was kept is gone", async () => {
        const { takeReturn } = await import("./passkey");
        window.sessionStorage.setItem(HOP_KEY, JSON.stringify({ state: "s2", resume: { kind: "signin", name: "alice", renewed: true } }));
        at(`${PAGE}?app=tokens&pk_error=cancelled&pk_state=other`);
        expect(await takeReturn()).toBeUndefined();
        expect(window.sessionStorage.getItem(HOP_KEY)).toBeNull();
    });

    it("AN ADDRESS CANNOT SAY IT: where the tab left no such word, none comes back, whatever the address carries and whatever this document shows", async () => {
        const { takeReturn } = await import("./passkey");
        window.sessionStorage.setItem(HOP_KEY, JSON.stringify({ state: "s3", resume: { kind: "signin", name: "alice" } }));
        at(`${PAGE}?app=tokens&renewed=true&pk_error=cancelled&pk_state=s3`);
        const back = await takeReturn();
        expect(back?.resume).toEqual({ kind: "signin", name: "alice" });
        expect(renewedLogIn("alice", "alice", back?.resume)).toBe(false);
    });
});

// THE WORD THAT A LOG-IN WAS A PERSON'S PRESS ON THIS PAGE (`Resume.pressed`; once-more.ts `pressedLogIn`): only after
// such a log-in is the vault's own page told that the account is their choice for the app, and asks nothing. Where the
// passkey was asked for on the vault's own page the word comes back as the name does: in what this tab left for that
// visit, for the visit's own state, once. Nothing else says it.
describe("the word that a log-in was pressed for on this page, back from the vault's page", () => {
    beforeEach(() => {
        asked.length = 0;
        window.sessionStorage.clear();
    });

    it("WHAT THIS TAB LEFT FOR THE VISIT comes back with it, the word beside the name it was pressed for: that log-in is the person's", async () => {
        const { takeReturn } = await import("./passkey");
        window.sessionStorage.setItem(HOP_KEY, JSON.stringify({ state: "s4", resume: { kind: "signin", name: "alice", pressed: true } }));
        at(`${PAGE}?app=tokens&pk_error=cancelled&pk_state=s4`);
        const back = await takeReturn();
        expect(back?.resume).toEqual({ kind: "signin", name: "alice", pressed: true });
        expect(pressedLogIn(false, back?.resume)).toBe(true);
    });

    it("TAKEN ONCE, AND ONLY FOR THE VISIT'S OWN STATE: the same address loaded again carries nothing on; nor does an address with another state than the tab left, and what was kept is then gone", async () => {
        const { takeReturn } = await import("./passkey");
        window.sessionStorage.setItem(HOP_KEY, JSON.stringify({ state: "s4", resume: { kind: "signin", name: "alice", pressed: true } }));
        at(`${PAGE}?app=tokens&pk_error=cancelled&pk_state=s4`);
        await takeReturn();
        at(`${PAGE}?app=tokens&pk_error=cancelled&pk_state=s4`);
        expect(await takeReturn()).toBeUndefined();
        window.sessionStorage.setItem(HOP_KEY, JSON.stringify({ state: "s4", resume: { kind: "signin", name: "alice", pressed: true } }));
        at(`${PAGE}?app=tokens&pk_error=cancelled&pk_state=other`);
        expect(await takeReturn()).toBeUndefined();
        expect(window.sessionStorage.getItem(HOP_KEY)).toBeNull();
    });

    it("AN ADDRESS CANNOT SAY IT: where the tab left no such word (the page asked for the passkey by itself), none comes back, whatever the address carries and whatever is said in this document", async () => {
        const { takeReturn } = await import("./passkey");
        window.sessionStorage.setItem(HOP_KEY, JSON.stringify({ state: "s5", resume: { kind: "signin", name: "alice" } }));
        at(`${PAGE}?app=tokens&pressed=true&asked=1&pk_error=cancelled&pk_state=s5`);
        const back = await takeReturn();
        expect(back?.resume).toEqual({ kind: "signin", name: "alice" });
        expect(pressedLogIn(true, back?.resume)).toBe(false);
    });
});
