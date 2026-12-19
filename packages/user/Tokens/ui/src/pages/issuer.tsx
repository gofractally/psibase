import { useInfiniteQuery, useQuery, useQueryClient } from "@tanstack/react-query";
import dayjs from "dayjs";
import { useRef, useState } from "react";

import { type NeedsUser, needsUser } from "@psibase/common-lib";
import { Link } from "react-router-dom";

import { AmountDialog } from "@/components/amount-dialog";
import { TokenName } from "@/components/info";
import { TokenFacts } from "@/components/token-facts";
import { TokenIcon } from "@/components/token-icon";
import { TokenNameField } from "@/components/token-name-field";

import { useAddressState } from "@/hooks/use-address-state";
import { useCommand } from "@/hooks/use-command";
import { historyFrom, tokenHistoryOf } from "@/hooks/use-history";
import { useIssuedTokens } from "@/hooks/use-tokens";
import { useWallet } from "@/hooks/use-wallet";
import { commands, ownAddress } from "@/lib/commands";
import {
    MAX_ICON_BYTES,
    MAX_PRECISION,
    commaHint,
    exampleAmount,
    formatAmount,
    formatBytes,
    fromUnits,
    isZero,
    largestAmount,
    normalizeAmount,
    toUnits,
} from "@/lib/decimal";
import { appCalled } from "@/lib/host";
import {
    CANCELLED,
    PROXY,
    RUN_BY_ISSUER,
    cancellation,
    proxyWords,
} from "@/lib/issuer";
import QueryKey from "@/lib/query-keys";
import {
    type HolderPage,
    type HolderStanding,
    type TokenInfo,
    zHolderPage,
    zHolderStanding,
} from "@/lib/schemas";
import { callWallet, callWalletAs, walletPlugin } from "@/lib/plugin";
import { ACCOUNT_PATTERN, tokenName } from "@/lib/wallet";

import {
    AlertDialog,
    AlertDialogAction,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
} from "@shared/shadcn/ui/alert-dialog";
import { Button } from "@shared/shadcn/ui/button";
import {
    Card,
    CardContent,
    CardDescription,
    CardHeader,
    CardTitle,
} from "@shared/shadcn/ui/card";
import { Input } from "@shared/shadcn/ui/input";
import { Label } from "@shared/shadcn/ui/label";
import { Skeleton } from "@shared/shadcn/ui/skeleton";
import { Switch } from "@shared/shadcn/ui/switch";

const ICON_TYPES = ["image/png", "image/jpeg", "image/webp"];

/**
 * Reads again what is not part of the live wallet: the list of tokens the
 * user issues and one token's public details.
 */
const useRefreshOwned = (user: string) => {
    const queryClient = useQueryClient();
    return (tokenId?: number) => {
        void queryClient.invalidateQueries({
            queryKey: QueryKey.issuedTokens(user),
        });
        if (tokenId !== undefined) {
            void queryClient.invalidateQueries({
                queryKey: QueryKey.token(tokenId),
            });
        }
    };
};

