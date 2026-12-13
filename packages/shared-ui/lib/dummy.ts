// What every app's dummy data layer (`src/data/dummy.ts`; packages/user/UI-LOOP.md) is written with. Nothing here
// is in a live build: only a dummy file imports it.

/**
 * The scenario the page was opened in: `?scenario=<name>` of its address, which the stand-in dock's panel sets.
 * "typical" where none is named. The names every app answers to: typical, empty, error, slow. An app adds its own
 * (quota-full, host-down, …) and lists them per screen in `src/data/screens.json`.
 */
export const scenario = (): string => new URLSearchParams(window.location.search).get("scenario") || "typical";

export const is = (...names: string[]): boolean => names.includes(scenario());

export const wait = (ms: number): Promise<void> => new Promise((done) => setTimeout(done, ms));

/**
 * A dummy answer, as a live one comes: later. In the scenario `slow` it takes 2.5 seconds; in `error` it fails
 * with `words` (unless `sure`, for an answer the screen cannot be drawn without).
 */
export async function answer<T>(value: T | (() => T), options: { words?: string; sure?: boolean } = {}): Promise<T> {
    await wait(is("slow") ? 2500 : 120);
    if (is("error") && !options.sure) throw new Error(options.words ?? "The network did not answer. Try again.");
    return typeof value === "function" ? (value as () => T)() : value;
}

/** A dummy act (a transaction, an upload): takes a moment, and fails in `error`. */
export const act = (words?: string): Promise<void> => answer(undefined, { words });
