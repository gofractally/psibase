import type { Draft, GroupRow } from "@/lib/groups";

import { Info } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { Link, Navigate, useParams, useSearchParams } from "react-router-dom";

import { AcceptToken, IssuerTerms } from "@/components/accept-token";
import { Actions } from "@/components/actions";
import { ActivityList } from "@/components/activity-list";
import { AddressHistory } from "@/components/address-history";
import { AmountDialog } from "@/components/amount-dialog";
import { HeroCoin } from "@/components/coin";
import {
    BalanceGroups,
    GroupNotes,
    GroupTitle,
} from "@/components/balance-groups";
import { AlwaysAcceptOffer } from "@/components/pending-transfers";
import { AcceptAll } from "@/components/accept-all";
import { RowActionDialog } from "@/components/row-action-dialog";
import { TokenHeading } from "@/components/own-name";
import { Back, Panel } from "@/components/screen";
import { SetUpEscrow } from "@/components/set-up-escrow";
import { TokenFacts } from "@/components/token-facts";

import { useAcceptance } from "@/hooks/use-acceptance";
import { useCommand } from "@/hooks/use-command";
import { useGroups } from "@/hooks/use-groups";
import { rememberKept } from "@/hooks/use-issuer-kept";
import { useRowActions } from "@/hooks/use-row-actions";
import { useFoundToken, useToken } from "@/hooks/use-tokens";
import { useWallet } from "@/hooks/use-wallet";
import { type AddressArg, commands } from "@/lib/commands";
import { isZero } from "@/lib/decimal";
import { rowsOf } from "@/lib/groups";
import { balancesKeptByIssuer, cancellation } from "@/lib/issuer";
import { type TokenInfo } from "@/lib/schemas";
import {
    acceptedIn,
    iconShownFor,
    notIssuersToken,
    stateOf,
    tokenCalled,
    tokenName,
    tokenOf,
} from "@/lib/wallet";

import { Button } from "@shared/shadcn/ui/button";
import { Label } from "@shared/shadcn/ui/label";
import { Skeleton } from "@shared/shadcn/ui/skeleton";
import { Switch } from "@shared/shadcn/ui/switch";

