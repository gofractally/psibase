// @vitest-environment happy-dom
//
// A TOKEN OUTSIDE THE WALLET IS ASKED FOR EACH TIME A PAGE THAT SHOWS IT
// OPENS (gofractally/psibase#2583). The shared query client's default is to
// read once and then only when told; nothing tells the wallet of such a
// token (its issuer renames it, a name is given to a new token), so these
// two say it themselves. The hooks run here on the shared client, over a
// model of what the plugin answers.
import { QueryClientProvider } from "@tanstack/react-query";
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { queryClient } from "@shared/lib/query-client";

import { useFoundToken, useToken } from "./use-tokens";

/** What the chain says the token is called, and how often it was asked. */
const chain = { name: "gold", asked: 0 };
vi.mock("@psibase/common-lib", () => ({
    account: { callAs: async () => null },
    clientPlugin: () => ({
        call: async () => {
            chain.asked++;
            return chain.name === "" ? null : { id: 9, name: chain.name };
        },
        on: () => () => {},
    }),
}));
// (The plugin's record of a token is checked where it is read; its shape is not this test's matter.)
vi.mock("@/lib/groups", () => ({ zPluginToken: { nullish: () => ({ parse: (value: unknown) => value }) } }));
vi.mock("@/lib/wallet", () => ({ TOKEN_NAME_PATTERN: /^[a-z.]+$/, followsToken: () => false, noteTokens: () => {} }));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
const ById = () => <p>{(useToken(9).data as { name?: string } | null | undefined)?.name ?? "none"}</p>;
const ByName = () => <p>{(useFoundToken("silver").data as { name?: string } | null | undefined)?.name ?? "none"}</p>;
/** Opens a page that shows the token, says what it shows, and closes it. */
const opened = async (Page: () => React.JSX.Element) => {
    const host = document.createElement("div");
    const root: Root = createRoot(host);
    await act(async () => root.render(<QueryClientProvider client={queryClient}><Page /></QueryClientProvider>));
    for (let i = 0; i < 5; i++) await act(async () => { await new Promise((done) => setTimeout(done, 0)); });
    const shown = host.textContent;
    await act(async () => root.unmount());
    return shown;
};

beforeEach(() => {
    queryClient.clear();
    chain.name = "gold";
    chain.asked = 0;
});

describe("a token the wallet does not hold", () => {
    // THE FAULT: read once for the life of the tab, the token kept the name it had when a page first showed it.
    it("is shown by the name its issuer gave it since, the next time a page shows it", async () => {
        expect(await opened(ById)).toBe("gold");
        chain.name = "fine.gold";
        expect(await opened(ById)).toBe("fine.gold");
        expect(chain.asked).toBe(2);
    });
    // THE FAULT: a name that found nothing went on finding nothing after a token was given it.
    it("is found by a name given to it after the name was first asked for", async () => {
        chain.name = "";
        expect(await opened(ByName)).toBe("none");
        chain.name = "silver";
        expect(await opened(ByName)).toBe("silver");
    });
});