const CreateToken = ({ user }: { user: string }) => {
    const refresh = useRefreshOwned(user);
    const [nameText, setNameText] = useState("");
    // Why the last one was not created, in the words it was refused
    // with (a text that is no name: the plugin's sentence), until the
    // name is changed.
    const [refused, setRefused] = useState("");
    const [precisionText, setPrecisionText] = useState("4");
    const [maxIssued, setMaxIssued] = useState("");
    // Whether the issuer may read every balance and transfer of the token:
    // said when it is created, or never.
    const [seesAll, setSeesAll] = useState(false);
    // The groups of the token's actions the issuer's own contract may
    // come to run: said when the token is created, or never.
    const [mayProxy, setMayProxy] = useState(0);
    const proxied = mayProxy !== 0;

    const create = useCommand(commands.create, {
        toast: {
            loading: "Creating your token",
            success: "Token created",
            error: "Could not create the token",
        },
        // Whether the name is one is the plugin's to say: its words, as
        // given, stay in the form until the name is changed.
        onError: (error) => setRefused(error.message),
        onSuccess: () => {
            setNameText("");
            setMaxIssued("");
            setSeesAll(false);
            setMayProxy(0);
            // The new token is listed below: its creator is its issuer.
            refresh();
        },
    });
    // What the issuer calls the token, as typed (in small letters). The
    // page has no rule for it: the plugin reads it and says what is wrong.
    const name = nameText.trim();

    const precision = /^\d{1,2}$/.test(precisionText)
        ? Number(precisionText)
        : NaN;
    const precisionOk = precision >= 0 && precision <= MAX_PRECISION;
    const normalized = precisionOk
        ? normalizeAmount(maxIssued, precision)
        : null;
    let maxError: string | null = null;
    if (precisionOk && maxIssued.trim() !== "") {
        if (normalized === null) {
            maxError =
                commaHint(maxIssued) ??
                `Enter a number no larger than ${formatAmount(
                    largestAmount(precision),
                )}, with at most ${precision} decimal places.`;
        } else if (isZero(normalized)) {
            maxError = "Enter more than zero.";
        }
    }
    const ready =
        name !== "" && precisionOk && normalized !== null && maxError === null;

    return (
        <Card>
            <CardHeader>
                <CardTitle>Create a token</CardTitle>
                <CardDescription>
                    You will be its issuer, for good: only you can mint it and
                    set its rules. People see it under your account and the
                    name you give it here.
                </CardDescription>
            </CardHeader>
            <CardContent>
                <form
                    className="space-y-4"
                    onSubmit={(e) => {
                        e.preventDefault();
                        if (!ready || normalized === null || create.isPending)
                            return;
                        setRefused("");
                        create.mutate([
                            name,
                            precision,
                            normalized,
                            seesAll || proxied,
                            mayProxy,
                        ]);
                    }}
                >
                    <TokenNameField
                        user={user}
                        value={nameText}
                        onChange={(typed) => {
                            setNameText(typed);
                            setRefused("");
                        }}
                    />
                    {refused !== "" && (
                        <p
                            role="alert"
                            data-testid="create-refused"
                            className="text-destructive text-sm"
                        >
                            {refused}
                        </p>
                    )}
                    <div className="space-y-1.5">
                        <Label htmlFor="create-precision">Decimal places</Label>
                        <Input
                            id="create-precision"
                            value={precisionText}
                            onChange={(e) => setPrecisionText(e.target.value)}
                            inputMode="numeric"
                            className="w-24"
                        />
                        <p
                            className={
                                precisionOk
                                    ? "text-muted-foreground text-sm"
                                    : "text-destructive text-sm"
                            }
                        >
                            {precisionOk
                                ? `Amounts will look like ${exampleAmount(precision)}. This cannot be changed later.`
                                : `Choose a whole number from 0 to ${MAX_PRECISION}.`}
                        </p>
                    </div>
                    <div className="space-y-1.5">
                        <Label htmlFor="create-max">
                            Most that can ever be minted
                        </Label>
                        <div className="flex gap-2">
                            <Input
                                id="create-max"
                                value={maxIssued}
                                onChange={(e) => setMaxIssued(e.target.value)}
                                inputMode="decimal"
                                autoComplete="off"
                                placeholder="1000000"
                            />
                            <Button
                                type="button"
                                variant="outline"
                                disabled={!precisionOk}
                                onClick={() =>
                                    setMaxIssued(largestAmount(precision))
                                }
                            >
                                Largest
                            </Button>
                        </div>
                        <p
                            className={
                                maxError
                                    ? "text-destructive text-sm"
                                    : "text-muted-foreground text-sm"
                            }
                        >
                            {maxError ?? "This cannot be changed later."}
                        </p>
                    </div>
                    <div className="flex items-start justify-between gap-4">
                        <div className="space-y-1">
                            <Label htmlFor="create-sees-all">
                                Let me see every balance and transfer
                            </Label>
                            <p className="text-muted-foreground text-sm">
                                {seesAll
                                    ? "You will be able to list who holds this token and read every transfer of it. Everyone is told so before they accept it."
                                    : "You will see only the balances and transfers you are a party of."}{" "}
                                This is fixed when the token is created and
                                cannot be changed later, either way.
                            </p>
                        </div>
                        <Switch
                            id="create-sees-all"
                            checked={seesAll || proxied}
                            disabled={proxied}
                            onCheckedChange={setSeesAll}
                        />
                    </div>
                    <div className="space-y-2" data-testid="create-may-proxy">
                        <div className="text-sm font-medium">
                            My account's contract may come to run
                        </div>
                        <p className="text-muted-foreground text-sm">
                            Your account's own service can be asked first
                            about each of these, and may refuse, let the
                            network's rule run, or do it itself. What you
                            leave off here can never be turned on. Leave
                            all off for a token the network's own rules run
                            for good: such a token is open to all.
                        </p>
                        {(
                            [
                                [PROXY.transfer, "Transfers and burns"],
                                [PROXY.accept, "Who may hold it"],
                                [PROXY.setUp, "Setting up escrows and offers"],
                                [PROXY.read, "Balances"],
                            ] as const
                        ).map(([bit, label]) => (
                            <div
                                key={bit}
                                className="flex items-center justify-between gap-4"
                            >
                                <Label htmlFor={`create-proxy-${bit}`}>
                                    {label}
                                </Label>
                                <Switch
                                    id={`create-proxy-${bit}`}
                                    checked={(mayProxy & bit) !== 0}
                                    onCheckedChange={(on) =>
                                        setMayProxy((was) =>
                                            on ? was | bit : was & ~bit,
                                        )
                                    }
                                />
                            </div>
                        ))}
                        {proxied && (
                            <p className="text-sm" data-testid="create-proxy-rule">
                                Holders will be told: {RUN_BY_ISSUER}. The
                                network cannot enforce promises about a
                                token a contract runs, so this token must
                                let you see every balance and transfer, and
                                you cannot give up taking, freezing or
                                cancelling while any of these stays
                                possible. You can give each of them up
                                later, for good.
                            </p>
                        )}
                    </div>
                    <Button
                        type="submit"
                        disabled={!ready || create.isPending}
                    >
                        Create token
                    </Button>
                </form>
            </CardContent>
        </Card>
    );
};

/**
 * ISSUER OVERRIDES: which groups of the token's actions ask the issuer's
 * own contract first, within what the token may proxy; and giving the
 * right up, group by group, for good.
 */
const Overrides = ({
    token,
    onChanged,
}: {
    token: TokenInfo;
    onChanged: () => void;
}) => {
    const [givingUp, setGivingUp] = useState<number | null>(null);
    const setProxies = useCommand(commands.setProxies, {
        toast: { loading: "Saving", success: "Saved", error: "Could not save" },
        onSuccess: onChanged,
    });
    const giveUp = useCommand(commands.giveUpProxy, {
        toast: {
            loading: "Giving it up",
            success: "Given up for good",
            error: "Could not save",
        },
        onSuccess: () => {
            setGivingUp(null);
            onChanged();
        },
    });
    if (token.mayProxy === 0) {
        return (
            <p className="text-sm" data-testid="overrides-none">
                The network's own rules run this token, for good: your
                account's contract is never asked about it.
            </p>
        );
    }
    const groups = (
        [
            [PROXY.transfer, "Transfers and burns"],
            [PROXY.accept, "Who may hold it"],
            [PROXY.setUp, "Setting up escrows and offers"],
            [PROXY.read, "Balances"],
        ] as const
    ).filter(([bit]) => token.mayProxy & bit);
    return (
        <div className="space-y-3" data-testid="overrides">
            <div className="text-sm font-semibold">
                What your account's contract runs
            </div>
            <p className="text-muted-foreground text-sm">
                Holders are told: {RUN_BY_ISSUER}. While a group is on,
                every call of it asks your account's service first, yours
                included; a service that does not answer stops those
                calls.
            </p>
            {groups.map(([bit, label]) => (
                <div
                    key={bit}
                    className="flex items-center justify-between gap-3"
                    data-testid={`override-${bit}`}
                >
                    <Label htmlFor={`override-${token.id}-${bit}`}>
                        {label}
                    </Label>
                    <div className="flex items-center gap-2">
                        <Switch
                            id={`override-${token.id}-${bit}`}
                            checked={(token.proxies & bit) !== 0}
                            disabled={setProxies.isPending}
                            onCheckedChange={(on) =>
                                setProxies.mutate([
                                    token.id,
                                    on
                                        ? token.proxies | bit
                                        : token.proxies & ~bit,
                                ])
                            }
                        />
                        <Button
                            size="sm"
                            variant="destructive"
                            onClick={() => setGivingUp(bit)}
                        >
                            Give up, for good
                        </Button>
                    </div>
                </div>
            ))}
            <AlertDialog
                open={givingUp !== null}
                onOpenChange={(open) => !open && setGivingUp(null)}
            >
                {givingUp !== null && (
                    <AlertDialogContent>
                        <AlertDialogHeader>
                            <AlertDialogTitle>
                                Give up running {proxyWords(givingUp)}?
                            </AlertDialogTitle>
                            <AlertDialogDescription>
                                {tokenName(token.id)}: after this your
                                account's contract is never asked about{" "}
                                {proxyWords(givingUp)} again, and the
                                network's own rule runs it. This is
                                irreversible: it cannot be undone, by you
                                or by anyone else.
                            </AlertDialogDescription>
                        </AlertDialogHeader>
                        <AlertDialogFooter>
                            <AlertDialogCancel>Not now</AlertDialogCancel>
                            <AlertDialogAction
                                variant="destructive"
                                disabled={giveUp.isPending}
                                onClick={(e) => {
                                    e.preventDefault();
                                    giveUp.mutate([token.id, givingUp]);
                                }}
                            >
                                Give it up for good
                            </AlertDialogAction>
                        </AlertDialogFooter>
                    </AlertDialogContent>
                )}
            </AlertDialog>
        </div>
    );
};

