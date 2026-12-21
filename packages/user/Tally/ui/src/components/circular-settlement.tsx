import type { Asset, SettlementOpportunity } from "@/lib/graphql";

import { ChevronRight, Repeat2 } from "lucide-react";
import { useState } from "react";

import {
    Dialog,
    DialogClose,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
    DialogTrigger,
} from "@/components/ui/dialog";

import { QueryError } from "@/components/query-error";

import {
    useNettingSettings,
    useSettlementOpportunity,
} from "@/hooks/use-tally-data";
import { useSetNetting, useSettle } from "@/hooks/use-tally-mutations";
import { formatMoney, humanToRaw } from "@/lib/amount";

import { Button } from "@shared/shadcn/ui/button";
import { Label } from "@shared/shadcn/ui/label";
import {
    Select,
    SelectContent,
    SelectItem,
    SelectTrigger,
    SelectValue,
} from "@shared/shadcn/ui/select";
import { Switch } from "@shared/shadcn/ui/switch";

export function SettlementSettings({
    assetId,
    symbol,
    label,
    specific,
}: {
    assetId: number;
    symbol: string;
    label: (account: string) => string;
    specific?: { account: string; onClose: () => void };
}) {
    const settings = useNettingSettings();
    const save = useSetNetting();
    const rows = (settings.data ?? []).filter((r) => r.assetId === assetId);
    const defaultOn = rows.find((r) => r.isGlobal)?.allowed ?? false;
    const defaultText = defaultOn ? "On" : "Off";
    const status = settings.isSuccess
        ? defaultText
        : settings.isError
          ? "Unavailable"
          : "…";
    // An exception can outlive both the balance and the credit line.
    const exceptions = new Map(
        rows.filter((r) => !r.isGlobal).map((r) => [r.counterparty, r.allowed]),
    );
    const people = specific ? [specific.account] : [...exceptions.keys()];
    const busy = save.isPending || settings.fetchStatus !== "idle";

    const update = (
        counterparty: string | undefined,
        allowed: boolean | undefined,
    ) => save.mutate({ counterparty, assetId, allowed });

    const renderChoice = (account: string) => {
        const name = label(account);
        const allowed = exceptions.get(account);
        const choice =
            allowed === undefined ? "default" : allowed ? "allow" : "deny";
        return (
            <div key={account} className="grid gap-2">
                <Label htmlFor={`settlement-${account}`}>
                    With {name}
                    {name !== account ? ` (${account})` : ""}
                </Label>
                <Select
                    disabled={busy}
                    value={choice}
                    onValueChange={(value) =>
                        update(
                            account,
                            value === "default" ? undefined : value === "allow",
                        )
                    }
                >
                    <SelectTrigger
                        id={`settlement-${account}`}
                        className="w-full"
                    >
                        <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                        <SelectItem value="default">
                            Use my {symbol} default ({defaultText})
                        </SelectItem>
                        <SelectItem value="allow">Always allow</SelectItem>
                        <SelectItem value="deny">Never allow</SelectItem>
                    </SelectContent>
                </Select>
            </div>
        );
    };

    return (
        <Dialog
            defaultOpen={!!specific}
            onOpenChange={(open) => {
                if (!open) specific?.onClose();
            }}
        >
            {!specific ? (
                <DialogTrigger asChild>
                    <button
                        type="button"
                        className="hover:bg-muted/40 flex w-full cursor-pointer items-center gap-3 p-4 text-left"
                    >
                        <Repeat2 className="size-5 shrink-0" aria-hidden />
                        <span className="flex-1 space-y-1">
                            <span className="block font-medium">
                                Circular settlement
                            </span>
                            <span className="text-muted-foreground block text-sm">
                                Reduce matching debts across your network without
                                sending money.
                                <span className="mt-1 block">
                                    Default: {status}
                                    {settings.isSuccess &&
                                        exceptions.size > 0 &&
                                        ` · ${exceptions.size} exception${exceptions.size === 1 ? "" : "s"}`}
                                </span>
                            </span>
                        </span>
                        <ChevronRight className="size-4" aria-hidden />
                    </button>
                </DialogTrigger>
            ) : null}
            <DialogContent className="sm:max-w-md">
                <DialogHeader>
                    <DialogTitle>Circular settlement in {symbol}</DialogTitle>
                    <DialogDescription>
                        These settings apply to network settlement, not automatic
                        debt simplification within groups. Tally finds circles
                        of three or more people.
                        Everyone must allow settlement with the person they owe
                        and the person who owes them. Anyone in the circle can
                        then clear the same amount from each debt. No money moves
                        and there are no fees.
                        <span className="text-foreground mt-2 block font-medium">
                            Allowing this may let people infer other debts.
                        </span>
                    </DialogDescription>
                </DialogHeader>
                {settings.isError ? (
                    <QueryError
                        what="your settlement settings"
                        onRetry={() => void settings.refetch()}
                    />
                ) : null}
                {settings.isPending ? (
                    <p role="status" className="text-muted-foreground text-sm">
                        Loading settings…
                    </p>
                ) : null}
                {settings.isSuccess && !specific ? (
                    <>
                        <Label className="justify-between rounded-lg border p-3 leading-snug">
                            Allow circular settlement by default for {symbol}
                            <Switch
                                checked={defaultOn}
                                disabled={busy}
                                onCheckedChange={(allowed) =>
                                    update(undefined, allowed)
                                }
                            />
                        </Label>
                        <div className="space-y-1">
                            <h3 className="text-sm font-medium">Exceptions</h3>
                            <p className="text-muted-foreground text-xs">
                                These override your {symbol} default. To add
                                one, open a person’s account, select {symbol},
                                then choose Credit & permissions → Circular
                                settlement.
                            </p>
                        </div>
                    </>
                ) : null}
                {settings.isSuccess ? people.map(renderChoice) : null}
                <DialogFooter>
                    <DialogClose asChild>
                        <Button type="button" disabled={save.isPending}>
                            {save.isPending ? "Saving…" : "Done"}
                        </Button>
                    </DialogClose>
                </DialogFooter>
            </DialogContent>
        </Dialog>
    );
}

