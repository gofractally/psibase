import { useState } from "react";
import { Link, useSearchParams } from "react-router-dom";

import { FormScreen } from "@/components/screen";
import { TokenIcon } from "@/components/token-icon";

import { useAllowStanding, useStanding } from "@/hooks/use-standing";
import { useFoundToken, useToken } from "@/hooks/use-tokens";
import { useWallet } from "@/hooks/use-wallet";
import { formatAmount, normalizeAmount, toUnits } from "@/lib/decimal";
import {
    daysText,
    invoiceReturn,
    parsePermissionRequest,
} from "@/lib/request-link";
import { balanceOf, tokenName, tokenOf } from "@/lib/wallet";

import { switchAccount } from "@shared/hooks/use-switch-account";
import { Button } from "@shared/shadcn/ui/button";

/** The network's host, which this app's host is a subdomain of. */
const rootHost = () => window.location.host.split(".").slice(1).join(".");

/**
 * An app asks to take payments from the user's balance without the
 * wallet's page each time. It sent the visitor here with which token, how
 * much one payment may be, and how much in any stretch of days; the user
 * reads that on the wallet's own page and allows or declines, and is then
 * sent back to the app if the address to go back to is the app's own site
 * (lib/request-link.ts).
 *
 * Nothing is allowed until the user presses Allow, and what is allowed is
 * exactly what is shown: the limits cannot be edited here, since the app
 * asked for those. What is allowed is kept by the wallet's plugin in this
 * browser (the plugin's `standing` interface); the user takes it back in
 * Settings.
 */
