import { Info } from "lucide-react";
import { useState } from "react";
import { Link, Navigate, useParams } from "react-router-dom";

import { AcceptToken, IssuerTerms } from "@/components/accept-token";
import { Actions } from "@/components/actions";
import { ActivityList } from "@/components/activity-list";
import { AmountDialog } from "@/components/amount-dialog";
import { HeldForYou } from "@/components/held";
import {
    AwaitingAcceptance,
    WaitingForYou,
} from "@/components/pending-transfers";
import { Back, Panel } from "@/components/screen";
import { TokenFacts } from "@/components/token-facts";
import { TokenFigures } from "@/components/token-figures";
import { TokenIcon } from "@/components/token-icon";

import { useAcceptance } from "@/hooks/use-acceptance";
import { useCommand } from "@/hooks/use-command";
import { useIsDesktop } from "@/hooks/use-is-desktop";
import { useFoundToken, useToken } from "@/hooks/use-tokens";
import { useWallet } from "@/hooks/use-wallet";
import { commands } from "@/lib/commands";
import { formatAmount, isZero } from "@/lib/decimal";
import { type TokenInfo } from "@/lib/schemas";
import {
    acceptedIn,
    balanceOf,
    stateOf,
    tokenName,
    tokenOf,
    zeroOf,
} from "@/lib/wallet";

import { Button } from "@shared/shadcn/ui/button";
import { Label } from "@shared/shadcn/ui/label";
import { Skeleton } from "@shared/shadcn/ui/skeleton";
import { Switch } from "@shared/shadcn/ui/switch";

const NoSuchToken = ({ failed }: { failed: boolean }) => (
    <div className="flex flex-1 flex-col">
        <Back />
        <div className="space-y-4 px-5 pt-6 text-center">
            <p className="font-semibold">
                {failed
                    ? "This token could not be loaded"
                    : "There is no such token"}
            </p>
            <Button asChild variant="outline" className="rounded-xl">
                <Link to="/">Back to your tokens</Link>
            </Button>
        </div>
    </div>
);

const Loading = () => (
    <div className="space-y-4 p-5">
        <Skeleton className="h-40 w-full" />
        <Skeleton className="h-48 w-full" />
    </div>
);

/**
 * /token/<number>, or /token/<symbol>, which goes on to the number: a
 * token's number never changes, and its symbol can.
 */
export const TokenPage = () => {
    const { id = "" } = useParams();
    const bySymbol = /^[A-Za-z]{3,7}$/.test(id);
    const found = useFoundToken(bySymbol ? id : "");
    if (!bySymbol) {
        // A screen of its own for each token: what was opened on one
        // (its details) is not open on the next.
        return (
            <TokenScreen
                key={id}
                tokenId={/^[1-9]\d{0,9}$/.test(id) ? Number(id) : undefined}
            />
        );
    }
    if (found.data) {
        return <Navigate to={`/token/${found.data.id}`} replace />;
    }
    if (found.isPending) return <Loading />;
    return <NoSuchToken failed={found.isError} />;
};

/**
 * What sits behind the ⓘ: what happens to this token when it is sent to
 * the user, the token's public details, and burning.
 */
