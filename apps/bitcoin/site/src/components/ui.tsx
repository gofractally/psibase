// The wallet's small building blocks: the pieces every screen is made of.
import { Check, ChevronLeft, CircleAlert, Copy, Info } from "lucide-react";
import { type ReactNode, useEffect, useId, useRef, useState } from "react";
import { Link } from "react-router-dom";

import { formatBtc, formatSats } from "@/lib/bitcoin/format";
import type { Network } from "@/lib/bitcoin/networks";
import type { Unit } from "@/lib/prefs";
import { unitLabel } from "@/lib/words";

import { cn } from "@shared/lib/utils";
import { Button, type ButtonProps } from "@shared/shadcn/ui/button";
import { Popover, PopoverContent, PopoverTrigger } from "@shared/shadcn/ui/popover";

/** The network's accent as a filled button: the one primary action of a screen. */
export const PrimaryButton = ({ className, ...props }: ButtonProps) => (
    <Button
        className={cn(
            "h-12 rounded-2xl bg-[var(--net)] px-5 text-base font-semibold text-[var(--net-ink)] hover:bg-[var(--net)] hover:brightness-105 active:brightness-95",
            className,
        )}
        {...props}
    />
);

export const SecondaryButton = ({ className, ...props }: ButtonProps) => (
    <Button
        variant="secondary"
        className={cn("h-12 rounded-2xl px-5 text-base font-semibold", className)}
        {...props}
    />
);

/**
 * Marks everything on a test network. Mainnet has no badge: it is the
 * unmarked case, and the orange accent is its sign.
 */
export const NetworkBadge = ({
    network,
    className,
}: {
    network: Network;
    className?: string;
}) =>
    network.badge ? (
        <span
            className={cn(
                "inline-flex items-center rounded-md border border-[var(--net)]/50 bg-[var(--net)]/15 px-1.5 py-0.5 text-[10px] font-bold tracking-widest text-[var(--net)]",
                className,
            )}
            title="Test network: these coins have no value"
        >
            {network.badge}
        </span>
    ) : null;

/** An amount with its unit, the unit quieter than the figure. */
export const Amount = ({
    sats,
    network,
    unit = "btc",
    sign,
    className,
}: {
    sats: bigint;
    network: Network;
    unit?: Unit;
    /** Show "+" for positive amounts (history lines). */
    sign?: boolean;
    className?: string;
}) => (
    <span className={cn("figures whitespace-nowrap", className)}>
        {sign && sats > 0n ? "+" : ""}
        {unit === "btc" ? formatBtc(sats) : formatSats(sats)}
        <span className="text-muted-foreground ml-[0.3em] text-[0.8em] font-normal">
            {unitLabel(network, unit)}
        </span>
    </span>
);

/** Copies text and says so where the button is, for a moment. */
export const useCopy = () => {
    const [copied, setCopied] = useState(false);
    const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
    useEffect(() => () => clearTimeout(timer.current), []);
    const copy = async (text: string) => {
        try {
            await navigator.clipboard.writeText(text);
            setCopied(true);
            clearTimeout(timer.current);
            timer.current = setTimeout(() => setCopied(false), 1800);
        } catch {
            // Clipboard access can be refused; the text stays selectable.
            setCopied(false);
        }
    };
    return { copied, copy };
};

export const CopyButton = ({
    text,
    label = "Copy",
    copiedLabel = "Copied",
    iconOnly,
    className,
    variant = "secondary",
}: {
    text: string;
    label?: string;
    copiedLabel?: string;
    iconOnly?: boolean;
    className?: string;
    variant?: ButtonProps["variant"];
}) => {
    const { copied, copy } = useCopy();
    const Icon = copied ? Check : Copy;
    return (
        <Button
            type="button"
            variant={variant}
            size={iconOnly ? "icon" : "default"}
            className={cn(!iconOnly && "h-10 rounded-xl px-4", className)}
            onClick={() => void copy(text)}
            aria-label={iconOnly ? label : undefined}
        >
            <Icon className={cn("size-4", copied && "text-emerald-500")} />
            {!iconOnly && (copied ? copiedLabel : label)}
            <span className="sr-only" role="status">
                {copied ? copiedLabel : ""}
            </span>
        </Button>
    );
};

/** A choice among a few options, shown all at once. Native radios underneath. */
export const Segmented = <T extends string>({
    label,
    value,
    onChange,
    options,
    className,
}: {
    /** For screen readers; the control has no visible caption of its own. */
    label: string;
    value: T;
    onChange: (value: T) => void;
    options: { value: T; label: ReactNode }[];
    className?: string;
}) => {
    const name = useId();
    return (
        <div
            role="radiogroup"
            aria-label={label}
            className={cn("bg-muted inline-flex rounded-xl p-1", className)}
        >
            {options.map((o) => (
                <label
                    key={o.value}
                    className={cn(
                        "flex-1 cursor-pointer whitespace-nowrap rounded-lg px-3 py-1.5 text-center text-sm font-medium transition-colors",
                        "has-[:focus-visible]:ring-ring/60 has-[:focus-visible]:ring-2",
                        o.value === value
                            ? "bg-background text-foreground shadow-sm"
                            : "text-muted-foreground hover:text-foreground",
                    )}
                >
                    <input
                        type="radio"
                        name={name}
                        className="sr-only"
                        checked={o.value === value}
                        onChange={() => onChange(o.value)}
                    />
                    {o.label}
                </label>
            ))}
        </div>
    );
};

/**
 * THE "i": what a heading or a figure means, for whoever asks. A screen
 * says its key figures and no more; the rest is here, in a few lines, and
 * the write-up it links to (pages/about.tsx) says it in full.
 */
