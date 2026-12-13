// THE DOCK'S OWN RING: two tones, made here (no file, nothing fetched). A browser starts sound only in a page the
// person has pressed in at some time; where it will not, there is no sound and the bar and the tab's title say it.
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
    const beat = () => {
        if (over || made.state === "closed") return;
        const at = made.currentTime;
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
    void made.resume().then(beat, () => undefined);
    const timer = setInterval(beat, 2000);
    return () => {
        over = true;
        clearInterval(timer);
        void made.close().catch(() => undefined);
    };
};
