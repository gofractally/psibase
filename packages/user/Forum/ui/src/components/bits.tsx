// The small pieces every screen uses.
import type { ComponentProps, ReactNode } from "react";

import { Link } from "react-router-dom";

import type { Category, Community, Membership } from "@/plugin";
import { cn } from "@shared/lib/utils";
import { Button } from "@shared/shadcn/ui/button";

/** A community's icon: an emoji or a few letters on its colour. */
export const Glyph = ({
    of,
    size = 40,
    className,
}: {
    of: Pick<Community | Membership, "glyph" | "hue">;
    size?: number;
    className?: string;
}) => (
    <span
        aria-hidden
        className={cn("grid shrink-0 place-items-center rounded-[22%] font-bold leading-none text-white", className)}
        style={{ width: size, height: size, fontSize: size * 0.5, background: `hsl(${of.hue} 55% 42%)` }}
    >
        {of.glyph}
    </span>
);

export const CategoryTag = ({ category, className }: { category: Category | undefined; className?: string }) =>
    category ? (
        <span className={cn("text-muted-foreground inline-flex items-center gap-1.5 whitespace-nowrap text-[12.5px]", className)}>
            <i className="inline-block size-[9px] shrink-0 rounded-[2px]" style={{ background: `hsl(${category.hue} 60% 50%)` }} />
            {category.name}
        </span>
    ) : null;

export const Pill = ({
    tone,
    className,
    children,
    ...rest
}: { tone?: "staff" | "warn"; children: ReactNode } & ComponentProps<"span">) => (
    <span
        {...rest}
        className={cn(
            "text-muted-foreground inline-flex items-center gap-1 whitespace-nowrap rounded-full border px-2 py-px text-[11.5px] [&_svg]:size-3",
            tone === "staff" && "border-ok/40 text-ok",
            tone === "warn" && "border-warn/40 text-warn",
            className,
        )}
    >
        {children}
    </span>
);

export const Card = ({ className, ...rest }: ComponentProps<"div">) => (
    <div {...rest} className={cn("bg-card rounded-xl border", className)} />
);

/** A line across the top of a page that says something and may offer one thing to do. */
export const Banner = ({ tone, children }: { tone?: "warn"; children: ReactNode }) => (
    <Card className={cn("mb-4 flex flex-wrap items-center gap-3 px-4 py-3 [&>svg]:size-4 [&>svg]:shrink-0", tone === "warn" && "border-warn")}>
        {children}
    </Card>
);

export const Page = ({ className, ...rest }: ComponentProps<"div">) => (
    <div {...rest} className={cn("min-w-0 px-6 pb-16 pt-[22px]", className)} />
);

export const Hint = ({ className, ...rest }: ComponentProps<"p">) => (
    <p {...rest} className={cn("text-muted-foreground mt-1 text-[12.5px]", className)} />
);

export const FieldLabel = ({ className, ...rest }: ComponentProps<"label">) => (
    <label {...rest} className={cn("mb-1.5 mt-4 block font-semibold", className)} />
);

export const Tab = ({ to, on, children }: { to: string; on: boolean; children: ReactNode }) => (
    <Link
        to={to}
        aria-current={on ? "page" : undefined}
        className={cn(
            "text-muted-foreground hover:text-foreground inline-flex items-center gap-1.5 whitespace-nowrap rounded-xl px-3 py-1.5 [&_svg]:size-4",
            on && "bg-muted text-foreground font-semibold",
        )}
    >
        {children}
    </Link>
);

/** What a list says while it has nothing, cannot be read, or has more. */
export const ListFoot = ({
    listing,
    empty,
}: {
    listing: { loading: boolean; error: string | null; hasMore: boolean; busy: string | null; more: () => void; nodes: unknown[] };
    empty: ReactNode;
}) => (
    <>
        {listing.error && (
            <p role="alert" className="text-destructive py-3">
                {listing.error}
            </p>
        )}
        {listing.loading && <p className="text-muted-foreground py-10 text-center">Loading…</p>}
        {!listing.loading && !listing.error && listing.nodes.length === 0 && (
            <div className="text-muted-foreground py-10 text-center">{empty}</div>
        )}
        {listing.hasMore && (
            <div className="pt-3 text-center">
                <Button variant="outline" size="sm" disabled={listing.busy !== null} onClick={listing.more}>
                    {listing.busy === "more" ? "Loading…" : "Show more"}
                </Button>
            </div>
        )}
    </>
);

export const Th = ({ className, ...rest }: ComponentProps<"th">) => (
    <th
        {...rest}
        className={cn(
            "text-muted-foreground border-b-2 px-2.5 py-2 text-left text-[11.5px] font-semibold uppercase tracking-wider",
            className,
        )}
    />
);
export const Td = ({ className, ...rest }: ComponentProps<"td">) => (
    <td {...rest} className={cn("border-b px-2.5 py-[11px] align-middle", className)} />
);
