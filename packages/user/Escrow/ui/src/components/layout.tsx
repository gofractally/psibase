import { Handshake } from "lucide-react";
import { useEffect } from "react";
import { NavLink, Outlet, useLocation } from "react-router-dom";

import { AccountName } from "@/components/account-name";

import { ShownContext, useLive, useReadAt } from "@/hooks/use-escrow";

import { asOf } from "@/lib/live";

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

/**
 * The pages of a signed-in account, with whether they are kept live.
 *
 * NOT LIVE (the node is not sending this page the escrow's events): the
 * mark the pages here have for what is not kept current, the time of the
 * read shown, and Check. What is shown is read again when the page comes
 * to the front, when the person goes to another place in it, and when
 * they press Check: never because time passed (lib/live.ts).
 */
const Pages = ({ user }: { user: string }) => {
    const { state, check } = useLive(user);
    const readAt = useReadAt(user);
    // Another place in the page: the person's moment.
    const { key } = useLocation();
    useEffect(() => check(), [key, check]);
    return (
        <ShownContext.Provider value={{ user }}>
            <div
                className="text-muted-foreground mb-4 flex items-center justify-between gap-2 text-xs"
                data-testid="whoami"
            >
                <span>
                    Signed in as <AccountName name={user} />
                </span>
                <span
                    className="flex items-center gap-2"
                    data-testid="live"
                    data-live={state === "live"}
                    data-state={state}
                >
                    {state === "live" && (
                        <span title="This page is told of every step as it happens.">
                            Live
                        </span>
                    )}
                    {state === "not live" && (
                        <span
                            className="rounded border px-1.5 py-0.5"
                            data-testid="not-live"
                            title="The node is not sending this page updates. What is shown is read again when you come back to the page, go to another part of it, or press Check."
                        >
                            Not live
                        </span>
                    )}
                    {state !== "live" && readAt !== null && (
                        <time
                            data-testid="as-of"
                            dateTime={new Date(readAt).toISOString()}
                        >
                            {asOf(readAt)}
                        </time>
                    )}
                    {state === "not live" && (
                        <Button
                            variant="outline"
                            size="sm"
                            className="h-6 px-2 text-xs"
                            data-testid="check"
                            onClick={check}
                        >
                            Check
                        </Button>
                    )}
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
            <header className="flex h-14 items-center justify-between gap-4">
                <div className="flex items-center gap-4">
                    <span className="flex items-center gap-2 font-semibold">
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
