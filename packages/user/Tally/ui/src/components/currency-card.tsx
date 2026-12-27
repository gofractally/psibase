import type { Asset } from "@/lib/graphql";
import type { ComponentType } from "react";

import { ChevronDown, MoreHorizontal } from "lucide-react";

import { Money } from "@/components/money";

import { cn } from "@shared/lib/utils";
import { Button } from "@shared/shadcn/ui/button";
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuGroup,
    DropdownMenuItem,
    DropdownMenuLabel,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from "@shared/shadcn/ui/dropdown-menu";

type Icon = ComponentType<{ className?: string }>;

export type CardAction = {
    key: string;
    label: string;
    description?: string;
    icon: Icon;
    onClick: () => void;
    destructive?: boolean;
};

type CardMenuGroup = { title: string; items: CardAction[] };

export function ActionMenu({
    groups,
    label,
    icon: TriggerIcon = MoreHorizontal,
}: {
    groups: CardMenuGroup[];
    label: string;
    icon?: Icon;
}) {
    const shown = groups.filter((g) => g.items.length > 0);
    if (shown.length === 0) return null;
    return (
        <DropdownMenu>
            <DropdownMenuTrigger asChild>
                <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    className="min-h-10 gap-1.5 sm:min-h-9"
                >
                    <TriggerIcon className="size-4" />
                    {label}
                    <ChevronDown className="size-3.5 opacity-60" />
                </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent
                align="end"
                className="w-72 max-w-[calc(100vw-1.5rem)]"
                collisionPadding={12}
            >
                {shown.map((group, i) => (
                    <div key={group.title}>
                        {i > 0 ? <DropdownMenuSeparator /> : null}
                        <DropdownMenuGroup>
                            <DropdownMenuLabel
                                className={cn(
                                    "text-xs",
                                    group.items.some((i) => i.destructive)
                                        ? "text-destructive"
                                        : "text-muted-foreground",
                                )}
                            >
                                {group.title}
                            </DropdownMenuLabel>
                            {group.items.map((item) => (
                                <DropdownMenuItem
                                    key={item.key}
                                    className="items-start gap-2.5 py-2"
                                    variant={
                                        item.destructive
                                            ? "destructive"
                                            : "default"
                                    }
                                    onSelect={item.onClick}
                                >
                                    <item.icon className="mt-0.5 size-4 shrink-0" />
                                    <span className="grid gap-0.5 [overflow-wrap:anywhere]">
                                        <span className="text-sm font-medium">
                                            {item.label}
                                        </span>
                                        {item.description && (
                                            <span className="text-muted-foreground text-xs">
                                                {item.description}
                                            </span>
                                        )}
                                    </span>
                                </DropdownMenuItem>
                            ))}
                        </DropdownMenuGroup>
                    </div>
                ))}
            </DropdownMenuContent>
        </DropdownMenu>
    );
}

export function CurrencyCard({
    asset,
    net,
    display,
    onPaid,
    menu,
}: {
    asset: Asset;
    net: bigint;
    display: string;
    onPaid: () => void;
    menu: CardMenuGroup[];
}) {
    const { symbol, precision } = asset;
    return (
        <section className="bg-card space-y-3 rounded-xl border p-4">
            <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="min-w-0 flex-1 basis-32 [overflow-wrap:anywhere]">
                    {net === 0n ? (
                        <p className="text-muted-foreground text-sm">
                            Nothing owed either way in {symbol}
                        </p>
                    ) : (
                        <>
                            <h2 className="text-muted-foreground text-sm">
                                {net > 0n
                                    ? `${display} owes you`
                                    : `You owe ${display}`}
                            </h2>
                            <p
                                className={cn(
                                    "mt-1 text-2xl font-semibold tracking-tight sm:text-3xl",
                                    net > 0n
                                        ? "text-emerald-800 dark:text-emerald-300"
                                        : "text-amber-900 dark:text-amber-300",
                                )}
                            >
                                <Money
                                    raw={net > 0n ? net : -net}
                                    precision={precision}
                                    symbol={symbol}
                                />
                            </p>
                        </>
                    )}
                </div>
                <ActionMenu groups={menu} label="Advanced" />
            </div>
            {net < 0n && (
                <div className="flex flex-wrap items-center justify-between gap-2 border-t pt-3">
                    <p className="text-muted-foreground min-w-0 flex-1 basis-36 text-sm">
                        Paid outside Tally? Ask them to confirm.
                    </p>
                    <Button
                        type="button"
                        variant="outline"
                        className="min-h-10"
                        onClick={onPaid}
                    >
                        I already paid
                    </Button>
                </div>
            )}
            {net > 0n && (
                <p className="text-muted-foreground border-t pt-3 text-sm">
                    If they paid you outside Tally, use Record.
                </p>
            )}
        </section>
    );
}