/** The most things one removal takes. */
const SWEEP = 32;

/**
 * CANCELLING AN ISSUANCE, and removing what is left of a cancelled token.
 * Cancelling is for good and holders lose what they held: it is confirmed
 * with those words. What is stored is then removed a batch at a time (the
 * balances of the holders the issuer can list, a balance named by hand),
 * and last the token itself.
 */
const CancelIssuance = ({
    token,
    user,
    onChanged,
}: {
    token: TokenInfo;
    user: string;
    onChanged: () => void;
}) => {
    const [daysText, setDaysText] = useState("30");
    const [confirming, setConfirming] = useState(false);
    const [account, setAccount] = useState("");
    const days = /^\d{1,2}$/.test(daysText) ? Number(daysText) : NaN;
    const daysOk = days >= 0 && days <= 30;
    const state = cancellation(token, user);
    const cancel = useCommand(commands.cancelToken, {
        toast: {
            loading: "Cancelling",
            success: "Cancelled, for good",
            error: "Could not cancel",
        },
        onSuccess: () => {
            setConfirming(false);
            onChanged();
        },
    });
    const sweep = useCommand(commands.sweep, {
        toast: {
            loading: "Removing",
            success: "Removed",
            error: "Could not remove",
        },
        onSuccess: onChanged,
    });
    const holders = useQuery({
        queryKey: [...QueryKey.holders(user, token.id), "sweep"],
        enabled: state.cancelled && token.issuerSeesAll,
        staleTime: 0,
        retry: false,
        queryFn: async () =>
            zHolderPage.parse(
                await callWalletAs(user, "holders", {
                    token: token.id,
                    first: SWEEP,
                    after: "",
                }),
            ),
    });

    if (!state.cancelled) {
        return (
            <div className="space-y-2" data-testid="cancel-issuance">
                <div className="text-sm font-semibold">Cancel this token</div>
                {token.uncancellable ? (
                    <p className="text-sm" data-testid="uncancellable">
                        You gave up cancelling: this token can never be
                        cancelled.
                    </p>
                ) : (
                    <>
                        <p className="text-muted-foreground text-sm">
                            Cancelling is for good. Nothing of the token
                            moves again, for anybody, you included, and
                            its holders lose their balances. You then
                            remove what is stored of it; after the number
                            of days you set, anyone may.
                        </p>
                        <div className="flex flex-wrap items-end gap-2">
                            <div className="space-y-1">
                                <Label htmlFor={`cancel-days-${token.id}`}>
                                    Days before anyone may remove it (0 to
                                    30)
                                </Label>
                                <Input
                                    id={`cancel-days-${token.id}`}
                                    value={daysText}
                                    onChange={(e) =>
                                        setDaysText(e.target.value)
                                    }
                                    inputMode="numeric"
                                    className="w-24"
                                />
                            </div>
                            <Button
                                size="sm"
                                variant="destructive"
                                disabled={!daysOk}
                                onClick={() => setConfirming(true)}
                            >
                                Cancel this token, for good
                            </Button>
                        </div>
                    </>
                )}
                <AlertDialog
                    open={confirming}
                    onOpenChange={(open) => !open && setConfirming(false)}
                >
                    <AlertDialogContent>
                        <AlertDialogHeader>
                            <AlertDialogTitle>
                                Cancel {tokenName(token.id)} for good?
                            </AlertDialogTitle>
                            <AlertDialogDescription>
                                Everyone who holds {tokenName(token.id)}{" "}
                                loses their balance. Nothing of it can be
                                sent, accepted or minted again, by anyone,
                                you included. This is irreversible, and
                                the token's number is never used again.
                            </AlertDialogDescription>
                        </AlertDialogHeader>
                        <AlertDialogFooter>
                            <AlertDialogCancel>Not now</AlertDialogCancel>
                            <AlertDialogAction
                                variant="destructive"
                                disabled={cancel.isPending || !daysOk}
                                onClick={(e) => {
                                    e.preventDefault();
                                    cancel.mutate([token.id, days]);
                                }}
                            >
                                Holders lose their balances: cancel it
                            </AlertDialogAction>
                        </AlertDialogFooter>
                    </AlertDialogContent>
                </AlertDialog>
            </div>
        );
    }

    const listed = holders.data?.holders ?? [];
    const named = account.trim();
    return (
        <div className="space-y-3" data-testid="sweep-issuance">
            <div className="text-sm font-semibold">
                This token is {CANCELLED}
            </div>
            <p className="text-muted-foreground text-sm">
                Nothing of it moves again. Remove what is stored of it, at
                most {SWEEP} things at a time, then the token itself; the
                storage freed is refunded to whoever pays for the removal.
                From {dayjs.unix(state.deadline).format("MMMM D, YYYY HH:mm")}{" "}
                anyone may remove what is left.
            </p>
            {token.issuerSeesAll && (
                <Button
                    size="sm"
                    variant="outline"
                    disabled={sweep.isPending || listed.length === 0}
                    data-testid="sweep-holders"
                    onClick={() =>
                        sweep.mutate([
                            token.id,
                            listed.map((h) => ownAddress(h.account)),
                            [],
                            false,
                        ])
                    }
                >
                    {listed.length === 0
                        ? "No balances are listed"
                        : `Remove the balances of ${listed.length} holders`}
                </Button>
            )}
            <div className="flex flex-wrap items-end gap-2">
                <div className="space-y-1">
                    <Label htmlFor={`sweep-account-${token.id}`}>
                        Remove one account's balance
                    </Label>
                    <Input
                        id={`sweep-account-${token.id}`}
                        value={account}
                        onChange={(e) => setAccount(e.target.value)}
                        autoComplete="off"
                    />
                </div>
                <Button
                    size="sm"
                    variant="outline"
                    disabled={sweep.isPending || !ACCOUNT_PATTERN.test(named)}
                    onClick={() =>
                        sweep.mutate([
                            token.id,
                            [ownAddress(named)],
                            [named],
                            false,
                        ])
                    }
                >
                    Remove
                </Button>
            </div>
            <Button
                size="sm"
                variant="destructive"
                disabled={sweep.isPending}
                data-testid="sweep-record"
                onClick={() => sweep.mutate([token.id, [], [], true])}
            >
                Remove the token itself (once no funds are left)
            </Button>
        </div>
    );
};

