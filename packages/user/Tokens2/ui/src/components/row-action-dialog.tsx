import type { Draft, Form, GroupRow, RowAction } from "@/lib/groups";

import { useQuery } from "@tanstack/react-query";
import { useState } from "react";

import { Said } from "@/components/balance-groups";

import { askForm } from "@/hooks/use-groups";
import { withTyped } from "@/lib/groups";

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

// WHAT A ROW'S ACTION ASKS BEFORE IT IS DONE (a memo with a claim, an
// amount to withdraw, the terms of a token accepted with its first
// payment): the wallet's client plugin's own form for the row's draft
// (`form`), drawn as it is. Its title, the sentence that says what it
// does, its fields, what is wrong with what was typed, and the word on
// the button are the plugin's; the terminal view asks the same form.

/** The fields of the form, with what was typed, and the way to do it. */
const Fields = ({
    user,
    action,
    first,
    pending,
    onClose,
    onPlace,
}: {
    user: string;
    action: RowAction;
    /** The form as it was asked when the dialog opened. */
    first: Form;
    pending: boolean;
    onClose: () => void;
    onPlace: (draft: Draft, form: Form) => void;
}) => {
    const [draft, setDraft] = useState<Draft>(action.draft);
    // Asked again with what was typed: the plugin says what is wrong.
    const asked = useQuery({
        queryKey: ["row-form", user, JSON.stringify(draft)],
        queryFn: () => askForm(user, draft),
        placeholderData: (previous) => previous,
        staleTime: 0,
        retry: false,
    });
    const form = asked.data ?? first;
    // What the row held when it was read: the most a withdrawal may be.
    const most = typeof draft.second === "string" ? draft.second : "";
    const typed = (field: string): string => {
        const member =
            field === "token" ? "token_text" : field === "type" ? "type_text" : field;
        const value = draft[member];
        return typeof value === "string" ? value : "";
    };
    const ready = form.ready && !asked.isFetching && !asked.isError;

    return (
        <form
            className="space-y-4"
            data-testid="row-form"
            data-kind={form.kind}
            onSubmit={(e) => {
                e.preventDefault();
                if (!ready || pending) return;
                onPlace(draft, form);
            }}
        >
            {form.problem !== "" && (
                <p className="text-destructive text-sm" data-testid="form-problem">
                    <Said text={form.problem} names={form.names} />
                </p>
            )}
            {form.fields.map((field) =>
                field.fixed ? (
                    // Not the user's to change (what leaves only whole).
                    <div key={field.name} className="space-y-1.5">
                        <div className="text-sm font-medium">{field.label}</div>
                        <div className="text-sm tabular-nums" data-testid="form-fixed">
                            {field.value} {field.unit}
                        </div>
                    </div>
                ) : (
                    <div key={field.name} className="space-y-1.5">
                        <Label htmlFor={`row-form-${field.name}`}>
                            {field.label}
                        </Label>
                        <div className="flex items-center gap-2">
                            <Input
                                id={`row-form-${field.name}`}
                                value={typed(field.name)}
                                onChange={(e) =>
                                    setDraft((was) =>
                                        withTyped(was, field.name, e.target.value),
                                    )
                                }
                                inputMode={
                                    field.name === "amount" ? "decimal" : undefined
                                }
                                autoComplete="off"
                                placeholder={field.placeholder}
                            />
                            {field.unit !== "" && (
                                <span className="text-muted-foreground text-sm">
                                    {field.unit}
                                </span>
                            )}
                            {field.name === "amount" && most !== "" && (
                                <Button
                                    type="button"
                                    variant="outline"
                                    onClick={() =>
                                        setDraft((was) =>
                                            withTyped(was, "amount", most),
                                        )
                                    }
                                >
                                    Max
                                </Button>
                            )}
                        </div>
                        {field.problem !== "" &&
                            field.value === typed(field.name) && (
                                <p
                                    className="text-destructive text-sm"
                                    data-testid="field-problem"
                                >
                                    {field.problem}
                                </p>
                            )}
                    </div>
                ),
            )}
            {form.caution !== "" && (
                <p className="text-sm text-amber-600 dark:text-amber-400">
                    <Said text={form.caution} names={form.names} />
                </p>
            )}
            {asked.isError && (
                <p className="text-destructive text-sm">
                    {(asked.error as Error).message}
                </p>
            )}
            <DialogFooter>
                <Button type="button" variant="outline" onClick={onClose}>
                    Cancel
                </Button>
                <Button
                    type="submit"
                    disabled={!ready || pending}
                    data-testid="form-submit"
                >
                    {form.action}
                </Button>
            </DialogFooter>
        </form>
    );
};

/**
 * The dialog of one row's action. `asking`: the row, its action, and the
 * form the plugin answered for the action's draft; `null`: closed.
 */
export const RowActionDialog = ({
    user,
    asking,
    pending,
    onClose,
    onPlace,
}: {
    user: string;
    asking: { row: GroupRow; action: RowAction; form: Form } | null;
    pending: boolean;
    onClose: () => void;
    onPlace: (draft: Draft, form: Form) => void;
}) => (
    <Dialog open={asking !== null} onOpenChange={(open) => !open && onClose()}>
        <DialogContent>
            {asking && (
                <>
                    <DialogHeader>
                        <DialogTitle>{asking.form.title}</DialogTitle>
                        {asking.form.note !== "" && (
                            <DialogDescription>
                                <Said
                                    text={asking.form.note}
                                    names={asking.form.names}
                                />
                            </DialogDescription>
                        )}
                    </DialogHeader>
                    <Fields
                        // (Starts from the row's draft each time it opens.)
                        key={`${asking.row.key}/${asking.action.label}`}
                        user={user}
                        action={asking.action}
                        first={asking.form}
                        pending={pending}
                        onClose={onClose}
                        onPlace={onPlace}
                    />
                </>
            )}
        </DialogContent>
    </Dialog>
);
