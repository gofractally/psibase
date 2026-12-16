import { describe, expect, it, vi } from "vitest";

import { exchangeLogin } from "./login-exchange";

const LOGIN = "AQID"; // bytes 1 2 3
const reply = (ok: boolean, body: unknown = {}) => ({ ok, json: async () => body }) as Response;

describe("a signed sign-in exchanged for the app host's session", () => {
    it("posts the sign-in's bytes to the network, then gives the token to that app's host as its session cookie", async () => {
        const send = vi.fn<typeof fetch>(async (address) => (String(address).endsWith("/login") ? reply(true, { access_token: "TOKEN" }) : reply(true)));
        expect(await exchangeLogin("https://transact.psibase.localhost/login", "https://wallet.psibase.localhost", LOGIN, send)).toBe(true);
        expect(send.mock.calls.map((c) => String(c[0]))).toEqual(["https://transact.psibase.localhost/login", "https://wallet.psibase.localhost/common/set-host-cookie"]);
        const first = send.mock.calls[0]![1]!;
        expect(first.method).toBe("POST");
        expect([...new Uint8Array(await (first.body as Blob).arrayBuffer())]).toEqual([1, 2, 3]);
        const second = send.mock.calls[1]![1]!;
        expect(second.credentials).toBe("include");
        expect(JSON.parse(String(second.body))).toEqual({ name: "SESSION", value: "TOKEN", maxAge: 30 * 24 * 3600, httpOnly: true });
    });

    it("sets no cookie where the network did not take the sign-in, or gave no token", async () => {
        for (const first of [reply(false, { access_token: "TOKEN" }), reply(true, {}), reply(true, { access_token: "" }), reply(true, { access_token: 7 })]) {
            const send = vi.fn<typeof fetch>(async () => first);
            expect(await exchangeLogin("https://t/login", "https://w", LOGIN, send)).toBe(false);
            expect(send).toHaveBeenCalledTimes(1);
        }
    });

    it("says so where the app's host did not take the session", async () => {
        const send = vi.fn<typeof fetch>(async (address) => (String(address).endsWith("/login") ? reply(true, { access_token: "TOKEN" }) : reply(false)));
        expect(await exchangeLogin("https://t/login", "https://w", LOGIN, send)).toBe(false);
    });
});
