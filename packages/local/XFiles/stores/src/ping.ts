// How quick a host is from this device: round trips of `GET /ping` (tiny,
// never kept by anything between, no account). One warm-up that is not
// counted (it pays for the connection), then the median of five.
// It runs only when the person presses "Measure speed".

export type Speed = {
    /** The median round trip, in whole milliseconds. */
    ms: number;
    /** When it was measured (milliseconds). */
    at: number;
};

export const SAMPLES = 5;

/** `once`: one round trip; it throws if the host did not answer. `now`: a clock in milliseconds. */
export const measure = async (
    once: () => Promise<void>,
    now: () => number = () => performance.now(),
    wall: () => number = () => Date.now(),
): Promise<Speed> => {
    await once();
    const taken: number[] = [];
    for (let i = 0; i < SAMPLES; i++) {
        const from = now();
        await once();
        taken.push(now() - from);
    }
    taken.sort((a, b) => a - b);
    return { ms: Math.round(taken[(SAMPLES - 1) / 2]), at: wall() };
};

/** A plain word for a round trip. */
export const quality = (ms: number): string =>
    ms < 40 ? "quick" : ms < 120 ? "fine" : ms < 250 ? "slow" : "very slow";

const KEY = "hosts.speed.v1";
type Kept = Record<string, Speed>;

/** The last result for each domain, kept on this device. */
export const remembered = (storage: Pick<Storage, "getItem">): Kept => {
    try {
        const kept = JSON.parse(storage.getItem(KEY) ?? "{}") as Kept;
        return kept && typeof kept === "object" ? kept : {};
    } catch {
        return {};
    }
};

export const remember = (storage: Pick<Storage, "getItem" | "setItem">, domain: string, speed: Speed): void => {
    storage.setItem(KEY, JSON.stringify({ ...remembered(storage), [domain]: speed }));
};
