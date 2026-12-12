// Whether there is a picture is asked as data before the picture is asked
// for (@shared/lib/pictures.ts, used by the account menu's avatar and the
// network's logo in this page's header). Seen 2026-12-10: this page asked
// `/proxy/branding/network_logo` and `/proxy/profiles/avatar/<account>` on
// every load, and both answered 404 (no logo, a new account).
import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@psibase/common-lib", () => ({ proxyUrl: (service: string, path: string) => `/proxy/${service}${path}` }));

const { askPicture, avatarPathOf, forgetPictures, logoPath } = await import("@shared/lib/pictures");

/** A node whose services answer `answers[service]` to a query; it keeps what it was asked. */
const node = (answers: Record<string, unknown>) => {
    const asked: string[] = [];
    const ask = async (url: string, init: RequestInit) => {
        asked.push(`${init.method} ${url} ${init.body}`);
        const service = url.split("/")[2];
        if (!(service in answers)) throw new Error("no such host");
        const answer = answers[service];
        return { ok: answer !== 404, json: async () => answer } as Pick<Response, "ok" | "json">;
    };
    return { ask, asked };
};

describe("whether there is a picture, asked of the service that keeps it", () => {
    beforeEach(() => forgetPictures());

    it("an account with no picture: empty, from one POST to profiles' query through the page's own host; the picture is never asked for", async () => {
        const { ask, asked } = node({ profiles: { data: { avatar: "" } } });
        expect(await avatarPathOf("dantheman", "", ask)).toBe("");
        expect(asked).toEqual(['POST /proxy/profiles/graphql { avatar(account: "dantheman") }']);
        // Shown in many places, asked once.
        expect(await avatarPathOf("dantheman", "", ask)).toBe("");
        expect(asked.length).toBe(1);
        // Whoever changed the picture asks again, under another version.
        await avatarPathOf("dantheman", "changed", ask);
        expect(asked.length).toBe(2);
    });
    it("an account with a picture: its path on the profiles service's site", async () => {
        const { ask } = node({ profiles: { data: { avatar: "/avatar/keeper" } } });
        expect(await avatarPathOf("keeper", "", ask)).toBe("/avatar/keeper");
    });
    it("what is no account's name is asked of nobody", async () => {
        const { ask, asked } = node({});
        expect(await avatarPathOf('x") { a } evil: avatar(account: "y', "", ask)).toBe("");
        expect(asked).toEqual([]);
    });
    it("the network's logo: empty for none, its path otherwise", async () => {
        const none = node({ branding: { data: { logo: "" } } });
        expect(await logoPath("", none.ask)).toBe("");
        expect(none.asked).toEqual(["POST /proxy/branding/graphql { logo }"]);
        forgetPictures();
        expect(await logoPath("", node({ branding: { data: { logo: "/network_logo" } } }).ask)).toBe("/network_logo");
    });
    it("a service that does not have the field yet, refuses, or cannot be reached has not said: undefined (the caller then asks as it did before), and it is asked again next time", async () => {
        const older = node({ branding: { data: null, errors: [{ message: 'Unknown field "logo" on type "Query".' }] }, profiles: 404 });
        expect(await logoPath("", older.ask)).toBeUndefined();
        expect(await avatarPathOf("dantheman", "", older.ask)).toBeUndefined();
        expect(await askPicture("nobody", "{ logo }", "logo", older.ask)).toBeUndefined();
        await Promise.resolve();
        expect(await logoPath("", older.ask)).toBeUndefined();
        expect(older.asked.filter((line) => line.includes("branding")).length).toBe(2);
    });
});

describe("the logo's file", () => {
    it("is asked for only when branding says there is one, or does not say (an older branding); never before it has answered, never when it has none", async () => {
        vi.doMock("@shared/hooks/use-branding", () => ({ brandingNotAsked: () => false, useBranding: () => ({}) }));
        vi.doMock("@shared/shadcn/ui/skeleton", () => ({ Skeleton: () => null }));
        const { logoIsAskedFor } = await import("@shared/components/network-logo");
        expect(logoIsAskedFor("pending")).toBe(false);
        expect(logoIsAskedFor("")).toBe(false);
        expect(logoIsAskedFor("/network_logo")).toBe(true);
        expect(logoIsAskedFor(undefined)).toBe(true);
    });
});
