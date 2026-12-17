import { useState } from "react";

import { useCommand } from "@/hooks/use-command";
import { FIRST_TRUSTEE_KIND, tagNote, typedTag } from "@/lib/addresses";
import { type TermsArg, commands } from "@/lib/commands";
import { ACCOUNT_PATTERN } from "@/lib/wallet";

import { Button } from "@shared/shadcn/ui/button";
import { Checkbox } from "@shared/shadcn/ui/checkbox";
import { Input } from "@shared/shadcn/ui/input";
import { Label } from "@shared/shadcn/ui/label";

const NO_TERMS: TermsArg = {
    trusteeWithdraws: true,
    beneficiaryWithdraws: false,
    strangersDeposit: false,
    keptAtZero: false,
    allOrNothing: false,
};

/**
 * A trustee opens an escrow in its own name before anybody funds it: for
 * whom, of which kind, on which terms. Only its trustee creates an escrow;
 * the terms are fixed from then on.
 */
export const SetUpEscrow = ({
    tokenId,
    me,
    onDone,
}: {
    tokenId: number;
    me: string;
    onDone: () => void;
}) => {
    const [open, setOpen] = useState(false);
    const [beneficiary, setBeneficiary] = useState("");
    const [kind, setKind] = useState(String(FIRST_TRUSTEE_KIND));
    const [name, setName] = useState("");
    const [terms, setTerms] = useState<TermsArg>(NO_TERMS);
    const [order, setOrder] = useState(true);

    const setUp = useCommand(commands.setUpEscrow, {
        toast: {
            loading: "Setting the escrow up",
            success: "The escrow is set up",
            error: "Could not set it up",
        },
        onSuccess: () => {
            setOpen(false);
            onDone();
        },
    });

    const who = beneficiary.trim();
    const kindNumber = /^\d{1,3}$/.test(kind.trim()) ? Number(kind) : NaN;
    // A tag as a person types one: nothing, a number, or a word (which is
    // put in lower case as it is typed) that is turned into its number:
    // the escrow is listed by the NUMBER, and the note under the field
    // says which. The sentence for anything else is the plugin's.
    const { tag, problem: tagProblem } = typedTag(name);
    const note = tagNote(name);
    const problem = !ACCOUNT_PATTERN.test(who)
        ? who === ""
            ? null
            : "That is not an account's name."
        : !(kindNumber >= FIRST_TRUSTEE_KIND && kindNumber <= 255)
          ? `A kind of your own is a number from ${FIRST_TRUSTEE_KIND} to 255.`
          : tagProblem !== undefined
            ? `${tagProblem[0].toUpperCase()}${tagProblem.slice(1)}.`
            : !terms.trusteeWithdraws && !terms.beneficiaryWithdraws
              ? "Somebody has to be able to take the funds out: you, the beneficiary, or both."
              : !order && !terms.keptAtZero
                ? "An empty escrow stays only if it is kept when empty or has your standing order: choose one."
                : null;
    const ready = who !== "" && problem === null;

    const term = (key: keyof TermsArg, label: string) => (
        <div className="flex items-center gap-2">
            <Checkbox
                id={`set-up-${key}`}
                checked={terms[key]}
                onCheckedChange={(on) =>
                    setTerms((was) => ({ ...was, [key]: on === true }))
                }
            />
            <Label htmlFor={`set-up-${key}`} className="font-normal">
                {label}
            </Label>
        </div>
    );

    if (!open) {
        return (
            <div className="mx-5 mb-4">
                <Button
                    variant="outline"
                    size="sm"
                    className="rounded-xl"
                    data-testid="set-up-escrow-open"
                    onClick={() => setOpen(true)}
                >
                    Set up an escrow
                </Button>
            </div>
        );
    }
    return (
        <form
            className="bg-muted/40 mx-5 mb-4 space-y-3 rounded-2xl px-3.5 py-3"
            data-testid="set-up-escrow"
            onSubmit={(e) => {
                e.preventDefault();
                if (!ready || setUp.isPending || tag === undefined) return;
                setUp.mutate([tokenId, who, kindNumber, tag, terms, order]);
            }}
        >
            <div>
                <div className="text-sm font-semibold">Set up an escrow</div>
                <p className="text-muted-foreground text-xs">
                    You will hold it, as {me}, for the account you name. It
                    starts empty; its terms cannot be changed afterwards.
                </p>
            </div>
            <div className="grid gap-3 sm:grid-cols-3">
                <div className="space-y-1.5">
                    <Label htmlFor="set-up-beneficiary">For (account)</Label>
                    <Input
                        id="set-up-beneficiary"
                        value={beneficiary}
                        onChange={(e) => setBeneficiary(e.target.value)}
                        autoComplete="off"
                        autoCapitalize="none"
                        spellCheck={false}
                    />
                </div>
                <div className="space-y-1.5">
                    <Label htmlFor="set-up-kind">Kind (a number)</Label>
                    <Input
                        id="set-up-kind"
                        value={kind}
                        onChange={(e) => setKind(e.target.value)}
                        inputMode="numeric"
                        autoComplete="off"
                    />
                </div>
                <div className="space-y-1.5">
                    <Label htmlFor="set-up-tag">Tag (optional: a number)</Label>
                    <Input
                        id="set-up-tag"
                        value={name}
                        onChange={(e) => setName(e.target.value.toLowerCase())}
                        autoComplete="off"
                        autoCapitalize="none"
                        spellCheck={false}
                        aria-describedby="set-up-tag-note"
                    />
                </div>
            </div>
            <p
                id="set-up-tag-note"
                className="text-muted-foreground text-xs"
                data-testid="set-up-tag-note"
            >
                {note}
            </p>
            <div className="space-y-2">
                {term("trusteeWithdraws", "I may withdraw")}
                {term("beneficiaryWithdraws", "The beneficiary may withdraw")}
                {term("strangersDeposit", "Anyone may deposit")}
                {term("keptAtZero", "Kept when empty")}
                {term("allOrNothing", "All or nothing: it leaves only whole")}
                <div className="flex items-center gap-2">
                    <Checkbox
                        id="set-up-order"
                        checked={order}
                        onCheckedChange={(on) => setOrder(on === true)}
                    />
                    <Label htmlFor="set-up-order" className="font-normal">
                        Place my standing order: every transfer out of it can
                        be proven to another chain
                    </Label>
                </div>
            </div>
            {problem && (
                <p className="text-destructive text-sm" data-testid="set-up-problem">
                    {problem}
                </p>
            )}
            <div className="flex gap-2">
                <Button
                    type="submit"
                    size="sm"
                    className="rounded-xl"
                    disabled={!ready || setUp.isPending}
                >
                    Set it up
                </Button>
                <Button
                    type="button"
                    size="sm"
                    variant="ghost"
                    className="rounded-xl"
                    onClick={() => setOpen(false)}
                >
                    Cancel
                </Button>
            </div>
        </form>
    );
};
