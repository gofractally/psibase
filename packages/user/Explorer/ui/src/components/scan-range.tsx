import type { ScannedRange } from "@/lib/types";

import { formatNumber } from "@/lib/format";

import { Button } from "@shared/shadcn/ui/button";

interface Props {
    scanned: ScannedRange | undefined;
    /** Whether the range shown ends at the newest block. */
    latest: boolean;
    onOlder: (before: number) => void;
    onLatest: () => void;
}

/** Which blocks a look back through the headers covered, and how to go on. */
export const ScanRange = ({ scanned, latest, onOlder, onLatest }: Props) => (
    <div className="flex flex-wrap items-center gap-2">
        <span className="text-muted-foreground text-xs">
            {scanned && scanned.last > 0
                ? `Looked at blocks #${formatNumber(scanned.first)} to #${formatNumber(scanned.last)}`
                : "No blocks to look at"}
        </span>
        <Button
            size="sm"
            variant="outline"
            className="h-7 text-xs"
            disabled={!scanned?.hasOlder}
            onClick={() => scanned && onOlder(scanned.first)}
        >
            Look further back
        </Button>
        <Button
            size="sm"
            variant="ghost"
            className="h-7 text-xs"
            disabled={latest}
            onClick={onLatest}
        >
            Latest
        </Button>
    </div>
);
