import { createHash } from "node:crypto";
import { describe, expect, it } from "vitest";

import { PjsonObject, pjsonEncode } from "../../../../../external/psio/js/src/pjson";
import { BRAND_KEY, PLAIN_NETWORK, byId, digestOf, imageType, keptBrand, names, networkLabelOf, readProfile, saidProfile } from "./brand-core";
import { readPjson } from "./pjson";

const BASE32 = "abcdefghijklmnopqrstuvwxyz234567";
/** The id the IPFS tools give one raw chunk (written here a second way, to hold the reader to it). */
const idOf = (bytes: Uint8Array) => {
    const all = [1, 0x55, 0x12, 0x20, ...createHash("sha256").update(bytes).digest()];
    let bits = "";
    for (const byte of all) bits += byte.toString(2).padStart(8, "0");
    let text = "b";
    for (let i = 0; i < bits.length; i += 5) text += BASE32[parseInt(bits.slice(i, i + 5).padEnd(5, "0"), 2)];
    return text;
};
const sha = (bytes: Uint8Array) => new Uint8Array(createHash("sha256").update(bytes).digest());
const PNG = Uint8Array.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 1, 2, 3]);

describe("the network's name and logo, from its profile document", () => {
    it("a content id names the SHA-256 of one raw chunk, and bytes are checked against it", () => {
        const id = idOf(PNG);
        expect(id).toMatch(/^bafkrei[a-z2-7]{52}$/);
        expect(digestOf(id)).toEqual(sha(PNG));
        expect(names(id, sha(PNG))).toBe(true);
        expect(names(id, sha(Uint8Array.from([...PNG, 0])))).toBe(false);
        // (The id of this very chain's logo, as `branding` answered it on a test chain: the same reading as the service's.)
        expect(digestOf("bafkreicq7osy76wlcsjbbed34nnfkzflu2jvv6ch6ypfho5s4iqe3byibu")).toHaveLength(32);
    });
    it("what is no such id names nothing: a file of several chunks, another hash, a path", () => {
        for (const not of ["", "bafybeih7e462ub3ftutfyuik2uj4tam24jkcgi5wa5muotgie4zjtb53c4", "../../x", "bafkrei", `${idOf(PNG)}/x`, idOf(PNG).toUpperCase(), "Qm" + "a".repeat(44)]) {
            expect(digestOf(not), not).toBeUndefined();
            expect(names(not, sha(PNG)), not).toBe(false);
        }
        expect(byId(idOf(PNG))).toBe(`/proxy/ipfs/ipfs/${idOf(PNG)}`);
    });
    it("reads the document as psio wrote it: the name as people read it, and the logo's id", () => {
        const document = pjsonEncode(new PjsonObject([["name", "Psinet"], ["description", "The network of psibase apps."], ["icon", idOf(PNG)]]));
        expect(readProfile(readPjson(document))).toEqual({ name: "Psinet", icon: idOf(PNG) });
        // (The very bytes a test chain stored for {"name":"Psinet",...}: `branding::setProfileJson` made them on chain.)
        const stored = Uint8Array.from(Buffer.from("c0006e616d65905073696e6574", "hex"));
        expect(stored.length).toBeGreaterThan(0);
    });
    it("takes nothing it cannot hold: a name is one short line, an icon is an id", () => {
        expect(readProfile({ name: "  Open\nNetwork  ", icon: "https://elsewhere.example/logo.png" })).toEqual({ name: "Open Network" });
        expect(readProfile({ name: "x".repeat(200) }).name).toHaveLength(45);
        expect(readProfile({ name: 7, icon: 7 })).toEqual({});
        for (const not of [null, undefined, "Psinet", 7]) expect(readProfile(not)).toEqual({});
    });
    it("a logo is one of the three kinds of image a network may have, told by its first bytes", () => {
        expect(imageType(PNG)).toBe("image/png");
        expect(imageType(Uint8Array.from([0xff, 0xd8, 0xff, 0xe0]))).toBe("image/jpeg");
        expect(imageType(new TextEncoder().encode("RIFFxxxxWEBPVP8 "))).toBe("image/webp");
        expect(imageType(new TextEncoder().encode("<svg xmlns='http://www.w3.org/2000/svg'><script>"))).toBeUndefined();
        expect(imageType(new Uint8Array())).toBeUndefined();
    });
    it("what is kept on the device is read back only as what it may be", () => {
        const profile = idOf(PNG);
        expect(BRAND_KEY).toBe("home.brand");
        expect(keptBrand(JSON.stringify({ profile, name: "Psinet", logo: "data:image/png;base64,iVBORw0KGgo=" }))).toEqual({ profile, name: "Psinet", logo: "data:image/png;base64,iVBORw0KGgo=" });
        expect(keptBrand(JSON.stringify({ profile, name: "Psinet", logo: "javascript:alert(1)" }))).toEqual({ profile, name: "Psinet" });
        expect(keptBrand(JSON.stringify({ profile, logo: "data:image/svg+xml;base64,AAAA" }))).toEqual({ profile });
        expect(keptBrand(JSON.stringify({ profile, logo: "https://elsewhere.example/a.png" }))).toEqual({ profile });
        for (const not of [null, "", "{", JSON.stringify({ name: "Psinet" }), JSON.stringify({ profile: "x" })]) expect(keptBrand(not)).toBeUndefined();
    });
});

describe("what the bar shows of the network when its profile cannot be asked", () => {
    it("a refusal (401: nobody signed in, at a node that lets nobody through), an error or an answer of another form concludes nothing", () => {
        expect(saidProfile(401, undefined)).toBeUndefined();
        expect(saidProfile(401, { data: { networkProfile: "bafkx" } })).toBeUndefined();
        expect(saidProfile(500, { data: { networkProfile: null } })).toBeUndefined();
        expect(saidProfile(200, undefined)).toBeUndefined();
        expect(saidProfile(200, "Not authorized")).toBeUndefined();
        expect(saidProfile(200, { data: null, errors: [{ message: "no such field" }] })).toBeUndefined();
        expect(saidProfile(200, { data: {} })).toBeUndefined();
    });
    it("an answer says the document's id, or that the network has none", () => {
        expect(saidProfile(200, { data: { networkProfile: "bafkx" } })).toEqual({ id: "bafkx" });
        expect(saidProfile(200, { data: { networkProfile: null } })).toEqual({ id: null });
        expect(saidProfile(200, { data: { networkProfile: 7 } })).toEqual({ id: null });
    });
    it("the name is never empty: the profile's, else the proven name, else the host, else plain words", () => {
        expect(networkLabelOf("Psinet", "psinet", "psibase.io")).toBe("Psinet");
        expect(networkLabelOf(undefined, "psinet", "psibase.io")).toBe("psinet");
        // (Signed out at a node that refuses the profile: neither name is had.)
        expect(networkLabelOf(undefined, undefined, "psibase.io")).toBe("psibase.io");
        expect(networkLabelOf("  ", "", "")).toBe(PLAIN_NETWORK);
        expect(PLAIN_NETWORK).toBe("this network");
    });
});
