// The words the page says, in one place.
export const COUNTRY: Record<string, string> = { DE: "Germany", NL: "Netherlands", US: "United States", JP: "Japan", IS: "Iceland", BR: "Brazil", PT: "Portugal" };

export const country = (code: string): string => COUNTRY[code] ?? code;

/** How an answer time feels. */
export const speedWord = (ms: number): string => (ms < 40 ? "quick" : ms < 120 ? "fine" : ms < 250 ? "slow" : "very slow");

export const ago = (at: number): string => {
    const minutes = Math.round((Date.now() - at) / 60000);
    if (minutes < 1) return "just now";
    if (minutes < 60) return `${minutes} min ago`;
    if (minutes < 1440) return `${Math.round(minutes / 60)} h ago`;
    return minutes < 2880 ? "yesterday" : `${Math.round(minutes / 1440)} days ago`;
};

export const count = (n: number): string => n.toLocaleString("en-US");

export const why = (error: unknown): string => (error instanceof Error ? error.message : String(error));
