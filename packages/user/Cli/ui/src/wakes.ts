// A VIEW'S ONE TIMER (`term.wake`, psibase_client_plugin term.rs): a view has no clock and may not wait in a call,
// so it asks the terminal to say `tick` to it once, some milliseconds from now. The rules are clpsi's
// (rust/clpsi/src/driver.rs `Driver::wake`) and the shell keeps them (cli-host shell.rs `wake`): which wake a view
// waits for, the soonest and the latest it may be, and that a key or a 0 takes it back.
//
// This is the part only a page can do: the timer itself. ONE FOR A VIEW: the next takes the place of the one before.
// IT RUNS ONCE, BECAUSE A VIEW ASKED: nothing here sets a timer again by itself, and when it comes the shell is told
// which wake it was (it says `tick` to the view only if that is still the one the view waits for).

/** The browser's timer, or a test's. */
export type Clock = { set(due: () => void, ms: number): unknown; clear(timer: unknown): void };
const BROWSER: Clock = { set: (due, ms) => setTimeout(due, ms), clear: (timer) => clearTimeout(timer as ReturnType<typeof setTimeout>) };

export interface Wakes {
    /** `app`'s view is to be told of its wake `id` in `ms` milliseconds: in place of the timer it had, if it had one. */
    set(app: string, id: number, ms: number): void;
    /** `app`'s view waits for no wake any more. */
    stop(app: string): void;
}

/** `due(app, id)`: the timer of `app`'s wake `id` came. */
export const startWakes = (due: (app: string, id: number) => void, clock: Clock = BROWSER): Wakes => {
    const pending = new Map<string, unknown>();
    const stop = (app: string) => {
        if (!pending.has(app)) return;
        clock.clear(pending.get(app));
        pending.delete(app);
    };
    return {
        set(app, id, ms) {
            stop(app);
            const timer = clock.set(() => {
                if (pending.get(app) !== timer) return;
                pending.delete(app);
                due(app, id);
            }, ms);
            pending.set(app, timer);
        },
        stop,
    };
};
