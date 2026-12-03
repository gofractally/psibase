import type { RowAction, WaitingRow } from "@/lib/plugin";
import type { Wallet } from "@/lib/schemas";

import { useRef, useState } from "react";

import { Waiting, keyOf } from "@/components/waiting-row";

import { stateOf, tokenName } from "@/lib/wallet";

import { tokens2, usePluginFunctionMutation } from "@shared/lib/plugins";
import { Button } from "@shared/shadcn/ui/button";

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
    const always = usePluginFunctionMutation(tokens2.settings.setTokenState, {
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
                That transfer is in your balance either way. With always accept,
                what you are sent of {name} later goes straight in, without
                asking. You can change this under the token's details.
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
 *
 * The rows are the plugin's. The WRITES are the legacy plugin's, as they
 * were, with what a row's action carries; and the offer made after a
 * first accept ("Always accept ... from now on?") is still this page's,
 * until these are the plugin's forms.
 */
export const WaitingForYou = ({
    waiting,
    wallet,
    tokenId,
}: {
    waiting: readonly WaitingRow[];
    /** For the offer only: whether a token is still asked about. */
    wallet: Wallet;
    tokenId?: number;
}) => {
    // Accepting a token for the first time is agreeing to its terms: the
    // plugin says so on the row. Those are the tokens about which the
    // user is asked, once accepted, whether to accept them from now on.
    const firstOf = useRef(new Set<number>());
    const [asked, setAsked] = useState<number[]>([]);
    // The wallet is not read again after these: the plugin's events do it.
    const accept = usePluginFunctionMutation(tokens2.transfer.accept, {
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
    const decline = usePluginFunctionMutation(tokens2.transfer.decline, {
        toast: {
            loading: "Declining",
            success: "Declined; it was sent back",
            error: "Could not decline",
        },
    });
    const busy = accept.isPending || decline.isPending;
    const mine = (id: number) => tokenId === undefined || id === tokenId;
    const incoming = waiting.filter(
        ({ transfer }) => transfer.incoming && mine(transfer.token_id),
    );
    // Asked only while it is still a question: not once the user accepts
    // or refuses the token some other way.
    const offers = asked.filter(
        (id) => mine(id) && stateOf(wallet, id) === "ask",
    );
    if (incoming.length === 0 && offers.length === 0) return null;

    const act = (row: WaitingRow, { draft }: RowAction) => {
        const { transfer, shown } = row;
        const args: [number, string, string, string] = [
            draft.token,
            draft.account,
            draft.tag,
            transfer.amount,
        ];
        if (draft.kind === "accept") {
            // The plugin said there is something to agree to.
            if (shown.detail) firstOf.current.add(draft.token);
            accept.mutate(args);
        } else if (draft.kind === "decline") decline.mutate(args);
    };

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
                    {incoming.map((row) => (
                        <Waiting
                            key={keyOf(row)}
                            row={row}
                            showToken={tokenId === undefined}
                            busy={busy}
                            onAction={(action) => act(row, action)}
                        />
                    ))}
                </div>
            )}
        </section>
    );
};

/** Transfers the user sent that the receiver has not accepted yet. */
export const AwaitingAcceptance = ({
    waiting,
    tokenId,
}: {
    waiting: readonly WaitingRow[];
    tokenId?: number;
}) => {
    const cancel = usePluginFunctionMutation(tokens2.transfer.cancel, {
        toast: {
            loading: "Cancelling",
            success: "Cancelled; it is back in your balance",
            error: "Could not cancel",
        },
    });
    const outgoing = waiting.filter(
        ({ transfer }) =>
            !transfer.incoming &&
            (tokenId === undefined || transfer.token_id === tokenId),
    );
    if (outgoing.length === 0) return null;

    return (
        <section
            className="space-y-2.5 px-3.5 pb-3"
            data-testid="awaiting-acceptance"
        >
            {outgoing.map((row) => (
                <Waiting
                    key={keyOf(row)}
                    row={row}
                    showToken={tokenId === undefined}
                    busy={cancel.isPending}
                    onAction={({ draft }) => {
                        if (draft.kind === "cancel")
                            cancel.mutate([
                                draft.token,
                                draft.account,
                                draft.tag,
                                row.transfer.amount,
                            ]);
                    }}
                />
            ))}
        </section>
    );
};
