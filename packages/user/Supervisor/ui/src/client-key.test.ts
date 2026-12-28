// The supervisor's client key (client-key.ts) through the storage a browser
// of each kind gets (device-storage.ts): which key a document starts on and
// hands to the plugins, and what its start meets where there is none.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { type DeviceStorage } from "./device-storage";
import { SAFARI, stores, text, writer } from "./host/reader-test-stores";
import { openStore } from "./host/token-reader";

// The key's code uses the two base64 methods of Uint8Array, which the node
// these tests run on may not have: stand-ins, only where one is missing. Each
// does what the method does with the options and the texts met here.
type Base64Options = {
    alphabet?: "base64" | "base64url";
    omitPadding?: boolean;
};
if (!("fromBase64" in Uint8Array)) {
    Object.defineProperty(Uint8Array, "fromBase64", {
        configurable: true,
        value: (encoded: string, options?: Base64Options) => {
            const url = options?.alphabet === "base64url";
            const bare = encoded
                .replace(/[\t\n\f\r ]/g, "")
                .replace(/={1,2}$/, "");
            const alphabet = url ? /^[A-Za-z0-9_-]*$/ : /^[A-Za-z0-9+/]*$/;
            if (!alphabet.test(bare) || bare.length % 4 === 1) {
                throw new SyntaxError("The text is not base64");
            }
            return new Uint8Array(
                Buffer.from(bare, url ? "base64url" : "base64"),
            );
        },
    });
}
if (!("toBase64" in Uint8Array.prototype)) {
    Object.defineProperty(Uint8Array.prototype, "toBase64", {
        configurable: true,
        value(this: Uint8Array, options?: Base64Options) {
            const url = options?.alphabet === "base64url";
            const bare = Buffer.from(this).toString("base64url");
            const encoded = url
                ? bare
                : bare.replace(/-/g, "+").replace(/_/g, "/");
            return options?.omitPadding
                ? encoded
                : encoded.padEnd(Math.ceil(encoded.length / 4) * 4, "=");
        },
    });
}

// What a start fails with, and what a hand-out fails with after it.
const NOT_KEPT =
    "This browser has not kept what this network needs to remember you here. Try again. If it happens again, allow cookies for this site.";
const NOT_SAID =
    "Failed to set HOSTDB-KEY cookie: the node did not say which value stands";
const NO_RESPONSE = "Load failed";
const NOT_LOADED = "Client key is not loaded";
const failedWith = (status: number) =>
    `Failed to set HOSTDB-KEY cookie: HTTP ${status}`;

// A key's stored text: 32 bytes as base64url without padding.
const keyText = (fill: number) => Buffer.alloc(32, fill).toString("base64url");
const bytesOf = (stored: string) =>
    new Uint8Array(Buffer.from(stored, "base64url"));
const cookieOf = (stored: string) => `__Host-HOSTDB-KEY=${stored}`;

const KEY = keyText(0x11);
const OTHER = keyText(0x22);

// Texts that are a key: the second has bits past the 32 bytes in its last
// character.
const KEYS: [string, string][] = [
    ["a key", KEY],
    ["a key with bits past its bytes", `${KEY.slice(0, 42)}_`],
];
// Texts a cookie can carry that are not 32 bytes of base64url without
// padding: the first three a base64url decoding alone would take.
const SHORT = KEY.slice(0, 42);
const STANDING_NOT_KEYS: [string, string][] = [
    ["31 bytes", SHORT],
    ["33 bytes", `${KEY}A`],
    ["a padded text", `${KEY}=`],
    ["a text of the other alphabet", `${KEY.slice(0, 42)}+`],
];
// A text no cookie can carry.
const SPACED = `${KEY.slice(0, 20)} ${KEY.slice(20)}`;
// Every text met here that is not a key.
const NOT_KEYS: [string, string][] = [
    ...STANDING_NOT_KEYS,
    ["a text with a space in it", SPACED],
    ["an empty text", ""],
];
// What a cookie text can show under the key's name that is no one key.
const NO_KEY_SHOWN: [string, string[]][] = [
    ["no cookie", []],
    ["the name twice with different values", [KEY, OTHER]],
    ["the name twice with the same value", [KEY, KEY]],
    ...NOT_KEYS.map(([what, stored]): [string, string[]] => [what, [stored]]),
];

type Asked = { value: string; keep?: boolean };
type Met = number | "no response" | "no keep" | undefined;
// A browser and a node as a test arranges them: what the browser holds,
// whether it takes a cookie the node sets, and what the requests meet.
type Arranged = { held?: string[]; taking?: boolean; meets?: Met[] };