export const InfoNote = ({
    label,
    children,
    more,
    testId,
}: {
    /** What the button is, for a screen reader: "About the bridge". */
    label: string;
    children: ReactNode;
    /** The part of the write-up that says it in full. */
    more?: string;
    testId?: string;
}) => (
    <Popover>
        <PopoverTrigger asChild>
            <button
                type="button"
                aria-label={label}
                data-testid={testId}
                className="text-muted-foreground hover:text-foreground focus-visible:ring-ring/60 inline-flex size-6 shrink-0 items-center justify-center rounded-full outline-none focus-visible:ring-2"
            >
                <Info className="size-4" />
            </button>
        </PopoverTrigger>
        <PopoverContent align="start" className="w-80 max-w-[calc(100vw-2rem)] space-y-2 rounded-2xl text-sm leading-relaxed">
            <div className="space-y-2">{children}</div>
            {more && (
                <Link to={more} className="text-foreground inline-block font-medium underline underline-offset-4">
                    Read the write-up
                </Link>
            )}
        </PopoverContent>
    </Popover>
);

/** The small heading of a part of a screen, with what it is in a few words and its "i". */
export const PartHeading = ({
    id,
    title,
    lede,
    info,
}: {
    id: string;
    title: string;
    lede: ReactNode;
    info?: ReactNode;
}) => (
    <div className="flex items-center gap-1.5">
        <h2 id={id} className="text-muted-foreground text-xs font-semibold uppercase tracking-wider">
            {title} <span className="ml-1 font-normal normal-case tracking-normal">{lede}</span>
        </h2>
        {info}
    </div>
);

/** A message inside a screen: something went wrong, or something to know. */
export const Notice = ({
    tone = "info",
    title,
    children,
    action,
    className,
}: {
    tone?: "info" | "error" | "warn";
    title?: string;
    children?: ReactNode;
    action?: ReactNode;
    className?: string;
}) => {
    const Icon = tone === "info" ? Info : CircleAlert;
    return (
        <div
            role={tone === "error" ? "alert" : "note"}
            className={cn(
                "flex gap-3 rounded-2xl border px-4 py-3 text-sm",
                tone === "error" &&
                    "border-destructive/30 bg-destructive/10 text-destructive",
                tone === "warn" &&
                    "border-amber-500/30 bg-amber-500/10 text-amber-700 dark:text-amber-300",
                tone === "info" && "bg-muted/50 text-muted-foreground",
                className,
            )}
        >
            <Icon className="mt-0.5 size-4 shrink-0" />
            <div className="min-w-0 flex-1 space-y-1">
                {title && <p className="font-semibold">{title}</p>}
                {children && <div className="break-words">{children}</div>}
                {action && <div className="pt-1">{action}</div>}
            </div>
        </div>
    );
};

/** The frame of a screen opened from the wallet: a way back, a title, the content. */
export const Screen = ({
    title,
    lede,
    back = { to: "/", label: "Wallet" },
    aside,
    children,
}: {
    title: string;
    lede?: ReactNode;
    back?: { to: string; label: string } | { onClick: () => void; label: string };
    /** Sits at the right of the title: a badge, usually. */
    aside?: ReactNode;
    children: ReactNode;
}) => {
    const backClass =
        "text-muted-foreground hover:text-foreground -ml-1 inline-flex items-center gap-0.5 rounded-md text-sm outline-none focus-visible:ring-2 focus-visible:ring-ring/60";
    return (
        <div className="mx-auto w-full max-w-xl px-5 pb-12 pt-4 lg:px-8 lg:pt-8">
            {"to" in back ? (
                <Link to={back.to} className={backClass}>
                    <ChevronLeft className="size-4" />
                    {back.label}
                </Link>
            ) : (
                <button type="button" onClick={back.onClick} className={backClass}>
                    <ChevronLeft className="size-4" />
                    {back.label}
                </button>
            )}
            <div className="mb-6 mt-3">
                <div className="flex items-center gap-3">
                    <h1 className="text-2xl font-bold tracking-tight">{title}</h1>
                    {aside}
                </div>
                {lede && (
                    <p className="text-muted-foreground mt-1.5 text-sm leading-relaxed">
                        {lede}
                    </p>
                )}
            </div>
            <div className="space-y-6">{children}</div>
        </div>
    );
};

/** A caption and its value on one line; the value may wrap. */
export const Row = ({
    label,
    children,
    strong,
}: {
    label: ReactNode;
    children: ReactNode;
    strong?: boolean;
}) => (
    <div
        className={cn(
            "flex items-baseline justify-between gap-4 py-2.5 text-sm",
            strong && "text-base font-semibold",
        )}
    >
        <span className={cn(!strong && "text-muted-foreground")}>{label}</span>
        <span className="min-w-0 text-right">{children}</span>
    </div>
);

/** A titled group of rows or controls. */
export const Section = ({
    title,
    children,
    className,
}: {
    title?: string;
    children: ReactNode;
    className?: string;
}) => (
    <section className={className}>
        {title && (
            <h2 className="text-muted-foreground mb-2 text-xs font-semibold uppercase tracking-wider">
                {title}
            </h2>
        )}
        {children}
    </section>
);

/**
 * An address in full, as one unbroken string: what is selected and copied
 * is exactly the address, with no spaces or line breaks in it.
 */
export const AddressText = ({
    address,
    className,
}: {
    address: string;
    className?: string;
}) => <span className={cn("break-all font-mono", className)}>{address}</span>;
