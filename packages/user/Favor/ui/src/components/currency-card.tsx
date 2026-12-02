import type { ComponentType } from "react";

import { ChevronDown, MoreHorizontal } from "lucide-react";

import { Money, RollNumber } from "@/components/money";
import { drawableRaw, type CounterpartyRow } from "@/lib/account-groups";
import {
    humanToRaw,
    isIsoCurrency,
    moneyFormatOptions,
    rawToNumber,
} from "@/lib/amount";

import { cn } from "@shared/lib/utils";
import { Badge } from "@shared/shadcn/ui/badge";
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
    /** One line shown under the label in the menu. */
    description?: string;
    icon: Icon;
    onClick: () => void;
    /** Irreversible or harmful to someone else. Shown in red. */
    destructive?: boolean;
};

export type CardMenuGroup = { title: string; items: CardAction[] };

/** A "More" menu of actions, grouped, each with a label and a line of help. */
export function ActionMenu({
    groups,
    label = "More",
    icon: TriggerIcon = MoreHorizontal,
    align = "end",
    className,
}: {
    groups: CardMenuGroup[];
    label?: string;
    icon?: Icon;
    align?: "start" | "end";
    className?: string;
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
                    className={cn("h-9 gap-1.5 sm:h-8", className)}
                >
                    <TriggerIcon className="size-4" />
                    {label}
                    <ChevronDown className="size-3.5 opacity-60" />
                </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align={align} className="w-72">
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
                                    <span className="grid gap-0.5">
                                        <span className="text-sm font-medium">
                                            {item.label}
                                        </span>
                                        {item.description ? (
                                            <span className="text-muted-foreground text-xs">
                                                {item.description}
                                            </span>
                                        ) : null}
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

/**
 * One currency with one person, both directions together: what is owed, the
 * line each of you has extended, and the actions that make sense here.
 */
export function CurrencyCard({
    row,
    symbol,
    precision,
    primary,
    menu,
}: {
    row: CounterpartyRow;
    symbol: string;
    precision: number;
    /** Labelled buttons, most useful first. */
    primary: CardAction[];
    menu: CardMenuGroup[];
}) {
    const owed = row.net > 0n;
    const owing = row.net < 0n;
    const amount = owing ? -row.net : row.net;
    const format = moneyFormatOptions(symbol, precision);
    const ticker =
        !isIsoCurrency(symbol) && symbol ? (
            <span className="text-muted-foreground ml-1 text-xs font-sans font-normal sm:text-sm">
                {symbol}
            </span>
        ) : null;
    const offered = row.lineToThem
        ? humanToRaw(row.lineToThem.limit || "0", precision)
        : null;
    const drawable = drawableRaw(row.lineFromThem, row.youOwe, precision);
    const caption = owed ? "Owed to you" : owing ? "You owe" : "Even";
    const amountCls = owed
        ? "text-emerald-800 dark:text-emerald-300"
        : owing
          ? "text-amber-900 dark:text-amber-300"
          : "text-muted-foreground";
    const border = owed
        ? "border-emerald-500/20"
        : owing
          ? "border-amber-500/25"
          : "";
    const shrinks =
        row.lineToThem?.depleteOnDebit || row.lineFromThem?.depleteOnDebit;

    return (
        <div className={cn("rounded-xl border p-4", border)}>
            <div className="flex items-start justify-between gap-3">
                <div className="min-w-0 space-y-1.5">
                    <Badge variant="outline" className="font-mono">
                        {symbol}
                    </Badge>
                    <div className="text-muted-foreground space-y-0.5 text-xs sm:text-sm">
                        {drawable !== undefined ? (
                            <p>
                                You can draw{" "}
                                <span className="text-foreground tabular-nums">
                                    <Money
                                        raw={drawable}
                                        precision={precision}
                                        symbol={symbol}
                                    />
                                </span>
                            </p>
                        ) : null}
                        {offered !== null ? (
                            <p>
                                You offered up to{" "}
                                <span className="text-foreground tabular-nums">
                                    <Money
                                        raw={offered}
                                        precision={precision}
                                        symbol={symbol}
                                    />
                                </span>
                            </p>
                        ) : null}
                        {shrinks ? (
                            <p className="text-xs opacity-80">
                                A limit shrinks as it is drawn.
                            </p>
                        ) : null}
                        {!row.hasBalance &&
                        drawable === undefined &&
                        offered === null ? (
                            <p>No balance</p>
                        ) : null}
                    </div>
                </div>
                <div className="shrink-0 text-right">
                    <p className="text-muted-foreground text-[10px] font-medium tracking-wide uppercase sm:text-xs">
                        {caption}
                    </p>
                    <p className="text-lg font-semibold tracking-tight sm:text-2xl">
                        <RollNumber
                            value={rawToNumber(amount, precision)}
                            format={format}
                            className={cn("whitespace-nowrap", amountCls)}
                        />
                        {ticker}
                    </p>
                </div>
            </div>

            {primary.length > 0 || menu.some((g) => g.items.length > 0) ? (
                <div className="mt-3 flex flex-wrap items-center gap-1.5">
                    {primary.map((action) => (
                        <Button
                            key={action.key}
                            type="button"
                            variant="outline"
                            size="sm"
                            className="h-9 gap-1.5 sm:h-8"
                            title={action.description}
                            onClick={action.onClick}
                        >
                            <action.icon className="size-3.5" />
                            {action.label}
                        </Button>
                    ))}
                    <ActionMenu groups={menu} />
                </div>
            ) : null}
        </div>
    );
}
