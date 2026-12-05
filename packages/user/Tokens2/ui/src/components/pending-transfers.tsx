import type { PendingTransfer, Wallet } from "@/lib/schemas";

import { useRef, useState } from "react";
import { Link } from "react-router-dom";

import { useCommand } from "@/hooks/use-command";
import { commands } from "@/lib/commands";
import { formatAmount, isZero } from "@/lib/decimal";
import { balanceOf, stateOf, tokenName } from "@/lib/wallet";

import { Button } from "@shared/shadcn/ui/button";

/** One transfer that waits, with what can be done about it. */
const Waiting = ({
    transfer,
    showToken,
    children,
    note,
    line,
}: {
    transfer: PendingTransfer;
    /** Name the token: off on a token's own screen. */
    showToken: boolean;
    /** The sentence: who sent whom how much. */
    line: React.ReactNode;
    /** Said under the memo, where there is more to say. */
    note?: string;
    children: React.ReactNode;
}) => (
    <div
        className="bg-muted rounded-2xl px-3.5 py-3"
        data-testid="waiting"
        data-token={transfer.tokenId}
    >
        <div className="text-sm">
            {line}
            {showToken && (
                <>
                    {" "}
                    <Link
                        to={`/token/${transfer.tokenId}`}
                        className="font-semibold hover:underline"
                    >
                        {tokenName(transfer.tokenId)}
                    </Link>
                </>
            )}
        </div>
        {transfer.memo && (
            <div
                className="text-muted-foreground mt-0.5 text-xs"
                data-testid="pending-memo"
            >
                “{transfer.memo}”
            </div>
        )}
        {transfer.frozen ? (
            // Frozen by the token's issuer: neither of its two accounts
            // moves it until it is unfrozen, so nothing is offered.
            <div className="mt-1 text-xs" data-testid="pending-frozen">
                The token's issuer has frozen this transfer: it can be
                neither accepted nor sent back until it is unfrozen.
            </div>
        ) : (
            <>
                {note && <div className="mt-1 text-xs">{note}</div>}
                <div className="mt-2.5 flex flex-wrap gap-2">{children}</div>
            </>
        )}
    </div>
);

/**
 * Asked right after the user accepts, for the first time, a token they do
 * not accept automatically: whether to accept that token, and no other,
 * from now on. It stands where the transfer stood, in the page and not in
 * a corner of it. The transfer is already accepted: this only asks about
 * the future, with a plain way to say no. The same choice is on the
 * token's screen, under its details.
 */
const AlwaysAcceptOffer = ({
    tokenId,
    onDone,
}: {
    tokenId: number;
    onDone: () => void;
}) => {
    const name = tokenName(tokenId);
    const always = useCommand(commands.setTokenState, {
        toast: {
            loading: "Saving",
            success: `${name} is accepted automatically from now on`,
            error: "Could not save",
        },
        onSuccess: onDone,
    });
    return (
        <div
            className="border-primary/40 rounded-2xl border px-3.5 py-3"
            data-testid="always-accept-offer"
            data-token={tokenId}
        >
            <div className="text-sm font-semibold">
                Accepted. Always accept {name} from now on?
            </div>
            <div className="text-muted-foreground mt-0.5 text-xs">
                That transfer is in your balance either way. With always
                accept, what you are sent of {name} later goes straight in,
                without asking. You can change this under the token's
                details.
            </div>
            <div className="mt-2.5 flex flex-wrap gap-2">
                <Button
                    size="sm"
                    className="rounded-xl bg-indigo-500 text-white hover:bg-indigo-500/90"
                    disabled={always.isPending}
                    onClick={() => always.mutate([tokenId, "accept"])}
                >
                    Always accept {name}
                </Button>
                <Button
                    size="sm"
                    variant="secondary"
                    className="rounded-xl"
                    disabled={always.isPending}
                    onClick={onDone}
                >
                    Just this once
                </Button>
            </div>
        </div>
    );
};

/**
 * Transfers others sent that wait for the user: accept or decline. Of one
 * token, on that token's screen; of every token, on Activity.
 */
