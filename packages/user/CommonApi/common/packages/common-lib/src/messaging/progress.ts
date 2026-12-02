// What the supervisor is waiting on while a page waits for it.
//
// A page's call can take seconds the first time: the supervisor fetches the
// components (plugins) the call needs, then runs them, and they ask the
// network. While a page's call is under way the supervisor says which of
// these it is at, so that the page can show it (common-lib draws a thin
// strip by default: progress-strip.ts). It names a step, the service
// concerned and how many pieces are done so far; never a total it does not
// know, and nothing of what it fetches ahead in the background, which
// nobody is waiting for.

export const SUPERVISOR_PROGRESS = "SUPERVISOR_PROGRESS" as const;

export type SupervisorProgress =
    /** Components are being fetched: `done` have arrived so far. */
    | { step: "components"; done: number }
    /** The call is being made: `service`'s plugin is running and asking the network. */
    | { step: "asking"; service: string }
    /** The vault is being asked (for a signature, or to open). */
    | { step: "vault" };

export interface SupervisorProgressMessage {
    type: typeof SUPERVISOR_PROGRESS;
    payload: SupervisorProgress;
}

export const isSupervisorProgress = (data: any): data is SupervisorProgressMessage => {
    if (!data || data.type !== SUPERVISOR_PROGRESS || !data.payload) return false;
    const p = data.payload;
    if (p.step === "components") return Number.isSafeInteger(p.done) && p.done >= 0;
    if (p.step === "asking") return typeof p.service === "string" && /^[a-z0-9-]{1,32}$/.test(p.service);
    return p.step === "vault";
};

export const buildSupervisorProgress = (payload: SupervisorProgress): SupervisorProgressMessage => ({
    type: SUPERVISOR_PROGRESS,
    payload,
});
