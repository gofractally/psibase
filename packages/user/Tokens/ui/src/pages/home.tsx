import { Link } from "react-router-dom";

import { Actions } from "@/components/actions";
import { Panel, PanelHeading } from "@/components/screen";
import { Banner, Summary, YourTokens } from "@/components/token-list";

import { useIsDesktop } from "@/hooks/use-is-desktop";
import { type KeptBalance, useIssuerKept } from "@/hooks/use-issuer-kept";
import { useTokenList } from "@/hooks/use-token-list";
import { useWallet } from "@/hooks/use-wallet";
import { formatAmount } from "@/lib/decimal";
import { firstShown } from "@/lib/token-list";
import { tokenName } from "@/lib/wallet";

import { Skeleton } from "@shared/shadcn/ui/skeleton";

import { TokenScreen } from "./token";

/**
 * BALANCES KEPT BY ITS ISSUER: tokens whose balances are in their
 * issuer's contract, not in the network's ledger. They are in none of
 * the wallet's lists; the ones the user opened on this device are shown
 * here, each with what the issuer's contract answers now.
 */
const IssuerKept = ({ kept }: { kept: KeptBalance[] }) =>
    kept.length === 0 ? null : (
        <Panel data-testid="issuer-kept">
            <PanelHeading>Balances kept by its issuer</PanelHeading>
            <ul>
                {kept.map(({ token, amount }) => (
                    <li key={token.id}>
                        <Link
                            to={`/token/${token.id}`}
                            data-testid="issuer-kept-row"
                            data-token={token.id}
                            className="hover:bg-muted/60 flex items-center justify-between gap-3 rounded-2xl px-3.5 py-2.5"
                        >
                            <div className="min-w-0">
                                <div className="font-semibold">
                                    {tokenName(token.id)}
                                </div>
                                <div className="text-muted-foreground text-xs">
                                    kept by {token.issuer}
                                </div>
                            </div>
                            <div className="font-semibold tabular-nums">
                                {amount === undefined
                                    ? "…"
                                    : formatAmount(amount)}
                            </div>
                        </Link>
                    </li>
                ))}
            </ul>
        </Panel>
    );

/**
 * The first screen answers "what do I have?": one row per token, and
 * anything waiting on a token shows on its row. The newest thing that
 * needs a decision is a banner; a token's own screen has the rest.
 *
 * On a wide window the list is always there, down the left (the layout
 * puts it there), so this place shows a token beside it: the first one,
 * until another is chosen.
 */
export const Home = () => {
    const { user, wallet } = useWallet();
    const desktop = useIsDesktop();
    // The user's tokens as the person arranged them: the client plugin's
    // answer.
    const list = useTokenList(user);
    const kept = useIssuerKept(user);

    if (desktop) {
        if (list.data === undefined) {
            return list.isError ? (
                <p className="text-muted-foreground p-7 text-sm">
                    Your tokens could not be listed.
                </p>
            ) : (
                <div className="space-y-4 p-5">
                    <Skeleton className="h-40 w-full" />
                    <Skeleton className="h-48 w-full" />
                </div>
            );
        }
        const first = firstShown(list.data);
        return first ? (
            <TokenScreen key={first.token.id} tokenId={first.token.id} />
        ) : (
            <div
                className="flex flex-1 flex-col px-2 pt-6"
                data-testid="empty-wallet"
            >
                <div className="px-5 pb-4">
                    <h1 className="text-2xl font-bold tracking-tight">
                        Your wallet is empty
                    </h1>
                    <p className="text-muted-foreground mt-1 max-w-md text-sm">
                        To receive tokens, give the sender your account name,{" "}
                        <span className="font-mono">{user}</span>, or send them
                        a request. To make your own, go to Issue.
                    </p>
                </div>
                <div className="max-w-md">
                    <Actions />
                </div>
            </div>
        );
    }

    return (
        <div className="flex flex-1 flex-col">
            <Summary wallet={wallet} user={user} />
            <Actions />
            <Banner wallet={wallet} user={user} />
            <Panel data-testid="your-tokens">
                <YourTokens
                    wallet={wallet}
                    user={user}
                    list={list.data}
                    failed={list.isError}
                />
            </Panel>
            <IssuerKept kept={kept} />
        </div>
    );
};