/** Something an issuer can do once and never undo. */
type Permanent =
    | "unrecallable"
    | "unfreezable"
    | "uncancellable"
    | "open-to-all";

const PERMANENT: Record<
    Permanent,
    { title: string; body: string; confirm: string }
> = {
    unrecallable: {
        title: "Give up taking this token back?",
        body: "After this you can never take this token from anyone who holds it, whatever happens. This cannot be undone, by you or by anyone else.",
        confirm: "Give it up for good",
    },
    unfreezable: {
        title: "Give up freezing?",
        body: "After this you can never freeze what anyone holds of this token. What is frozen now you can still unfreeze. This cannot be undone, by you or by anyone else.",
        confirm: "Give it up for good",
    },
    uncancellable: {
        title: "Give up cancelling?",
        body: "After this you can never cancel this token. This cannot be undone, by you or by anyone else.",
        confirm: "Give it up for good",
    },
    "open-to-all": {
        title: "Open this token to all, for good?",
        body: "After this anyone may accept this token, and you can never choose who holds it: no approving, no rejecting, and what you recorded for an account stops counting. This is irreversible: it cannot be undone, by you or by anyone else.",
        confirm: "Open it to all for good",
    },
};

const STANDING: Record<HolderStanding, string> = {
    none: "Nothing is recorded for it.",
    approved: "You approved it.",
    rejected: "You rejected it.",
};

/**
 * WHO MAY HOLD THE TOKEN. The issuer chooses its holders (an account
 * accepts the token only if approved) or lets anyone accept it unless
 * rejected first; and records, for one account at a time, that it is
 * approved or rejected, before that account accepts the token. None of it
 * touches what an account already holds. Once the token is open to all
 * the issuer chooses nobody, for good.
 */
const Holders = ({
    token,
    onChanged,
    onOpen,
}: {
    token: TokenInfo;
    onChanged: () => void;
    /** Asks to open the token to all, which is confirmed first. */
    onOpen: () => void;
}) => {
    const [account, setAccount] = useState("");
    const name = account.trim();
    const named = ACCOUNT_PATTERN.test(name);
    // What is recorded for the account named: the node tells the issuer.
    const recorded = useQuery({
        queryKey: QueryKey.holder(token.id, name),
        enabled: named,
        staleTime: 0,
        gcTime: 0,
        retry: false,
        queryFn: async () =>
            zHolderStanding.parse(
                await callWallet("holder", { token: token.id, account: name }),
            ),
    });
    const setFlag = useCommand(commands.setApprovesHolders, {
        toast: { loading: "Saving", success: "Saved", error: "Could not save" },
        onSuccess: onChanged,
    });
    // Three commands, one for each thing an issuer says of an account.
    const saying = {
        toast: { loading: "Saving", success: "Saved", error: "Could not save" },
        onSuccess: () => void recorded.refetch(),
    };
    const allowHolder = useCommand(commands.allowHolder, saying);
    const denyHolder = useCommand(commands.denyHolder, saying);
    const forgetHolder = useCommand(commands.forgetHolder, saying);
    const busy =
        allowHolder.isPending ||
        denyHolder.isPending ||
        forgetHolder.isPending ||
        !named ||
        !recorded.isSuccess;
    const now = recorded.data;

    return (
        <div className="space-y-3" data-testid="holders-say">
            <div className="text-sm font-semibold">Who may hold it</div>
            {token.openToAll ? (
                <p className="text-sm" data-testid="open-to-all">
                    This token is open to all, for good: anyone may accept
                    it, and you can never choose who holds it.
                </p>
            ) : (
                <>
                    <div className="flex items-start justify-between gap-4">
                        <div className="space-y-1">
                            <Label htmlFor={`approves-${token.id}`}>
                                I choose who may hold it
                            </Label>
                            <p className="text-muted-foreground text-sm">
                                {token.approvesHolders
                                    ? "An account can accept this token only if you approved it below, or your account's service approves it when asked. Those who already hold it keep it."
                                    : "Anyone can accept this token, unless you rejected their account below first."}{" "}
                                You can turn this on and off.
                            </p>
                        </div>
                        <Switch
                            id={`approves-${token.id}`}
                            checked={token.approvesHolders}
                            disabled={setFlag.isPending}
                            onCheckedChange={(on) =>
                                setFlag.mutate([token.id, on])
                            }
                        />
                    </div>
                    <div className="space-y-2">
                        <Label htmlFor={`holder-${token.id}`}>
                            Approve or reject an account
                        </Label>
                        <div className="flex flex-wrap items-center gap-2">
                            <Input
                                id={`holder-${token.id}`}
                                value={account}
                                onChange={(e) => setAccount(e.target.value)}
                                placeholder="account"
                                autoComplete="off"
                                className="max-w-xs"
                            />
                            <Button
                                variant="outline"
                                disabled={busy || now === "approved"}
                                data-testid="holder-allow"
                                onClick={() =>
                                    allowHolder.mutate([token.id, name])
                                }
                            >
                                Approve
                            </Button>
                            <Button
                                variant="outline"
                                disabled={busy || now === "rejected"}
                                data-testid="holder-deny"
                                onClick={() =>
                                    denyHolder.mutate([token.id, name])
                                }
                            >
                                Reject
                            </Button>
                            <Button
                                variant="ghost"
                                disabled={busy || now === "none"}
                                data-testid="holder-forget"
                                onClick={() =>
                                    forgetHolder.mutate([token.id, name])
                                }
                            >
                                Clear
                            </Button>
                        </div>
                        <p
                            className="text-muted-foreground text-sm"
                            data-testid="holder-state"
                        >
                            {!named
                                ? "This is recorded before the account accepts the token. It does nothing to what an account already holds."
                                : recorded.isPending
                                  ? "Looking it up"
                                  : recorded.isError
                                    ? "What is recorded for that account could not be read."
                                    : `${name}: ${STANDING[recorded.data]}`}
                        </p>
                    </div>
                    <Button
                        variant="destructive"
                        size="sm"
                        onClick={onOpen}
                    >
                        Open to all, for good
                    </Button>
                </>
            )}
        </div>
    );
};

