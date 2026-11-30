import type { PendingTransfer, Wallet } from "@/lib/schemas";

import { useRef, useState } from "react";
import { Link } from "react-router-dom";

import { formatAmount } from "@/lib/decimal";
import { isZero } from "@/lib/decimal";
import { balanceOf, stateOf, tokenName, tokenOf } from "@/lib/wallet";

import { tokens2, usePluginFunctionMutation } from "@shared/lib/plugins";
import { Button } from "@shared/shadcn/ui/button";
import {
    Card,
    CardContent,
    CardDescription,
    CardHeader,
    CardTitle,
} from "@shared/shadcn/ui/card";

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
            {transfer.memo && (
                <div className="text-sm" data-testid="pending-memo">
                    “{transfer.memo}”
                </div>
            )}
        </div>
        <div className="flex gap-2">{children}</div>
    </li>
);

/**
 * Asked right after the user accepts, for the first time, a token they do
 * not accept automatically: whether to accept that token, and no other,
 * from now on. It stands where the transfer stood, in the page and not in
 * a corner of it. The transfer is already accepted: this only asks about
 * the future, with a plain way to say no. The same choice is on the
 * token's page.
 */
const AlwaysAcceptOffer = ({
    tokenId,
    onDone,
}: {
    tokenId: number;
    onDone: () => void;
}) => {
    const name = tokenName(tokenId);
    const always = usePluginFunctionMutation(tokens2.settings.setTokenState, {
        toast: {
            loading: "Saving",
            success: `${name} is accepted automatically from now on`,
            error: "Could not save",
        },
        onSuccess: onDone,
    });
    return (
        <Card
            className="border-primary/40"
            data-testid="always-accept-offer"
            data-token={tokenId}
        >
            <CardHeader>
                <CardTitle>Accepted. Always accept {name} from now on?</CardTitle>
                <CardDescription>
                    That transfer is in your balance either way. With always
                    accept, what you are sent of {name} later goes straight
                    in, without asking. You can change this on the token's
                    page.
                </CardDescription>
            </CardHeader>
            <CardContent className="flex flex-wrap gap-2">
                <Button
                    size="sm"
                    disabled={always.isPending}
                    onClick={() => always.mutate([tokenId, "accept"])}
                >
                    Always accept {name}
                </Button>
                <Button
                    size="sm"
                    variant="outline"
                    disabled={always.isPending}
                    onClick={onDone}
                >
                    Just this once
                </Button>
            </CardContent>
        </Card>
    );
};

/** Transfers others sent that wait for the user: accept or decline. */
export const WaitingForYou = ({
    wallet,
    user,
}: {
    wallet: Wallet;
    user: string;
}) => {
    // Accepting a token for the first time is agreeing to its terms. The
    // ledger keeps no record of a first time, so the wallet says so for a
    // token the user holds none of and has said nothing about.
    const firstOf = useRef(new Set<number>());
    // The tokens just accepted for the first time, about which the user
    // is asked whether to accept them from now on.
    const [asked, setAsked] = useState<number[]>([]);
    const isFirst = (tokenId: number) => {
        const have = balanceOf(wallet, tokenId);
        return (
            stateOf(wallet, tokenId) === "ask" &&
            (have === undefined || isZero(have))
        );
    };
    // The wallet is not refetched after these: the events update it.
    const accept = usePluginFunctionMutation(tokens2.transfer.accept, {
        toast: {
            loading: "Accepting",
            success: "Accepted",
            error: "Could not accept",
        },
        onSuccess: (_, [tokenId]) => {
            if (firstOf.current.delete(tokenId)) {
                setAsked((old) =>
                    old.includes(tokenId) ? old : [...old, tokenId],
                );
            }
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
    // Asked only while it is still a question: not once the user accepts
    // or refuses the token some other way.
    const offers = asked
        .filter((tokenId) => stateOf(wallet, tokenId) === "ask")
        .map((tokenId) => (
            <AlwaysAcceptOffer
                key={tokenId}
                tokenId={tokenId}
                onDone={() =>
                    setAsked((old) => old.filter((id) => id !== tokenId))
                }
            />
        ));
    if (incoming.length === 0) return offers.length ? <>{offers}</> : null;

    return (
        <>
        {offers}
        <Card className="border-primary/40">
            <CardHeader>
                <CardTitle>Waiting for you</CardTitle>
                <CardDescription>
                    These were sent to you. Each is yours once you accept it,
                    whole; declining sends it back.
                </CardDescription>
            </CardHeader>
            <CardContent>
                <ul className="divide-y">
                    {incoming.map((p) => (
                        <Row
                            key={p.tag}
                            wallet={wallet}
                            transfer={p}
                            text={
                                isFirst(p.tokenId)
                                    ? `From ${p.creditor}. You hold none of this token: accepting it is agreeing to its terms.`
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
                                        p.tag,
                                        p.amount,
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
                                    decline.mutate([
                                        p.tokenId,
                                        p.creditor,
                                        p.tag,
                                        p.amount,
                                    ])
                                }
                            >
                                Decline
                            </Button>
                        </Row>
                    ))}
                </ul>
            </CardContent>
        </Card>
        </>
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
                            key={p.tag}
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
                                        p.tag,
                                        p.amount,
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
