import type { ReactNode } from "react";

import {
    House,
    KeyRound,
    LogIn,
    LogOut,
    Monitor,
    Moon,
    Sun,
    UserRound,
    Users,
} from "lucide-react";

import { account } from "@psibase/common-lib";

import { Avatar } from "@shared/components/avatar";
import { useTheme } from "@shared/components/theme-provider";
import { useConnectAccount } from "@shared/hooks/use-connect-account";
import { useCurrentUser } from "@shared/hooks/use-current-user";
import { useLogout } from "@shared/hooks/use-logout";
import { useProfile } from "@shared/hooks/use-profile";
import {
    signOutHere,
    switchHere,
    useConnectedAccounts,
} from "@shared/hooks/use-switch-account";
import {
    DropdownMenuGroup,
    DropdownMenuItem,
    DropdownMenuLabel,
    DropdownMenuRadioGroup,
    DropdownMenuRadioItem,
    DropdownMenuSeparator,
    DropdownMenuSub,
    DropdownMenuSubContent,
    DropdownMenuSubTrigger,
} from "@shared/shadcn/ui/dropdown-menu";
import { toast } from "@shared/shadcn/ui/sonner";

interface Props {
    /**
     * Opens the profile in place, for an app that has its own profile view.
     * Without it, Profile goes to the home app's editor.
     */
    onProfile?: () => void;
    /** Items of the app itself, shown between the account and the theme. */
    children?: ReactNode;
}

/**
 * The contents of the account menu, the same in every app:
 *
 *   who is signed in
 *   Network home                        (the way back to `www`)
 *   Profile · Accounts & keys
 *   (the app's own items)
 *   Theme
 *   Switch account · Log out            or, signed out:  Sign in
 *
 * "Switch account" lists the other accounts this app has been entered as
 * on this browser, each one click away (by way of the sign-in app, which
 * does not ask again for those), and "Another account", which is the
 * sign-in app's chooser; with no other account it goes there directly.
 *
 * What each item does once pressed (where it goes, and what the round is
 * given on its way) is common-lib's `account`, as in every app: the menu
 * has no copy of it.
 *
 * Render it inside a DropdownMenuContent. `AccountMenu` (top bar) and
 * `UserSidebarNavFooter` (sidebar) are the two triggers that do.
 */