const HOLDERS_PAGE = 25;

/**
 * For a token that was created letting its issuer see all: the accounts
 * that accepted it with what each holds, and every transfer of it. The
 * node refuses both for any other token, so they are not asked for one.
 */
type TokenHistoryPage = ReturnType<typeof tokenHistoryOf>;

const SeenByIssuer = ({ token, user }: { token: TokenInfo; user: string }) => {
    const [showHolders, setShowHolders] = useState(false);
    const [showHistory, setShowHistory] = useState(false);
    const holders = useInfiniteQuery({
        queryKey: QueryKey.holders(user, token.id),
        enabled: showHolders,
        staleTime: 0,
        initialPageParam: "",
        getNextPageParam: (last: HolderPage) => last.next || undefined,
        queryFn: async ({ pageParam }: { pageParam: string }) =>
            zHolderPage.parse(
                await callWalletAs(user, "holders", {
                    token: token.id,
                    first: HOLDERS_PAGE,
                    after: pageParam,
                }),
            ),
    });
    // The record of every transfer is the token's to keep or not
    // (`keepsHistory`, which the plugin says again whenever the chain
    // changes it): while it keeps none, nothing is asked.
    const history = useInfiniteQuery({
        queryKey: QueryKey.tokenHistory(user, token.id),
        enabled: showHistory && token.keepsHistory,
        staleTime: 0,
        initialPageParam: "",
        getNextPageParam: (last: TokenHistoryPage) => last.next || undefined,
        queryFn: async ({ pageParam }: { pageParam: string }) =>
            tokenHistoryOf(
                await callWalletAs(user, "token_history", {
                    token: token.id,
                    page: historyFrom(HOLDERS_PAGE, pageParam),
                }),
            ),
    });
    const refreshOwned = useRefreshOwned(user);
    const keepRecord = useCommand(commands.setHistory, {
        toast: {
            loading: "Saving",
            success: "A record is kept from now on",
            error: "Could not turn the record on",
        },
        onSuccess: () => {
            setShowHistory(true);
            refreshOwned(token.id);
        },
    });
    // Kept, unless the token says it keeps none or the plugin answered so
    // (the token turned it off between what is drawn and the read).
    const kept =
        token.keepsHistory && (history.data?.pages[0]?.kept ?? true);
    if (!token.issuerSeesAll) {
        return (
            <p className="text-muted-foreground text-sm" data-testid="not-seen">
                This token was created without letting its issuer see its
                holders and transfers: you see only what you are a party
                of. That cannot be changed.
            </p>
        );
    }
    // Where funds were or went: an account's own balance by its name, an
    // escrow by who holds it for whom.
    const place = (holder: string, owner: string, kind: number) =>
        kind === 2
            ? "newly minted"
            : kind === 3
              ? "destroyed"
              : holder === owner
                ? holder
                : `${holder}, for ${owner}`;
    const holderRows = holders.data?.pages.flatMap((p) => p.holders) ?? [];
    const entries = history.data?.pages.flatMap((p) => p.items) ?? [];
    return (
        <div className="space-y-4" data-testid="seen-by-issuer">
            <div className="space-y-2">
                <div className="flex items-center justify-between gap-3">
                    <div className="text-sm font-semibold">Holders</div>
                    <Button
                        size="sm"
                        variant="outline"
                        onClick={() =>
                            showHolders
                                ? void holders.refetch()
                                : setShowHolders(true)
                        }
                    >
                        {showHolders ? "Read again" : "Show holders"}
                    </Button>
                </div>
                <p className="text-muted-foreground text-sm">
                    The accounts that accepted this token, with what each
                    has in its own balance. Holders were told you can see
                    this before they accepted.
                </p>
                {showHolders &&
                    (holders.isPending ? (
                        <Skeleton className="h-16 w-full" />
                    ) : holders.isError ? (
                        <p className="text-sm">
                            The holders could not be read:{" "}
                            {holders.error.message}
                        </p>
                    ) : (
                        <>
                            <ul className="divide-y" data-testid="holder-list">
                                {holderRows.map((h) => (
                                    <li
                                        key={h.account}
                                        className="flex justify-between gap-3 py-1.5 text-sm"
                                        data-testid="holder-row"
                                        data-account={h.account}
                                    >
                                        <span>
                                            {h.account}
                                            {h.frozen && (
                                                <span className="text-muted-foreground">
                                                    {" "}
                                                    (frozen)
                                                </span>
                                            )}
                                        </span>
                                        <span className="tabular-nums">
                                            {formatAmount(h.amount)}
                                        </span>
                                    </li>
                                ))}
                            </ul>
                            {holders.hasNextPage && (
                                <Button
                                    size="sm"
                                    variant="ghost"
                                    disabled={holders.isFetchingNextPage}
                                    onClick={() => void holders.fetchNextPage()}
                                >
                                    Show more holders
                                </Button>
                            )}
                        </>
                    ))}
            </div>
            <div className="space-y-2">
                <div className="flex items-center justify-between gap-3">
                    <div className="text-sm font-semibold">
                        Every transfer
                    </div>
                    {kept ? (
                        <Button
                            size="sm"
                            variant="outline"
                            onClick={() =>
                                showHistory
                                    ? void history.refetch()
                                    : setShowHistory(true)
                            }
                        >
                            {showHistory ? "Read again" : "Show transfers"}
                        </Button>
                    ) : (
                        <Button
                            size="sm"
                            variant="outline"
                            disabled={keepRecord.isPending}
                            onClick={() => keepRecord.mutate([token.id, true])}
                            data-testid="keep-record"
                        >
                            Keep a record from now on
                        </Button>
                    )}
                </div>
                {!kept && (
                    <p
                        className="text-muted-foreground text-sm"
                        data-testid="no-record"
                    >
                        This token keeps no record of its transfers yet.
                    </p>
                )}
                {kept &&
                    showHistory &&
                    (history.isPending ? (
                        <Skeleton className="h-16 w-full" />
                    ) : history.isError ? (
                        <p className="text-sm">
                            The transfers could not be read:{" "}
                            {history.error.message}
                        </p>
                    ) : entries.length === 0 ? (
                        <p className="text-muted-foreground text-sm">
                            No transfer of this token is recorded yet.
                        </p>
                    ) : (
                        <>
                            <ul
                                className="divide-y"
                                data-testid="token-history"
                            >
                                {entries.map((item) => (
                                    <li
                                        key={item.cursor}
                                        className="py-1.5 text-sm"
                                        data-testid="token-history-entry"
                                    >
                                        <div className="flex justify-between gap-3">
                                            <span>
                                                {place(
                                                    item.fromHolder,
                                                    item.fromOwner,
                                                    item.fromKind,
                                                )}{" "}
                                                to{" "}
                                                {place(
                                                    item.toHolder,
                                                    item.toOwner,
                                                    item.toKind,
                                                )}
                                            </span>
                                            <span className="tabular-nums">
                                                {formatAmount(item.amount)}
                                            </span>
                                        </div>
                                        <div className="text-muted-foreground text-xs">
                                            {item.kind}
                                            {item.by && `, by ${item.by}`}
                                            {item.time &&
                                                dayjs(item.time).isValid() &&
                                                ` · ${dayjs(item.time).format("D MMM YYYY HH:mm")}`}
                                            {item.memo && ` · “${item.memo}”`}
                                        </div>
                                    </li>
                                ))}
                            </ul>
                            {history.hasNextPage && (
                                <Button
                                    size="sm"
                                    variant="ghost"
                                    disabled={history.isFetchingNextPage}
                                    onClick={() => void history.fetchNextPage()}
                                >
                                    Show older transfers
                                </Button>
                            )}
                        </>
                    ))}
            </div>
        </div>
    );
};

