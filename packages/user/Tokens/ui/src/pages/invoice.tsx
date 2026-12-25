import { useState } from "react";
import { Link, useSearchParams } from "react-router-dom";

import { FormScreen } from "@/components/screen";
import { TokenIcon } from "@/components/token-icon";

import { useCommand } from "@/hooks/use-command";
import { useToken } from "@/hooks/use-tokens";
import { useWallet } from "@/hooks/use-wallet";
import { rootHost } from "@/lib/host";
import { commands } from "@/lib/commands";
import { formatAmount, normalizeAmount, toUnits } from "@/lib/decimal";
import { invoiceReturn, parseInvoice } from "@/lib/request-link";
import {
    balanceOf,
    iconShownFor,
    tokenName,
    tokenOf,
    waitingToClaim,
} from "@/lib/wallet";

import { Button } from "@shared/shadcn/ui/button";

/** The network's host, which this app's host is a subdomain of. */

/**
 * Another app asks to be paid. It sent the visitor here with who is to be
 * paid, which token, how much and what for; the user reads that on the
 * wallet's own page and pays or declines, and then has ONE LINK BACK to
 * the app, if the address to go back to is the site of the account that
 * is paid (lib/request-link.ts). The page moves nobody by itself: the
 * wallet is shown in Home (gofractally/psibase#2892), where a frame does
 * not move the tab, and a plain link to another app is what Home shows
 * that app for, at the person's own press.
 *
 * Nothing is sent until the user presses Pay, and what is sent is exactly
 * what is shown: the amount cannot be edited here, since the app asked
 * for that amount. Somebody who wants to send something else uses Send.
 */
