import { type ReactNode, useState } from "react";

import { Button } from "@shared/shadcn/ui/button";
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@shared/shadcn/ui/dialog";

import { MemoField, memoTooLong } from "./memo-field";

interface Props {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    title: string;
    description?: ReactNode;
    confirmLabel: string;
    pending: boolean;
    onSubmit: (memo: string) => void;
}

const Form = ({
    confirmLabel,
    pending,
    onSubmit,
    onOpenChange,
}: Omit<Props, "open" | "title" | "description">) => {
    const [memo, setMemo] = useState("");
    return (
        <form
            className="space-y-4"
            onSubmit={(e) => {
                e.preventDefault();
                if (pending || memoTooLong(memo)) return;
                onSubmit(memo);
            }}
        >
            <MemoField id="memo-dialog-memo" value={memo} onChange={setMemo} />
            <DialogFooter>
                <Button
                    type="button"
                    variant="outline"
                    onClick={() => onOpenChange(false)}
                >
                    Cancel
                </Button>
                <Button type="submit" disabled={pending || memoTooLong(memo)}>
                    {confirmLabel}
                </Button>
            </DialogFooter>
        </form>
    );
};

/**
 * Asks what the user wants to say with something that moves a whole
 * amount: claiming a payment that waits, sending it back, taking it back.
 * The memo is kept with that movement in both accounts' history.
 */
export const MemoDialog = ({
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
