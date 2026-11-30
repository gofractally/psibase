import type { PendingTransfer, Wallet } from "@/lib/schemas";

import { useRef } from "react";
import { Link } from "react-router-dom";

import { formatAmount } from "@/lib/decimal";
import { tokenName, tokenOf } from "@/lib/wallet";

import {
    callPluginFunction,
    tokens2,
    usePluginFunctionMutation,
} from "@shared/lib/plugins";
import { Button } from "@shared/shadcn/ui/button";
import {
    Card,
    CardContent,
    CardDescription,
    CardHeader,
    CardTitle,
} from "@shared/shadcn/ui/card";
import { toast } from "@shared/shadcn/ui/sonner";

import { TokenIcon } from "./token-icon";

const Row = ({
    wallet,
    transfer,
    text,
    wrap = false,
    children,
}: {
    wallet: Wallet;
    transfer: PendingTransfer;
    text: string;
    /** The text is a sentence to be read whole, not a line to cut short. */
    wrap?: boolean;
    children: React.ReactNode;
}) => (
    <li className="flex flex-wrap items-center gap-3 py-3">
        <TokenIcon
            tokenId={transfer.tokenId}
            iconHash={tokenOf(wallet, transfer.tokenId)?.iconHash}
        />
        <div className="min-w-0 flex-1">
            <div className="font-medium tabular-nums">
                {formatAmount(transfer.amount)}{" "}
                <Link
                    to={`/token/${transfer.tokenId}`}
                    className="text-muted-foreground font-normal hover:underline"
                >
                    {tokenName(transfer.tokenId)}
                </Link>
            </div>
            <div
                className={`text-muted-foreground text-sm ${wrap ? "" : "truncate"}`}
            >
                {text}
            </div>
        </div>
        <div className="flex gap-2">{children}</div>
    </li>
);

/**
 * Offered once, right after the user accepts a token for the first time:
 * to accept that token, and no other, automatically from now on. The same
 * switch is on the token's page.
 */
const offerAlways = (tokenId: number) => {
    const name = tokenName(tokenId);
    // The transfer is already accepted: this only asks about the future,
    // and says so, with a plain way to say no.
    toast(`Accepted, and you have agreed to ${name}'s terms. Always accept it from now on?`, {
        description:
            "This transfer is in your balance either way. Without always accept, you accept each later payment yourself, which says nothing more about the terms. You can change this on the token's page.",
        duration: 30000,
        cancel: { label: "Just this once", onClick: () => undefined },
        action: {
            label: `Always accept ${name}`,
            onClick: () =>
                void toast.promise(
                    callPluginFunction(tokens2.settings.setTokenAutoAccept, [
                        tokenId,
                        true,
                    ]),
                    {
                        loading: "Saving",
                        success: `${name} is accepted automatically from now on`,
                        error: "Could not save",
                    },
                ),
        },
    });
};

/** Transfers others sent that wait for the user: accept or decline. */
export const WaitingForYou = ({
    wallet,
    user,
}: {
    wallet: Wallet;
    user: string;
}) => {
    // The tokens being accepted whose terms the user has not agreed to:
    // accepting one of these for the first time is the agreement. Every
    // later acceptance only accepts that payment.
    const firstOf = useRef(new Set<number>());
    const isFirst = (tokenId: number) => !wallet.agreed.includes(tokenId);
    // The wallet is not refetched after these: the events update it.
    const accept = usePluginFunctionMutation(tokens2.transfer.accept, {
        toast: {
            loading: "Accepting",
            success: "Accepted",
            error: "Could not accept",
        },
        onSuccess: (_, [tokenId]) => {
            if (firstOf.current.delete(tokenId)) offerAlways(tokenId);
        },
    });
    const decline = usePluginFunctionMutation(tokens2.transfer.decline, {
        toast: {
            loading: "Declining",
            success: "Declined; it was sent back",
            error: "Could not decline",
        },
    });
    const busy = accept.isPending || decline.isPending;
    const incoming = wallet.pending.filter((p) => p.debitor === user);
    if (incoming.length === 0) return null;

    return (
        <Card className="border-primary/40">
            <CardHeader>
                <CardTitle>Waiting for you</CardTitle>
                <CardDescription>
                    These were sent to you. They are yours once you accept;
                    declining sends them back.
                </CardDescription>
            </CardHeader>
            <CardContent>
                <ul className="divide-y">
                    {incoming.map((p) => (
                        <Row
                            key={`${p.creditor}/${p.tokenId}`}
                            wallet={wallet}
                            transfer={p}
                            text={
                                isFirst(p.tokenId)
                                    ? `From ${p.creditor}. You have not accepted this token before: accepting it is agreeing to its terms.`
                                    : `From ${p.creditor}`
                            }
                            wrap={isFirst(p.tokenId)}
                        >
                            <Button
                                size="sm"
                                disabled={busy}
                                onClick={() => {
                                    if (isFirst(p.tokenId))
                                        firstOf.current.add(p.tokenId);
                                    accept.mutate([
                                        p.tokenId,
                                        p.creditor,
                                        p.amount,
                                        "",
                                    ]);
                                }}
                            >
                                {isFirst(p.tokenId) ? "Agree and accept" : "Accept"}
                            </Button>
                            <Button
                                size="sm"
                                variant="outline"
                                disabled={busy}
                                onClick={() =>
                                    decline.mutate([p.tokenId, p.creditor, ""])
                                }
                            >
                                Decline
                            </Button>
                        </Row>
                    ))}
                </ul>
            </CardContent>
        </Card>
    );
};

/** Transfers the user sent that the receiver has not accepted yet. */
export const AwaitingAcceptance = ({
    wallet,
    user,
}: {
    wallet: Wallet;
    user: string;
}) => {
    const cancel = usePluginFunctionMutation(tokens2.transfer.cancel, {
        toast: {
            loading: "Cancelling",
            success: "Cancelled; it is back in your balance",
            error: "Could not cancel",
        },
    });
    const outgoing = wallet.pending.filter((p) => p.creditor === user);
    if (outgoing.length === 0) return null;

    return (
        <Card>
            <CardHeader>
                <CardTitle>Awaiting acceptance</CardTitle>
                <CardDescription>
                    You sent these and the receiver has not accepted them yet.
                    You can take them back until they do.
                </CardDescription>
            </CardHeader>
            <CardContent>
                <ul className="divide-y">
                    {outgoing.map((p) => (
                        <Row
                            key={`${p.debitor}/${p.tokenId}`}
                            wallet={wallet}
                            transfer={p}
                            text={`To ${p.debitor}`}
                        >
                            <Button
                                size="sm"
                                variant="outline"
                                disabled={cancel.isPending}
                                onClick={() =>
                                    cancel.mutate([
                                        p.tokenId,
                                        p.debitor,
                                        p.amount,
                                        "",
                                    ])
                                }
                            >
                                Cancel
                            </Button>
                        </Row>
                    ))}
                </ul>
            </CardContent>
        </Card>
    );
};
