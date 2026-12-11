// Stars, drawn by the store: one shape, five in a row, legible on a light
// page and on a dark one.

const STAR = "M12 2.6l2.9 5.9 6.5.9-4.7 4.6 1.1 6.5-5.8-3.1-5.8 3.1 1.1-6.5L2.6 9.4l6.5-.9z";

/** The colour of a star that is given: amber, darker on a light page so that it holds against white. */
export const STAR_ON = "text-amber-600 dark:text-amber-400";
/** A star that is not given: its outline only. */
const STAR_OFF = "text-muted-foreground/60";

export const Star = ({ on, className = "size-4" }: { on: boolean; className?: string }) => (
    <svg viewBox="0 0 24 24" aria-hidden className={`${className} shrink-0 ${on ? STAR_ON : STAR_OFF}`} data-star={on ? "on" : "off"}>
        <path d={STAR} fill={on ? "currentColor" : "none"} stroke="currentColor" strokeWidth="1.6" strokeLinejoin="round" />
    </svg>
);

/** Five stars showing `value` (0 to 5, fractions drawn): a row of outlines, and over it the given part of a row of full ones. */
export const Stars = ({ value, className = "size-4", label }: { value: number; className?: string; label?: string }) => {
    const part = Math.max(0, Math.min(5, value)) / 5;
    const row = (on: boolean) => [1, 2, 3, 4, 5].map((n) => <Star key={n} on={on} className={className} />);
    return (
        <span className="relative inline-flex align-middle" role="img" aria-label={label ?? `${value} out of 5 stars`} data-testid="stars" data-value={value}>
            <span className="inline-flex">{row(false)}</span>
            <span aria-hidden className="absolute inset-y-0 left-0 inline-flex overflow-hidden" style={{ width: `${part * 100}%` }}>
                {row(true)}
            </span>
        </span>
    );
};

/** Five stars to tap: each at least 44 px square. Choosing one gives that many. */
export const StarInput = ({ value, onChange, disabled }: { value: number; onChange: (stars: number) => void; disabled?: boolean }) => (
    <span role="radiogroup" aria-label="Your rating" className="inline-flex" data-testid="star-input">
        {[1, 2, 3, 4, 5].map((n) => (
            <button
                key={n}
                type="button"
                role="radio"
                aria-checked={value === n}
                aria-label={n === 1 ? "1 star" : `${n} stars`}
                disabled={disabled}
                onClick={() => onChange(n)}
                className="focus-visible:ring-ring inline-flex size-11 items-center justify-center rounded-full outline-none focus-visible:ring-2 disabled:opacity-50"
                data-testid={`star-${n}`}
            >
                <Star on={n <= value} className="size-8" />
            </button>
        ))}
    </span>
);
