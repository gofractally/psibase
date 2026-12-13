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

import { type BootTemplate } from "../hooks/use-templated-packages";

interface ChipProps {
    label: string;
    value: string;
    hint?: string;
}

const Chip = ({ label, value, hint }: ChipProps) => (
    <div className="w-60 truncate rounded-md border p-2 text-right">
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
}

const templateLabel: Record<BootTemplate, string> = {
    dev: "Developer",
    prod: "Production",
    priv: "Private",
};

/** The same on every template: the account is booted with no key, and claimed after the boot (gofractally/psibase#2529). */
const accountHint =
    "The chain is booted with your account on it and no key of its own. Right after the boot you claim it: you make your account passkey in the network's Vault, and the account takes that passkey's keys. No key is shown, saved or typed here.";

export const InstallationSummary = ({
    template,
    bpName,
    rows,
    setRows,
    packages,
}: Props) => {
    return (
        <div>
            <div className="grid grid-cols-1 gap-6 py-2 sm:grid-cols-2">
                <h1 className="text-2xl font-semibold tracking-tight">
                    Installation summary
                </h1>
                <div className="flex flex-row-reverse ">
                    <div className="flex flex-col gap-3  ">
                        <Chip
                            label="Template"
                            value={templateLabel[template]}
                        />
                        <Chip label="Block Producer Name" value={bpName} />
                        <Chip
                            label="Your account"
                            value="Claimed after the boot"
                            hint={accountHint}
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
