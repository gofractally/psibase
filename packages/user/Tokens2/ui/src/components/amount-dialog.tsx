import { type ReactNode, useState } from "react";

import { formatAmount, isZero, normalizeAmount, toUnits } from "@/lib/decimal";
import { ACCOUNT_PATTERN } from "@/lib/wallet";

import { Button } from "@shared/shadcn/ui/button";
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@shared/shadcn/ui/dialog";
import { Input } from "@shared/shadcn/ui/input";
import { Label } from "@shared/shadcn/ui/label";

import { MemoField, memoTooLong } from "./memo-field";

export type AmountDialogValues = {
    /** With exactly the token's decimal places. */
    amount: string;
    account: string;
    memo: string;
};

interface Props {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    title: string;
    description?: ReactNode;
    precision: number;
    /** The most that can be entered; adds a Max button. */
    max?: string;
    /** Ask for an account too, under this label. */
    accountLabel?: string;
    askMemo?: boolean;
    confirmLabel: string;
    destructive?: boolean;
    pending: boolean;
    onSubmit: (values: AmountDialogValues) => void;
}

const Form = ({
    precision,
    max,
    accountLabel,
    askMemo,
    confirmLabel,
    destructive,
    pending,
    onSubmit,
    onOpenChange,
}: Omit<Props, "open" | "title" | "description">) => {
    const [amount, setAmount] = useState("");
    const [account, setAccount] = useState("");
    const [memo, setMemo] = useState("");

    const normalized = normalizeAmount(amount, precision);
    const maxUnits = max === undefined ? null : toUnits(max, precision);
    let amountError: string | null = null;
    if (amount.trim() !== "") {
        if (normalized === null) {
            amountError =
                precision === 0
                    ? "Enter a whole number."
                    : `Enter a number with at most ${precision} decimal places.`;
        } else if (isZero(normalized)) {
            amountError = "Enter more than zero.";
        } else if (
            maxUnits !== null &&
            (toUnits(normalized, precision) ?? 0n) > maxUnits
        ) {
            amountError = `The most is ${formatAmount(max!)}.`;
        }
    }
    const accountOk = !accountLabel || ACCOUNT_PATTERN.test(account.trim());
    const ready =
        normalized !== null &&
        amountError === null &&
        accountOk &&
        !memoTooLong(memo);

    return (
        <form
            className="space-y-4"
            onSubmit={(e) => {
                e.preventDefault();
                if (!ready || pending || normalized === null) return;
                onSubmit({
                    amount: normalized,
                    account: account.trim(),
                    memo,
                });
            }}
        >
            {accountLabel && (
                <div className="space-y-1.5">
                    <Label htmlFor="amount-dialog-account">
                        {accountLabel}
                    </Label>
                    <Input
                        id="amount-dialog-account"
                        value={account}
                        onChange={(e) => setAccount(e.target.value)}
                        autoComplete="off"
                        autoCapitalize="none"
                        spellCheck={false}
                    />
                </div>
            )}
            <div className="space-y-1.5">
                <Label htmlFor="amount-dialog-amount">Amount</Label>
                <div className="flex gap-2">
                    <Input
                        id="amount-dialog-amount"
                        value={amount}
                        onChange={(e) => setAmount(e.target.value)}
                        inputMode="decimal"
                        autoComplete="off"
                        placeholder="0"
                    />
                    {max !== undefined && (
                        <Button
                            type="button"
                            variant="outline"
                            onClick={() => setAmount(max)}
                        >
                            Max
                        </Button>
                    )}
                </div>
                {amountError && (
                    <p className="text-destructive text-sm">{amountError}</p>
                )}
            </div>
            {askMemo && (
                <MemoField
                    id="amount-dialog-memo"
                    value={memo}
                    onChange={setMemo}
                />
            )}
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
                    variant={destructive ? "destructive" : "default"}
                    disabled={!ready || pending}
                >
                    {confirmLabel}
                </Button>
            </DialogFooter>
        </form>
    );
};

/** Asks for an amount of one token, and optionally an account and a memo. */
export const AmountDialog = ({
    open,
    onOpenChange,
    title,
    description,
    ...form
}: Props) => (
    <Dialog open={open} onOpenChange={onOpenChange}>
        <DialogContent>
            <DialogHeader>
                <DialogTitle>{title}</DialogTitle>
                {description && (
                    <DialogDescription>{description}</DialogDescription>
                )}
            </DialogHeader>
            {/* Mounted only while open, so it starts empty each time. */}
            {open && <Form {...form} onOpenChange={onOpenChange} />}
        </DialogContent>
    </Dialog>
);