export const PermissionRequestPage = () => {
    const { user, wallet } = useWallet();
    const [searchParams] = useSearchParams();
    // Read once: what the page shows is what the address said when it
    // was opened.
    const [asked] = useState(() =>
        parsePermissionRequest(searchParams, rootHost()),
    );
    const request = "request" in asked ? asked.request : undefined;
    const [done, setDone] = useState(false);

    // The token, by its number or by a symbol in the address; from the
    // wallet if it mentions it, otherwise read once.
    const named = useFoundToken(request?.symbol ?? "");
    const tokenId = request?.token ?? named.data?.id;
    const mentioned =
        tokenId === undefined ? undefined : tokenOf(wallet, tokenId);
    const looked = useToken(tokenId, tokenId !== undefined && !mentioned);
    const token = mentioned ?? looked.data ?? undefined;

    const given = useStanding(user);
    const had = given.data?.find(
        (p) => p.app === request?.app && p.tokenId === tokenId,
    );

    const allow = useAllowStanding(user, () => {
        setDone(true);
        if (request?.returnTo)
            window.location.assign(invoiceReturn(request.returnTo, "allowed"));
    });

    if (!request) {
        return (
            <FormScreen
                title="Payments without asking"
                lede="An app sent you here to ask for a permission, but the request cannot be read."
            >
                <p className="text-sm" data-testid="permission-problem">
                    {"problem" in asked ? asked.problem : ""}
                </p>
                <Button asChild variant="secondary">
                    <Link to="/">To your wallet</Link>
                </Button>
            </FormScreen>
        );
    }

    const { app } = request;
    const searching =
        (request.token === undefined && named.isPending) ||
        (tokenId !== undefined && !token && looked.isPending);
    const each = token ? normalizeAmount(request.each, token.precision) : null;
    const total = token
        ? normalizeAmount(request.total, token.precision)
        : null;
    const balance =
        tokenId === undefined ? undefined : balanceOf(wallet, tokenId);
    const name = tokenId === undefined ? "" : tokenName(tokenId);
    const asOther = request.user !== undefined && request.user !== user;

    // Why it cannot be allowed as asked, in the order a person would check.
    let problem: string | null = null;
    if (searching) problem = null;
    else if (!token || tokenId === undefined)
        problem = "There is no such token.";
    else if (app === user)
        problem = "It asks for payments to your own account.";
    else if (each === null || total === null)
        problem = `${name} has ${token.precision} decimal places, and an amount asked has more.`;
    else if (
        (toUnits(total, token.precision) ?? 0n) <
        (toUnits(each, token.precision) ?? 0n)
    )
        problem = "It asks for less in all than for one payment.";

    const leave = () => {
        if (request.returnTo)
            window.location.assign(invoiceReturn(request.returnTo, "declined"));
    };

    return (
        <FormScreen
            title="Payments without asking"
            lede={`${app} asks to take payments from your balance without asking you each time. Nothing is allowed until you press Allow.`}
        >
            <div
                className="bg-muted/60 space-y-3 rounded-2xl p-4"
                data-testid="permission-request"
            >
                <div className="flex items-center gap-3">
                    {tokenId !== undefined && (
                        <TokenIcon
                            tokenId={tokenId}
                            iconHash={token?.iconHash}
                            className="size-10 text-sm"
                        />
                    )}
                    <div>
                        <div className="text-lg font-bold tracking-tight">
                            {app}
                        </div>
                        <div className="text-muted-foreground text-sm">
                            may take {name} from{" "}
                            <b className="text-foreground">{user}</b>
                        </div>
                    </div>
                </div>
                <ul className="space-y-1.5 text-sm">
                    <li data-testid="permission-each">
                        Up to{" "}
                        <b className="tabular-nums">
                            {formatAmount(each ?? request.each)} {name}
                        </b>{" "}
                        in one payment
                    </li>
                    <li data-testid="permission-total">
                        Up to{" "}
                        <b className="tabular-nums">
                            {formatAmount(total ?? request.total)} {name}
                        </b>{" "}
                        in any {daysText(request.days)}
                    </li>
                    <li>
                        Paid to {app} and nobody else, and only while you are in{" "}
                        {app}
                    </li>
                </ul>
                {had && (
                    <p
                        className="text-muted-foreground text-xs"
                        data-testid="permission-existing"
                    >
                        {app} already may take up to {formatAmount(had.each)}{" "}
                        {name} in one payment and {formatAmount(had.total)} in
                        any {daysText(had.days)}, and has taken{" "}
                        {formatAmount(had.taken)} of that. Allowing this
                        replaces those limits. What it has taken stays counted.
                    </p>
                )}
                {balance !== undefined && (
                    <div className="text-muted-foreground text-xs">
                        You have {formatAmount(balance)} {name}.
                    </div>
                )}
            </div>

            {problem && (
                <p
                    className="text-destructive text-sm"
                    data-testid="permission-problem"
                >
                    {problem}
                </p>
            )}

            {asOther && !done && (
                <div
                    className="space-y-2 rounded-2xl border p-4 text-sm"
                    data-testid="permission-other-account"
                >
                    <p>
                        {app} asked as <b>{request.user}</b>, and this wallet is{" "}
                        <b>{user}</b>. A permission given here would be {user}
                        's, which is not who {app} would take payments from.
                    </p>
                    <Button
                        variant="secondary"
                        className="rounded-xl"
                        onClick={() => switchAccount(request.user!)}
                    >
                        Switch this wallet to {request.user}
                    </Button>
                </div>
            )}

            {done ? (
                <div className="space-y-3" data-testid="permission-allowed">
                    <p className="text-sm">
                        Allowed.{" "}
                        {request.returnTo
                            ? `Taking you back to ${new URL(request.returnTo).host}.`
                            : `${app} can take payments now.`}
                    </p>
                    <Button asChild variant="secondary">
                        <Link to="/settings">See it in Settings</Link>
                    </Button>
                </div>
            ) : (
                <div className="flex gap-2.5">
                    <Button
                        className="flex-1 rounded-xl bg-indigo-500 text-white hover:bg-indigo-500/90"
                        disabled={
                            searching ||
                            problem !== null ||
                            asOther ||
                            each === null ||
                            total === null ||
                            tokenId === undefined ||
                            allow.isPending
                        }
                        onClick={() => {
                            if (
                                tokenId === undefined ||
                                each === null ||
                                total === null
                            )
                                return;
                            allow.mutate([
                                app,
                                tokenId,
                                each,
                                total,
                                request.days,
                            ]);
                        }}
                    >
                        Allow
                    </Button>
                    {request.returnTo ? (
                        <Button
                            variant="secondary"
                            className="rounded-xl"
                            disabled={allow.isPending}
                            onClick={leave}
                        >
                            Decline
                        </Button>
                    ) : (
                        <Button
                            asChild
                            variant="secondary"
                            className="rounded-xl"
                        >
                            <Link to="/">Decline</Link>
                        </Button>
                    )}
                </div>
            )}

            <p className="text-muted-foreground text-xs">
                This is kept in this browser and nowhere else: in another
                browser {app} asks again. You take it back in Settings at any
                time, and every payment {app} takes is listed there.
            </p>
            <p
                className="text-muted-foreground text-xs"
                data-testid="permission-return"
            >
                {request.returnTo
                    ? `Afterwards you go back to ${new URL(request.returnTo).host}, the site of ${app}.`
                    : request.refusedReturn
                      ? `It asked to send you on to another address afterwards. That address is not the site of ${app}, so you will stay in your wallet.`
                      : "Afterwards you stay in your wallet."}
            </p>
        </FormScreen>
    );
};
