import { Handshake } from "lucide-react";
import { NavLink, Outlet } from "react-router-dom";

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
                <div data-dock-hide="" className="mx-auto">
                    <Handshake className="h-12 w-12" />
                </div>
                <CardTitle>Sign in to manage deals</CardTitle>
                <CardDescription>
                    A buyer&apos;s payment, held for a seller until it is
                    released, refunded, settled or resolved by an agent.
                </CardDescription>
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
                <span data-dock-hide="">
                    Signed in as <AccountName name={user} />
                </span>
                <span
                    className="ml-auto"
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

export const Layout = () => {
    const { data: user, isPending } = useCurrentUser();
    return (
        <div className="mx-auto flex min-h-dvh w-full max-w-3xl flex-col px-4">
            <header
                data-dock-hide={user ? undefined : ""}
                className="flex h-14 items-center justify-between gap-4"
            >
                <div className="flex items-center gap-4">
                    <span data-dock-hide="" className="flex items-center gap-2 font-semibold">
                        <Handshake className="size-5" /> Escrow
                    </span>
                    {user && (
                        <nav aria-label="Escrow" className="flex gap-1">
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
                    )}
                </div>
                <AccountMenu />
            </header>
            <main className="flex-1 py-4">
                {isPending ? null : user ? (
                    // Drawn anew for another account: nothing of the
                    // account before is kept on the page.
                    <Pages key={user} user={user} />
                ) : (
                    <SignInCard />
                )}
            </main>
        </div>
    );
};