export const InvoicePage = () => {
    const { user, wallet } = useWallet();
    const [searchParams] = useSearchParams();
    // Read once: what the page shows is what the address said when it
    // was opened.
    const [asked] = useState(() => parseInvoice(searchParams, rootHost()));
    const invoice = "invoice" in asked ? asked.invoice : undefined;
    const [done, setDone] = useState<"paid" | undefined>();

    // The token, by its number in the address; from the wallet if it
    // mentions it, otherwise read once.
    const tokenId = invoice?.token;
    const mentioned =
        tokenId === undefined ? undefined : tokenOf(wallet, tokenId);
    const looked = useToken(tokenId, tokenId !== undefined && !mentioned);
    const token = mentioned ?? looked.data ?? undefined;

    const pay = useCommand(commands.send, {
        toast: { loading: "Paying", success: "Paid", error: "Could not pay" },
        onSuccess: () => setDone("paid"),
    });

    if (!invoice) {
        return (
            <FormScreen
                title="Payment request"
                lede="An app sent you here to pay, but the request cannot be read."
            >
                <p className="text-sm" data-testid="invoice-problem">
                    {"problem" in asked ? asked.problem : ""}
                </p>
                <Button asChild variant="secondary">
                    <Link to="/">To your wallet</Link>
                </Button>
            </FormScreen>
        );
    }

    const searching = !token && looked.isPending;
    const amount = token
        ? normalizeAmount(invoice.amount, token.precision)
        : null;
    const balance =
        tokenId === undefined ? undefined : balanceOf(wallet, tokenId);
    const name = tokenId === undefined ? "" : tokenName(tokenId);

    // Why it cannot be paid as asked, in the order a person would check.
    let problem: string | null = null;
    if (searching) problem = null;
    else if (!token || tokenId === undefined)
        problem = "There is no such token.";
    else if (invoice.to === user) problem = "It asks you to pay yourself.";
    else if (amount === null)
        problem = `${name} has ${token.precision} decimal places, and the amount asked has more.`;
    else if (
        (toUnits(amount, token.precision) ?? 0n) >
        (toUnits(balance ?? "0", token.precision) ?? 0n)
    ) {
        problem =
            balance === undefined
                ? `You have no ${name}.`
                : `You have ${formatAmount(balance)} ${name}, which is less than it asks.`;
        // What waits of a token not accepted yet is not in the balance.
        const toClaim = waitingToClaim(wallet, user, token.id);
        if (toClaim) problem += ` ${toClaim}, on its screen in this wallet.`;
    }

    return (
        <FormScreen
            title="Payment request"
            lede={`${invoice.to} asks you to pay. Nothing is sent until you press Pay.`}
        >
            <div
                className="bg-muted/60 space-y-3 rounded-2xl p-4"
                data-testid="invoice"
            >
                <div className="flex items-center gap-3">
                    {tokenId !== undefined && (
                        <TokenIcon
                            tokenId={tokenId}
                            icon={token?.icon}
                            accepted={iconShownFor(wallet, user, tokenId)}
                            className="size-10 text-sm"
                        />
                    )}
                    <div>
                        <div
                            className="text-2xl font-bold tabular-nums tracking-tight"
                            data-testid="invoice-amount"
                        >
                            {formatAmount(amount ?? invoice.amount)} {name}
                        </div>
                        <div className="text-muted-foreground text-sm">
                            to <b className="text-foreground">{invoice.to}</b>
                        </div>
                    </div>
                </div>
                {invoice.memo && (
                    <div className="text-sm" data-testid="invoice-memo">
                        <span className="text-muted-foreground">For: </span>
                        {invoice.memo}
                    </div>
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
                    data-testid="invoice-problem"
                >
                    {problem}
                </p>
            )}

            {done === "paid" ? (
                <div className="space-y-3" data-testid="invoice-paid">
                    <p className="text-sm">
                        Paid. {invoice.to} may still need to accept it; until
                        then you can take it back from the token's screen.
                    </p>
                    <div className="flex flex-wrap gap-2.5">
                        {invoice.returnTo && (
                            <Button asChild className="rounded-xl">
                                <a
                                    href={invoiceReturn(
                                        invoice.returnTo,
                                        "paid",
                                    )}
                                    data-testid="invoice-back"
                                >
                                    Back to {invoice.to}
                                </a>
                            </Button>
                        )}
                        {tokenId !== undefined && (
                            <Button
                                asChild
                                variant="secondary"
                                className="rounded-xl"
                            >
                                <Link to={`/token/${tokenId}`}>
                                    See it in your wallet
                                </Link>
                            </Button>
                        )}
                    </div>
                </div>
            ) : (
                <div className="flex gap-2.5">
                    <Button
                        className="flex-1 rounded-xl bg-indigo-500 text-white hover:bg-indigo-500/90"
                        disabled={
                            searching ||
                            problem !== null ||
                            amount === null ||
                            tokenId === undefined ||
                            pay.isPending
                        }
                        onClick={() => {
                            if (tokenId === undefined || amount === null)
                                return;
                            pay.mutate([
                                tokenId,
                                invoice.to,
                                amount,
                                invoice.memo,
                                false,
                            ]);
                        }}
                    >
                        Pay {formatAmount(amount ?? invoice.amount)} {name}
                    </Button>
                    {invoice.returnTo && pay.isPending ? (
                        <Button
                            variant="secondary"
                            className="rounded-xl"
                            disabled
                        >
                            Decline
                        </Button>
                    ) : invoice.returnTo ? (
                        <Button
                            asChild
                            variant="secondary"
                            className="rounded-xl"
                        >
                            <a
                                href={invoiceReturn(
                                    invoice.returnTo,
                                    "declined",
                                )}
                                data-testid="invoice-decline"
                            >
                                Decline
                            </a>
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

            <p
                className="text-muted-foreground text-xs"
                data-testid="invoice-return"
            >
                {invoice.returnTo
                    ? `Afterwards you can go back to ${new URL(invoice.returnTo).host}, the site of the account you pay.`
                    : invoice.refusedReturn
                      ? `It asked to send you on to another address afterwards. That address is not the site of ${invoice.to}, so you will stay in your wallet.`
                      : "Afterwards you stay in your wallet."}
            </p>
        </FormScreen>
    );
};
