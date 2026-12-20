import type { ReactNode } from "react";

/**
 * A panel of the page: a title, what it is measured in, and its content. `anchor`: the panel has an address within
 * the page (`#<anchor>`), and can take the focus when the page is opened at it.
 */
export const Card = ({ id, title, sub, anchor, children }: { id: string; title: string; sub?: string; anchor?: string; children: ReactNode }) => (
    <section
        className={`bg-card text-card-foreground min-w-0 rounded-lg border p-3${anchor ? " rs-anchor" : ""}`}
        data-testid={id}
        aria-label={title}
        {...(anchor ? { id: anchor, tabIndex: -1 } : {})}
    >
        <header className="mb-1 flex flex-wrap items-baseline gap-x-2">
            <h2 className="text-sm font-semibold">{title}</h2>
            {sub && <span className="text-muted-foreground text-xs">{sub}</span>}
        </header>
        {children}
    </section>
);

/** A part of the page that is not built yet: its place, and what will be there. */
export const Soon = ({ id, title, what }: { id: string; title: string; what: string }) => (
    <Card id={id} title={title}>
        <p className="text-muted-foreground py-4 text-sm" data-soon>
            Not available yet. {what}
        </p>
    </Card>
);

/**
 * Why a part could not be read, and the one thing to do about it: "Try again" opens the page's queries anew (the
 * plugin then reads again what failed). Nothing tries by itself.
 */
export const Unread = ({ problem, onRetry }: { problem: string; onRetry?: () => void }) => (
    <p role="alert" className="flex flex-wrap items-center gap-3 py-4 text-sm">
        <span>This could not be read: {problem}</span>
        {onRetry && (
            <button type="button" className="rounded-md border px-3 py-1 text-xs" onClick={onRetry} data-testid="try-again">
                Try again
            </button>
        )}
    </p>
);

/** One of the figures across the top. */
export const Tile = ({ id, label, text, below }: { id: string; label: string; text: string; below: string }) => {
    // "16.8200 psi / MB": the figure, and what it is in.
    const cut = text.indexOf(" ");
    const [figure, unit] = cut < 0 ? [text, ""] : [text.slice(0, cut), text.slice(cut + 1)];
    return (
        <div className="bg-card min-w-0 rounded-lg border px-3 py-2" data-testid={id}>
            <div className="text-muted-foreground text-xs">{label}</div>
            <div className="text-lg leading-tight font-semibold tabular-nums">
                {figure}
                {unit && <span className="text-muted-foreground ml-1 text-xs font-normal">{unit}</span>}
            </div>
            <div className="text-muted-foreground text-xs">{below}</div>
        </div>
    );
};
