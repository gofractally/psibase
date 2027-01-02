import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const played = vi.hoisted(() => ({
    entered: "alice" as string | null | undefined,
    refused: undefined as string | undefined,
    asked: [] as string[],
}));
vi.mock("@psibase/common-lib", () => ({
    account: {
        get ready() {
            return Promise.resolve(played.entered);
        },
    },
    clientPlugin: () => ({
        networkName: async () => {
            played.asked.push("the host: network-name");
            if (played.refused !== undefined) throw new Error(played.refused);
            return { name: "Open Network", block: 7 };
        },
    }),
}));
vi.mock("@shared/lib/supervisor", () => ({
    supervisor: {
        functionCall: async ({ service, method }: { service: string; method: string }) => {
            played.asked.push(`the legacy supervisor: ${service} ${method}`);
            return "the plugin's name";
        },
    },
}));

const HOST_ONLY = '<meta name="psibase-plugins" content="host-only" />';
const at = (url: string) => (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(url);
const named = async () => {
    const { queryBranding, brandingNotAsked } = await import("@shared/hooks/use-branding");
    const name = await (queryBranding.queryFn as unknown as () => Promise<string>)();
    return { name, notAsked: brandingNotAsked() };
};

describe("the network's name is asked of the host, in every page", () => {
    beforeEach(() => {
        vi.resetModules();
        played.entered = "alice";
        played.refused = undefined;
        played.asked.length = 0;
        document.head.innerHTML = "";
    });
    afterEach(() => {
        vi.restoreAllMocks();
    });

    it("a page that also uses the legacy supervisor, entered as an account: the host is asked, and no app's plugin", async () => {
        at("https://host.network.test/plugin/web/prompt/connect");
        expect([await named(), played.asked]).toEqual([{ name: "Open Network", notAsked: false }, ["the host: network-name"]]);
    });

    it("a page that uses only the host: the same question", async () => {
        document.head.innerHTML = HOST_ONLY;
        at("https://tokens.network.test/");
        expect([await named(), played.asked]).toEqual([{ name: "Open Network", notAsked: false }, ["the host: network-name"]]);
    });

    it("nobody is asked for a visitor who is signed out, or on a page of the node's own: the network's host name stands", async () => {
        played.entered = null;
        at("https://permissions.network.test/plugin/web/prompt/permissions");
        expect([await named(), played.asked]).toEqual([{ name: "network.test", notAsked: true }, []]);
        vi.resetModules();
        played.entered = "alice";
        at("https://x-admin.network.test/");
        expect([await named(), played.asked]).toEqual([{ name: "network.test", notAsked: true }, []]);
    });

    it("a host that cannot say: the network's host name stands, said once and quietly, and nobody is asked in its place", async () => {
        const loud = vi.spyOn(console, "error").mockImplementation(() => undefined);
        const quiet = vi.spyOn(console, "debug").mockImplementation(() => undefined);
        played.refused = "the host could not start";
        at("https://host.network.test/plugin/web/prompt/connect");
        expect([await named(), played.asked]).toEqual([{ name: "network.test", notAsked: false }, ["the host: network-name"]]);
        expect([loud.mock.calls.length, quiet.mock.calls.length]).toEqual([0, 1]);
        expect(String(quiet.mock.calls[0][1])).toContain("the host could not start");
    });
});
