import { RowSelectionState } from "@tanstack/react-table";
import { Info } from "lucide-react";

import { ConfirmationForm } from "@/components/forms/confirmation-form";

import { PackageInfo } from "@/types";

import {
    Accordion,
    AccordionContent,
    AccordionItem,
    AccordionTrigger,
} from "@shared/shadcn/ui/accordion";
import {
    Popover,
    PopoverContent,
    PopoverTrigger,
} from "@shared/shadcn/ui/popover";

import { Input } from "@shared/shadcn/ui/input";
import { Label } from "@shared/shadcn/ui/label";

import { type ChoiceFields } from "@/lib/boot-opening";
import { type Covers } from "@/lib/signup-count";

import { type BootTemplate } from "../hooks/use-templated-packages";

interface ChipProps {
    label: string;
    value: string;
    hint?: string;
}

const Chip = ({ label, value, hint }: ChipProps) => (
    <div className="w-full truncate rounded-md border p-2 text-right sm:w-60">
        <div className="text-muted-foreground text-sm">{label}</div>
        <div className="flex items-center justify-end space-x-1">
            <div>{value}</div>
            {hint ? (
                <Popover>
                    <PopoverTrigger>
                        <Info size={16} />
                    </PopoverTrigger>
                    <PopoverContent>{hint}</PopoverContent>
                </Popover>
            ) : null}
        </div>
    </div>
);

interface Props {
    template: BootTemplate;
    bpName: string;
    rows: RowSelectionState;
    setRows: React.Dispatch<React.SetStateAction<RowSelectionState>>;
    packages: PackageInfo[];
    /** The sign-up choices, where the boot opens sign-up (src/lib/boot-opening.ts). */
    signup?: {
        fields: ChoiceFields;
        onChange: (change: Partial<ChoiceFields>) => void;
        withPot: boolean;
        /** Why the boot cannot be sent with these amounts; then there is no count. */
        refusal?: string;
        line?: string;
        limit?: string;
        covers?: Covers;
    };
}

const AMOUNTS: { field: keyof ChoiceFields; label: string }[] = [
    { field: "gift", label: "Gift to each new person" },
    { field: "fund", label: "Paid into the sign-up account" },
    { field: "pot", label: "Paid into the miner's pot" },
];

const templateLabel: Record<BootTemplate, string> = {
    dev: "Developer",
    prod: "Production",
    priv: "Private",
};

const accountTypeHint: Record<BootTemplate, string> = {
    dev: "Creating a network with the Development template creates your account in an insecure keyless mode. The account is automatically imported into the accounts app in the current device's web browser.",
    prod: "Creating a network with the Production template automatically generates a keypair for your account. The account is automatically imported into the accounts app in the current device's web browser.",
    priv: "Creating a network with the Private template automatically generates a keypair for your account. The account is automatically imported into the accounts app in the current device's web browser.",
};

export const InstallationSummary = ({
    template,
    bpName,
    rows,
    setRows,
    packages,
    signup,
}: Props) => {
    const isDev = template === "dev";
    return (
        <div>
            <div className="grid grid-cols-1 gap-6 py-2 sm:grid-cols-2">
                <div>
                    <h1 className="text-2xl font-semibold tracking-tight">
                        Installation summary
                    </h1>
                    {signup && (
                        <div className="mt-4 grid gap-2" data-testid="create-signup">
                            <p className="text-muted-foreground text-sm">
                                For new people, in PSI. You can leave these as they are.
                            </p>
                            {AMOUNTS.filter(({ field }) => field !== "pot" || signup.withPot).map(({ field, label }) => (
                                <div key={field} className="flex items-center justify-between gap-3">
                                    <Label htmlFor={`create-${field}`} className="text-sm font-normal">
                                        {label}
                                    </Label>
                                    <Input
                                        id={`create-${field}`}
                                        data-testid={`create-${field}`}
                                        className="h-8 w-32 shrink-0 text-right"
                                        inputMode="decimal"
                                        autoComplete="off"
                                        value={signup.fields[field]}
                                        onChange={(e) => signup.onChange({ [field]: e.target.value })}
                                    />
                                </div>
                            ))}
                            {signup.refusal ? (
                                <p className="text-destructive text-sm" data-testid="create-signup-refused">
                                    {signup.refusal}
                                </p>
                            ) : (
                                <p
                                    className="text-sm"
                                    data-testid="create-signup-covers"
                                    data-count={signup.covers ? String(signup.covers.count) : ""}
                                    data-each={signup.covers ? String(signup.covers.each) : ""}
                                >
                                    {signup.line}
                                    {signup.limit && (
                                        <span className="text-muted-foreground block" data-testid="create-signup-limit">
                                            {signup.limit}
                                        </span>
                                    )}
                                </p>
                            )}
                        </div>
                    )}
                </div>
                <div className="flex sm:flex-row-reverse">
                    <div className="grid w-full grid-cols-2 gap-3 sm:flex sm:w-auto sm:flex-col">
                        <Chip
                            label="Template"
                            value={templateLabel[template]}
                        />
                        <Chip label="Block Producer Name" value={bpName} />
                        <Chip
                            label="Account Type"
                            value={isDev ? "Insecure" : "Secure"}
                            hint={accountTypeHint[template]}
                        />
                        <Chip
                            label="Block signing key"
                            value="The node's vault"
                            hint="The node signs its blocks with the key in its vault, which your passkey unlocked."
                        />
                    </div>
                </div>
            </div>
            <div className="max-h-full ">
                <Accordion type="single" collapsible>
                    <AccordionItem value="item-1">
                        <AccordionTrigger className="w-60">
                            Advanced
                        </AccordionTrigger>
                        <AccordionContent>
                            <ConfirmationForm
                                rowSelection={rows}
                                onRowSelectionChange={setRows}
                                packages={packages}
                            />
                        </AccordionContent>
                    </AccordionItem>
                </Accordion>
            </div>
        </div>
    );
};
