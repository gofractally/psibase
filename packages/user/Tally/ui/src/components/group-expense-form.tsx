import { useState } from "react";

import { CurrencyPicker } from "@/components/currency-picker";

import { useAssetMap } from "@/hooks/use-assets";
import { type ExpenseGroup, pendingMembers } from "@/hooks/use-expense-groups";
import { usePreferredAsset } from "@/hooks/use-preferred-asset";
import { formatMoney, rawToFixed } from "@/lib/amount";
import { mostUsedExpenseAsset } from "@/lib/group-balances";
import { type SplitMode, splitExpense } from "@/lib/group-split";

import { Button } from "@shared/shadcn/ui/button";
import { Input } from "@shared/shadcn/ui/input";

const modes = {
    equal: "Equal",
    amounts: "Exact amounts",
    percentages: "Percentages",
    shares: "Shares",
    adjustment: "Adjustment",
};
const selectClass =
    "bg-background h-11 w-full rounded-md border px-3 text-base sm:text-sm";

export function GroupExpenseForm({
    group,
    expense,
    user,
    busy,
    onSave,
    onCancel,
}: {
    group: ExpenseGroup;
    expense?: ExpenseGroup["expenses"][number];
    user: string;
    busy: boolean;
    onSave: (
        payer: string,
        memo: string,
        assetId: number,
        shares: string[],
    ) => Promise<boolean>;
    onCancel: () => void;
}) {
    const { members, expenses } = group;
    const pending = pendingMembers(group);
    const payers = members.filter((name) => !pending.has(name));
    const { assets, byId, isLoading, isError } = useAssetMap();
    const { assetId: preferred } = usePreferredAsset(assets);
    const [selected, setSelected] = useState(
        () => expense?.assetId ?? mostUsedExpenseAsset(expenses),
    );
    const assetId = selected ?? preferred;
    const asset = assetId === undefined ? undefined : byId.get(assetId);
    const [payer, setPayer] = useState(
        expense?.payer ?? (payers.includes(user) ? user : (payers[0] ?? "")),
    );
    const [description, setDescription] = useState(expense?.memo ?? "");
    const [total, setTotal] = useState(() =>
        expense && asset
            ? rawToFixed(
                  expense.shares.reduce(
                      (sum, share) => sum + BigInt(share),
                      0n,
                  ),
                  asset.precision,
              )
            : "",
    );
    const [mode, setMode] = useState<SplitMode>(expense ? "amounts" : "equal");
    const [entries, setEntries] = useState(() => {
        const values = new Map<string, string>();
        if (expense && asset)
            expense.shares.forEach((share, i) =>
                values.set(
                    `amounts:${members[i]}`,
                    rawToFixed(BigInt(share), asset.precision),
                ),
            );
        return values;
    });
    const [saving, setSaving] = useState(false);
    const [failed, setFailed] = useState(false);
    const locked = busy || saving;
    const memo = description.trim();
    const bytes = new TextEncoder().encode(memo).length;
    const validMembers =
        payers.includes(payer) &&
        new Set(members).size === members.length &&
        members.every((name) => name.trim());
    const inputs = members.map(
        (name) =>
            entries.get(`${mode}:${name}`) ??
            (mode === "shares" || mode === "equal" ? "1" : ""),
    );
    const split =
        asset &&
        splitExpense(total, asset.precision, mode, inputs, (value) =>
            formatMoney(value, asset.precision, asset.symbol),
        );
    const showSummary =
        mode === "percentages" || (mode === "amounts" && !!total);
    const ready = validMembers && bytes > 0 && bytes <= 80 && !!split?.shares;

    function update(name: string, value: string) {
        setEntries((prev) => new Map(prev).set(`${mode}:${name}`, value));
    }

    async function save() {
        if (locked || !ready || !asset || !split?.shares) return;
        setSaving(true);
        setFailed(false);
        try {
            if (!(await onSave(payer, memo, asset.id, split.shares)))
                setFailed(true);
        } catch {
            setFailed(true);
        } finally {
            setSaving(false);
        }
    }

    return (
        <form
            className="min-w-0 text-sm"
            onChange={() => setFailed(false)}
            onSubmit={(event) => {
                event.preventDefault();
                event.stopPropagation();
                void save();
            }}
        >
            <fieldset disabled={locked} className="grid min-w-0 gap-4">
                <label className="grid min-w-0 gap-1.5">
                    Paid by
                    <select
                        className={selectClass}
                        value={payer}
                        onChange={(e) => setPayer(e.target.value)}
                    >
                        {payers.map((name) => (
                            <option key={name} value={name}>
                                {name === user ? `${name} (you)` : name}
                            </option>
                        ))}
                    </select>
                </label>
                {pending.size > 0 && (
                    <p className="text-muted-foreground">
                        Pending members can share expenses but can’t be listed
                        as the payer until they join.
                    </p>
                )}
                {!validMembers && (
                    <p role="alert">
                        Check the group members and select a payer.
                    </p>
                )}
                <label className="grid gap-1.5">
                    Expense description
                    <Input
                        required
                        placeholder="Dinner, tickets…"
                        value={description}
                        onChange={(e) => setDescription(e.target.value)}
                        aria-invalid={bytes > 80 || (!!description && !bytes)}
                    />
                    <span
                        className={
                            bytes > 80
                                ? "text-destructive"
                                : "text-muted-foreground"
                        }
                    >
                        {bytes}/80 UTF-8 bytes · required
                    </span>
                </label>
                <div className="grid min-w-0 grid-cols-2 gap-2">
                    <div className="grid min-w-0 gap-1.5">
                        Currency
                        <CurrencyPicker
                            variant="field"
                            assets={assets}
                            assetId={assetId}
                            onAssetId={setSelected}
                            disabled={locked || isLoading}
                        />
                    </div>
                    <label className="grid min-w-0 gap-1.5">
                        Total
                        <Input
                            required
                            inputMode="decimal"
                            placeholder="0"
                            value={total}
                            onChange={(e) => setTotal(e.target.value)}
                        />
                    </label>
                </div>
                {!asset && (
                    <p role="status">
                        {isLoading
                            ? "Loading currencies…"
                            : isError
                              ? "Could not load currencies."
                              : "Choose a currency to continue."}
                    </p>
                )}
                <label className="grid gap-1.5">
                    Split by
                    <select
                        className={selectClass}
                        value={mode}
                        onChange={(e) => setMode(e.target.value as SplitMode)}
                    >
                        {Object.entries(modes).map(([key, label]) => (
                            <option key={key} value={key}>
                                {label}
                            </option>
                        ))}
                    </select>
                </label>
                {mode === "adjustment" && (
                    <p className="text-muted-foreground">
                        Enter extra costs or discounts, like +1 or −2. Leave the
                        others blank to split the rest equally.
                    </p>
                )}
                {mode === "shares" && (
                    <p className="text-muted-foreground">
                        Someone with 2 shares pays twice as much as someone with
                        1.
                    </p>
                )}
                {showSummary && split && (
                    <p
                        role="status"
                        className="bg-muted break-words rounded-lg px-3 py-2 font-medium tabular-nums"
                    >
                        {split.error ?? split.summary}
                    </p>
                )}
                <div className="min-w-0 divide-y rounded-lg border px-3">
                    {members.map((name, i) => (
                        <div
                            key={name}
                            className="grid min-h-12 grid-cols-2 items-center gap-2 py-2"
                        >
                            <label className="col-span-2 flex min-w-0 items-center gap-2">
                                {mode === "equal" && (
                                    <input
                                        type="checkbox"
                                        className="size-5 shrink-0"
                                        checked={inputs[i] === "1"}
                                        onChange={(e) =>
                                            update(
                                                name,
                                                e.target.checked ? "1" : "0",
                                            )
                                        }
                                    />
                                )}
                                <span className="min-w-0 flex-1 break-all">
                                    {name}
                                </span>
                                {mode !== "equal" && (
                                    <Input
                                        className="w-1/2 text-right tabular-nums"
                                        aria-label={`${modes[mode]} for ${name}`}
                                        inputMode={
                                            mode === "adjustment"
                                                ? "text"
                                                : "decimal"
                                        }
                                        required={mode === "shares"}
                                        value={inputs[i]}
                                        placeholder={
                                            mode === "percentages" ? "%" : "0"
                                        }
                                        onChange={(e) =>
                                            update(name, e.target.value)
                                        }
                                    />
                                )}
                            </label>
                            {asset && split?.shares && (
                                <span className="text-muted-foreground col-span-2 break-all text-right tabular-nums">
                                    Share:{" "}
                                    {rawToFixed(
                                        BigInt(split.shares[i]),
                                        asset.precision,
                                    )}{" "}
                                    {asset.symbol}
                                </span>
                            )}
                        </div>
                    ))}
                </div>
                {!showSummary && total && split?.error && (
                    <p role="status" className="text-destructive">
                        {split.error}
                    </p>
                )}
                {failed && (
                    <p role="alert" className="text-destructive">
                        Could not save this expense. Please try again.
                    </p>
                )}
                <div className="flex flex-wrap justify-end gap-2">
                    <Button
                        type="button"
                        variant="outline"
                        disabled={locked}
                        onClick={onCancel}
                    >
                        Cancel
                    </Button>
                    <Button type="submit" disabled={locked || !ready}>
                        {locked
                            ? "Saving…"
                            : expense
                              ? "Save changes"
                              : "Save expense"}
                    </Button>
                </div>
            </fieldset>
        </form>
    );
}
