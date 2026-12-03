import type { ActivityRow } from "@/lib/plugin";

import dayjs from "dayjs";
import {
    ArrowDown,
    ArrowUp,
    Clock,
    Landmark,
    type LucideIcon,
    Plus,
    X,
} from "lucide-react";
import { Link } from "react-router-dom";

import { Said, figureOf } from "@/components/said";

import { cn } from "@shared/lib/utils";

/** How an entry's figure is set, by what it did to the balance. */
const EFFECT: Record<string, string> = {
    in: "text-emerald-500",
    out: "",
    none: "text-muted-foreground",
};

/** The sign of an entry: which way, or what kind of thing it was. */
const iconOf = (row: ActivityRow): LucideIcon => {
    if (row.kind === "minted") return Plus;
    if (row.kind === "burned" || row.kind === "recalled") return X;
    if (row.effect === "in") return ArrowDown;
    if (row.effect === "out") return ArrowUp;
    if (row.kind === "credited" || row.kind === "debited") return Clock;
    return Landmark;
};

// The day and the clock are the reader's own (their time zone, their
// language): the plugin gives the time, the page writes it.

/** The day an entry belongs under: Today, Yesterday, or its date. */
export const dayOf = (time: string, now = dayjs()) => {
    const at = dayjs(time);
    if (!time || !at.isValid()) return "Time not known";
    if (at.isSame(now, "day")) return "Today";
    if (at.isSame(now.subtract(1, "day"), "day")) return "Yesterday";
    return at.format(at.isSame(now, "year") ? "D MMMM" : "D MMMM YYYY");
};

const clockOf = (time: string) =>
    time && dayjs(time).isValid() ? dayjs(time).format("LT") : "Time not known";

/**
 * One movement, as the plugin says it: its sentence (with the accounts
 * it names marked), what was written with it (as written), and its figure
 * with the sign of what it did to the balance.
 */
export const ActivityEntry = ({
    row,
    showToken,
}: {
    row: ActivityRow;
    /** Name the token under the figure: off on a token's own screen. */
    showToken: boolean;
}) => {
    const Icon = iconOf(row);
    const [figure, token] = figureOf(row.amount, row.token_name);
    return (
        <li className="flex items-center gap-3 px-3.5 py-2.5">
            <span className="bg-muted flex size-[34px] shrink-0 items-center justify-center rounded-full">
                <Icon className="size-4" />
            </span>
            <div className="min-w-0 flex-1">
                <div className="text-sm font-semibold">
                    <Said text={row.title} names={row.names} />
                </div>
                <div className="text-muted-foreground flex gap-1.5 text-xs">
                    {row.memo && (
                        <span className="truncate" data-testid="memo">
                            {row.memo}
                        </span>
                    )}
                    {row.memo && <span>·</span>}
                    <span className="shrink-0">{clockOf(row.time)}</span>
                </div>
            </div>
            <div className="text-right">
                <div
                    className={cn(
                        "text-sm font-semibold tabular-nums",
                        EFFECT[row.effect] ?? "",
                    )}
                >
                    {row.sign}
                    {figure}
                </div>
                {showToken && token && (
                    <Link
                        to={`/token/${row.token_id}`}
                        className="text-muted-foreground text-xs hover:underline"
                    >
                        {token}
                    </Link>
                )}
            </div>
        </li>
    );
};
