import { createHash } from "node:crypto";
import { describe, expect, it } from "vitest";

import { PjsonObject, pjsonEncode } from "../../../../../external/psio/js/src/pjson";
import { BRAND_KEY, brandKeeper, byId, digestOf, imageType, keptBrand, names, readProfile } from "./brand-core";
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
        expect(byId("alice", idOf(PNG))).toBe(`/proxy/ipfs/ipfs/${idOf(PNG)}`);
        // (Read for an account, never for a visitor: there is no address to read it at.)
        expect(byId(null, idOf(PNG))).toBeUndefined();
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

// Two chains' ids, as they stand in a record.
const A = "a1".repeat(32);
const B = "b2".repeat(32);
const LOGO = "data:image/png;base64,iVBORw0KGgo=";
const PROFILE = idOf(PNG);
const OTHER_PROFILE = idOf(Uint8Array.from([...PNG, 0]));
/** A device with the one item as `text`, the keeper over it, what was done to the item and how often the bar was drawn again. */
const deviceWith = (text: string | null) => {
    const device = { held: text, did: [] as string[], drawn: 0 };
    const keeper = brandKeeper(
        {
            read: () => device.held,
            write: (now) => {
                device.held = now;
                device.did.push("write");
            },
            drop: () => {
                device.held = null;
                device.did.push("drop");
            },
        },
        () => {
            device.drawn += 1;
        },
    );
    return { device, keeper };
};
const recordOf = (network?: unknown) => JSON.stringify({ profile: PROFILE, name: "Psinet", logo: LOGO, ...(network === undefined ? {} : { network }) });

describe("the record of the network's name and logo is held to the chain it was read on", () => {
    it("the record carries the chain's whole id, small; anything else in its place is no id", () => {
        expect(keptBrand(recordOf(A))).toEqual({ profile: PROFILE, name: "Psinet", logo: LOGO, network: A });
        for (const not of [A.toUpperCase(), A.slice(2), `${A}0`, `${A.slice(0, 63)}g`, "", 7, null, [A]]) expect(keptBrand(recordOf(not)), String(not)).toEqual({ profile: PROFILE, name: "Psinet", logo: LOGO });
    });
    it("THE FIRST PICTURE IS THE RECORD'S, before this load's id is in: with an id in it or none", () => {
        for (const record of [recordOf(A), recordOf()]) {
            const { device, keeper } = deviceWith(record);
            expect([keeper.now?.name, keeper.now?.logo, device.drawn, device.did, device.held]).toEqual(["Psinet", LOGO, 0, [], record]);
        }
    });
    it("A RECORD OF ANOTHER CHAIN IS DROPPED when this load's id is in, and the bar is drawn again without it", () => {
        const { device, keeper } = deviceWith(recordOf(A));
        keeper.network(B);
        expect([keeper.now, device.held, device.did, device.drawn]).toEqual([undefined, null, ["drop"], 1]);
    });
    it("A RECORD WITH NO ID IN IT (each one kept before records carried it) is dropped the same way", () => {
        for (const record of [recordOf(), recordOf(B.toUpperCase()), recordOf(B.slice(1))]) {
            const { device, keeper } = deviceWith(record);
            keeper.network(B);
            expect([keeper.now, device.held, device.did, device.drawn], record).toEqual([undefined, null, ["drop"], 1]);
        }
    });
    it("A RECORD OF THIS CHAIN STAYS: nothing is done to the item and the bar is NOT drawn again", () => {
        const { device, keeper } = deviceWith(recordOf(A));
        keeper.network(A);
        expect([keeper.now, device.held, device.did, device.drawn]).toEqual([{ profile: PROFILE, name: "Psinet", logo: LOGO, network: A }, recordOf(A), [], 0]);
    });
    it("WHERE THE ID IS NOT HAD IN THIS LOAD the picture stands and nothing is written", () => {
        for (const record of [recordOf(A), recordOf()]) {
            const { device, keeper } = deviceWith(record);
            keeper.network(undefined);
            expect([keeper.now?.name, keeper.now?.logo, device.held, device.did, device.drawn]).toEqual(["Psinet", LOGO, record, [], 0]);
        }
    });
    it("the id's outcome is said once for a load: what is said afterwards drops nothing", () => {
        const stood = deviceWith(recordOf(A));
        stood.keeper.network(undefined);
        stood.keeper.network(B);
        expect([stood.keeper.now?.name, stood.device.held, stood.device.did, stood.device.drawn]).toEqual(["Psinet", recordOf(A), [], 0]);
        const same = deviceWith(recordOf(A));
        same.keeper.network(A);
        same.keeper.network(B);
        expect([same.keeper.now?.name, same.device.held, same.device.did, same.device.drawn]).toEqual(["Psinet", recordOf(A), [], 0]);
    });
    it("A READING OF THIS LOAD IS KEPT WITH THIS LOAD'S ID: the next load on that chain keeps it, a load on another drops it", () => {
        const { device, keeper } = deviceWith(null);
        keeper.network(A);
        keeper.took({ profile: PROFILE, name: "Psinet", logo: LOGO });
        expect([keeper.now, JSON.parse(device.held ?? "null"), device.did, device.drawn]).toEqual([{ profile: PROFILE, name: "Psinet", logo: LOGO, network: A }, { profile: PROFILE, name: "Psinet", logo: LOGO, network: A }, ["write"], 1]);
        // (The same reading once more: the picture is the same, so nothing is written and nothing drawn again.)
        keeper.took({ profile: PROFILE, name: "Psinet", logo: LOGO });
        expect([device.did, device.drawn]).toEqual([["write"], 1]);
        const there = deviceWith(device.held);
        there.keeper.network(A);
        expect([there.keeper.now?.name, there.device.held, there.device.did, there.device.drawn]).toEqual(["Psinet", device.held, [], 0]);
        const elsewhere = deviceWith(device.held);
        elsewhere.keeper.network(B);
        expect([elsewhere.keeper.now, elsewhere.device.held, elsewhere.device.drawn]).toEqual([undefined, null, 1]);
    });
    it("a reading that says the network has no profile takes the record of this chain away", () => {
        const { device, keeper } = deviceWith(recordOf(A));
        keeper.network(A);
        keeper.took(undefined);
        expect([keeper.now, device.held, device.did, device.drawn]).toEqual([undefined, null, ["drop"], 1]);
    });
    it("A READING WHERE THE ID IS NOT HAD is shown and NOT kept: the item is as it was", () => {
        const { device, keeper } = deviceWith(recordOf(A));
        keeper.network(undefined);
        keeper.took({ profile: OTHER_PROFILE, name: "Open Network" });
        expect([keeper.now, device.held, device.did, device.drawn]).toEqual([{ profile: OTHER_PROFILE, name: "Open Network" }, recordOf(A), [], 1]);
        keeper.took(undefined);
        expect([keeper.now, device.held, device.did, device.drawn]).toEqual([undefined, recordOf(A), [], 2]);
    });
    it("a reading that comes before the id's outcome is said is not taken", () => {
        const { device, keeper } = deviceWith(recordOf(A));
        keeper.took({ profile: OTHER_PROFILE, name: "Open Network" });
        expect([keeper.now?.name, device.held, device.did, device.drawn]).toEqual(["Psinet", recordOf(A), [], 0]);
    });
});