/**
 * The issuer freezes or unfreezes an account's balance of its token:
 * frozen, nothing arrives there and nothing leaves, for everybody but the
 * issuer. The account's balance and whether it is frozen now are read
 * when an account is named (the node tells the issuer of a token that
 * was created letting its issuer see all; of any other token the issuer
 * is told only of addresses it is a party of, and freezes without it).
 */
const FreezeBalance = ({ token }: { token: TokenInfo }) => {
    const [account, setAccount] = useState("");
    const name = account.trim();
    const named = ACCOUNT_PATTERN.test(name);
    // Only the issuer of a token created to let its issuer see all is told
    // what somebody else holds and whether it is frozen. Of any other
    // token the issuer freezes and unfreezes without being shown either.
    const sees = token.issuerSeesAll || name === token.issuer;
    const at = useAddressState(token.id, ownAddress(name), named && sees);
    const freeze = useCommand(commands.freeze, {
        toast: {
            loading: "Saving",
            success: "Saved",
            error: "Could not save",
        },
        onSuccess: () => sees && void at.refetch(),
    });
    const frozen = at.data?.frozen ?? false;
    if (!sees || !named) {
        // Not shown the balance: both acts are offered, and the service
        // says what it refuses (an account that has not accepted the
        // token has no balance to freeze).
        return (
            <div className="space-y-2" data-testid="freeze-balance">
                <Label htmlFor={`freeze-${token.id}`}>
                    Freeze an account's balance
                </Label>
                <div className="flex flex-wrap items-center gap-2">
                    <Input
                        id={`freeze-${token.id}`}
                        value={account}
                        onChange={(e) => setAccount(e.target.value)}
                        placeholder="account"
                        autoComplete="off"
                        className="max-w-xs"
                    />
                    <Button
                        variant="outline"
                        disabled={!named || freeze.isPending || token.unfreezable}
                        onClick={() =>
                            freeze.mutate([token.id, ownAddress(name), true])
                        }
                    >
                        Freeze
                    </Button>
                    <Button
                        variant="outline"
                        disabled={!named || freeze.isPending}
                        onClick={() =>
                            freeze.mutate([token.id, ownAddress(name), false])
                        }
                    >
                        Unfreeze
                    </Button>
                </div>
                <p
                    className="text-muted-foreground text-sm"
                    data-testid="freeze-state"
                >
                    Frozen, a balance takes nothing in and lets nothing out,
                    for everybody but you.
                    {named &&
                        ` You cannot see what ${name} holds or whether it is frozen: this token was created without letting its issuer see balances.`}
                    {token.unfreezable && " You gave up freezing; you can still unfreeze."}
                </p>
            </div>
        );
    }
    return (
        <div className="space-y-2" data-testid="freeze-balance">
            <Label htmlFor={`freeze-${token.id}`}>
                Freeze an account's balance
            </Label>
            <div className="flex flex-wrap items-center gap-2">
                <Input
                    id={`freeze-${token.id}`}
                    value={account}
                    onChange={(e) => setAccount(e.target.value)}
                    placeholder="account"
                    autoComplete="off"
                    className="max-w-xs"
                />
                <Button
                    variant="outline"
                    disabled={
                        !named ||
                        !at.isSuccess ||
                        freeze.isPending ||
                        (!frozen && token.unfreezable)
                    }
                    onClick={() =>
                        freeze.mutate([token.id, ownAddress(name), !frozen])
                    }
                >
                    {frozen ? "Unfreeze" : "Freeze"}
                </Button>
            </div>
            <p className="text-muted-foreground text-sm" data-testid="freeze-state">
                {!named
                    ? "Frozen, a balance takes nothing in and lets nothing out, for everybody but you."
                    : at.isPending
                      ? "Looking it up"
                      : at.isError
                        ? "That account's balance could not be read."
                        : `${name} holds ${formatAmount(at.data.amount)}. ${
                              frozen
                                  ? "Its balance is frozen."
                                  : token.unfreezable
                                    ? "Its balance is not frozen, and you gave up freezing."
                                    : "Its balance is not frozen."
                          }`}
            </p>
        </div>
    );
};

