// HOW THE ADMIN PAGES READ THE NODE'S JSON (gofractally/psibase#2396).
//
// A NUMBER OF 64 BITS IS A NUMBER OR A STRING. The node writes one as a JSON
// number while it fits what every JSON reader keeps exactly (up to 2^53 - 1)
// and as a string of decimal digits beyond that; some answers have written
// strings throughout, and the two nodes have not always agreed. So a page
// never asks for one form: `u64` takes either and gives a number, `u64Exact`
// gives a BigInt for the few figures whose last digit matters. A schema that
// insists on a string for a count reads nothing at all the day the node
// sends a number, and the panel is empty.
//
// AN ANSWER THAT IS NOT UNDERSTOOD IS SAID TO BE. `understood` reads an
// answer with its schema; where the answer does not fit, the error names the
// route in plain words, for the panel to show: an empty panel says nothing.
import { z } from "zod";

const DIGITS = /^(0|[1-9][0-9]*)$/;

/**
 * A count the node sends as a number or as decimal digits: a number here.
 * Beyond 2^53 the last digits are rounded, as they are in any chart or
 * figure of bytes; where they matter, `u64Exact`.
 */
export const u64 = z.union([z.number().nonnegative(), z.string().regex(DIGITS)]).transform((value) => Number(value));

/** The same, exact: a BigInt. A number that is not a whole number is refused. */
export const u64Exact = z.union([z.number().int().nonnegative(), z.string().regex(DIGITS)]).transform((value) => BigInt(value));

/** The same, as the digits (for a figure that is passed on, not reckoned with). */
export const u64Digits = z.union([z.number().int().nonnegative(), z.string().regex(DIGITS)]).transform((value) => String(value));

/** The node's answer did not have the shape the page reads. */
export class NotUnderstood extends Error {
    route: string;
    constructor(route: string, cause: unknown) {
        super(`The node's answer was not understood (${route}).`);
        this.name = "NotUnderstood";
        this.route = route;
        this.cause = cause;
    }
}

/** `answer` read with `schema`; a `NotUnderstood` that names `route` where it does not fit. */
export const understood = <S extends z.ZodTypeAny>(route: string, schema: S, answer: unknown): z.output<S> => {
    const read = schema.safeParse(answer);
    if (!read.success) throw new NotUnderstood(route, read.error);
    return read.data;
};

/** What a panel says of an error: the error's own words. */
export const sayError = (error: unknown): string => (error instanceof Error ? error.message : String(error));

// -------------------------------------------------- GET /native/admin/perf

export const Performance = z.object({
    /** Microseconds on the node's steady clock. */
    timestamp: u64,
    memory: z
        .object({
            database: u64.nullable(),
            databaseAttribution: z.enum(["file-backed", "unavailable"]).default("unavailable"),
            code: u64,
            data: u64,
            wasmMemory: u64,
            wasmCode: u64,
            unclassified: u64,
        })
        .nullable(),
    tasks: z
        .object({
            id: z.number(),
            group: z.string(),
            /** Microseconds of processor time. */
            user: u64,
            system: u64,
            pageFaults: u64,
            read: u64,
            written: u64,
        })
        .array()
        .nullable(),
});
export type PerformanceType = z.output<typeof Performance>;
