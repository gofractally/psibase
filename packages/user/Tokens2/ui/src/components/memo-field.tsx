import { MAX_MEMO_BYTES, byteLength } from "@/lib/decimal";

import { cn } from "@shared/lib/utils";
import { Input } from "@shared/shadcn/ui/input";
import { Label } from "@shared/shadcn/ui/label";

interface Props {
    id: string;
    value: string;
    onChange: (value: string) => void;
    label?: string;
}

export const memoTooLong = (memo: string) => byteLength(memo) > MAX_MEMO_BYTES;

/** A memo with its length as the chain counts it. */
export const MemoField = ({
    id,
    value,
    onChange,
    label = "Memo (optional)",
}: Props) => {
    const used = byteLength(value);
    return (
        <div className="space-y-1.5">
            <div className="flex items-baseline justify-between">
                <Label htmlFor={id}>{label}</Label>
                <span
                    className={cn(
                        "text-xs",
                        used > MAX_MEMO_BYTES
                            ? "text-destructive"
                            : "text-muted-foreground",
                    )}
                >
                    {used} / {MAX_MEMO_BYTES}
                </span>
            </div>
            <Input
                id={id}
                value={value}
                onChange={(e) => onChange(e.target.value)}
                autoComplete="off"
            />
        </div>
    );
};
