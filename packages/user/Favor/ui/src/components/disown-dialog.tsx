import { useEffect, useState } from "react";

import { TriangleAlert } from "lucide-react";

import { useDisown } from "@/hooks/use-favor-mutations";
import {
    amountPlaceholder,
    formatRawAmount,
    humanToRaw,
} from "@/lib/amount";
import { amountFieldValidator, useAppForm } from "@/lib/form";

import { Button } from "@shared/shadcn/ui/button";
import { Checkbox } from "@shared/shadcn/ui/checkbox";
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@shared/shadcn/ui/dialog";

const MEMO_MAX_BYTES = 80;

function memoError(value: string): string | undefined {
    return new TextEncoder().encode(value).length > MEMO_MAX_BYTES
        ? `Keep it to ${MEMO_MAX_BYTES} bytes or fewer`
        : undefined;
}

export type DisownTarget = {
    creditor: string;
    /** Name to show for the creditor. */
    display: string;
    assetId: number;
    /** What you owe them, raw units. */
    maxRaw: string;
    symbol: string;
    precision: number;
};

/**
 * The debtor reduces their own debt to one account, for when something went
 * wrong. The creditor does not sign. It never goes below zero, and the chain
 * caps the amount at what is owed.
 */
export function DisownDialog({
    open,
    onOpenChange,
    target,
}: {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    target: DisownTarget | null;
}) {
    const disown = useDisown();
    const [understood, setUnderstood] = useState(false);
    const precision = target?.precision ?? 0;
    const maxHuman = target
        ? formatRawAmount(target.maxRaw, target.precision).replace(/,/g, "")
        : "0";

    const form = useAppForm({
        defaultValues: { amount: "", memo: "" },
        onSubmit: async ({ value }) => {
            if (!target) return;
            await disown.mutateAsync({
                creditor: target.creditor,
                assetId: target.assetId,
                amount: value.amount.trim(),
                memo: value.memo.trim(),
            });
            onOpenChange(false);
        },
    });

    useEffect(() => {
        if (!open) return;
        form.reset({ amount: "", memo: "" });
        setUnderstood(false);
        // form identity is stable; reset when the dialog target changes.
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [open, target?.creditor, target?.assetId]);

    const name = target?.display ?? "this account";

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="border-destructive/60 sm:max-w-md">
                <DialogHeader>
                    <DialogTitle className="text-destructive flex items-center gap-2">
                        <TriangleAlert className="size-5" />
                        Disown debt
                    </DialogTitle>
                    <DialogDescription>
                        Reduce what you owe{" "}
                        <span className="text-foreground font-medium">
                            {name}
                        </span>{" "}
                        in {target?.symbol ?? "this asset"}. They do not sign
                        and nobody is paid. This is only for when something
                        went wrong, like a deposit booked by mistake.
                    </DialogDescription>
                </DialogHeader>

                {target ? (
                    <form
                        className="grid gap-4"
                        onSubmit={(e) => {
                            e.preventDefault();
                            e.stopPropagation();
                            void form.handleSubmit();
                        }}
                    >
                        <div className="border-destructive/40 bg-destructive/10 text-destructive rounded-lg border px-3 py-2 text-sm">
                            You owe {name}{" "}
                            <span className="font-mono font-semibold tabular-nums">
                                {maxHuman} {target.symbol}
                            </span>
                            . You can take that down to zero and no further.
                            This cannot be undone.
                        </div>

                        <form.AppField
                            name="amount"
                            validators={{
                                onChange: ({ value }) => {
                                    if (!String(value).trim()) return undefined;
                                    const base = amountFieldValidator(
                                        precision,
                                        { allowZero: false },
                                    )({ value });
                                    if (base) return base;
                                    const raw = humanToRaw(
                                        String(value),
                                        precision,
                                    );
                                    if (raw > BigInt(target.maxRaw || "0")) {
                                        return `You only owe ${maxHuman} ${target.symbol}`;
                                    }
                                    return undefined;
                                },
                                onSubmit: ({ value }) => {
                                    const base = amountFieldValidator(
                                        precision,
                                        { allowZero: false },
                                    )({ value });
                                    if (base) return base;
                                    const raw = humanToRaw(
                                        String(value),
                                        precision,
                                    );
                                    return raw > BigInt(target.maxRaw || "0")
                                        ? `You only owe ${maxHuman} ${target.symbol}`
                                        : undefined;
                                },
                            }}
                            children={(field) => (
                                <div className="grid gap-1.5">
                                    <field.TextField
                                        label={`Amount to disown (${target.symbol})`}
                                        inputMode="decimal"
                                        placeholder={amountPlaceholder(
                                            precision,
                                        )}
                                    />
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        size="sm"
                                        className="text-muted-foreground w-fit"
                                        onClick={() =>
                                            field.handleChange(maxHuman)
                                        }
                                    >
                                        All {maxHuman} {target.symbol}
                                    </Button>
                                </div>
                            )}
                        />

                        <form.AppField
                            name="memo"
                            validators={{
                                onChange: ({ value }) => memoError(value),
                                onSubmit: ({ value }) => memoError(value),
                            }}
                            children={(field) => (
                                <field.TextField
                                    label="Memo"
                                    description={`Why you are doing this. ${name} sees it in their history.`}
                                    placeholder="Booked by mistake, wrong amount…"
                                />
                            )}
                        />

                        <label
                            htmlFor="disown-understood"
                            className="border-destructive/40 bg-destructive/5 hover:bg-destructive/10 flex cursor-pointer items-start gap-3 rounded-lg border p-3 text-sm leading-snug transition-colors"
                        >
                            <Checkbox
                                id="disown-understood"
                                checked={understood}
                                onCheckedChange={(checked) =>
                                    setUnderstood(checked === true)
                                }
                                className="border-destructive/70 data-[state=checked]:border-destructive data-[state=checked]:bg-destructive focus-visible:ring-destructive/30 mt-0.5 size-5 data-[state=checked]:text-white"
                            />
                            <span>
                                I understand this can't be undone, and that{" "}
                                <span className="font-medium">{name}</span>{" "}
                                will see it in their history.
                            </span>
                        </label>

                        <DialogFooter>
                            <Button
                                type="button"
                                variant="outline"
                                onClick={() => onOpenChange(false)}
                            >
                                Cancel
                            </Button>
                            <Button
                                type="submit"
                                variant="destructive"
                                disabled={!understood || disown.isPending}
                            >
                                {disown.isPending
                                    ? "Disowning…"
                                    : "Disown debt"}
                            </Button>
                        </DialogFooter>
                    </form>
                ) : null}
            </DialogContent>
        </Dialog>
    );
}