export function CircularSettlement({
    asset,
    held,
    owed,
}: {
    asset: Asset;
    held: bigint;
    owed: bigint;
}) {
    const settings = useNettingSettings();
    const settle = useSettle(asset.id);
    // Individual exceptions can enable discovery even when the default is off.
    const allowed =
        settings.isSuccess &&
        settings.data.some((r) => r.assetId === asset.id && r.allowed);
    const possible = held > 0n && owed > 0n;
    const query = useSettlementOpportunity(
        asset.id,
        possible &&
            allowed &&
            settings.fetchStatus === "idle" &&
            !settle.isPending,
    );
    // Keep the exact proposal that was reviewed. A refresh can replace it with
    // a different match even if the amount is identical.
    const [reviewed, setReviewed] = useState<SettlementOpportunity | null>(
        null,
    );
    if (!possible) return null;
    if (settings.isError)
        return (
            <QueryError
                what="your settlement settings"
                onRetry={() => void settings.refetch()}
            />
        );
    if (!allowed) return null;
    if (query.isError && !reviewed)
        return (
            <QueryError
                what="circular settlements"
                onRetry={() => void query.refetch()}
            />
        );

    const proposal = reviewed ?? query.data;
    if (!proposal) return null;
    const amount = humanToRaw(proposal.amount, asset.precision);
    const valid =
        query.isSuccess &&
        query.data === proposal &&
        proposal.expiresAt * 1000 > Date.now() &&
        amount > 0n &&
        amount <= held &&
        amount <= owed;
    if (!valid && !reviewed) return null;
    const checking =
        settings.fetchStatus !== "idle" || query.fetchStatus !== "idle";
    const money = (value: bigint) =>
        formatMoney(value, asset.precision, asset.symbol);

    return (
        <Dialog
            open={!!reviewed}
            onOpenChange={(open) => {
                if (!settle.isPending) setReviewed(open ? proposal : null);
            }}
        >
            <section className="bg-card flex flex-wrap items-center justify-between gap-3 rounded-xl border p-4">
                <div className="min-w-0 flex-1 basis-44 space-y-1 [overflow-wrap:anywhere]">
                    <h2 className="font-semibold">
                        You can clear {money(amount)}
                    </h2>
                    <p
                        id="settlement-effect"
                        className="text-muted-foreground text-sm"
                    >
                        Reduce both totals by the same amount. No money moves
                        and there are no fees.
                    </p>
                </div>
                <DialogTrigger asChild>
                    <Button
                        type="button"
                        className="min-h-11 sm:min-h-9"
                        aria-describedby="settlement-effect"
                        disabled={checking || !valid || settle.isPending}
                    >
                        Review
                    </Button>
                </DialogTrigger>
            </section>
            <DialogContent
                className="grid-cols-1 p-4 sm:max-w-md sm:p-6"
                showCloseButton={!settle.isPending}
            >
                <DialogHeader className="text-left">
                    <DialogTitle className="pr-6">
                        Review circular settlement
                    </DialogTitle>
                    <DialogDescription>
                        Clearing the same amount from each debt in the circle
                        leaves your overall balance unchanged. No payments or fees.
                    </DialogDescription>
                </DialogHeader>
                {valid || settle.isPending ? (
                    <table className="w-full table-fixed text-right text-sm tabular-nums [overflow-wrap:anywhere]">
                        <thead className="text-muted-foreground">
                            <tr>
                                <th className="text-left">{asset.symbol}</th>
                                <th>Now</th>
                                <th>After</th>
                            </tr>
                        </thead>
                        <tbody>
                            <tr>
                                <th
                                    scope="row"
                                    className="py-2 text-left font-normal"
                                >
                                    Owed to you
                                </th>
                                <td>{money(held)}</td>
                                <td className="font-semibold">
                                    {money(held - amount)}
                                </td>
                            </tr>
                            <tr>
                                <th
                                    scope="row"
                                    className="text-left font-normal"
                                >
                                    You owe
                                </th>
                                <td>{money(owed)}</td>
                                <td className="font-semibold">
                                    {money(owed - amount)}
                                </td>
                            </tr>
                        </tbody>
                    </table>
                ) : (
                    <p role="alert" className="text-sm">
                        This match is no longer available. Close this review to
                        check for another match.
                    </p>
                )}
                <DialogFooter className="*:min-h-11 sm:*:min-h-9">
                    <DialogClose asChild>
                        <Button variant="outline" disabled={settle.isPending}>
                            {valid ? "Cancel" : "Close"}
                        </Button>
                    </DialogClose>
                    {reviewed && (valid || settle.isPending) && (
                        <Button
                            disabled={checking || settle.isPending}
                            onClick={() =>
                                settle.mutate(reviewed, {
                                    onSettled: () => setReviewed(null),
                                })
                            }
                        >
                            {settle.isPending
                                ? "Clearing…"
                                : checking
                                  ? "Checking…"
                                  : `Clear ${money(amount)}`}
                        </Button>
                    )}
                </DialogFooter>
            </DialogContent>
        </Dialog>
    );
}