const IconUpload = ({
    token,
    onDone,
}: {
    token: TokenInfo;
    onDone: () => void;
}) => {
    const input = useRef<HTMLInputElement>(null);
    const [file, setFile] = useState<File | null>(null);
    // The Files app's question, where it must be answered first: the
    // image is kept in the account's own files, and the first time Files
    // asks the person to let the wallet keep files there.
    const [need, setNeed] = useState<NeedsUser | null>(null);

    // THE PLUGIN DOES THE STORING (`set_icon`): the page hands it the
    // image's bytes and its type, and names no address.
    const setIcon = useCommand(commands.setIcon, {
        toast: {
            loading: "Uploading the icon",
            success: "Icon set",
            error: "Could not set the icon",
        },
        onError: (error) => setNeed(needsUser(error)),
        onSuccess: () => {
            setFile(null);
            if (input.current) input.current.value = "";
            onDone();
        },
    });
    const removeIcon = useCommand(commands.removeIcon, {
        toast: {
            loading: "Removing the icon",
            success: "Icon removed",
            error: "Could not remove the icon",
        },
        onSuccess: onDone,
    });

    const problem = !file
        ? null
        : !ICON_TYPES.includes(file.type)
          ? "Choose a PNG, JPEG or WebP image."
          : file.size > MAX_ICON_BYTES
            ? `That is too large: an icon is at most ${formatBytes(MAX_ICON_BYTES)}.`
            : file.size === 0
              ? "That file is empty."
              : null;
    const busy = setIcon.isPending || removeIcon.isPending;

    return (
        <div className="space-y-2">
            <Label htmlFor={`icon-${token.id}`}>Icon</Label>
            <div className="flex flex-wrap items-center gap-2">
                <Input
                    id={`icon-${token.id}`}
                    ref={input}
                    type="file"
                    accept={ICON_TYPES.join(",")}
                    className="max-w-xs"
                    onChange={(e) => setFile(e.target.files?.[0] ?? null)}
                />
                <Button
                    variant="outline"
                    disabled={!file || problem !== null || busy}
                    onClick={async () => {
                        if (!file || problem !== null) return;
                        const image = new Uint8Array(await file.arrayBuffer());
                        setNeed(null);
                        setIcon.mutate([token.id, image, file.type]);
                    }}
                >
                    Upload
                </Button>
                {token.icon !== "" && (
                    <Button
                        variant="ghost"
                        disabled={busy}
                        onClick={() => removeIcon.mutate([token.id])}
                    >
                        Remove icon
                    </Button>
                )}
            </div>
            {need && (
                <div
                    className="bg-muted/50 space-y-2 rounded-md border p-3"
                    data-testid="icon-needs-you"
                    data-app={need.app}
                >
                    <p className="text-sm">{need.sentence}</p>
                    <p className="text-muted-foreground text-sm">
                        Nothing was stored. Once you have answered, choose
                        the image and upload it again.
                    </p>
                    <Button
                        type="button"
                        size="sm"
                        data-testid="icon-decide"
                        onClick={() => walletPlugin().proceed(need)}
                    >
                        Answer in {appCalled(need.app)}
                    </Button>
                </div>
            )}
            <p
                className={
                    problem
                        ? "text-destructive text-sm"
                        : "text-muted-foreground text-sm"
                }
            >
                {problem
                    ? `${problem} (${formatBytes(file!.size)})`
                    : file
                      ? `${file.name}, ${formatBytes(file.size)}`
                      : `PNG, JPEG or WebP, at most ${formatBytes(MAX_ICON_BYTES)}. It is kept in your own files, where anyone can see it; the first time, Files asks you to let the wallet keep it there.`}
            </p>
        </div>
    );
};