export const WaitingForYou = ({
    wallet,
    user,
    tokenId,
}: {
    wallet: Wallet;
    user: string;
    tokenId?: number;
}) => {
    // Accepting a token for the first time is agreeing to its terms. The
    // ledger keeps no record of a first time, so the wallet says so for a
    // token the user holds none of and has said nothing about.
    const firstOf = useRef(new Set<number>());
    // The tokens just accepted for the first time, about which the user
    // is asked whether to accept them from now on.
    const [asked, setAsked] = useState<number[]>([]);
    const isFirst = (id: number) => {
        const have = balanceOf(wallet, id);
        return (
            stateOf(wallet, id) === "ask" &&
            (have === undefined || isZero(have))
        );
    };
    // The wallet is not refetched after these: the events update it.
    const accept = useCommand(commands.accept, {
        toast: {
            loading: "Accepting",
            success: "Accepted",
            error: "Could not accept",
        },
        onSuccess: (_, [id]) => {
            if (firstOf.current.delete(id)) {
                setAsked((old) => (old.includes(id) ? old : [...old, id]));
            }
        },
    });
    const decline = useCommand(commands.decline, {
        toast: {
            loading: "Declining",
            success: "Declined; it was sent back",
            error: "Could not decline",
        },
    });
    const busy = accept.isPending || decline.isPending;
    const mine = (id: number) => tokenId === undefined || id === tokenId;
    const incoming = wallet.pending.filter(
        (p) => p.debitor === user && mine(p.tokenId),
    );
    // Asked only while it is still a question: not once the user accepts
    // or refuses the token some other way.
    const offers = asked.filter(
        (id) => mine(id) && stateOf(wallet, id) === "ask",
    );
    if (incoming.length === 0 && offers.length === 0) return null;

    return (
        <section className="space-y-2.5 px-3.5 pb-3">
            {offers.map((id) => (
                <AlwaysAcceptOffer
                    key={id}
                    tokenId={id}
                    onDone={() =>
                        setAsked((old) => old.filter((t) => t !== id))
                    }
                />
            ))}
            {incoming.length > 0 && (
                <div className="space-y-2.5" data-testid="waiting-for-you">
                    {incoming.map((p) => {
                        const first = isFirst(p.tokenId);
                        return (
                            <Waiting
                                key={p.tag}
                                transfer={p}
                                showToken={tokenId === undefined}
                                line={
                                    <>
                                        <b>{p.creditor}</b> sent you{" "}
                                        <b className="tabular-nums">
                                            {formatAmount(p.amount)}
                                        </b>
                                    </>
                                }
                                note={
                                    first
                                        ? "You hold none of this token: accepting it is agreeing to its terms."
                                        : undefined
                                }
                            >
                                <Button
                                    size="sm"
                                    className="rounded-xl bg-indigo-500 text-white hover:bg-indigo-500/90"
                                    disabled={busy}
                                    onClick={() => {
                                        if (first)
                                            firstOf.current.add(p.tokenId);
                                        accept.mutate([
                                            p.tokenId,
                                            p.creditor,
                                            p.tag,
                                            p.amount,
                                        ]);
                                    }}
                                >
                                    {first ? "Agree and accept" : "Accept"}
                                </Button>
                                <Button
                                    size="sm"
                                    variant="secondary"
                                    className="rounded-xl"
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
                            </Waiting>
                        );
                    })}
                </div>
            )}
        </section>
    );
};

/** Transfers the user sent that the receiver has not accepted yet. */
export const AwaitingAcceptance = ({
    wallet,
    user,
    tokenId,
}: {
    wallet: Wallet;
    user: string;
    tokenId?: number;
}) => {
    const cancel = useCommand(commands.cancel, {
        toast: {
            loading: "Cancelling",
            success: "Cancelled; it is back in your balance",
            error: "Could not cancel",
        },
    });
    const outgoing = wallet.pending.filter(
        (p) =>
            p.creditor === user &&
            (tokenId === undefined || p.tokenId === tokenId),
    );
    if (outgoing.length === 0) return null;

    return (
        <section
            className="space-y-2.5 px-3.5 pb-3"
            data-testid="awaiting-acceptance"
        >
            {outgoing.map((p) => (
                <Waiting
                    key={p.tag}
                    transfer={p}
                    showToken={tokenId === undefined}
                    line={
                        <>
                            You sent <b>{p.debitor}</b>{" "}
                            <b className="tabular-nums">
                                {formatAmount(p.amount)}
                            </b>
                        </>
                    }
                    note={`Waiting for ${p.debitor} to accept. Until they do, you can take it back.`}
                >
                    <Button
                        size="sm"
                        variant="secondary"
                        className="rounded-xl"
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
                </Waiting>
            ))}
        </section>
    );
};
