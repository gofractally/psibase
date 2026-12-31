import { colorFor } from "@/lib/colors";

import { cn } from "@shared/lib/utils";

interface Props {
    name: string;
    className?: string;
    dot?: boolean;
    mono?: boolean;
}

export const AccountName = ({ name, className, dot = true, mono = true }: Props) => {
    if (!name) {
        return (
            <span
                className={cn(
                    "text-muted-foreground inline-flex items-center gap-1.5 text-xs italic",
                    className,
                )}
            >
                system
            </span>
        );
    }
    return (
        <span
            className={cn(
                "text-foreground/90 inline-flex items-center gap-1.5",
                mono && "font-mono text-[13px]",
                className,
            )}
        >
            {dot && (
                <span
                    aria-hidden
                    className="inline-block size-2 shrink-0 rounded-full"
                    style={{ backgroundColor: colorFor(name) }}
                />
            )}
            <span className="truncate">{name}</span>
        </span>
    );
};
