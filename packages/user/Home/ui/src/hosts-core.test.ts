import { describe, expect, it } from "vitest";

import { MAX_HOSTS, allowStep, claimantsOf, cleanApproved, pressedNow, isOutsideDomain, mayContact, underRoot, withApproval, withoutApproval, MAX_OWN_HOSTS, ownHosts } from "./hosts-core";

const here = { protocol: "https:", host: "home.psinet.example" };
const isApp = (name: string) => /^[a-z][a-z0-9-]{0,17}$/.test(name);

describe("a host outside the network", () => {
    it("is a host's domain that is not the network's own or under it, by whole labels", () => {
        for (const inside of ["psinet.example", "psiber.psinet.example", "a.b.psinet.example"]) {
            expect(underRoot(inside, here), inside).toBe(true);
            expect(isOutsideDomain(inside, here), inside).toBe(false);
        }
        for (const outside of ["nordhost.example", "evil-psinet.example", "psinet.example.evil.com", "example.com"]) expect(isOutsideDomain(outside, here), outside).toBe(true);
        // What is not a registry domain is neither: nothing is asked or fetched for it.
        for (const not of ["psinet.example.", "nordhost.example:8443", "NORDHOST.example", "nordhost.example/x", "localhost", "a..b", "", 7, null, "nordhost.example@evil.com", "evil.com#.x"]) {
            expect(isOutsideDomain(not, here), String(not)).toBe(false);
        }
        // A port on the dock's own address is not part of the root.
        expect(underRoot("hosta.psihosts.localhost", { host: "home.psihosts.localhost:8840" })).toBe(true);
        expect(isOutsideDomain("hostb.localhost", { host: "home.psihosts.localhost:8840" })).toBe(true);
    });

    it("is approved per app and per domain, by exact name, and taken back the same way", () => {
        let approved = withApproval(undefined, "ipfs", "nordhost.example");
        expect(mayContact(approved, "ipfs", "nordhost.example")).toBe(true);
        // Another app has no share in it; nor has a parent, a child or a look-alike of the domain.
        expect(mayContact(approved, "chat", "nordhost.example")).toBe(false);
        for (const other of ["example", "a.nordhost.example", "nordhost.example.evil.com", "xnordhost.example"]) expect(mayContact(approved, "ipfs", other), other).toBe(false);
        approved = withApproval(approved, "ipfs", "nordhost.example");
        expect(approved.ipfs).toEqual(["nordhost.example"]);
        approved = withApproval(approved, "chat", "kumo.example");
        approved = withoutApproval(approved, "ipfs", "nordhost.example");
        expect(approved).toEqual({ chat: ["kumo.example"] });
        expect(mayContact(approved, "ipfs", "nordhost.example")).toBe(false);
        for (let i = 0; i < MAX_HOSTS + 4; i++) approved = withApproval(approved, "ipfs", `h${i}.example`);
        expect(approved.ipfs.length).toBe(MAX_HOSTS);
    });

    it("is put to the person only after their press, for the app in front, and never again after a refusal", () => {
        const base = { approved: undefined, refused: undefined, app: "ipfs", domain: "nordh0st.example", ask: true, inFront: true, busy: false, pressed: true };
        // Everything in order: the registry is read next (and only a registered domain is asked about).
        expect(allowStep(base)).toBe("look-up");
        // A PAGE'S SCRIPT WITH NO PRESS OF THE PERSON brings up nothing, however often it asks.
        for (let i = 0; i < 50; i++) expect(allowStep({ ...base, pressed: false })).toBe("no-press");
        // Not the app in front, no question wanted, or another question up: nothing.
        expect(allowStep({ ...base, inFront: false })).toBe("not-asked");
        expect(allowStep({ ...base, ask: false })).toBe("not-asked");
        expect(allowStep({ ...base, busy: true })).toBe("not-asked");
        // "DON'T ALLOW" IS REMEMBERED, per app and per domain by exact name: the same app is not heard on it again,
        // with a press or without; another app, or another domain, is its own question.
        const refused = withApproval(undefined, "ipfs", "nordh0st.example");
        for (let i = 0; i < 50; i++) expect(allowStep({ ...base, refused })).toBe("refused-before");
        expect(allowStep({ ...base, refused, app: "chat" })).toBe("look-up");
        expect(allowStep({ ...base, refused, domain: "nordhost.example" })).toBe("look-up");
        // Taken back in Settings: asked like the first time.
        expect(allowStep({ ...base, refused: withoutApproval(refused, "ipfs", "nordh0st.example") })).toBe("look-up");
        // What the account approved needs neither a press nor the app in front.
        expect(allowStep({ ...base, approved: withApproval(undefined, "ipfs", "nordh0st.example"), pressed: false, inFront: false, ask: false, busy: true })).toBe("allowed");
    });

    it("fails closed where the browser does not say the person pressed: no question, no host added", () => {
        expect(pressedNow({ userActivation: { isActive: true } })).toBe(true);
        // No `userActivation` at all (an older browser), none of it, or anything but the browser's own `true`.
        for (const nav of [undefined, null, {}, { userActivation: undefined }, { userActivation: null }, { userActivation: {} }, { userActivation: { isActive: false } }, { userActivation: { isActive: "true" } }, { userActivation: { isActive: 1 } }, { userActivation: { hasBeenActive: true } }])
            expect(pressedNow(nav as never), JSON.stringify(nav)).toBe(false);
        // And with no press nothing is asked, so nothing can be allowed: the registry is not even read. (No browser
        // is known by its name anywhere: what decides is what `navigator.userActivation` says, and only `true`.)
        const asked = (nav: unknown) => allowStep({ approved: undefined, refused: undefined, app: "ipfs", domain: "nordhost.example", ask: true, inFront: true, busy: false, pressed: pressedNow(nav as never) });
        expect(asked({ userActivation: undefined })).toBe("no-press");
        expect(asked({})).toBe("no-press");
        expect(asked({ userActivation: { isActive: 1 } })).toBe("no-press");
        expect(asked({ userActivation: { isActive: true } })).toBe("look-up");
    });

    it("names who registered the domain from the registry's answer, and nobody when the answer is not one", () => {
        expect(claimantsOf(["nordhost"])).toEqual(["nordhost"]);
        expect(claimantsOf(["nordhost", "kumo-2", "nordhost"])).toEqual(["nordhost", "kumo-2"]);
        // NOBODY REGISTERED IT: no question is drawn (main.ts `askHost` refuses with "not-registered").
        expect(claimantsOf([])).toEqual([]);
        // Not a list of account names (an error, markup, a number): nobody, never a name put on the bar.
        for (const not of [undefined, null, "nordhost", { 0: "nordhost" }, ["nordhost", 7], ["<b>host</b>"], ["Nordhost"], ["a".repeat(19)], [""]]) expect(claimantsOf(not), JSON.stringify(not)).toEqual([]);
    });

    it("keeps of stored approvals only apps that are apps and domains that are domains", () => {
        expect(cleanApproved({ ipfs: ["nordhost.example", "NOT.example", 7, "nordhost.example"], "Not An App": ["a.example"], chat: "x", mail: [] }, isApp)).toEqual({ ipfs: ["nordhost.example"] });
        expect(cleanApproved(["a.example"], isApp)).toBeUndefined();
        expect(cleanApproved(null, isApp)).toBeUndefined();
    });

    it("is put to the person only where a host the account itself lists registered it", () => {
        // The domain's claimants, and the account's own list: the question names only what is in both.
        expect(ownHosts(["nordhost"], ["nordhost", "suedhost"])).toEqual(["nordhost"]);
        expect(ownHosts(["squatter", "nordhost"], ["nordhost"])).toEqual(["nordhost"]);
        // A REGISTERED HOST THE ACCOUNT DOES NOT LIST: nobody to ask about, so no question (main.ts answers "not-your-host").
        expect(ownHosts(["otherhost"], ["nordhost"])).toEqual([]);
        expect(ownHosts(["otherhost"], [])).toEqual([]);
        expect(ownHosts([], ["nordhost"])).toEqual([]);
        // Only the first sixteen of a list count.
        const many = Array.from({ length: 20 }, (_, i) => `host${i}`);
        expect(MAX_OWN_HOSTS).toBe(16);
        expect(ownHosts(["host15"], many)).toEqual(["host15"]);
        expect(ownHosts(["host16"], many)).toEqual([]);
        // A list that could not be read is taken as no list (`claimantsOf` of a failed answer).
        expect(ownHosts(["nordhost"], claimantsOf(undefined))).toEqual([]);
    });
});
