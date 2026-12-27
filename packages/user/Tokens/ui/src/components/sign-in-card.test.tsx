import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import type { ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { MemoryRouter } from "react-router-dom";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

// THE CARD DRAWN FOR NOBODY, in place of every page of the wallet.
//
// Inside the dock signing in is the dock's: the card asks the dock for the
// sign-in round itself (the library's `account.signIn()`), with nobody's
// press and once for a load of the page, and points at no control. At the
// wallet's own address it keeps its "Log in".
//
// A draw to markup runs no effect, and these tests have no DOM. So React's
// `useEffect` is stood in for: what a drawn component gives it is kept, and
// `drawn` runs it after the draw, as React does once a component is on the
// page. The button is stood in for too: it keeps what it was drawn with, so
// a test can press it. Each test is one load of the page: the card and the
// layout are loaded anew for it.

type Pressable = { onClick?: () => void; disabled?: boolean; children?: ReactNode };
const world = vi.hoisted(() => ({
    effects: [] as (() => void)[],
    buttons: [] as Pressable[],
    signIn: vi.fn(async () => {}),
    switchTo: vi.fn(async () => {}),
    /** Whether the page is the top of its tab: false is inside the dock. */
    ownTab: false,
    /** Who the page is told is signed in; undefined: not told yet. */
    user: undefined as string | null | undefined,
}));

vi.mock("react", async (original) => ({
    ...(await original<typeof import("react")>()),
    useEffect: (run: () => void) => void world.effects.push(run),
}));
// (The node's library, which a page is given by its host.)
vi.mock("@psibase/common-lib", () => ({
    account: { signIn: world.signIn, switchTo: world.switchTo },
    ownsTab: () => world.ownTab,
    siblingUrl: () => "/",
}));
vi.mock("@shared/shadcn/ui/button", async () => {
    const { createElement } = await vi.importActual<typeof import("react")>("react");
    return {
        Button: (props: Pressable) => {
            world.buttons.push(props);
            return createElement("button", { disabled: props.disabled }, props.children);
        },
    };
});
// (What the layout holds besides the card: none of it is drawn for nobody.)
vi.mock("@shared/hooks/use-current-user", () => ({
    useCurrentUser: () => ({ data: world.user, isPending: world.user === undefined }),
}));
vi.mock("@/hooks/use-live-wallet", () => ({
    useLiveWallet: () => ({ wallet: undefined, status: "connecting", error: undefined, retry: () => {} }),
}));
vi.mock("@/hooks/use-is-desktop", () => ({ useIsDesktop: () => false }));
vi.mock("@/hooks/use-fuel", () => ({ useFuel: () => ({ data: undefined }) }));
vi.mock("@/hooks/use-after-paint", () => ({ useAfterPaint: () => false }));
vi.mock("@/hooks/use-token-list", () => ({ useTokenList: () => ({}), useArrange: () => ({}) }));
vi.mock("@/hooks/use-tokens", () => ({ useIssuedTokens: () => ({}) }));
vi.mock("@/components/token-list", () => ({ Banner: () => null, Summary: () => null, YourTokens: () => null }));
vi.mock("@shared/components/account-menu", () => ({ AccountMenu: () => null }));
vi.mock("@shared/components/network-logo", () => ({ NetworkLogo: () => null }));

/** The card's first words, which it keeps everywhere. */
const CARD = "Hold, send and receive tokens, and create your own.";
const HOW = 'data-testid="sign-in-how"';

/**
 * Draws `what` and then runs the effects of what was drawn, as React does:
 * once, or `runs` times (its strict mode runs a new component's twice).
 */
const drawn = (what: ReactNode, runs = 1): string => {
    const markup = renderToStaticMarkup(
        <QueryClientProvider client={new QueryClient()}>
            <MemoryRouter>{what}</MemoryRouter>
        </QueryClientProvider>,
    );
    const effects = world.effects.splice(0);
    for (let run = 0; run < runs; run++) effects.forEach((effect) => effect());
    return markup;
};
/** A load of the page: its modules anew. */
const loaded = async () => {
    vi.resetModules();
    const { SignInCard } = await import("./sign-in-card");
    const { Layout } = await import("./layout");
    return { SignInCard, Layout };
};

// (The first load is the one that reads the page's modules, which a busy
// machine takes its time over: it is made here, outside any test's time.)
beforeAll(async () => {
    await loaded();
}, 120_000);
beforeEach(() => {
    world.effects.length = 0;
    world.buttons.length = 0;
    world.signIn.mockClear();
    world.switchTo.mockClear();
    world.ownTab = false;
    world.user = undefined;
});

describe("the card for nobody, inside the dock", () => {
    it("asks the dock for the sign-in round when it is drawn, with nobody's press", async () => {
        const { SignInCard } = await loaded();
        drawn(<SignInCard inDock />);
        expect(world.signIn.mock.calls).toEqual([[]]);
        expect(world.switchTo).not.toHaveBeenCalled();
    });

    it("asks once for a load of the page, however often it is drawn", async () => {
        const { SignInCard } = await loaded();
        drawn(<SignInCard inDock />, 2);
        drawn(<SignInCard inDock />);
        drawn(<SignInCard inDock />, 2);
        expect(world.signIn).toHaveBeenCalledTimes(1);
    });

    it("asks again in the page's next load", async () => {
        const first = await loaded();
        drawn(<first.SignInCard inDock />);
        const next = await loaded();
        drawn(<next.SignInCard inDock />);
        expect(world.signIn).toHaveBeenCalledTimes(2);
    });

    it("keeps its picture, title and first words, with no button and no word about where to sign in", async () => {
        const { SignInCard } = await loaded();
        const markup = drawn(<SignInCard inDock />);
        expect(markup).toContain("<svg");
        expect(markup).toContain(">Wallet<");
        expect(markup).toContain(CARD);
        expect(world.buttons).toEqual([]);
        expect(markup).not.toContain(HOW);
        expect(markup).not.toMatch(/sign in|log in/i);
    });
});

describe("the card for nobody, at the wallet's own address", () => {
    it("asks nothing by itself: its Log in stands, and a press goes to the sign-in page as before", async () => {
        const { SignInCard } = await loaded();
        const markup = drawn(<SignInCard />, 2);
        expect(markup).toContain(CARD);
        expect(markup).toMatch(new RegExp(`${HOW}[^>]*>Log in to continue<`));
        expect(markup).toContain("<button>Log in</button>");
        expect(world.signIn).not.toHaveBeenCalled();

        // (The one visit is the press's: a visit the card made by itself would be a second.)
        expect(world.buttons).toHaveLength(1);
        world.buttons[0]?.onClick?.();
        await vi.waitFor(() => expect(world.switchTo.mock.calls).toEqual([[undefined, { path: undefined }]]));
        expect(world.signIn).not.toHaveBeenCalled();
    });
});

describe("the wallet's page", () => {
    it("for nobody inside the dock: draws the card and asks the dock", async () => {
        world.user = null;
        const { Layout } = await loaded();
        const markup = drawn(<Layout />);
        expect(markup).toContain(CARD);
        expect(markup).not.toContain(HOW);
        expect(world.signIn.mock.calls).toEqual([[]]);
    });

    it("for nobody at its own address: draws the card with its Log in and asks nothing", async () => {
        world.user = null;
        world.ownTab = true;
        const { Layout } = await loaded();
        const markup = drawn(<Layout />);
        expect(markup).toContain(CARD);
        expect(markup).toContain("<button>Log in</button>");
        expect(world.signIn).not.toHaveBeenCalled();
    });

    it("for somebody: no card, and nothing is asked", async () => {
        world.user = "alice";
        const { Layout } = await loaded();
        const markup = drawn(<Layout />);
        expect(markup).toContain('role="status"');
        expect(markup).not.toContain(CARD);
        expect(world.signIn).not.toHaveBeenCalled();
    });

    it("while it is not told who is there: no card, and nothing is asked", async () => {
        const { Layout } = await loaded();
        const markup = drawn(<Layout />);
        expect(markup).not.toContain(CARD);
        expect(world.signIn).not.toHaveBeenCalled();
    });
});
