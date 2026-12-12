import { Handshake } from "lucide-react";
import { NavLink, Outlet } from "react-router-dom";

import { ownsTab } from "@psibase/common-lib";

import { AccountName } from "@/components/account-name";

import { ShownContext, useLive } from "@/hooks/use-escrow";

import { AccountMenu } from "@shared/components/account-menu";
import { useConnectAccount } from "@shared/hooks/use-connect-account";
import { useCurrentUser } from "@shared/hooks/use-current-user";
import { cn } from "@shared/lib/utils";
import { Button } from "@shared/shadcn/ui/button";
import {
    Card,
    CardDescription,
    CardFooter,
    CardHeader,
    CardTitle,
} from "@shared/shadcn/ui/card";

const PLACES = [
    { to: "/", label: "My deals" },
    { to: "/new", label: "New deal" },
    { to: "/agents", label: "Agents" },
];

/** Shown in place of every page while nobody is signed in. */
const SignInCard = () => {
    const { mutate: login, isPending } = useConnectAccount();
    return (
        <Card className="mx-auto mt-8 w-[350px]" data-testid="sign-in">
            <CardHeader>
                <div className="mx-auto">
                    <Handshake className="h-12 w-12" />
                </div>
                <CardTitle>Escrow</CardTitle>
                <CardDescription>
                    A buyer&apos;s payment, held for a seller until it is
                    released, refunded, settled or resolved by an agent.
                </CardDescription>
                <CardDescription>Log in to continue</CardDescription>
            </CardHeader>
            <CardFooter className="flex justify-end">
                <Button disabled={isPending} onClick={() => login()}>
                    Log in
                </Button>
            </CardFooter>
        </Card>
    );
};

/** The pages of a signed-in account, with whether they are kept live. */
const Pages = ({ user }: { user: string }) => {
    const live = useLive(user);
    return (
        <ShownContext.Provider value={{ user, live }}>
            <div
                className="text-muted-foreground mb-4 flex items-center justify-between text-xs"
                data-testid="whoami"
            >
                <span>
                    Signed in as <AccountName name={user} />
                </span>
                <span
                    data-testid="live"
                    data-live={live}
                    title={
                        live
                            ? "This page is told of every step as it happens."
                            : "The node is not sending this page events: it asks again every 10 seconds."
                    }
                >
                    {live ? "Live" : "Not live: asking every 10 s"}
                </span>
            </div>
            <Outlet />
        </ShownContext.Provider>
    );
};

/** The escrow's places, as a line of the page itself. */
const Places = () => (
    <nav aria-label="Escrow" className="flex gap-1" data-testid="places">
        {PLACES.map(({ to, label }) => (
            <NavLink
                key={to}
                to={to}
                end={to === "/"}
                className={({ isActive }) =>
                    cn(
                        "rounded-xl px-3 py-1.5 text-sm",
                        isActive
                            ? "bg-muted text-foreground font-semibold"
                            : "text-muted-foreground hover:text-foreground",
                    )
                }
            >
                {label}
            </NavLink>
        ))}
    </nav>
);

export const Layout = () => {
    const { data: user, isPending } = useCurrentUser();
    // IN THE DOCK (a frame of `home.<network>`) THE PAGE DRAWS NO BAR OF ITS
    // OWN (Supervisor/DOCK-APPS.md, sections 3 and 10): the dock's bar names
    // the app and the account, and the account menu is not mounted there
    // (it watches this host's own session, which the dock does not use).
    // The places stay, as the first line of the page.
    const ownTab = ownsTab();
    return (
        <div className="mx-auto flex min-h-dvh w-full max-w-3xl flex-col px-4">
            {ownTab ? (
                <header className="flex h-14 items-center justify-between gap-4">
                    <div className="flex items-center gap-4">
                        <span className="flex items-center gap-2 font-semibold">
                            <Handshake className="size-5" /> Escrow
                        </span>
                        {user && <Places />}
                    </div>
                    <AccountMenu />
                </header>
            ) : (
                user && (
                    <div className="pt-3">
                        <Places />
                    </div>
                )
            )}
            <main className="flex-1 py-4">
                {isPending ? null : user ? (
                    // Drawn anew for another account: nothing of the
                    // account before is kept on the page.
                    <Pages key={user} user={user} />
                ) : ownTab ? (
                    <SignInCard />
                ) : (
                    // (Under the dock's bar a "Log in" of the page's own
                    // would say nobody is signed in, and could go nowhere.)
                    <p className="text-muted-foreground mt-8 text-center text-sm" data-testid="signed-out-in-dock">
                        Sign in at the top right to use Escrow.
                    </p>
                )}
            </main>
        </div>
    );
};