const Details = ({
    token,
    balance,
    accepted,
}: {
    token: TokenInfo;
    balance: string | undefined;
    /** The user has accepted the token: only then has it a setting for it. */
    accepted: boolean;
}) => {
    const { wallet } = useWallet();
    const [burnOpen, setBurnOpen] = useState(false);
    const tokenId = token.id;
    const name = tokenName(tokenId);
    // It waits to be accepted (the default), it lands, or it is refused.
    // Said for this token alone: there is no setting for all tokens.
    const state = stateOf(wallet, tokenId);
    const hasBalance = balance !== undefined && !isZero(balance);
    const forOthers = wallet.balances.find(
        (b) => b.tokenId === tokenId,
    )?.heldForOthers;

    const setTokenState = useCommand(commands.setTokenState, {
        toast: {
            loading: "Saving",
            success: "Saved",
            error: "Could not save",
        },
    });
    const burn = useCommand(commands.burn, {
        toast: {
            loading: "Burning",
            success: "Burned",
            error: "Could not burn",
        },
        onSuccess: () => setBurnOpen(false),
    });

    return (
        <div
            className="bg-muted/50 mx-3.5 mb-3 space-y-5 rounded-2xl px-4 py-4"
            data-testid="token-details"
        >
            <div className="space-y-3">
                {!accepted && (
                    <p className="text-sm" data-testid="settings-need-acceptance">
                        You have not accepted {name}, so what you are sent
                        of it waits, held by its sender. The two choices
                        below are for a token you have accepted.
                    </p>
                )}
                <div className="flex items-start justify-between gap-4">
                    <div className="space-y-1">
                        <Label htmlFor="token-auto-accept">
                            Take payments of this token in automatically
                        </Label>
                        <p className="text-muted-foreground text-sm">
                            {state === "accept"
                                ? `What people send you of ${name} goes straight into your balance.`
                                : state === "reject"
                                  ? `Nobody can send you ${name}.`
                                  : `What people send you of ${name} waits until you accept or decline it.`}{" "}
                            This is chosen for each token by itself.
                        </p>
                    </div>
                    <Switch
                        id="token-auto-accept"
                        checked={state === "accept"}
                        disabled={!accepted || setTokenState.isPending}
                        onCheckedChange={(on) =>
                            setTokenState.mutate([
                                tokenId,
                                on ? "accept" : "ask",
                            ])
                        }
                    />
                </div>
                <div className="flex items-start justify-between gap-4">
                    <div className="space-y-1">
                        <Label htmlFor="token-reject">Refuse this token</Label>
                        <p className="text-muted-foreground text-sm">
                            A transfer of {name} to you fails, so that it never
                            waits for you either. What you hold of it, and what
                            already waits, is not touched.
                        </p>
                    </div>
                    <Switch
                        id="token-reject"
                        checked={state === "reject"}
                        disabled={!accepted || setTokenState.isPending}
                        onCheckedChange={(on) =>
                            setTokenState.mutate([
                                tokenId,
                                on ? "reject" : "ask",
                            ])
                        }
                    />
                </div>
            </div>

            <div>
                <div className="text-sm font-semibold">About {name}</div>
                <p className="text-muted-foreground mb-1 text-xs">
                    Token #{tokenId}. Anyone can see these details.
                </p>
                <TokenFacts token={token} />
            </div>

            {/* For a token not accepted yet the same is in the panel
                that offers its acceptance. */}
            {accepted && (
                <div>
                    <div className="mb-1 text-sm font-semibold">
                        The issuer
                    </div>
                    <IssuerTerms token={token} rights={false} />
                </div>
            )}

            {forOthers && !isZero(forOthers) && (
                <p
                    className="text-muted-foreground text-sm"
                    data-testid="holding-for-others"
                >
                    Beside your balance, this account holds{" "}
                    <span className="tabular-nums">
                        {formatAmount(forOthers)}
                    </span>{" "}
                    for others: what you sent that is not yet accepted, and
                    anything it holds in trust.
                </p>
            )}

            <Button
                variant="ghost"
                size="sm"
                className="text-destructive hover:text-destructive rounded-xl"
                disabled={!hasBalance}
                onClick={() => setBurnOpen(true)}
            >
                Burn some
            </Button>
            <AmountDialog
                open={burnOpen}
                onOpenChange={setBurnOpen}
                title={`Burn ${name}`}
                description="Burning destroys tokens from your balance. Nobody gets them and it cannot be undone."
                precision={token.precision}
                max={balance}
                askMemo
                confirmLabel="Burn for good"
                destructive
                pending={burn.isPending}
                onSubmit={({ amount, memo }) =>
                    burn.mutate([tokenId, amount, memo])
                }
            />
        </div>
    );
};

/**
 * A token: its balance, the same three actions for this token, what is
 * waiting, what is held, then this token's history by day. Its details
 * and what happens when it is sent to the user sit behind the ⓘ.
 *
 * On a phone it is a screen of its own; on a wide window it is the pane
 * beside the token list, with its head laid out across.
 */
