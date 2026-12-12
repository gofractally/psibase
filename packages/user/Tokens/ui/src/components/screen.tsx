import { ChevronLeft } from "lucide-react";
import { Link } from "react-router-dom";

import { cn } from "@shared/lib/utils";

/** The way back from a screen that was opened from another. */
export const Back = ({
    to = "/",
    label = "Wallet",
}: {
    to?: string;
    label?: string;
}) => (
    <Link
        to={to}
        className="text-muted-foreground hover:text-foreground flex min-h-[44px] items-center gap-0.5 self-start px-4 text-sm lg:hidden"
    >
        <ChevronLeft className="size-4" />
        {label}
    </Link>
);

/**
 * The lower part of a screen: a panel that runs to the bottom, holding a
 * list (the tokens, a history).
 */
export const Panel = ({
    children,
    className,
    ...rest
}: React.HTMLAttributes<HTMLDivElement>) => (
    <div
        className={cn(
            "bg-card flex-1 rounded-t-3xl px-2 pb-6 pt-2 lg:rounded-none lg:border-t lg:bg-transparent",
            className,
        )}
        {...rest}
    >
        {children}
    </div>
);

/** A small heading inside a panel. */
export const PanelHeading = ({ children }: { children: React.ReactNode }) => (
    <h3 className="text-muted-foreground mx-3.5 mb-1 mt-3 text-xs font-semibold uppercase tracking-wider">
        {children}
    </h3>
);

/** A screen that is a form or settings: padded, with its title. */
export const FormScreen = ({
    title,
    lede,
    back,
    children,
}: {
    title: string;
    lede?: React.ReactNode;
    back?: { to: string; label: string };
    children: React.ReactNode;
}) => (
    <div className="flex flex-1 flex-col">
        <Back {...back} />
        <div className="space-y-4 px-5 pb-8 pt-1 lg:max-w-2xl lg:px-7 lg:pt-6">
            <div>
                <h1 className="text-2xl font-bold tracking-tight">{title}</h1>
                {lede && (
                    <p className="text-muted-foreground mt-1 text-sm">{lede}</p>
                )}
            </div>
            {children}
        </div>
    </div>
);
