// WHO THE PAGE STARTS THE WALLET'S CLIENT PLUGIN FOR, and what it says
// when it cannot show the wallet of the account it is signed in as.
//
// - A visitor (nobody signed in): the store is not made, so the page does
//   not connect to the client plugin (`walletPlugin()` is what attaches
//   the page to the host and has `client-plugin.wasm` started). The card
//   says the page's own sentence.
// - Somebody signed in: the store is made and started.
// - The two views of who is signed in differ and asking again did not
//   settle it: said in words, with the way out.
import { renderToStaticMarkup } from "react-dom/server";
import { MemoryRouter } from "react-router-dom";
import { beforeEach, describe, expect, it, vi } from "vitest";

const world = vi.hoisted(() => ({
    /** Who the legacy side says is signed in. */
    user: null as string | null,
    pending: false,
    /** How often the page connected to the client plugin. */
    connected: 0,
    subscribed: [] as string[],
    calls: [] as string[],
    /** How often who is signed in was asked again. */
    invalidated: 0,
}));

// The connection to the client plugin: counted, and it answers nothing.
vi.mock("@/lib/wallet-plugin", () => ({
    walletPlugin: () => {
        world.connected++;
        return {
            call: (method: string) => {
                world.calls.push(method);
                return new Promise(() => {});
            },
            on: (event: string) => {
                world.subscribed.push(event);
                return () => {};
            },
            onSession: () => () => {},
        };
    },
}));
// The legacy side, and the shared chrome that talks to the supervisor.
vi.mock("@shared/hooks/use-current-user", () => ({
    useCurrentUser: () => ({
        data: world.user,
        isPending: world.pending,
        isFetching: world.pending,
    }),
}));
vi.mock("@shared/hooks/use-connect-account", () => ({
    useConnectAccount: () => ({ mutate: () => {}, isPending: false }),
}));
vi.mock("@shared/components/account-menu", () => ({
    AccountMenu: () => null,
}));
vi.mock("@shared/components/network-logo", () => ({
    NetworkLogo: () => null,
}));
vi.mock("@shared/lib/query-keys", () => ({
    default: { currentUser: () => ["currentUser"] },
}));
vi.mock("@psibase/common-lib", () => ({ siblingUrl: () => "/" }));
vi.mock("@/hooks/use-is-desktop", () => ({ useIsDesktop: () => false }));
vi.mock("@tanstack/react-query", async (original) => ({
    ...(await original<typeof import("@tanstack/react-query")>()),
    useQueryClient: () => ({
        invalidateQueries: async () => void world.invalidated++,
    }),
}));

const draw = async () => {
    const { Layout } = await import("./layout");
    return renderToStaticMarkup(
        <MemoryRouter>
            <Layout />
        </MemoryRouter>,
    );
};
const text = (html: string) =>
    html.replace(/<[^>]*>/g, " ").replace(/\s+/g, " ");

beforeEach(() => {
    vi.resetModules();
    Object.assign(world, {
        user: null,
        pending: false,
        connected: 0,
        subscribed: [],
        calls: [],
        invalidated: 0,
    });
});

describe("the layout and the wallet's client plugin", () => {
    it("for a visitor: the store is not started, the page does not connect to the client plugin, and the card says the page's own sentence", async () => {
        const html = await draw();
        expect(world.connected).toBe(0);
        expect(world.subscribed).toEqual([]);
        expect(world.calls).toEqual([]);
        expect(html).toContain('data-testid="signed-out"');
        expect(text(html)).toContain("Sign in to see what you hold.");
        expect(text(html)).toContain("Log in");
        // Nor a pill that says the wallet is being connected to.
        expect(html).not.toContain('role="status"');
    });

    it("while who is signed in is not known yet: nothing is started either", async () => {
        world.pending = true;
        await draw();
        expect(world.connected).toBe(0);
    });

    it("for somebody signed in: the store is made and started (it subscribes, then reads)", async () => {
        world.user = "alice";
        const html = await draw();
        expect(world.connected).toBe(1);
        expect(world.subscribed).toContain("history_changed");
        expect(world.calls).toEqual(["home"]);
        // Until the wallet arrives: the page waits, and says nothing wrong.
        expect(html).not.toContain('data-testid="not-confirmed"');
        expect(html).not.toContain('data-testid="signed-out"');
    });

    it("a store that was started stays for whoever signs out in the tab; one that never was is not started by it", async () => {
        const { useWalletStore } = await import("@/hooks/use-wallet");
        const Probe = ({ signedIn }: { signedIn: boolean }) => {
            useWalletStore(signedIn);
            return null;
        };
        renderToStaticMarkup(<Probe signedIn={false} />);
        expect(world.connected).toBe(0);
        renderToStaticMarkup(<Probe signedIn />);
        renderToStaticMarkup(<Probe signedIn={false} />);
        renderToStaticMarkup(<Probe signedIn />);
        expect(world.connected).toBe(1);
    });
});