const OwnedToken = ({ token, user }: { token: TokenInfo; user: string }) => {
    const refreshOwned = useRefreshOwned(user);
    const refresh = () => refreshOwned(token.id);
    const [dialog, setDialog] = useState<
        "mint" | "take-back" | "destroy" | null
    >(null);
    const [confirming, setConfirming] = useState<Permanent | null>(null);

    const mint = useCommand(commands.mint, {
        toast: {
            loading: "Minting",
            success: "Minted into your balance",
            error: "Could not mint",
        },
        onSuccess: () => {
            setDialog(null);
            refresh();
        },
    });
    // What was "recall": the issuer's own transfer out of a holder's
    // balance, into its own balance (take back) or to the token's retired
    // address (destroy).
    const take = useCommand(commands.take, {
        toast: {
            loading: "Taking",
            success: "Taken",
            error: "Could not take",
        },
        onSuccess: () => {
            setDialog(null);
            refresh();
        },
    });
    // Given up for good: there is nothing here that turns one off again.
    const giveUp = useCommand(commands.giveUp, {
        toast: {
            loading: "Saving",
            success: "Saved",
            error: "Could not save",
        },
        onSuccess: () => {
            setConfirming(null);
            refresh();
        },
    });

    const issued = toUnits(token.issued, token.precision);
    const most = toUnits(token.maxIssued, token.precision);
    const mintable =
        issued !== null && most !== null && most >= issued
            ? fromUnits(most - issued, token.precision)
            : undefined;

    return (
        <Card data-testid="owned-token" data-token={token.id}>
            <CardHeader className="flex flex-row items-center gap-3">
                <TokenIcon tokenId={token.id} icon={token.icon} accepted />
                <CardTitle className="flex-1">
                    <Link to={`/token/${token.id}`} className="hover:underline">
                        <TokenName tokenId={token.id} />
                    </Link>
                </CardTitle>
                <div className="flex gap-2">
                    <Button
                        size="sm"
                        disabled={mintable !== undefined && isZero(mintable)}
                        onClick={() => setDialog("mint")}
                    >
                        Mint
                    </Button>
                    {!token.unrecallable && (
                        <>
                            <Button
                                size="sm"
                                variant="outline"
                                onClick={() => setDialog("take-back")}
                            >
                                Take back
                            </Button>
                            <Button
                                size="sm"
                                variant="outline"
                                onClick={() => setDialog("destroy")}
                            >
                                Destroy
                            </Button>
                        </>
                    )}
                </div>
            </CardHeader>
            <CardContent className="space-y-6">
                <TokenFacts token={token} />

                <div className="flex flex-wrap gap-2">
                    <Button
                        variant="destructive"
                        size="sm"
                        disabled={token.unrecallable}
                        onClick={() => setConfirming("unrecallable")}
                    >
                        {token.unrecallable
                            ? "Can never be taken back"
                            : "Give up taking back, for good"}
                    </Button>
                    <Button
                        variant="destructive"
                        size="sm"
                        disabled={token.unfreezable}
                        onClick={() => setConfirming("unfreezable")}
                    >
                        {token.unfreezable
                            ? "Can never be frozen"
                            : "Give up freezing, for good"}
                    </Button>
                    <Button
                        variant="destructive"
                        size="sm"
                        disabled={token.uncancellable}
                        onClick={() => setConfirming("uncancellable")}
                    >
                        {token.uncancellable
                            ? "Can never be cancelled"
                            : "Give up cancelling, for good"}
                    </Button>
                </div>
                {token.mayProxy !== 0 && (
                    <p className="text-muted-foreground text-sm">
                        A token your contract may run keeps your rights to
                        take, freeze and cancel: give up everything under
                        "What your account's contract runs" first.
                    </p>
                )}

                <Overrides token={token} onChanged={refresh} />

                <CancelIssuance token={token} user={user} onChanged={refresh} />

                <FreezeBalance token={token} />

                <Holders
                    token={token}
                    onChanged={refresh}
                    onOpen={() => setConfirming("open-to-all")}
                />

                <SeenByIssuer token={token} user={user} />

                <IconUpload token={token} onDone={refresh} />
            </CardContent>

            <AmountDialog
                open={dialog === "mint"}
                onOpenChange={(open) => !open && setDialog(null)}
                title={`Mint ${tokenName(token.id)}`}
                description="New tokens go into your own balance. Send them on from there."
                precision={token.precision}
                max={mintable}
                askMemo
                confirmLabel="Mint"
                pending={mint.isPending}
                onSubmit={({ amount, memo }) =>
                    mint.mutate([token.id, amount, memo])
                }
            />
            <AmountDialog
                open={dialog === "take-back"}
                onOpenChange={(open) => !open && setDialog(null)}
                title={`Take back ${tokenName(token.id)}`}
                description="This takes tokens out of a holder's balance into your own. The holder sees that you did it."
                precision={token.precision}
                accountLabel="From account"
                askMemo
                confirmLabel="Take back"
                destructive
                pending={take.isPending}
                onSubmit={({ amount, account, memo }) =>
                    take.mutate([
                        token.id,
                        ownAddress(account),
                        amount,
                        memo,
                        false,
                    ])
                }
            />
            <AmountDialog
                open={dialog === "destroy"}
                onOpenChange={(open) => !open && setDialog(null)}
                title={`Destroy ${tokenName(token.id)}`}
                description="This takes tokens out of a holder's balance and destroys them. The holder sees that you did it."
                precision={token.precision}
                accountLabel="From account"
                askMemo
                confirmLabel="Take and destroy"
                destructive
                pending={take.isPending}
                onSubmit={({ amount, account, memo }) =>
                    take.mutate([
                        token.id,
                        ownAddress(account),
                        amount,
                        memo,
                        true,
                    ])
                }
            />
            <AlertDialog
                open={confirming !== null}
                onOpenChange={(open) => !open && setConfirming(null)}
            >
                {confirming && (
                    <AlertDialogContent>
                        <AlertDialogHeader>
                            <AlertDialogTitle>
                                {PERMANENT[confirming].title}
                            </AlertDialogTitle>
                            <AlertDialogDescription>
                                {tokenName(token.id)}:{" "}
                                {PERMANENT[confirming].body}
                            </AlertDialogDescription>
                        </AlertDialogHeader>
                        <AlertDialogFooter>
                            <AlertDialogCancel>Not now</AlertDialogCancel>
                            <AlertDialogAction
                                variant="destructive"
                                disabled={giveUp.isPending}
                                onClick={(e) => {
                                    e.preventDefault();
                                    giveUp.mutate([token.id, confirming]);
                                }}
                            >
                                {PERMANENT[confirming].confirm}
                            </AlertDialogAction>
                        </AlertDialogFooter>
                    </AlertDialogContent>
                )}
            </AlertDialog>
        </Card>
    );
};

export const Issuer = () => {
    const { user } = useWallet();
    const owned = useIssuedTokens(user);

    return (
        // Creating beside the tokens already issued where the window is
        // wide enough for both; one under the other, at a readable width,
        // where it is not.
        <div className="w-full space-y-5 px-5 pb-8 pt-1.5 lg:px-7 lg:pt-6">
            <div>
                <h1 className="text-3xl font-bold tracking-tight">Issue</h1>
                <div className="text-muted-foreground text-[13px]">
                    Create a token, and look after the ones you issue
                </div>
            </div>
            <div className="grid items-start gap-5 min-[1600px]:grid-cols-2">
                <div className="max-w-4xl">
                    <CreateToken user={user} />
                </div>

                <div className="max-w-4xl space-y-4">
                    <h2 className="text-lg font-semibold">Tokens you issue</h2>
                    {owned.data?.more && (
                        // Only the first hundred are read: with more, no number.
                        <p
                            className="text-muted-foreground text-sm"
                            data-testid="owned-more"
                        >
                            100+ tokens. The first hundred are listed.
                        </p>
                    )}
                    {owned.isPending ? (
                        <Skeleton className="h-40 w-full" />
                    ) : owned.isError ? (
                        <div className="text-sm">
                            <p>Your tokens could not be loaded.</p>
                            <Button
                                variant="outline"
                                className="mt-2"
                                onClick={() => owned.refetch()}
                            >
                                Try again
                            </Button>
                        </div>
                    ) : owned.data.tokens.length === 0 ? (
                        <p className="text-muted-foreground text-sm">
                            You issue no tokens. Create one above.
                        </p>
                    ) : (
                        // Newest first: a token just created is at the top.
                        [...owned.data.tokens]
                            .reverse()
                            .map((token) => (
                                <OwnedToken
                                    key={token.id}
                                    token={token}
                                    user={user}
                                />
                            ))
                    )}
                </div>
            </div>
        </div>
    );
};
