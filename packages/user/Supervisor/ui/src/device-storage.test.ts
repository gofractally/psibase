import { afterEach, describe, expect, it, vi } from "vitest";

import { createDeviceStorage } from "./device-storage";

const SAFARI_MAC =
    "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.4 Safari/605.1.15";
const CHROME_MAC =
    "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";
const SUPERVISOR = "https://supervisor.network.test";

/** A browser of this kind whose document shows this cookie text. */
const browser = (userAgent: string, cookies = "") => {
    vi.spyOn(navigator, "userAgent", "get").mockReturnValue(userAgent);
    vi.spyOn(document, "cookie", "get").mockReturnValue(cookies);
};

/** A node that answers every request with this status and this body. */
const node = (status: number, body = "") => {
    const fetched = vi.fn(async (_url: string, _init: RequestInit) => ({
        ok: status >= 200 && status < 300,
        status,
        text: async () => body,
    }));
    vi.stubGlobal("fetch", fetched);
    return fetched;
};

/** What a request failed with: its words and the status it carries. */
const failureOf = (request: Promise<unknown> | undefined) =>
    Promise.resolve(request).then(
        () => undefined,
        ({ message, status }: Error & { status?: number }) => ({
            message,
            status,
        }),
    );

describe("the storage of a browser that keeps the item in a cookie", () => {
    afterEach(() => {
        vi.restoreAllMocks();
    });

    it.each([
        ["another value", "__Host-HOSTDB-KEY=wrong"],
        ["no cookie", ""],
    ])(
        "a set the node answered is done where the cookie text shows %s",
        async (_what, cookies) => {
            browser(SAFARI_MAC, cookies);
            node(200);
            await expect(
                createDeviceStorage().set("HOSTDB-KEY", "abc"),
            ).resolves.toBeUndefined();
        },
    );

    it("asks the node at the supervisor's own host to keep a value, and answers what the node said", async () => {
        (
            window as unknown as { happyDOM: { setURL(url: string): void } }
        ).happyDOM.setURL(`${SUPERVISOR}/a/page.html`);
        browser(SAFARI_MAC);
        const fetched = node(200, '{"stood":true,"value":"def"}');
        const kept = await createDeviceStorage().keep?.("HOSTDB-KEY", "abc");
        const [url, init] = fetched.mock.calls[0];
        expect(JSON.parse(String(init.body))).toEqual({
            name: "HOSTDB-KEY",
            value: "abc",
            maxAge: 400 * 24 * 60 * 60,
            httpOnly: false,
            keep: true,
        });
        expect([url, init.method, init.credentials]).toEqual([
            `${SUPERVISOR}/common/set-host-cookie`,
            "POST",
            "include",
        ]);
        expect(kept).toEqual({ stood: true, value: "def" });
    });

    it("fails a keep with the node's status where the node does not do it", async () => {
        browser(SAFARI_MAC);
        node(503, "The node does not do this");
        expect(
            await failureOf(createDeviceStorage().keep?.("HOSTDB-KEY", "abc")),
        ).toEqual({
            message: "Failed to set HOSTDB-KEY cookie: HTTP 503",
            status: 503,
        });
    });

    it.each([
        ["an empty body", ""],
        ["a text that is not JSON", "done"],
        ["no value", '{"stood":true}'],
        ["a `stood` that is neither yes nor no", '{"stood":1,"value":"abc"}'],
        ["a value that is no text", '{"stood":false,"value":7}'],
        ["no object", "null"],
    ])("fails a keep where the node's 200 carries %s", async (_what, body) => {
        browser(SAFARI_MAC);
        node(200, body);
        expect(
            await failureOf(createDeviceStorage().keep?.("HOSTDB-KEY", "abc")),
        ).toEqual({
            message:
                "Failed to set HOSTDB-KEY cookie: the node did not say which value stands",
            status: 200,
        });
    });

    it.each<[string, string, string | undefined]>([
        ["once", "other=1; __Host-HOSTDB-KEY=abc; more=2", "abc"],
        [
            "twice with different values",
            "__Host-HOSTDB-KEY=abc; __Host-HOSTDB-KEY=def",
            undefined,
        ],
        [
            "twice with the same value",
            "__Host-HOSTDB-KEY=abc; __Host-HOSTDB-KEY=abc",
            undefined,
        ],
    ])(
        "reads a value only where its name stands once in the cookie text: %s",
        async (_what, cookies, value) => {
            browser(SAFARI_MAC, cookies);
            expect(await createDeviceStorage().get("HOSTDB-KEY")).toBe(value);
        },
    );

    it("fails a delete where the cookie text still shows the name, be it twice", async () => {
        browser(SAFARI_MAC, "__Host-HOSTDB-KEY=abc; __Host-HOSTDB-KEY=def");
        node(200);
        expect(
            await failureOf(createDeviceStorage().delete("HOSTDB-KEY")),
        ).toEqual({
            message: "Failed to delete HOSTDB-KEY cookie: cookie still present",
        });
    });
});

describe("the storage of a browser that keeps the item in IndexedDB", () => {
    afterEach(() => {
        vi.restoreAllMocks();
    });

    it("has no `keep`", () => {
        browser(CHROME_MAC);
        expect(createDeviceStorage().keep).toBeUndefined();
    });
});
