// THE DOCK'S OWN RING: two tones, made here (no file, nothing fetched). A browser starts sound only in a page the
// person has pressed in at some time; where it will not, there is no sound and the bar and the tab's title say it.
//
// WHAT IS HEARD WHEN THE DOCK'S PAGE NEVER HAD A PRESS: nothing. Where the browser says so (`maySound() === false`)
// no context is made at all. Where it does not say, the context is made and stays suspended, and no tone is made
// while it is (`beat`): if the person presses in the page while it still rings, the browser may let it run and the
// ring is heard from the next beat, at most two seconds later.
//
// IT DOES NOT STOP WHEN THE TAB IS HIDDEN: a tab behind another is exactly where a ring is needed. It stops with
// the ring (answered, declined, stopped by the app, the grant taken away, 45 s).
type Ctx = AudioContext;

/** Whether this page may start sound now, as far as the browser tells (undefined: it does not tell). */
export const maySound = (): boolean | undefined => (navigator as unknown as { userActivation?: { hasBeenActive?: boolean } }).userActivation?.hasBeenActive;

/** Rings until the returned function is called. */
export const ringAloud = (): (() => void) => {
    const Make = (globalThis as { AudioContext?: typeof AudioContext }).AudioContext;
    let ctx: Ctx | undefined;
    try {
        ctx = typeof Make === "function" ? new Make() : undefined;
    } catch {
        ctx = undefined;
    }
    if (!ctx) return () => undefined;
    const made = ctx;
    let over = false;
    let last = -10;
    const beat = () => {
        // (Only while it runs. A context the browser has not let start is SUSPENDED and its clock stands still:
        // tones made then would pile up at one moment and all sound at once if it started later.)
        if (over || made.state !== "running") return;
        const at = made.currentTime;
        if (at - last < 1) return;
        last = at;
        for (const start of [0, 0.35])
            for (const hz of [660, 880]) {
                const osc = made.createOscillator();
                const gain = made.createGain();
                osc.frequency.value = hz;
                gain.gain.setValueAtTime(0.0001, at + start);
                gain.gain.exponentialRampToValueAtTime(0.12, at + start + 0.03);
                gain.gain.exponentialRampToValueAtTime(0.0001, at + start + 0.28);
                osc.connect(gain).connect(made.destination);
                osc.start(at + start);
                osc.stop(at + start + 0.3);
            }
    };
    // (Asked to run at each beat: a browser that would not let it start may, after a press. One beat a turn at
    // most, whatever answers come late.)
    const tick = () => {
        void made.resume().then(beat, () => undefined);
    };
    tick();
    const timer = setInterval(tick, 2000);
    return () => {
        over = true;
        clearInterval(timer);
        void made.close().catch(() => undefined);
    };
};
