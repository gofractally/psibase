// THE SHARED ACCOUNT MENU AND THE SIDE BAR'S FOOTER (packages/shared-ui: components/account-menu/account-menu.tsx
// and account-menu-items.tsx, components/user-sidebar-nav-footer.tsx), drawn in happy-dom as they are, with the
// shared `Avatar` and the shared profile hook as they are, inside a react-query client as every page has one.
// What is played: who the app is entered as and which other account it was entered as (the menu's hooks), the
// theme, what the menu's last items do, and `fetch` (every address it is given is written down). The menu's boxes
// and the side bar's (the dropdown's parts, the side bar's button) are plain boxes that draw what is inside them:
// THE MENU IS DRAWN AS IT IS WHEN IT IS OPEN, and the library's own opening of a menu is not what is tested.
// The test is here because shared-ui has no test tools of its own (see vitest.config.mts and ./avatar.test.ts).
//
// THE FAULT THIS HOLDS OFF. The menu is the same in every app. Reading the signed-in account's profile in it, to
// draw a display name (`useProfile`: a POST to the profiles service's own `/graphql`), is a request from every
// app's page that shows the menu, made by the page itself.
//
// Held here: the menu and the footer READ NO PROFILE. Drawn for an account, with another account in the "Switch
// account" list, nothing is asked but the chain's id (which the generated pictures are made from), and who is
// signed in is said as `@name`.
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { type FunctionComponent, type ReactNode, act, createElement } from "react";
import { type Root, createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { AccountMenu } from "@shared/components/account-menu";
import { UserSidebarNavFooter } from "@shared/components/user-sidebar-nav-footer";

/** Who the app is entered as (null: nobody), and the plain boxes: each draws what is inside it and says which it is. */
const played = vi.hoisted(() => ({
    user: "alice" as string | null,
    boxes: (react: typeof import("react"), names: string[]) =>
        Object.fromEntries(
            names.map((name) => {
                const said: Record<string, string> = { "data-box": name };
                return [name, ({ children }: { children?: ReactNode }) => react.createElement("div", said, children)];
            }),
        ),
}));
vi.mock("@shared/hooks/use-current-user", () => ({ useCurrentUser: () => ({ data: played.user, isPending: false }) }));
vi.mock("@shared/hooks/use-switch-account", () => ({
    useConnectedAccounts: () => ({ data: played.user ? [played.user, "bob"] : [] }),
    useOneAccountInEveryTab: () => undefined,
    signOutHere: async () => undefined,
    switchHere: async () => undefined,
}));
vi.mock("@shared/hooks/use-logout", () => ({ useLogout: () => ({ mutateAsync: async () => undefined }) }));
vi.mock("@shared/hooks/use-connect-account", () => ({ useConnectAccount: () => ({ mutateAsync: async () => undefined }) }));
vi.mock("@shared/components/theme-provider", () => ({ useTheme: () => ({ theme: "system", setTheme: () => undefined }) }));
vi.mock("@shared/shadcn/ui/sonner", () => ({ toast: { error: () => undefined } }));
vi.mock("@shared/shadcn/ui/dropdown-menu", async () =>
    played.boxes(await import("react"), [
        "DropdownMenu",
        "DropdownMenuTrigger",
        "DropdownMenuContent",
        "DropdownMenuGroup",
        "DropdownMenuLabel",
        "DropdownMenuItem",
        "DropdownMenuRadioGroup",
        "DropdownMenuRadioItem",
        "DropdownMenuSeparator",
        "DropdownMenuSub",
        "DropdownMenuSubTrigger",
        "DropdownMenuSubContent",
    ]),
);
vi.mock("@shared/shadcn/ui/sidebar", async () => ({
    ...played.boxes(await import("react"), ["SidebarMenu", "SidebarMenuButton", "SidebarMenuItem"]),
    useSidebar: () => ({ isMobile: false }),
}));
(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

/** The page: an app's own address on a sample network. */
const PAGE = "https://shop.network.test";
const CHAIN = "a-sample-chain-id";
const CHAIN_ID = "/common/chainid";

/** Every address `fetch` was given. */
let asked: string[] = [];
let client: QueryClient;
let root: Root | null = null;
let was = "";
const happy = () => (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM;

beforeEach(() => {
    played.user = "alice";
    asked = [];
    was = window.location.href;
    happy().setURL(`${PAGE}/`);
    vi.stubGlobal("fetch", async (input: unknown) => {
        const url = String(input);
        asked.push(url);
        // (Anything but the chain's id is answered as a profiles service that HAS a display name for the account would answer.)
        const answer = url === CHAIN_ID ? CHAIN : { data: { profile: { account: "alice", displayName: "Alice A", bio: "" } } };
        return { ok: true, status: 200, json: async () => answer, text: async () => JSON.stringify(answer) };
    });
    client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
});
afterEach(async () => {
    await act(async () => root?.unmount());
    root = null;
    client.clear();
    document.body.innerHTML = "";
    happy().setURL(was);
});

const draw = async (what: FunctionComponent) => {
    const host = document.createElement("div");
    document.body.append(host);
    root = createRoot(host);
    await act(async () => root!.render(createElement(QueryClientProvider, { client }, createElement(what))));
};
/** What the first box of that name says. */
const says = (box: string) => document.querySelector(`[data-box="${box}"]`)?.textContent ?? null;
/** What was asked besides the chain's id. */
const questions = () => asked.filter((url) => url !== CHAIN_ID);

describe("the shared account menu and the side bar's footer read no profile", () => {
    it("the account menu, drawn as when it is open, for alice with bob in its list of accounts: nothing is asked but the chain's id, and who is signed in is said as `@alice`", async () => {
        await draw(AccountMenu);
        expect(questions()).toEqual([]);
        expect(says("DropdownMenuLabel")).toBe("@alice");
    });

    it("the side bar's footer for alice: nothing is asked but the chain's id, and its button says `@alice`", async () => {
        await draw(UserSidebarNavFooter);
        expect(questions()).toEqual([]);
        expect(says("SidebarMenuButton")).toBe("@alice");
    });

    it("with nobody signed in the menu says so", async () => {
        played.user = null;
        await draw(AccountMenu);
        expect(says("DropdownMenuLabel")).toBe("GuestNo account chosen for this app");
    });
});
