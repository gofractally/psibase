import { describe, expect, it } from "vitest";

import { MAX_HOSTS, MAX_HOST_BODY, allowStep, claimantsOf, cleanApproved, pressedNow, devPorts, hostFetchInit, hostRequest, hostUrl, isOutsideDomain, mayContact, underRoot, wholeSize, withApproval, withoutApproval } from "./hosts-core";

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

    it("has only requests of one shape made for it", () => {
        const ok = hostRequest({ domain: "nordhost.example", method: "POST", path: "/block/bafkreiabc", token: "ab".repeat(32), json: true, body: new ArrayBuffer(8) }, here);
        expect(ok).toMatchObject({ domain: "nordhost.example", method: "POST", path: "/block/bafkreiabc", json: true });
        const no = (m: object) => typeof hostRequest({ domain: "nordhost.example", method: "GET", path: "/ping", ...m }, here) === "string";
        expect(no({})).toBe(false);
        // Never a domain of this network (the app asks those itself), never a name that is not a domain.
        expect(no({ domain: "psiber.psinet.example" })).toBe(true);
        expect(no({ domain: "nordhost.example:8443" })).toBe(true);
        expect(no({ domain: "nordhost.example/../evil" })).toBe(true);
        expect(no({ method: "PUT" })).toBe(true);
        expect(no({ method: "DELETE" })).toBe(true);
        // A path of the host's own: not an address, not another host, nothing odd in it.
        for (const path of ["ping", "//evil.com/x", "https://evil.com", "/a\\b", "/a b", "/a\n", "/a#b", "/@evil.com", `/${"a".repeat(600)}`]) expect(no({ path }), path).toBe(true);
        expect(no({ path: "/blocks?after=bafkreiabc" })).toBe(false);
        expect(no({ token: "Bearer x" })).toBe(true);
        expect(no({ token: "AB".repeat(32) })).toBe(true);
        expect(no({ body: new ArrayBuffer(1) })).toBe(true); // a GET with a body
        expect(no({ method: "POST", body: "text" })).toBe(true);
        expect(no({ method: "POST", body: new ArrayBuffer(MAX_HOST_BODY + 1) })).toBe(true);
    });

    it("is asked at https://x-files.<domain> and nowhere else, with nothing of this network sent along", () => {
        const request = hostRequest({ domain: "nordhost.example", method: "POST", path: "/session", body: new ArrayBuffer(4) }, here) as Exclude<ReturnType<typeof hostRequest>, string>;
        expect(hostUrl(request, here)).toBe("https://x-files.nordhost.example/session");
        // The developer's ports mean nothing on a real network.
        expect(hostUrl(request, here, { "nordhost.example": 8841 })).toBe("https://x-files.nordhost.example/session");
        const dev = { protocol: "http:", host: "home.psihosts.localhost:8840" };
        expect(hostUrl({ domain: "hostb.localhost", path: "/ping" }, dev, { "hostb.localhost": 8841 })).toBe("http://x-files.hostb.localhost:8841/ping");
        expect(hostUrl({ domain: "hostb.localhost", path: "/ping" }, dev)).toBe("http://x-files.hostb.localhost/ping");
        expect(devPorts('{"hostb.localhost":8841,"x":1,"a.example":"80","b.example":70000}')).toEqual({ "hostb.localhost": 8841 });
        expect(devPorts("nonsense")).toEqual({});
        const init = hostFetchInit({ ...request, token: "ab".repeat(32), json: true });
        expect(init).toMatchObject({ method: "POST", credentials: "omit", redirect: "error", cache: "no-store", referrerPolicy: "no-referrer" });
        expect(init.headers).toEqual({ Authorization: `Bearer ${"ab".repeat(32)}`, Accept: "application/json", "Content-Type": "application/octet-stream" });
        expect(hostFetchInit({ domain: "nordhost.example", method: "GET", path: "/ping", json: false }).headers).toEqual({});
        // A PART of a file: of a GET only, in order, at most one block; sent as Range, and the whole's size read back.
        const part = hostRequest({ domain: "nordhost.example", method: "GET", path: "/v1/read/alice/ipfs/bafkreiabc", range: "bytes=1048576-2097151" }, here) as Exclude<ReturnType<typeof hostRequest>, string>;
        expect(part.range).toBe("bytes=1048576-2097151");
        expect(hostFetchInit(part).headers).toEqual({ Range: "bytes=1048576-2097151" });
        expect(typeof hostRequest({ domain: "nordhost.example", method: "GET", path: "/ping", range: "bytes=1048576-" }, here)).toBe("object");
        for (const range of ["bytes=5-4", "bytes=0-9999999", "bytes=-5", "bytes=0-1,5-6", "items=0-1", 5])
            expect(typeof hostRequest({ domain: "nordhost.example", method: "GET", path: "/ping", range }, here)).toBe("string");
        expect(typeof hostRequest({ domain: "nordhost.example", method: "POST", path: "/ping", range: "bytes=0-1" }, here)).toBe("string");
        expect([wholeSize("bytes 0-9/3146505"), wholeSize("bytes 0-9/*"), wholeSize(null)]).toEqual([3146505, undefined, undefined]);
    });
});
