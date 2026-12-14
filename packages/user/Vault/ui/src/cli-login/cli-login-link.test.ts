// The sign-in's own vector, from the specification (the section "Signing in
// to the terminal client through the browser" of client-plugins.md; the
// same lines are rust/clpsi/tests/cli-login-vector.txt, which the terminal's
// Rust is held to). The numbers are copied from there.
import { describe, expect, it } from "vitest";

import {
    type HandOff,
    NotTheTerminalsCode,
    codeOf,
    deliveryUrl,
    isTheTerminalsCode,
    otherVersion,
    parseLink,
    recordText,
    sameCode,
    sealForTerminal,
} from "./cli-login-link";
import { type Ephemeral } from "./hpke";

const VECTOR = {
    k: "BAIX5hfwtkQ5KCePlpmeaaI6TywVK99tbN9m5bgCgtTtGUp968uXcS0t2jyoWqh2Wlb0X8dYWZZS8ol8ZTBuV5Q",
    n: "AAECAwQFBgcICQoLDA0ODw",
    port: 49152,
    machine: "laptop.local",
    account: "alice",
    code: "G5WA-4WR3-7J6H",
    ephemeralPrivateKey:
        "2222222222222222222222222222222222222222222222222222222222222222",
    plaintext:
        '{"v":2,"chain":"c0ffee","account":"alice","keyType":"secp256k1","privateKey":"KwDiBf89QgGbjEhKnhXJuH7LrciVrZi3qYjgd9M7rFU73sVHnoWn","expires":2000000000,"roots":{"enc":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","sig":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb","master":"cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc"}}',
    b:
        "BNZak5d8qj0bCBhS_1ennkZfFmBXcwS66tUF3TpIWJzzUBheiVNy32Ih6joTdVfkc_3bZ1XwW9UHw8Uz_OnJEoWPqnaQTXqg" +
        "pKHUUuJWcr9SCLWWnnbeaATswKtqfvrl7_zjpiHAYU6kt8zTFsR69aDr4CFpMW8zOhSW4SctNDO9ddmjG5-2H8kl2kgzlX1e" +
        "is_Xdb85oBnKA8fd4IrmHfaDMqEriujVKjyktK0vZ3tcYpr1RE4-YhXn6CPr4o_cH4a7CUEbGgm562GRYJOU1B-1WGHNL94o" +
        "96CcYR2xt8bOCDCLkV-U7Xt-QXSG7NP2dP4oZAlpEFOLiLVOqrZprO4j-P9ZLuODu5furm2LT2_QRr25xtDz9X5wjouBXEXB" +
        "RM6dRqke4exmhTz6ltQN7anaKOnJWczVUAZT0Wbhb03m-zwTK9hugKl7yU-8gajpU00Lq4At3qKJAHeiWViyn78CzAF0zvi1" +
        "RLvw72-BvRkovB1rQ8rAJlFPzFwNUVGR3-IEPprdLfL9E9qCVEbNiyPyutFJ2GX54ojeTydLvbAtaZ9cmhR7xqDM-TRIc4sH" +
        "AnnFZgi69UhNcyhtM06U-vJ6hEZNMflIDhbFen4PgcL136E83ZrL48Hi3gLg9GaAM7Lwx649m0dnQHSExbYB9G7uwUHZWF8n" +
        "W7iFNyFc5wvaZDnX-hvHQpRNMpq9tN4WmRwOE9Xs8FPhe0QJu38j4KgdEFFrTP6lU0RXGEIDbxsE_eIL2oQH1_zvTkzJZvdc" +
        "jXXs9d1dE4apDolJwdl0bKVT",
};

/** The vector's record, as the page makes it. */
const HAND_OFF: HandOff = {
    chain: "c0ffee",
    account: VECTOR.account,
    privateKey: "KwDiBf89QgGbjEhKnhXJuH7LrciVrZi3qYjgd9M7rFU73sVHnoWn",
    expires: 2000000000,
    roots: { enc: "aa".repeat(64), sig: "bb".repeat(64), master: "cc".repeat(32) },
};

const fragment = (over: Record<string, string | undefined> = {}) => {
    const members: Record<string, string | undefined> = {
        v: "2",
        k: VECTOR.k,
        p: String(VECTOR.port),
        n: VECTOR.n,
        m: VECTOR.machine,
        ...over,
    };
    return (
        "#" +
        Object.entries(members)
            .filter(([, value]) => value !== undefined)
            .map(([name, value]) => `${name}=${value}`)
            .join("&")
    );
};

const hex = (text: string) =>
    Uint8Array.from(text.match(/../g) ?? [], (pair) => parseInt(pair, 16));
