import { ActivityEntry, dayOf } from "@/components/activity-entry";

import { type ActivityItem, useActivity } from "@/hooks/use-activity";

import { Button } from "@shared/shadcn/ui/button";
import { Skeleton } from "@shared/shadcn/ui/skeleton";

/**
 * The user's history, newest first, under the day it happened: of one
 * token on that token's screen, of every token (`tokenId` 0) on Activity.
 */
export const ActivityList = ({
    user,
    tokenId,
}: {
    user: string;
    tokenId: number;
}) => {
    const history = useActivity(user, tokenId);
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
                Nothing has happened here yet. What you send and receive will be
                listed as it happens.
            </p>
        );
    }

    // The entries of each day together, in the order they came.
    const days: { day: string; items: ActivityItem[] }[] = [];
    for (const item of items) {
        const day = dayOf(item.row.time);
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
                        {entries.map((item) => (
                            <ActivityEntry
                                key={item.cursor}
                                row={item.row}
                                showToken={tokenId === 0}
                            />
                        ))}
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
