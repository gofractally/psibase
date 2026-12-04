// WHERE THE HEALTH PAGE'S JUDGEMENTS WILL GO (gofractally/psibase#2396, "Open").
//
// Which readings are "healthy", "watch" or "act" has not been decided. Until
// it is, the page draws values and judges none of them: nothing on it is
// green, amber or red. When the thresholds are decided they are written
// HERE, and `judge` is the one function the page asks; no chart or tile
// compares a figure with a limit of its own.
import type { HealthRecord } from "./record.ts";

export type Judgement = "healthy" | "watch" | "act";

export interface Threshold {
    /** What is judged, in words for the page. */
    label: string;
    /** The reading, out of a record. */
    of: (record: HealthRecord) => number | undefined;
    /** From this reading on: watch. */
    watch: number;
    /** From this reading on: act. */
    act: number;
}

/** The thresholds. None has been decided. */
export const THRESHOLDS: readonly Threshold[] = [];

/** What the thresholds say of a record: nothing for a threshold whose reading the record does not have. */
export const judge = (record: HealthRecord): { threshold: Threshold; judgement: Judgement }[] =>
    THRESHOLDS.flatMap((threshold) => {
        const reading = threshold.of(record);
        if (reading === undefined) return [];
        const judgement: Judgement = reading >= threshold.act ? "act" : reading >= threshold.watch ? "watch" : "healthy";
        return [{ threshold, judgement }];
    });