const b64url = (bytes: Uint8Array) =>
    btoa(String.fromCharCode(...bytes))
        .replace(/\+/g, "-")
        .replace(/\//g, "_")
        .replace(/=+$/, "");

/** The vector's sender key, which in use is random: the key pair of its scalar. */
const vectorEphemeral = async (): Promise<Ephemeral> => {
    const { p256 } = await import("@noble/curves/p256");
    const scalar = hex(VECTOR.ephemeralPrivateKey);
    const point = p256.getPublicKey(scalar, false);
    const privateKey = await crypto.subtle.importKey(
        "jwk",
        {
            kty: "EC",
            crv: "P-256",
            d: b64url(scalar),
            x: b64url(point.subarray(1, 33)),
            y: b64url(point.subarray(33)),
        },
        { name: "ECDH", namedCurve: "P-256" },
        false,
        ["deriveBits"],
    );
    return { privateKey, publicPoint: point };
};

/** Another point of the curve (the RFC's recipient key): the key of a link that another terminal, or nobody's, made. */
const OTHER_KEY = b64url(
    hex(
        "04fe8c19ce0905191ebc298a9245792531f26f0cece2460639e8bc39cb7f70" +
            "6a826a779b4cf969b8a0e539c7f62fb3d30ad6aa8f80e30f1d128aafd68a2ce72ea0",
    ),
);

describe("a terminal's link", () => {
    it("is read as its key, its nonce, its port and the name its machine says it has", async () => {
        const link = await parseLink(fragment());
        expect(link?.port).toBe(VECTOR.port);
        expect(link?.n).toBe(VECTOR.n);
        expect(link?.machine).toBe(VECTOR.machine);
        expect(link?.key.length).toBe(65);
        expect(Array.from(link!.nonce)).toEqual(Array.from({ length: 16 }, (_, i) => i));
    });

    // Catches: a code made differently here than in the terminal (the person's typed code would never match, or
    // would match for the wrong link); a comparison that is stricter or looser than letters and digits.
    it("has the code the terminal shows for the account, and a person may type it loosely", async () => {
        const link = await parseLink(fragment());
        const code = await codeOf(link!, VECTOR.account);
        expect(code).toBe(VECTOR.code);
        expect(sameCode("g5wa4wr37j6h", code)).toBe(true);
        expect(sameCode(" G5WA - 4WR3 7J6H ", code)).toBe(true);
        expect(sameCode("G5WA-4WR3-7J6M", code)).toBe(false);
        expect(sameCode("", code)).toBe(false);
    });

    // Catches: a code that leaves the key, the account, the machine's name, the nonce or the port out of what it is made of.
    it("has another code when its key, the account, its machine's name, its nonce or its port is another", async () => {
        const code = async (over: Record<string, string>, account = VECTOR.account) =>
            codeOf((await parseLink(fragment(over)))!, account);
        expect(await code({ k: OTHER_KEY })).not.toBe(VECTOR.code);
        expect(await code({}, "alicf")).not.toBe(VECTOR.code);
        expect(await code({ m: "laptop.locam" })).not.toBe(VECTOR.code);
        expect(await code({ p: "49153" })).not.toBe(VECTOR.code);
        expect(await code({ n: "AQECAwQFBgcICQoLDA0ODw" })).not.toBe(VECTOR.code);
        // (Where one name ends and the next begins is part of it.)
        expect(await code({ m: "ab" }, "c")).not.toBe(await code({ m: "a" }, "bc"));
    });

    it("is refused when it is not exactly what a terminal writes", async () => {
        const refused = async (text: string) => expect(await parseLink(text)).toBeUndefined();
        await refused("");
        await refused("#");
        await refused(fragment({ v: "1" }));
        await refused(fragment({ v: "3" }));
        await refused(fragment({ v: undefined }));
        await refused(fragment({ k: undefined }));
        await refused(fragment({ n: undefined }));
        await refused(fragment({ p: undefined }));
        await refused(fragment({ m: undefined }));
        // Nothing else a person would read may ride along.
        await refused(fragment() + "&account=alice");
        await refused(fragment() + "&p=49153");
        // A machine's name that could carry words or markup into the page: it is shown there.
        for (const m of ["", "my laptop", "a%20b", "<b>x</b>", "x".repeat(64), "caf\u00e9", "a_b", "a/b"]) {
            await refused(fragment({ m }));
        }
        // Ports the terminal never listens on, or that are not plain numbers.
        for (const p of ["80", "1023", "65536", "049152", "49152.0", "0xC000", " 49152", "-49152"]) {
            await refused(fragment({ p }));
        }
        // A key of the wrong length, with padding, or that is no point of the curve.
        await refused(fragment({ k: VECTOR.k.slice(0, -2) }));
        await refused(fragment({ k: VECTOR.k + "=" }));
        const off = Uint8Array.from(
            atob(VECTOR.k.replace(/-/g, "+").replace(/_/g, "/")),
            (c) => c.charCodeAt(0),
        );
        off[64] ^= 1;
        await refused(fragment({ k: b64url(off) }));
        // A nonce of the wrong length.
        await refused(fragment({ n: VECTOR.n.slice(0, -2) }));
    });

    // Catches: a link of another version shown as "not a terminal's link", with no word of which side is old.
    it("says which version a link of another version is of", () => {
        expect(otherVersion(fragment({ v: "1" }))).toBe("1");
        expect(otherVersion(fragment({ v: "3" }))).toBe("3");
        expect(otherVersion(fragment())).toBeUndefined();
        expect(otherVersion("#k=x")).toBeUndefined();
        expect(otherVersion("#v=<b>")).toBeUndefined();
    });

    it("is delivered to this computer and the terminal's port, and nowhere else", async () => {
        const link = await parseLink(fragment());
        expect(deliveryUrl(link!)).toBe("http://127.0.0.1:49152/cli-login");
    });
});

// THE BINDING OF AN APPROVAL TO THE TERMINAL THE PERSON IS LOOKING AT. The person's terminal made the vector's
// link and shows VECTOR.code. Somebody else's link (a page, a message, a program listening on a port of this
// computer) carries a key of his own.
describe("an approval is for the terminal whose code was typed", () => {
    // Catches (seen failing with the comparison taken out of `sealForTerminal`, and out of `isTheTerminalsCode`):
    // a record sealed to the key of a link that is not the terminal's whose code the person typed.
    it("seals nothing for a link with another key, though the code of the person's own terminal is typed", async () => {
        const mine = (await parseLink(fragment()))!;
        const his = (await parseLink(fragment({ k: OTHER_KEY })))!;
        expect(await isTheTerminalsCode(mine, VECTOR.account, VECTOR.code)).toBe(true);
        expect(await isTheTerminalsCode(his, VECTOR.account, VECTOR.code)).toBe(false);
        await expect(sealForTerminal(his, VECTOR.code, HAND_OFF)).rejects.toBeInstanceOf(NotTheTerminalsCode);
        // The same link with his port or his machine's name: the same refusal.
        for (const over of [{ p: "49153" }, { m: "his-machine" }, { n: "AQECAwQFBgcICQoLDA0ODw" }]) {
            const changed = (await parseLink(fragment(over)))!;
            await expect(sealForTerminal(changed, VECTOR.code, HAND_OFF)).rejects.toBeInstanceOf(NotTheTerminalsCode);
        }
    });

    // Catches: a code that is good for any account of the terminal's link (the terminal asked for one account).
    it("seals nothing for another account than the one the terminal's code is for", async () => {
        const mine = (await parseLink(fragment()))!;
        await expect(sealForTerminal(mine, VECTOR.code, { ...HAND_OFF, account: "bob" })).rejects.toBeInstanceOf(NotTheTerminalsCode);
    });

    it("seals nothing for no code, or a wrong one", async () => {
        const mine = (await parseLink(fragment()))!;
        for (const typed of ["", " ", "G5WA-4WR3-7J6M", "2222-2222-2222"]) {
            await expect(sealForTerminal(mine, typed, HAND_OFF)).rejects.toBeInstanceOf(NotTheTerminalsCode);
        }
    });
});

describe("the record a terminal is handed", () => {
    it("is the specification's text, member for member", () => {
        expect(recordText(HAND_OFF)).toBe(VECTOR.plaintext);
    });

    // Catches: a sealing that differs from the terminal's by a byte (label, nonce, suite): the terminal could not open it.
    it("seals to the specification's bytes, for the terminal's code", async () => {
        const link = await parseLink(fragment());
        expect(await sealForTerminal(link!, VECTOR.code, HAND_OFF, await vectorEphemeral())).toBe(VECTOR.b);
    });

    it("seals differently for another sign-in of the same terminal", async () => {
        const other = (await parseLink(fragment({ n: "AQECAwQFBgcICQoLDA0ODw" })))!;
        const sealed = await sealForTerminal(other, await codeOf(other, VECTOR.account), HAND_OFF, await vectorEphemeral());
        // The sender's point is the same; what follows it is not.
        expect(sealed.slice(0, 86)).toBe(VECTOR.b.slice(0, 86));
        expect(sealed.slice(88)).not.toBe(VECTOR.b.slice(88));
    });
});