export const TokenScreen = ({ tokenId }: { tokenId: number | undefined }) => {
    const { user, wallet } = useWallet();
    const [open, setOpen] = useState(false);
    const desktop = useIsDesktop();

    // A token the wallet mentions is kept current with the wallet. Any
    // other is read once: its details are public.
    const held = tokenId === undefined ? undefined : tokenOf(wallet, tokenId);
    const lookup = useToken(tokenId, held === undefined);
    const token = held ?? lookup.data ?? undefined;
    // Whether the user has accepted the token: the live wallet says so
    // for the balances it holds; where it has no balance of the token the
    // chain is asked (which also says whether the issuer rejected the
    // account, and covers a wallet of more balances than it holds).
    const live = tokenId !== undefined && acceptedIn(wallet, tokenId);
    const standing = useAcceptance(
        user,
        tokenId ?? 0,
        tokenId !== undefined && !live && user !== "",
    );
    const accepted = live || standing.data?.accepted === true;

    if (tokenId === undefined || (!token && !lookup.isPending)) {
        return <NoSuchToken failed={lookup.isError} />;
    }
    if (!token) return <Loading />;

    const balance = balanceOf(wallet, tokenId);
    const name = tokenName(tokenId);
    const waitsForMe = wallet.pending.some(
        (p) => p.tokenId === tokenId && p.debitor === user,
    );
    const heldForMe = wallet.heldForMe.some((h) => h.tokenId === tokenId);

    return (
        <div className="flex flex-1 flex-col">
            <Back />
            <div className="lg:flex lg:items-center lg:gap-4 lg:px-2 lg:pt-5">
                <div className="px-5 pb-4 pt-2 text-center lg:flex lg:min-w-0 lg:flex-1 lg:items-center lg:gap-4 lg:pb-3.5 lg:text-left">
                    <TokenIcon
                        tokenId={tokenId}
                        iconHash={token.iconHash}
                        className="mx-auto mb-2.5 size-16 text-2xl lg:mx-0 lg:mb-0 lg:shrink-0"
                    />
                    <div className="min-w-0">
                        <div className="text-muted-foreground flex flex-wrap items-center justify-center gap-x-1.5 text-[13px] lg:justify-start">
                            <span data-testid="token-title">{name}</span>
                            {token.symbol && (
                                <span className="whitespace-nowrap">
                                    · Token #{tokenId}
                                </span>
                            )}
                            <button
                                type="button"
                                aria-label="Details and settings"
                                aria-expanded={open}
                                onClick={() => setOpen((was) => !was)}
                                className="hover:text-foreground rounded-full"
                            >
                                <Info className="size-4" />
                            </button>
                        </div>
                        <div
                            className="my-1 truncate text-3xl font-bold tabular-nums tracking-tight"
                            data-testid="token-balance"
                        >
                            {formatAmount(balance ?? zeroOf(token))}
                        </div>
                    </div>
                </div>
                <div className="lg:w-80 lg:shrink-0">
                    <Actions tokenId={tokenId} />
                </div>
            </div>
            {desktop && (
                <TokenFigures
                    wallet={wallet}
                    user={user}
                    token={token}
                    onChange={() => setOpen(true)}
                />
            )}
            {open && (
                <Details token={token} balance={balance} accepted={accepted} />
            )}
            {/* The step before anything of this token can be claimed:
                shown where something waits or is held for the user, and
                with the details (a token can be accepted in advance). */}
            {!accepted && (waitsForMe || heldForMe || open) && (
                <AcceptToken user={user} token={token} waiting={waitsForMe} />
            )}
            <WaitingForYou
                wallet={wallet}
                user={user}
                tokenId={tokenId}
                refused={!accepted && (standing.data?.refused ?? false)}
            />
            <AwaitingAcceptance wallet={wallet} user={user} tokenId={tokenId} />
            <HeldForYou wallet={wallet} tokenId={tokenId} />
            {/* Every address of this token the account is a party of:
                what is held for it and by whom, what it holds for
                others, its fuel, with what each one's terms allow. */}
            <div className="px-5 pb-3 text-[13px]">
                <Link
                    to={`/token/${tokenId}/addresses`}
                    className="underline underline-offset-2"
                    data-testid="addresses-link"
                >
                    Addresses: what is held for you and by you
                </Link>
            </div>
            <Panel>
                <ActivityList user={user} wallet={wallet} tokenId={tokenId} />
            </Panel>
        </div>
    );
};
