// WHO IS ASKED THE NETWORK'S NAME (packages/shared-ui: hooks/use-branding.ts), asked of the hook's own query.
// (The test is here because shared-ui has no test tools of its own: this package resolves `@shared` and has vitest.)
//
// THE FAULT THIS HOLDS OFF. The name is the host's to answer, in every page. A page that also uses the legacy
// supervisor asked an app's old plugin for it instead (`branding`'s, by `supervisor.functionCall`): a second road to
// the one answer.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

/** What is played (who the page's host is entered as, what the host says) and what was asked, in order. */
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
// (The legacy supervisor, were the hook to reach for it: what it is asked is noted, and it answers a name of its own.)
vi.mock("@shared/lib/supervisor", () => ({
    supervisor: {
        functionCall: async ({ service, method }: { service: string; method: string }) => {
            played.asked.push(`the legacy supervisor: ${service} ${method}`);
            return "the plugin's name";
        },
    },
}));

/** What a page that uses only the host says in its document (shared-ui lib/host-only.ts). */
const HOST_ONLY = '<meta name="psibase-plugins" content="host-only" />';
const at = (url: string) => (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(url);
/** The hook's query, run once in a page loaded afresh: the name it gives, and whether it says branding was not asked. */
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
        // FAULT (such a page asks `branding`'s old plugin): red here, "the plugin's name" and the legacy supervisor asked.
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
        // FAULT (the question fails, so the sentences that hold the name show none): red here, the host's words thrown.
        // FAULT (the legacy supervisor asked where the host cannot say): red here, "the plugin's name" and the plugin asked.
        expect([await named(), played.asked]).toEqual([{ name: "network.test", notAsked: false }, ["the host: network-name"]]);
        expect([loud.mock.calls.length, quiet.mock.calls.length]).toEqual([0, 1]);
        expect(String(quiet.mock.calls[0][1])).toContain("the host could not start");
    });
});
