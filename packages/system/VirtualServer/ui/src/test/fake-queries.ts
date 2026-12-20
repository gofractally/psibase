// IN THE TESTS, every generated module `@/generated/<name>.pql` is this one
// (vitest.config.mts): the page's prepared queries, played. The tests play
// the plugin at the level of WHAT A QUERY ANSWERS (test/fake-plugin.ts), so
// a request here is the query's name and variables as JSON bytes, and an
// answer is JSON bytes `{ kind?, data, errors }`. The real readers (the
// bytes a prepared query makes, and the plugin's packed answers) are held
// to the plugin's own bytes elsewhere: a fixtures test beside lib/live.ts.
// Everything of the page above the reader (lib/live.ts, the hooks, the
// components) runs as it is.
import type { PqlAnswer, PqlTypedQuery } from "psio/pql-runtime";

/** What a played request says. */
export type FakeRequest = { name: string; variables: Record<string, unknown> };

const encoder = new TextEncoder();
const decoder = new TextDecoder();

/** JSON bytes; a 64-bit variable is written as a number. */
export const bytesOf = (value: unknown): Uint8Array => encoder.encode(JSON.stringify(value, (_, v: unknown) => (typeof v === "bigint" ? Number(v) : v)));
export const requestOf = (bytes: Uint8Array): FakeRequest => JSON.parse(decoder.decode(bytes)) as FakeRequest;

const fake = <V extends object, D>(name: string): PqlTypedQuery<V, D> =>
    ({
        request: (variables: V) => bytesOf({ name, variables }),
        read: (bytes: Uint8Array): PqlAnswer<D> => {
            const said = JSON.parse(decoder.decode(bytes)) as { kind?: string; reason?: string; data?: D; errors?: { message: string }[] };
            if (said.kind === "otherDefinitions") return { kind: "otherDefinitions" } as PqlAnswer<D>;
            if (said.kind === "refused") return { kind: "refused", reason: said.reason ?? "" } as PqlAnswer<D>;
            return { kind: "data", data: said.data ?? null, errors: said.errors ?? [] } as unknown as PqlAnswer<D>;
        },
    }) as unknown as PqlTypedQuery<V, D>;

// (The page reads an answer's members as the generated types name them; here they are whatever the fake plugin wrote.)
/* eslint-disable @typescript-eslint/no-explicit-any */
export const fuelQuery = fake<Record<string, never>, any>("fuel");
export const autoFillQuery = fake<Record<string, never>, any>("autoFill");
export const overviewQuery = fake<Record<string, never>, any>("overview");
export const barsQuery = fake<{ days: number }, any>("bars");
export const paramsQuery = fake<Record<string, never>, any>("params");
export const holdingQuery = fake<Record<string, never>, any>("holding");
export const ownBarsQuery = fake<{ days: number }, any>("ownBars");
export const historyQuery = fake<{ count: number; before: string }, any>("history");
export const seenQuery = fake<Record<string, never>, any>("seen");
export const quoteQuery = fake<{ bytes: bigint | number }, any>("quote");
