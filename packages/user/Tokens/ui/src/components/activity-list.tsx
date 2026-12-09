import type { Activity, Wallet } from "@/lib/schemas";

import dayjs from "dayjs";
import {
    ArrowDown,
    ArrowUp,
    Clock,
    Landmark,
    Plus,
    X,
    type LucideIcon,
} from "lucide-react";
import { Link } from "react-router-dom";

import { useAfterPaint } from "@/hooks/use-after-paint";
import { useHistory } from "@/hooks/use-history";
import { describeActivity } from "@/lib/activity";
import { formatAmount } from "@/lib/decimal";
import { tokenName } from "@/lib/wallet";

import { cn } from "@shared/lib/utils";
import { Button } from "@shared/shadcn/ui/button";
import { Skeleton } from "@shared/shadcn/ui/skeleton";

const EFFECT = {
    in: { sign: "+", className: "text-emerald-500" },
    out: { sign: "−", className: "" },
    none: { sign: "", className: "text-muted-foreground" },
} as const;

/** The sign of an entry: which way, or what kind of thing it was. */
const iconOf = (item: Activity, effect: "in" | "out" | "none"): LucideIcon => {
    if (item.kind === "minted") return Plus;
    if (item.kind === "burned" || item.kind === "taken") return X;
    if (effect === "in") return ArrowDown;
    if (effect === "out") return ArrowUp;
    if (item.kind === "credited" || item.kind === "debited") return Clock;
    return Landmark;
};

/** The day an entry belongs under: Today, Yesterday, or its date. */
export const dayOf = (time: string, now = dayjs()) => {
    const at = dayjs(time);
    if (!time || !at.isValid()) return "Time not known";
    if (at.isSame(now, "day")) return "Today";
    if (at.isSame(now.subtract(1, "day"), "day")) return "Yesterday";
    return at.format(at.isSame(now, "year") ? "D MMMM" : "D MMMM YYYY");
};

/**
 * The user's history, newest first, under the day it happened: of one
 * token on that token's screen, of every token (`tokenId` 0) on Activity.
 */
export const ActivityList = ({
    user,
    tokenId,
}: {
    user: string;
    wallet: Wallet;
    tokenId: number;
}) => {
    // Asked for once this list's place on the screen has been painted. On
    // a wide screen the first token's history is beside the balances, in
    // the render that first shows them: asked at once, it sometimes held
    // that first paint back by its whole round trip (two requests, about
    // 470 ms at 150 ms a request).
    const painted = useAfterPaint();
    const history = useHistory(user, tokenId, painted);
    const items = history.data?.pages.flatMap((page) => page.items) ?? [];

    if (history.isPending) {
        return (
            <div className="space-y-3 px-3.5 pt-3">
                <Skeleton className="h-11 w-full" />
                <Skeleton className="h-11 w-full" />
                <Skeleton className="h-11 w-full" />
            </div>
        );
    }
    if (history.isError) {
        return (
            <div className="py-6 text-center">
                <p className="text-sm">Your history could not be loaded.</p>
                <Button
                    variant="outline"
                    className="mt-3"
                    onClick={() => history.refetch()}
                >
                    Try again
                </Button>
            </div>
        );
    }
    if (items.length === 0) {
        return (
            <p className="text-muted-foreground px-6 py-8 text-center text-sm">
                Nothing has happened here yet. What you send and receive will
                be listed as it happens.
            </p>
        );
    }

    // The entries of each day together, in the order they came.
    const days: { day: string; items: Activity[] }[] = [];
    for (const item of items) {
        const day = dayOf(item.time);
        const last = days[days.length - 1];
        if (last && last.day === day) last.items.push(item);
        else days.push({ day, items: [item] });
    }

    return (
        <div data-testid="history">
            {days.map(({ day, items: entries }) => (
                <div key={`${day}/${entries[0].cursor}`}>
                    <div className="text-muted-foreground mx-3.5 mb-0.5 mt-2.5 text-[11px] font-medium uppercase tracking-wider">
                        {day}
                    </div>
                    <ul>
                        {entries.map((item) => {
                            const text = describeActivity(item, user);
                            const effect = EFFECT[text.effect];
                            const Icon = iconOf(item, text.effect);
                            return (
                                <li
                                    key={item.cursor}
                                    className="flex items-center gap-3 px-3.5 py-2.5"
                                >
                                    <span className="bg-muted flex size-[34px] shrink-0 items-center justify-center rounded-full">
                                        <Icon className="size-4" />
                                    </span>
                                    <div className="min-w-0 flex-1">
                                        <div className="text-sm font-semibold">
                                            {text.title}
                                        </div>
                                        <div className="text-muted-foreground flex gap-1.5 text-xs">
                                            {/* A transfer that waited has two
                                                memos: what its sender said, and
                                                what was said on ending it. */}
                                            {item.sentMemo && (
                                                <span
                                                    className="truncate"
                                                    data-testid="sent-memo"
                                                >
                                                    “{item.sentMemo}”
                                                </span>
                                            )}
                                            {item.sentMemo && <span>·</span>}
                                            {item.memo && (
                                                <span
                                                    className="truncate"
                                                    data-testid="memo"
                                                >
                                                    {item.memo}
                                                </span>
                                            )}
                                            {item.memo && <span>·</span>}
                                            <span className="shrink-0">
                                                {item.time &&
                                                dayjs(item.time).isValid()
                                                    ? dayjs(item.time).format(
                                                          "LT",
                                                      )
                                                    : "Time not known"}
                                            </span>
                                        </div>
                                    </div>
                                    <div className="text-right">
                                        <div
                                            className={cn(
                                                "text-sm font-semibold tabular-nums",
                                                effect.className,
                                            )}
                                        >
                                            {effect.sign}
                                            {formatAmount(item.amount)}
                                        </div>
                                        {/* The amount's token, always: a
                                            link to the token where the
                                            list is of several. */}
                                        {tokenId === 0 ? (
                                            <Link
                                                to={`/token/${item.tokenId}`}
                                                className="text-muted-foreground text-xs hover:underline"
                                                data-testid="activity-token"
                                            >
                                                {tokenName(item.tokenId)}
                                            </Link>
                                        ) : (
                                            <span
                                                className="text-muted-foreground text-xs"
                                                data-testid="activity-token"
                                            >
                                                {tokenName(item.tokenId)}
                                            </span>
                                        )}
                                    </div>
                                </li>
                            );
                        })}
                    </ul>
                </div>
            ))}
            {history.hasNextPage && (
                <div className="pt-4 text-center">
                    <Button
                        variant="outline"
                        className="rounded-xl"
                        disabled={history.isFetchingNextPage}
                        onClick={() => history.fetchNextPage()}
                    >
                        {history.isFetchingNextPage ? "Loading" : "Load more"}
                    </Button>
                </div>
            )}
        </div>
    );
};