// The browser: the values it holds under the key's cookie name, which every
// request carries and the document's cookie text shows, and whether it takes
// a cookie the node sets.
let jar: string[];
let takes: boolean;
// The node: the requests it was sent, and what the request of a place meets
// in place of the route: a status the node answers with, no response at all,
// or a route that does not know `keep`.
let asked: Asked[];
let met: Met[];
// What happens in the browser just before the request of a place arrives.
let before: (() => void)[];
// How often the document's cookie text was read.
let reads: number;

// A value a cookie can have, as the node takes one.
const COOKIE_VALUE = /^[!#-+\--:<-[\]-~]*$/;

/** The node's route over the jar: the status and the body it answers with. */
const route = ({ value, keep }: Asked): [number, string] => {
    const set = (stands: string) => {
        if (takes) jar = [stands];
    };
    if (!keep) {
        set(value);
        return [200, ""];
    }
    const carried = [...new Set(jar)];
    if (carried.length > 1 || !COOKIE_VALUE.test(carried[0] ?? "")) {
        return [400, "The request carries no one cookie value"];
    }
    const stood = carried.length === 1 && carried[0] !== "";
    const stands = stood ? carried[0] : value;
    set(stands);
    return [200, JSON.stringify({ stood, value: stands })];
};

const arrange = ({ held = [], taking = true, meets = [] }: Arranged) => {
    jar = held;
    takes = taking;
    met = meets;
};

/** The requests the node was sent, each by its kind. */
const kinds = () => asked.map(({ keep }) => (keep ? "keep" : "set"));

/** What a start ended in: the words it failed with, or nothing. */
const endOf = (start: Promise<void>) =>
    start.then(
        () => undefined,
        (failure: Error) => failure.message,
    );

/** What a hand-out gives: the key as its text, or the words it fails with. */
const handed = (handOut: () => Uint8Array): string => {
    try {
        return Buffer.from(handOut()).toString("base64url");
    } catch (failure) {
        return (failure as Error).message;
    }
};

/**
 * The key's module as a document that has just started has it, and the
 * storage's module of that same load: the key's code knows a failure of the
 * storage's by its class, which is a value of the storage's module.
 */
let createDeviceStorage: () => DeviceStorage;
const started = async () => {
    vi.resetModules();
    ({ createDeviceStorage } = await import("./device-storage"));
    return import("./client-key");
};

beforeEach(() => {
    jar = [];
    takes = true;
    asked = [];
    met = [];
    before = [];
    reads = 0;
    vi.spyOn(navigator, "userAgent", "get").mockReturnValue(SAFARI);
    vi.spyOn(document, "cookie", "get").mockImplementation(() => {
        reads += 1;
        return jar.map(cookieOf).join("; ");
    });
    vi.stubGlobal("fetch", async (_input: unknown, init?: RequestInit) => {
        const place = asked.length;
        const request: Asked = JSON.parse(String(init?.body));
        asked.push(request);
        before[place]?.();
        const instead = met[place];
        if (instead === "no response") {
            throw new TypeError(NO_RESPONSE);
        }
        const [status, body] =
            typeof instead === "number"
                ? [instead, "The node does not do this"]
                : route(instead ? { ...request, keep: false } : request);
        return {
            ok: status >= 200 && status < 300,
            status,
            text: async () => body,
        };
    });
    Object.defineProperty(navigator, "locks", {
        configurable: true,
        value: {
            request: async (_name: string, run: () => Promise<unknown>) =>
                run(),
        },
    });
});
afterEach(() => {
    vi.restoreAllMocks();
});

describe("the client key where the node says what stands", () => {
    it.each<[string, string[]]>([
        ["no cookie", []],
        ["an empty one", [""]],
    ])(
        "has its candidate set where the browser carries %s, asks again, and hands out what stands then",
        async (_what, held) => {
            const { loadClientKey, getClientKeyBytes } = await started();
            jar = held;
            await loadClientKey(createDeviceStorage());
            expect(kinds()).toEqual(["keep", "keep"]);
            expect(handed(getClientKeyBytes)).toBe(jar[0]);
        },
    );

    it("makes a candidate of its own at each start", async () => {
        const first = await started();
        await first.loadClientKey(createDeviceStorage());
        const one = handed(first.getClientKeyBytes);
        jar = [];
        const second = await started();
        await second.loadClientKey(createDeviceStorage());
        expect(handed(second.getClientKeyBytes)).not.toBe(one);
    });

    it.each(KEYS)(
        "starts on %s that stands, leaves it standing, and asks once",
        async (_what, stored) => {
            const { loadClientKey, getClientKeyBytes } = await started();
            jar = [stored];
            await loadClientKey(createDeviceStorage());
            expect(getClientKeyBytes()).toEqual(bytesOf(stored));
            expect(jar).toEqual([stored]);
            expect(kinds()).toEqual(["keep"]);
        },
    );

    it("starts on another document's key where that one stands at the second request", async () => {
        const { loadClientKey, getClientKeyBytes } = await started();
        before[1] = () => {
            jar = [OTHER];
        };
        await loadClientKey(createDeviceStorage());
        expect(getClientKeyBytes()).toEqual(bytesOf(OTHER));
    });

    it("fails the start in a person's words where the browser takes no cookie, and hands out nothing", async () => {
        const { loadClientKey, getClientKeyBytes } = await started();
        takes = false;
        expect(await endOf(loadClientKey(createDeviceStorage()))).toBe(
            NOT_KEPT,
        );
        expect(handed(getClientKeyBytes)).toBe(NOT_LOADED);
    });

    it.each(STANDING_NOT_KEYS)(
        "fails the start in the same words where %s stands at the second request",
        async (_what, stored) => {
            const { loadClientKey } = await started();
            before[1] = () => {
                jar = [stored];
            };
            expect(await endOf(loadClientKey(createDeviceStorage()))).toBe(
                NOT_KEPT,
            );
        },
    );

    it.each(STANDING_NOT_KEYS)(
        "replaces %s that stands by its candidate with one plain set, asks again, and hands the candidate out",
        async (_what, stored) => {
            const { loadClientKey, getClientKeyBytes } = await started();
            jar = [stored];
            expect([
                await endOf(loadClientKey(createDeviceStorage())),
                kinds(),
            ]).toEqual([undefined, ["keep", "set", "keep"]]);
            expect(handed(getClientKeyBytes)).toBe(asked[0].value);
        },
    );

    it.each<[string, string[]]>([
        ["two different values", [KEY, OTHER]],
        ["a text no cookie can carry", [SPACED]],
    ])(
        "fails the start with the node's 400 where the browser carries %s, and sets nothing over it",
        async (_what, held) => {
            const { loadClientKey } = await started();
            jar = held;
            expect(await endOf(loadClientKey(createDeviceStorage()))).toBe(
                failedWith(400),
            );
            expect(kinds()).toEqual(["keep"]);
        },
    );

    it.each<[string, Arranged, number]>([
        ["second request", { meets: [undefined, 400] }, 400],
        ["plain set", { held: [SHORT], meets: [undefined, 403] }, 403],
        [
            "request after the plain set",
            { held: [SHORT], meets: [undefined, undefined, 400] },
            400,
        ],
    ])(
        "fails the start with the status where the node refuses the %s",
        async (_what, arranged, status) => {
            const { loadClientKey } = await started();
            arrange(arranged);
            expect(await endOf(loadClientKey(createDeviceStorage()))).toBe(
                failedWith(status),
            );
        },
    );

    it("fails the start where the node's answer does not say what stands, and sets nothing after it", async () => {
        const { loadClientKey } = await started();
        met = ["no keep"];
        expect(await endOf(loadClientKey(createDeviceStorage()))).toBe(
            NOT_SAID,
        );
        expect(kinds()).toEqual(["keep"]);
    });

    it.each([400, 403])(
        "fails the start on the node's %i though the cookie text shows a key",
        async (status) => {
            const { loadClientKey } = await started();
            jar = [KEY];
            met = [status];
            expect(await endOf(loadClientKey(createDeviceStorage()))).toBe(
                failedWith(status),
            );
        },
    );

    it.each<[string, Arranged]>([
        ["none stands", {}],
        ["a key stands", { held: [KEY] }],
        ["a text that is not a key stands", { held: [SHORT] }],
        ["the browser takes no cookie", { taking: false }],
        ["a 400", { held: [KEY], meets: [400] }],
        ["a 403", { held: [KEY], meets: [403] }],
        ["an answer that does not say what stands", { meets: ["no keep"] }],
    ])(
        "reads the cookie text at no time where the node answered: %s",
        async (_what, arranged) => {
            const { loadClientKey, getClientKeyBytes } = await started();
            arrange(arranged);
            await endOf(loadClientKey(createDeviceStorage()));
            handed(getClientKeyBytes);
            expect(reads).toBe(0);
        },
    );

    // The node gives no answer to the last request named here, and the cookie
    // text shows one key as that request ends.
    const UNANSWERED_ON_A_KEY: [string, Arranged][] = [
        ["the first request fails", { held: [KEY], meets: ["no response"] }],
        ["the first request gets a 503", { held: [KEY], meets: [503] }],
        ["the second request fails", { meets: [undefined, "no response"] }],
        [
            "the request after the plain set gets a 503",
            { held: [SHORT], meets: [undefined, undefined, 503] },
        ],
    ];
    // The same, where the cookie text shows no key: with what the start fails.
    const UNANSWERED_ON_NO_KEY: [string, Arranged, string][] = [
        ["the first request fails", { meets: ["no response"] }, NO_RESPONSE],
        [
            "the second request gets a 503 and the browser took no cookie",
            { taking: false, meets: [undefined, 503] },
            failedWith(503),
        ],
        [
            "the plain set gets a 503",
            { held: [SHORT], meets: [undefined, 503] },
            failedWith(503),
        ],
    ];

    it.each(UNANSWERED_ON_A_KEY)(
        "starts on the key the cookie text shows where %s, and asks for nothing more",
        async (_what, arranged) => {
            const { loadClientKey, getClientKeyBytes } = await started();
            const logged = vi
                .spyOn(console, "error")
                .mockImplementation(() => undefined);
            arrange(arranged);
            expect(
                await endOf(loadClientKey(createDeviceStorage())),
            ).toBeUndefined();
            expect(handed(getClientKeyBytes)).toBe(jar[0]);
            expect(asked).toHaveLength(met.length);
            expect(logged.mock.calls).toEqual([
                ["Failed to renew client key:", expect.any(Error)],
            ]);
        },
    );

    it.each(NO_KEY_SHOWN)(
        "fails the start with the node's 503 where the cookie text shows %s",
        async (_what, held) => {
            const { loadClientKey } = await started();
            jar = held;
            met = [503];
            expect(await endOf(loadClientKey(createDeviceStorage()))).toBe(
                failedWith(503),
            );
        },
    );

    it.each(UNANSWERED_ON_NO_KEY)(
        "fails the start with what the request failed with where %s",
        async (_what, arranged, words) => {
            const { loadClientKey } = await started();
            arrange(arranged);
            expect(await endOf(loadClientKey(createDeviceStorage()))).toBe(
                words,
            );
        },
    );

    it.each<[string, Arranged]>([
        ...UNANSWERED_ON_A_KEY,
        ...UNANSWERED_ON_NO_KEY.map(([what, arranged]): [string, Arranged] => [
            `${what}, and no key shows`,
            arranged,
        ]),
    ])(
        "reads the cookie text once where the node gave no answer: %s",
        async (_what, arranged) => {
            const { loadClientKey, getClientKeyBytes } = await started();
            vi.spyOn(console, "error").mockImplementation(() => undefined);
            arrange(arranged);
            await endOf(loadClientKey(createDeviceStorage()));
            handed(getClientKeyBytes);
            expect(reads).toBe(1);
        },
    );

    it.each(KEYS)(
        "hands out, where %s stood, the key the reader of the same cookie text opens a record with",
        async (_what, stored) => {
            const { loadClientKey, getClientKeyBytes } = await started();
            jar = [stored];
            await loadClientKey(createDeviceStorage());
            const record = text.encode("a record");
            const [name, sealed] = await (
                await writer(handed(getClientKeyBytes))
            ).seal("a name", record);
            const reader = await openStore(
                stores({
                    local: {},
                    userAgent: SAFARI,
                    cookie: jar.map(cookieOf).join("; "),
                }).env,
            );
            if (!reader.ok) throw new Error(reader.why);
            expect(
                await reader.store.open(
                    name,
                    new Uint8Array(Buffer.from(sealed, "base64")),
                ),
            ).toEqual(record);
        },
    );
});

describe("the client key where the storage has no `keep`", () => {
    /** A storage that keeps its items as IndexedDB does. */
    const waited = (items: Map<string, string>): DeviceStorage => ({
        get: async (name) => items.get(name),
        set: async (name, value) => void items.set(name, value),
        delete: async (name) => void items.delete(name),
    });

    it("hands out the key the start read", async () => {
        const { loadClientKey, getClientKeyBytes } = await started();
        await loadClientKey(waited(new Map([["HOSTDB-KEY", KEY]])));
        expect(getClientKeyBytes()).toEqual(bytesOf(KEY));
    });

    it("hands out the key the start made and set", async () => {
        const { loadClientKey, getClientKeyBytes } = await started();
        const items = new Map<string, string>();
        await loadClientKey(waited(items));
        expect(handed(getClientKeyBytes)).toBe(items.get("HOSTDB-KEY"));
    });
});