export const AccountMenuItems = ({ onProfile, children }: Props) => {
    const { data: user } = useCurrentUser();
    const { data: profile } = useProfile(user);
    const displayName = profile?.profile?.displayName?.trim();

    const { mutateAsync: logout } = useLogout();
    const { mutateAsync: connect } = useConnectAccount({
        onError: (error) => toast.error(error.message),
    });

    // The other accounts this app may be switched to without leaving it.
    const { data: connected } = useConnectedAccounts(!!user);
    const others = (connected ?? []).filter((account) => account !== user);

    const returnPath = () =>
        `${window.location.pathname}${window.location.search}${window.location.hash}`;

    return (
        <>
            <DropdownMenuLabel className="p-0 font-normal">
                <div className="flex items-center gap-2.5 px-2 py-2">
                    {user ? (
                        <Avatar
                            account={user}
                            className="size-9 border-0 shadow-none"
                            alt=""
                        />
                    ) : (
                        <span className="bg-muted/60 text-muted-foreground flex size-9 items-center justify-center rounded-full border">
                            <UserRound className="size-4" />
                        </span>
                    )}
                    <div className="grid min-w-0 leading-tight">
                        <span className="truncate text-sm font-semibold">
                            {user ? displayName || user : "Guest"}
                        </span>
                        <span className="text-muted-foreground truncate font-mono text-[11px]">
                            {user
                                ? `@${user}`
                                : "No account chosen for this app"}
                        </span>
                    </div>
                </div>
            </DropdownMenuLabel>
            <DropdownMenuSeparator />

            {/* The way back to the network's front page, from every app
                that has this menu (gofractally/psibase#2438): a link, so
                it can be opened in another tab. */}
            <DropdownMenuItem asChild>
                <a href={account.links.home()} data-home-link>
                    <House />
                    Network home
                </a>
            </DropdownMenuItem>

            {user && (
                <>
                    <DropdownMenuGroup>
                        <DropdownMenuItem
                            onClick={() =>
                                onProfile
                                    ? onProfile()
                                    : window.location.assign(
                                          account.links.profile(),
                                      )
                            }
                        >
                            <UserRound />
                            Profile
                        </DropdownMenuItem>
                        <DropdownMenuItem
                            onClick={() => void account.manage()}
                        >
                            <KeyRound />
                            Accounts & keys
                        </DropdownMenuItem>
                    </DropdownMenuGroup>
                    <DropdownMenuSeparator />
                </>
            )}

            {children}

            <ThemeSubmenu />
            <DropdownMenuSeparator />

            {user ? (
                <>
                    {others.length === 0 ? (
                        <DropdownMenuItem
                            onClick={() => void account.switchTo()}
                        >
                            <Users />
                            Switch account
                        </DropdownMenuItem>
                    ) : (
                        <DropdownMenuSub>
                            <DropdownMenuSubTrigger>
                                <Users className="text-muted-foreground mr-2 size-4" />
                                Switch account
                            </DropdownMenuSubTrigger>
                            <DropdownMenuSubContent data-testid="switch-account">
                                {others.map((other) => (
                                    <DropdownMenuItem
                                        key={other}
                                        onClick={() => void switchHere(other)}
                                    >
                                        <Avatar
                                            account={other}
                                            className="size-5 border-0 shadow-none"
                                            alt=""
                                        />
                                        {other}
                                    </DropdownMenuItem>
                                ))}
                                <DropdownMenuSeparator />
                                <DropdownMenuItem
                                    onClick={() => void account.switchTo()}
                                >
                                    <UserRound />
                                    Another account
                                </DropdownMenuItem>
                            </DropdownMenuSubContent>
                        </DropdownMenuSub>
                    )}
                    <DropdownMenuItem
                        onClick={async () => {
                            // The page's own part first (a legacy page
                            // has its plugin forget the account; see
                            // useLogout). Then the supervisor's frame
                            // ends the app's session and the page is
                            // left. Until then it shows the account it
                            // shows; if that could not be begun, it says
                            // so and stays.
                            await logout().catch(() => undefined);
                            await signOutHere().catch(() =>
                                toast.error("Could not sign out: try again"),
                            );
                        }}
                    >
                        <LogOut />
                        Log out
                    </DropdownMenuItem>
                </>
            ) : (
                <DropdownMenuItem
                    onClick={() =>
                        connect({ enabled: true, returnPath: returnPath() })
                    }
                >
                    <LogIn />
                    Sign in or create an account
                </DropdownMenuItem>
            )}
        </>
    );
};

const ThemeSubmenu = () => {
    const { theme, setTheme } = useTheme();
    return (
        <DropdownMenuSub>
            <DropdownMenuSubTrigger>
                <Moon className="text-muted-foreground mr-2 size-4" />
                Theme
            </DropdownMenuSubTrigger>
            <DropdownMenuSubContent>
                <DropdownMenuRadioGroup
                    value={theme}
                    onValueChange={(v) => setTheme(v as typeof theme)}
                >
                    <DropdownMenuRadioItem value="light">
                        <Sun />
                        Light
                    </DropdownMenuRadioItem>
                    <DropdownMenuRadioItem value="dark">
                        <Moon />
                        Dark
                    </DropdownMenuRadioItem>
                    <DropdownMenuRadioItem value="system">
                        <Monitor />
                        System
                    </DropdownMenuRadioItem>
                </DropdownMenuRadioGroup>
            </DropdownMenuSubContent>
        </DropdownMenuSub>
    );
};