const NoSuchToken = ({
    failed,
    why,
}: {
    failed: boolean;
    /** The plugin's own sentence, where it refused what the address names. */
    why?: string | null;
}) => (
    <div className="flex flex-1 flex-col">
        <Back />
        <div className="space-y-4 px-5 pt-6 text-center">
            <p className="font-semibold" data-testid="no-such-token">
                {why ??
                    (failed
                        ? "This token could not be loaded"
                        : "There is no such token")}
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
 * A CANCELLED TOKEN: nothing of it moves again, and what is stored of it
 * is to be removed. The only thing offered is the removal, to whoever may
 * make it (the issuer at once, anyone from the deadline): of the rows of
 * this token the wallet holds for the user, at most 32 at a time. Whoever
 * removes is refunded the storage freed.
 */
const CancelledToken = ({
    token,
    user,
    rows,
    children,
}: {
    token: TokenInfo;
    user: string;
    rows: AddressArg[];
    /** What the wallet's plugin says of the cancelled token. */
    children?: React.ReactNode;
}) => {
    const state = cancellation(token, user);
    const sweep = useCommand(commands.sweep, {
        toast: {
            loading: "Removing",
            success: "Removed",
            error: "Could not remove",
        },
    });
    const batch = rows.slice(0, 32);
    return (
        <section
            className="border-destructive/40 mx-3.5 mb-3 space-y-2 rounded-2xl border px-4 py-4"
            data-testid="token-cancelled"
            data-can-remove={state.canRemove}
        >
            {/* That it is cancelled, by whom, and what that means: the
                plugin's sentence, the same in the terminal view. */}
            <div className="text-sm font-semibold">{children}</div>
            <p className="text-muted-foreground text-sm">
                {state.canRemove
                    ? "You can remove what is stored of it here; the storage freed is refunded to you."
                    : `Until ${new Date(state.deadline * 1000).toLocaleString()} only the issuer removes what is stored of it; after that anyone may.`}
            </p>
            {state.canRemove && batch.length > 0 && (
                <Button
                    size="sm"
                    variant="outline"
                    className="rounded-xl"
                    disabled={sweep.isPending}
                    data-testid="remove-cancelled"
                    onClick={() => sweep.mutate([token.id, batch, [], false])}
                >
                    Remove
                </Button>
            )}
        </section>
    );
};

/**
 * /token/<number>, or /token?token=<what the token is called> ("psi",
 * "alice.gold", "alice.#7"), which goes on to the number: the address
 * of a token's screen is its number, which never changes.
 *
 * WHAT A TOKEN IS CALLED IS NEVER IN THE PATH: a label has a dot wherever
 * it is `issuer.name`, and the site answers a path whose last name has a
 * dot as a file's ("Not found"), so `/token/alice.gold` could not be
 * opened as a document. It is read from the query, as `/send` reads it.
 */
export const TokenPage = () => {
    const { id = "" } = useParams();
    const [query] = useSearchParams();
    const called = tokenCalled(id, query.get("token") ?? "");
    const byName = called !== "";
    const found = useFoundToken(called);
    if (!byName) {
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
    return (
        <NoSuchToken
            failed={found.isError}
            why={found.isError ? notIssuersToken(found.error) : null}
        />
    );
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
                    Anyone can see these details.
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
 * A token: its name, the three things a person does with it, and ITS
 * BALANCES IN THREE GROUPS (gofractally/psibase#2404): what is the user's
 * own, what others hold for the user (with who the trustee is), what the
 * user holds for others (with who the beneficiary is). Each row is one
 * address of the token; its name, its figure and what its terms let this
 * user do are the wallet's client plugin's answer (`groups`), the same
 * the terminal view draws. Then this token's history by day. Its details
 * and what happens when it is sent to the user sit behind the ⓘ.
 *
 * On a phone it is a screen of its own; on a wide window it is the pane
 * beside the token list, with its head laid out across.
 */
export const TokenScreen = ({ tokenId }: { tokenId: number | undefined }) => {
    const { user, wallet } = useWallet();
    const [open, setOpen] = useState(false);
    // The rows whose details are open, and how many rows are read.
    const [opened, setOpened] = useState<ReadonlySet<string>>(new Set());
    const [history, setHistory] = useState<ReadonlySet<string>>(new Set());
    const [rows, setRows] = useState(100);
    // The token was just accepted with its first payment: whether to take
    // it in automatically from now on is asked once, here.
    const [offer, setOffer] = useState(false);

    // A token the wallet mentions is kept current with the wallet. Any
    // other is read once: its details are public.
    const held = tokenId === undefined ? undefined : tokenOf(wallet, tokenId);
    const lookup = useToken(tokenId, held === undefined);
    const token = held ?? lookup.data ?? undefined;
    // The token's balances in their three groups, as the plugin says them.
    const groups = useGroups(user, token === undefined ? undefined : tokenId, rows);
    // Whether the user has accepted the token: the plugin's answer says;
    // until it is here the live wallet does for the balances it holds,
    // and where it has no balance of the token the chain is asked (which
    // also says whether the issuer rejected the account).
    const live = tokenId !== undefined && acceptedIn(wallet, tokenId);
    const standing = useAcceptance(
        user,
        tokenId ?? 0,
        tokenId !== undefined && !live && user !== "",
    );
    const accepted =
        live || standing.data?.accepted === true || groups.data?.accepted === true;
    // BALANCES KEPT BY ITS ISSUER: the token routes reads to its issuer's
    // contract, so the token service has no rows of it and it is in none
    // of the wallet's lists: the ones the user opened are remembered on
    // this device. (Its balance is asked by its address, which the issuer
    // answers: the plugin does, and says so on the figure.)
    const kept = token !== undefined && balancesKeptByIssuer(token);
    useEffect(() => {
        if (kept && tokenId !== undefined) rememberKept(user, tokenId);
    }, [kept, tokenId, user]);

    const done = useCallback((draft: Draft) => {
        if (draft.kind === "accept" && draft.option === "terms") setOffer(true);
    }, []);
    const actions = useRowActions(user, tokenId ?? 0, done);

    if (tokenId === undefined || (!token && !lookup.isPending)) {
        return <NoSuchToken failed={lookup.isError} />;
    }
    if (!token) return <Loading />;

    const name = tokenName(tokenId);
    const cancelled = token.cancelled !== 0;
    const every = groups.data ? rowsOf(groups.data) : [];
    // The rows of this token that are the user's to remove once it is
    // cancelled: every address the plugin listed that has a row.
    const mine: AddressArg[] = cancelled
        ? every
              .filter((row) => row.what !== "balance" || accepted)
              .map((row) => ({
                  trustee: row.address.trustee,
                  beneficiary: row.address.beneficiary,
                  kind: row.address.kind,
                  tag: row.address.tag,
              }))
        : [];
    const waitsForMe = wallet.pending.some(
        (p) => p.tokenId === tokenId && p.debitor === user,
    );
    const heldForMe = wallet.heldForMe.some((h) => h.tokenId === tokenId);
    const balance = groups.data?.balance.amount;
    const toggle = (set: ReadonlySet<string>, key: string) => {
        const next = new Set(set);
        if (!next.delete(key)) next.add(key);
        return next;
    };
    /** Under an open row: its own history, a step away. */
    const under = (row: GroupRow) =>
        row.what === "balance" ? null : (
            <div>
                <button
                    type="button"
                    className="text-muted-foreground hover:text-foreground text-xs underline underline-offset-2"
                    aria-expanded={history.has(row.key)}
                    data-testid="row-history"
                    onClick={() => setHistory((was) => toggle(was, row.key))}
                >
                    {history.has(row.key) ? "Hide history" : "History"}
                </button>
                {history.has(row.key) && (
                    <AddressHistory
                        user={user}
                        tokenId={tokenId}
                        address={{
                            trustee: row.address.trustee,
                            beneficiary: row.address.beneficiary,
                            kind: row.address.kind,
                            tag: row.address.tag,
                        }}
                    />
                )}
            </div>
        );

    // A very wide window has room for the token's history beside its
    // balances: two columns there, one under the other anywhere else.
    return (
        <div className="flex flex-1 flex-col min-[1560px]:grid min-[1560px]:grid-cols-[minmax(0,1fr)_minmax(340px,30%)]">
            <div className="flex min-w-0 flex-col">
                <Back />
                <div className="lg:flex lg:items-center lg:gap-4 lg:px-2 lg:pt-5">
                    <div className="px-5 pb-3 pt-2 text-center lg:flex lg:min-w-0 lg:flex-1 lg:items-center lg:gap-4 lg:pb-3.5 lg:text-left">
                        <HeroCoin
                            key={tokenId}
                            user={user}
                            token={token}
                            accepted={iconShownFor(wallet, user, tokenId)}
                            unique={groups.data?.token_name ?? name}
                            className="mx-auto mb-2 lg:mx-0 lg:mb-0"
                        />
                        <TokenHeading
                            user={user}
                            tokenId={tokenId}
                            unique={groups.data?.token_name ?? name}
                            title={
                                groups.data ? (
                                    <GroupTitle groups={groups.data} />
                                ) : (
                                    // (Until the plugin has answered: the
                                    // name as the page knows it.)
                                    <span data-testid="token-title">{name}</span>
                                )
                            }
                        >
                            <button
                                type="button"
                                aria-label="Details and settings"
                                aria-expanded={open}
                                onClick={() => setOpen((was) => !was)}
                                className="text-muted-foreground hover:text-foreground rounded-full"
                            >
                                <Info className="size-4" />
                            </button>
                        </TokenHeading>
                    </div>
                    {!cancelled && (
                        <div className="lg:w-80 lg:shrink-0">
                            <Actions tokenId={tokenId} />
                        </div>
                    )}
                </div>
                {cancelled && (
                    <CancelledToken token={token} user={user} rows={mine}>
                        {groups.data && <GroupNotes groups={groups.data} />}
                    </CancelledToken>
                )}
                {!cancelled && groups.data && groups.data.notes.length > 0 && (
                    <div
                        className="text-muted-foreground px-5 pb-3 text-[13px]"
                        data-testid="run-by-issuer"
                    >
                        <GroupNotes groups={groups.data} />
                    </div>
                )}
                {open && (
                    <Details token={token} balance={balance} accepted={accepted} />
                )}
                {/* The step before anything of this token can be claimed:
                    shown where something waits or is held for the user, and
                    with the details (a token can be accepted in advance). */}
                {/* A token whose issuer keeps its balances has no row here to
                    say that the user accepted it: the acceptance is offered
                    with the details, and the issuer's contract is what knows. */}
                {!cancelled &&
                    !accepted &&
                    (kept ? open : waitsForMe || heldForMe || open) && (
                        <AcceptToken
                            user={user}
                            token={token}
                            waiting={waitsForMe}
                        />
                    )}
                {offer && accepted && stateOf(wallet, tokenId) === "ask" && (
                    <div className="px-3.5 pb-3">
                        <AlwaysAcceptOffer
                            tokenId={tokenId}
                            onDone={() => setOffer(false)}
                        />
                    </div>
                )}
                {/* The transfers that wait for the user of this token, in
                    one transaction: above the groups they are rows of. */}
                <div className="px-3.5 pb-3 empty:hidden" data-testid="accept-all-of-token">
                    <AcceptAll wallet={wallet} user={user} tokenId={tokenId} verb="Claim" />
                </div>
                {groups.data ? (
                    <BalanceGroups
                        groups={groups.data}
                        busy={actions.busy}
                        open={opened}
                        onToggle={(row) => setOpened((was) => toggle(was, row.key))}
                        onAct={(row, action) => void actions.act(row, action)}
                        under={under}
                        onChange={() => setOpen(true)}
                        onMore={() => setRows((was) => was + 100)}
                        loadingMore={groups.isFetching}
                    />
                ) : groups.isError ? (
                    <div className="px-5 pb-5 text-center" data-testid="groups-failed">
                        <p className="text-sm">
                            This token's balances could not be read.
                        </p>
                        <p className="text-muted-foreground text-xs">
                            {(groups.error as Error).message}
                        </p>
                        <Button
                            variant="outline"
                            className="mt-3 rounded-xl"
                            onClick={() => void groups.refetch()}
                        >
                            Try again
                        </Button>
                    </div>
                ) : (
                    <div className="space-y-3 px-5 pb-5">
                        <Skeleton className="h-10 w-full" />
                        <Skeleton className="h-16 w-full" />
                        <Skeleton className="h-16 w-full" />
                    </div>
                )}
                {/* A trustee opens an escrow in its own name before anybody
                    funds it: it then stands under what the user holds for
                    others. */}
                {!cancelled && accepted && (
                    <SetUpEscrow tokenId={tokenId} me={user} />
                )}
                <RowActionDialog
                    user={user}
                    asking={actions.asking}
                    pending={actions.busy}
                    onClose={actions.close}
                    onPlace={(draft, form) => void actions.place(draft, form)}
                />
            </div>
            <Panel className="min-[1560px]:border-l min-[1560px]:border-t-0">
                <ActivityList user={user} wallet={wallet} tokenId={tokenId} />
            </Panel>
        </div>
    );
};