describe("the two views of who is signed in", () => {
    it("differ only when somebody is signed in and the plugin has said it answers for another account, or for nobody", async () => {
        const { differ } = await import("./layout");
        expect(differ("alice", "bob")).toBe(true);
        expect(differ("alice", "")).toBe(true);
        expect(differ("alice", "alice")).toBe(false);
        // The plugin has not said yet: the page waits.
        expect(differ("alice", undefined)).toBe(false);
        // Nobody signed in: the plugin is not asked at all.
        expect(differ(null, "bob")).toBe(false);
        expect(differ(undefined, undefined)).toBe(false);
    });

    it("a difference that lasts is said in words, with the way out, and never a wallet", async () => {
        const { NotConfirmed, notConfirmed } = await import("./sign-in-card");
        const html = renderToStaticMarkup(<NotConfirmed user="alice" />);
        expect(text(html.replace(/<\/?span[^>]*>/g, ""))).toContain(
            "Your wallet could not be opened as @alice here. Sign in again to continue.",
        );
        expect(notConfirmed("alice")).toContain("@alice");
        expect(html).toContain('data-account="alice"');
        expect(html).toMatch(/<button[^>]*>Sign in again<\/button>/);
    });

    it("the layout's rule: before the answer to the one re-ask it waits; after it, a difference is said and is never a silent wait or a wallet", async () => {
        // (The re-ask itself is an effect of a mounted page, which these
        // tests do not have: its rule is held here, its parts above.)
        const { standing } = await import("./layout");
        const of = (
            user: string | null,
            shown: string | undefined,
            answered: boolean,
            ready = false,
        ) =>
            standing({
                pending: false,
                user,
                shown,
                answered,
                asking: false,
                ready,
            });
        expect(of("alice", "bob", false)).toBe("waiting");
        expect(of("alice", "bob", true)).toBe("unconfirmed");
        expect(of("alice", "", true)).toBe("unconfirmed");
        // Even with a wallet at hand: another account's is never shown.
        expect(of("alice", "bob", true, true)).toBe("unconfirmed");
        expect(of("alice", "bob", false, true)).toBe("waiting");
        // They agree: the wallet, once it has arrived.
        expect(of("alice", "alice", true, true)).toBe("wallet");
        expect(of("alice", "alice", false)).toBe("waiting");
        expect(of("alice", undefined, true)).toBe("waiting");
        expect(of(null, "bob", true, true)).toBe("visitor");
        expect(
            standing({
                pending: true,
                user: undefined,
                shown: undefined,
                answered: false,
                asking: true,
                ready: false,
            }),
        ).toBe("unknown");
    });

    it("AGAINST A FLASH: while either side is still being asked the page waits (the skeleton); the words are never drawn then, whatever else is so", async () => {
        const { standing } = await import("./layout");
        const users = ["alice", "bob"];
        const shownBy = [undefined, "", "alice", "bob"];
        const flags = [false, true];
        for (const user of users)
            for (const shown of shownBy)
                for (const answered of flags)
                    for (const asking of flags)
                        for (const ready of flags) {
                            // (A wallet at hand is that of `shown`.)
                            if (ready && shown !== user) continue;
                            const place = standing({
                                pending: false,
                                user,
                                shown,
                                answered,
                                asking,
                                ready,
                            });
                            // The store's side is pending: its session has
                            // not answered (`undefined`), or the re-ask
                            // of both has not (`answered` false). The
                            // legacy side: it is being asked (`asking`),
                            // or the re-ask has not answered.
                            const pending =
                                shown === undefined || !answered || asking;
                            if (pending)
                                expect(place, `${user}/${shown}`).not.toBe(
                                    "unconfirmed",
                                );
                            // And a wait is the skeleton unless the
                            // wallet of that very account is at hand.
                            if (pending && !(ready && shown === user))
                                expect(place).toBe("waiting");
                            // After both answered, with nobody asking: a
                            // difference is said, never waited on.
                            if (!pending && shown !== user)
                                expect(place).toBe("unconfirmed");
                        }
        // The moment an account is switched in the tab, in order: the
        // legacy side says bob while the store still shows alice's ...
        const at = (
            shown: string | undefined,
            answered: boolean,
            asking: boolean,
        ) =>
            standing({
                pending: false,
                user: "bob",
                shown,
                answered,
                asking,
                ready: false,
            });
        expect(at("alice", false, true)).toBe("waiting");
        expect(at("alice", false, false)).toBe("waiting");
        // ... the host starts the plugin for bob (the session ends) ...
        expect(at(undefined, false, false)).toBe("waiting");
        // ... and bob's wallet arrives: never the words on the way.
        expect(
            standing({
                pending: false,
                user: "bob",
                shown: "bob",
                answered: false,
                asking: false,
                ready: true,
            }),
        ).toBe("wallet");
    });

    it("the re-ask is of BOTH sides and is answered only when both have answered", async () => {
        const { askBothAgain } = await import("./layout");
        let legacy = () => {};
        let store = () => {};
        let answered = false;
        void askBothAgain(
            () => new Promise<void>((resolve) => (legacy = resolve)),
            { asked: () => new Promise<void>((resolve) => (store = resolve)) },
        ).then(() => (answered = true));
        const turn = () => new Promise((resolve) => setTimeout(resolve, 0));
        legacy();
        await turn();
        expect(answered).toBe(false);
        store();
        await turn();
        expect(answered).toBe(true);
        // The other way round, and a side that fails has answered.
        answered = false;
        let failLegacy = (_: Error) => {};
        void askBothAgain(
            () => new Promise<void>((_, reject) => (failLegacy = reject)),
            { asked: () => new Promise<void>((resolve) => (store = resolve)) },
        ).then(() => (answered = true));
        store();
        await turn();
        expect(answered).toBe(false);
        failLegacy(new Error("the supervisor did not answer"));
        await turn();
        expect(answered).toBe(true);
    });

    it("the skeleton, not the words, is what a signed-in page draws before anything has answered", async () => {
        world.user = "alice";
        const html = await draw();
        expect(html).toContain('data-slot="skeleton"');
        expect(html).not.toContain('data-testid="not-confirmed"');
    });
});
