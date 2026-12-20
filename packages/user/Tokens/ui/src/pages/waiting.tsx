import { Link, useParams } from "react-router-dom";

import {
    AwaitingAcceptance,
    WaitingForYou,
} from "@/components/pending-transfers";
import { Back } from "@/components/screen";

import { useWallet } from "@/hooks/use-wallet";
import { NO_TAG, tagOf } from "@/lib/addresses";

/**
 * THE PLACE OF ONE WAITING TRANSFER (lib/waiting-place.ts: /waiting/<its
 * number>), where a press on a notice of the wallet's badge goes.
 *
 * One transfer that waits, with what the person can do about it: the row
 * Activity shows for it, and that row's own buttons. OPENING THIS DOES
 * NOTHING: it reads the wallet the page already holds, asks nothing, and
 * only a press on a button gives a command.
 *
 * A transfer that is not in the wallet's list (accepted, declined or
 * cancelled since; a number nothing ever waited under) is said to be no
 * longer waiting, with the way to Activity, where what does wait is listed.
 */
export const WaitingPage = () => {
    const { id } = useParams();
    const { user, wallet } = useWallet();
    // (A number is one address: what `tagOf` does not read as a tag's
    // digits, a leading zero among it, names nothing.)
    const tag = tagOf(id);
    const there =
        tag !== undefined &&
        tag !== NO_TAG &&
        wallet.pending.some(
            (p) => p.tag === tag && (p.debitor === user || p.creditor === user),
        );
    return (
        <div className="flex flex-1 flex-col">
            <Back to="/history" label="Activity" />
            <div className="px-5 pb-3.5 pt-1.5 lg:px-7 lg:pt-6">
                <h1 className="text-3xl font-bold tracking-tight">
                    Waiting transfer
                </h1>
            </div>
            {there ? (
                <>
                    <WaitingForYou wallet={wallet} user={user} only={tag} />
                    <AwaitingAcceptance wallet={wallet} user={user} only={tag} />
                </>
            ) : (
                <section
                    className="space-y-2.5 px-5 pb-3 lg:px-7"
                    data-testid="waiting-gone"
                >
                    <p className="text-sm">
                        This transfer is no longer waiting. It may have been
                        accepted, declined or cancelled.
                    </p>
                    {wallet.morePending && (
                        <p className="text-muted-foreground text-xs">
                            More transfers are waiting than the wallet shows
                            at once: it may be among those.
                        </p>
                    )}
                    <Link
                        to="/history"
                        className="text-sm font-semibold hover:underline"
                    >
                        See what is waiting in Activity
                    </Link>
                </section>
            )}
        </div>
    );
};
