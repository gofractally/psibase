// THE SOUND OF A CALL THAT RINGS, made here (two tones, no file, nothing
// fetched): a call that rings in, and the quieter tone the caller hears
// while it rings out. Where the browser lets no sound start (no gesture
// yet in this frame, or no AudioContext) there is none, and the sheet is
// what says it rings.
type Ctx = AudioContext;

const make = (): Ctx | undefined => {
    const Make = (globalThis as { AudioContext?: typeof AudioContext }).AudioContext;
    if (typeof Make !== "function") return undefined;
    try {
        return new Make();
    } catch {
        return undefined;
    }
};

/** Rings until the returned function is called. `incoming`: the ring; false: the tone a caller hears. */
export const ring = (incoming: boolean): (() => void) => {
    const ctx = make();
    if (!ctx) return () => undefined;
    let over = false;
    const beat = () => {
        if (over || ctx.state === "closed") return;
        const at = ctx.currentTime;
        const tones = incoming ? [660, 880] : [440];
        const bursts = incoming ? [0, 0.35] : [0];
        for (const start of bursts)
            for (const hz of tones) {
                const osc = ctx.createOscillator();
                const gain = ctx.createGain();
                osc.frequency.value = hz;
                gain.gain.setValueAtTime(0, at + start);
                gain.gain.linearRampToValueAtTime(incoming ? 0.09 : 0.04, at + start + 0.03);
                gain.gain.setValueAtTime(incoming ? 0.09 : 0.04, at + start + (incoming ? 0.22 : 0.9));
                gain.gain.linearRampToValueAtTime(0, at + start + (incoming ? 0.27 : 1));
                osc.connect(gain).connect(ctx.destination);
                osc.start(at + start);
                osc.stop(at + start + (incoming ? 0.3 : 1.05));
            }
    };
    void ctx.resume().then(beat, () => undefined);
    const timer = setInterval(beat, incoming ? 2000 : 3000);
    return () => {
        over = true;
        clearInterval(timer);
        void ctx.close().catch(() => undefined);
    };
};
