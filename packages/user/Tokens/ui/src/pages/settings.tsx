import type { StandingPermission } from "@/lib/schemas";

import { Link } from "react-router-dom";

import { useRevokeStanding, useStanding } from "@/hooks/use-standing";
import { useWallet } from "@/hooks/use-wallet";
import { formatAmount } from "@/lib/decimal";
import { daysText } from "@/lib/request-link";
import { tokenName } from "@/lib/wallet";

import { ReadersCard } from "@/components/readers-card";

import { Button } from "@shared/shadcn/ui/button";
import {
    Card,
    CardContent,
    CardDescription,
    CardHeader,
    CardTitle,
} from "@shared/shadcn/ui/card";

/** A token as a permission names it: it carries the symbol itself. */
const nameOf = (p: StandingPermission) =>
    p.token || tokenName(p.tokenId);

/**
 * The apps the user lets take payments without being asked each time
 * (pages/permission-request.tsx is where one is allowed), with what each
 * has taken, and the way to take a permission back.
 */
const StandingCard = ({ user }: { user: string }) => {
    const given = useStanding(user);
    const revoke = useRevokeStanding(user);
    const rows = given.data ?? [];
    return (
        <Card data-testid="standing">
            <CardHeader>
                <CardTitle>Apps that take payments</CardTitle>
                <CardDescription>
                    An app you allowed takes payments from your balance without
                    asking you each time, up to the limits you gave it, to its
                    own account and only while you are in it. This is kept in
                    this browser: in another one the app asks again.
                </CardDescription>
            </CardHeader>
            <CardContent className="space-y-4 text-sm">
                {given.isError ? (
                    <p className="text-destructive">
                        The list could not be read.
                    </p>
                ) : given.isPending ? (
                    <p className="text-muted-foreground">Reading</p>
                ) : rows.length === 0 ? (
                    <p className="text-muted-foreground">
                        No app takes payments without asking you.
                    </p>
                ) : (
                    <ul className="space-y-4">
                        {rows.map((p) => (
                            <li
                                key={`${p.app}:${p.tokenId}`}
                                className="space-y-1.5"
                                data-testid="standing-row"
                            >
                                <div className="flex items-start justify-between gap-3">
                                    <div>
                                        <div className="font-semibold">
                                            {p.app}
                                        </div>
                                        <div className="text-muted-foreground">
                                            Up to {formatAmount(p.each)}{" "}
                                            {nameOf(p)} in one payment,{" "}
                                            {formatAmount(p.total)} in any{" "}
                                            {daysText(p.days)}
                                        </div>
                                        <div
                                            className="text-muted-foreground"
                                            data-testid="standing-taken"
                                        >
                                            Taken: {formatAmount(p.taken)}{" "}
                                            {nameOf(p)}. Left for now:{" "}
                                            {formatAmount(p.left)}.
                                        </div>
                                    </div>
                                    <Button
                                        variant="secondary"
                                        size="sm"
                                        className="shrink-0 rounded-xl"
                                        disabled={revoke.isPending}
                                        onClick={() =>
                                            revoke.mutate([p.app, p.tokenId])
                                        }
                                    >
                                        Take back
                                    </Button>
                                </div>
                                {p.payments.length > 0 && (
                                    <details data-testid="standing-payments">
                                        <summary className="text-muted-foreground cursor-pointer text-xs">
                                            {p.payments.length === 1
                                                ? "The payment it took"
                                                : `The latest ${p.payments.length} payments it took`}
                                        </summary>
                                        <ul className="mt-1.5 space-y-1 text-xs">
                                            {p.payments.map((paid, i) => (
                                                <li
                                                    key={i}
                                                    className="flex justify-between gap-3"
                                                >
                                                    <span className="text-muted-foreground">
                                                        {new Date(
                                                            paid.at * 1000,
                                                        ).toLocaleString()}
                                                        {paid.memo
                                                            ? `: ${paid.memo}`
                                                            : ""}
                                                    </span>
                                                    <span className="tabular-nums">
                                                        {formatAmount(
                                                            paid.amount,
                                                        )}{" "}
                                                        {nameOf(p)}
                                                    </span>
                                                </li>
                                            ))}
                                        </ul>
                                    </details>
                                )}
                            </li>
                        ))}
                    </ul>
                )}
            </CardContent>
        </Card>
    );
};

export const SettingsPage = () => {
    const { user, wallet } = useWallet();

    // What happens to a token that is sent to the user is chosen token by
    // token, on the token's page: there is no switch for all of them.
    // Here they are listed.
    const automatic = wallet.balances.filter((b) => b.state === "accept");
    const rejected = wallet.balances.filter((b) => b.state === "reject");

    const list = (rows: typeof automatic) => (
        <ul className="mt-1 space-y-1">
            {rows.map((b) => (
                <li key={b.tokenId}>
                    <Link
                        to={`/token/${b.tokenId}`}
                        className="hover:underline"
                    >
                        {tokenName(b.tokenId)}
                    </Link>
                </li>
            ))}
        </ul>
    );

    return (
        // The cards side by side where the window is wide enough for two
        // or three: the page fills its width, a card keeps a readable one.
        <div className="w-full space-y-4 px-5 pb-8 pt-1.5 lg:px-7 lg:pt-6">
            <h1 className="text-3xl font-bold tracking-tight">Settings</h1>
            <div className="grid items-start gap-4 xl:grid-cols-2 min-[1800px]:grid-cols-3">
                <Card>
                    <CardHeader>
                        <CardTitle>Receiving</CardTitle>
                        <CardDescription>
                            What people send you waits until you accept or decline
                            it. Accepting a token is agreeing to its terms, so you
                            choose token by token which ones go straight into your
                            balance, and which nobody may send you: on the token's
                            page, or when you accept it for the first time.
                        </CardDescription>
                    </CardHeader>
                    <CardContent className="space-y-4 text-sm">
                        <div data-testid="automatic-tokens">
                            {automatic.length === 0 ? (
                                <p className="text-muted-foreground">
                                    You accept no token automatically.
                                </p>
                            ) : (
                                <>
                                    <p className="text-muted-foreground">
                                        You accept these automatically:
                                    </p>
                                    {list(automatic)}
                                </>
                            )}
                        </div>
                        {rejected.length > 0 && (
                            <div data-testid="rejected-tokens">
                                <p className="text-muted-foreground">
                                    Nobody can send you these:
                                </p>
                                {list(rejected)}
                            </div>
                        )}
                    </CardContent>
                </Card>
                <StandingCard user={user} />
                <ReadersCard user={user} />
            </div>
        </div>
    );
};
