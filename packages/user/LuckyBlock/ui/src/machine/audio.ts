// A struck metal part rings down while its initial impact makes a short,
// much less tonal sound. Mix those components into reusable samples so the
// audio thread can keep time even during a busy animation frame.
function strike(
    clip: AudioBuffer,
    at: number,
    hz: number,
    level: number,
    decay: number,
    impact = 0,
) {
    const samples = clip.getChannelData(0);
    const start = Math.round(at * clip.sampleRate);
    const end = Math.min(samples.length, start + Math.ceil(7 * decay * clip.sampleRate));
    const phaseStep = (2 * Math.PI * hz) / clip.sampleRate;
    const ringDecay = Math.exp(-1 / (clip.sampleRate * decay));
    const tapDecay = Math.exp(-1 / (clip.sampleRate * 0.002));
    let ring = level;
    let tap = impact * level;
    for (let i = start; i < end; ++i) {
        samples[i] += ring * Math.sin(phaseStep * (i - start));
        ring *= ringDecay;
        if (tap > 0.00001) {
            samples[i] += tap * (Math.random() * 2 - 1);
            tap *= tapDecay;
        }
    }
}

function bell(clip: AudioBuffer, at: number, hz: number, level: number, decay = 0.18) {
    // Inharmonic partials decay faster than the bell's main pitch.
    strike(clip, at, hz, level, decay);
    strike(clip, at, hz * 2.71, level * 0.34, decay * 0.36);
    strike(clip, at, hz * 4.18, level * 0.13, decay * 0.15, 0.6);
}

// The reel locks play C–E–G. Resolve to C on a regular win, then
// extend that phrase as the proof's multiplier increases.
const melodies = [
    { min: 1000, notes: [1046.5, 1318.51, 1568, 1760, 1568, 2093] },
    { min: 100, notes: [784, 1046.5, 1318.51, 1568, 2093] },
    { min: 25, notes: [1046.5, 1318.51, 1568] },
    { min: 5, notes: [1046.5, 1318.51] },
    { min: 1, notes: [1046.5] },
];

function buildSounds(context: AudioContext) {
    const sample = (seconds: number) =>
        context.createBuffer(1, Math.ceil(seconds * context.sampleRate), context.sampleRate);

    const lever = sample(0.39);
    strike(lever, 0, 185, 0.38, 0.022, 0.45);
    // The pawl skips over the teeth, then hits the end stop and rebounds.
    [0.036, 0.062, 0.083, 0.1].forEach((time, i) => strike(lever, time, 620 + i * 55, 0.11, 0.006, 1));
    strike(lever, 0.128, 103, 0.46, 0.038, 0.35);
    strike(lever, 0.131, 370, 0.18, 0.017);
    strike(lever, 0.163, 1120, 0.11, 0.015, 0.7);

    const reel = sample(2);
    const track = reel.getChannelData(0);
    let friction = 0;
    for (let i = 0; i < track.length; ++i) {
        const phase = 2 * Math.PI * i / context.sampleRate;
        friction += 0.14 * (Math.random() * 2 - 1 - friction);
        const motor = Math.sin(phase * 83 + 0.5 * Math.sin(phase * 3));
        track[i] = (0.019 * motor + 0.085 * friction) * (1 + 0.25 * Math.sin(phase * 5));
    }
    for (let tooth = 0; tooth < 36; ++tooth) {
        const at = (tooth + 0.1) / 18;
        const accent = tooth % 6 === 0 ? 0.105 : 0.07;
        strike(reel, at, 440 + Math.random() * 90, accent, 0.004, 0.8);
        strike(reel, at + 0.002, 1570, 0.035, 0.003);
    }

    const locks = [523.25, 659.25, 784].map((hz) => {
        const lock = sample(1.3);
        strike(lock, 0, 150, 0.42, 0.023, 0.6);
        strike(lock, 0.014, 490, 0.18, 0.009, 0.45);
        bell(lock, 0.024, hz, 0.16);
        return lock;
    });

    const wins = melodies.map(({ min, notes }) => {
        // Leave room for the mechanical impact of the last reel.
        const beat = 0.09;
        const last = notes.length * beat;
        const decay = min === 1 ? 0.07 : min < 100 ? 0.1 : 0.14;
        const clip = sample(last + decay * 7);
        notes.forEach((hz, i) => bell(clip, (i + 1) * beat, hz, 0.16, decay));
        if (min >= 100) {
            bell(clip, last, 1046.5, 0.13, decay);
            bell(clip, last, 523.25, 0.1, decay);
        }
        if (min === 1000) {
            // A handful of coins landing in the tray, then bouncing.
            [0, 0.055, 0.138, 0.17, 0.243, 0.345].forEach((offset, i) => {
                const hz = 2370 + (i % 3) * 285;
                strike(clip, last + offset, hz, 0.058, 0.029, 0.8);
                strike(clip, last + offset + 0.037, hz * 1.67, 0.022, 0.017, 0.5);
            });
        }
        return { min, clip };
    });
    return { lever, reel, locks, wins };
}

type Voice = { source: AudioBufferSourceNode; volume: GainNode };

const muteKey = "luckyblock.muted";

function savedMute() {
    try {
        return localStorage.getItem(muteKey) === "true";
    } catch {
        return false;
    }
}

export class MachineAudio {
    private context?: AudioContext;
    private master?: GainNode;
    private sounds?: ReturnType<typeof buildSounds>;
    private reels = new Map<number, Voice>();
    private fanfare?: Voice;
    private muted = savedMute();

    get isMuted() {
        return this.muted;
    }

    // The owner calls this in the pull or sound button's user gesture.
    unlock() {
        if (this.muted || typeof AudioContext === "undefined") return;
        if (!this.context) {
            try {
                const context = new AudioContext();
                this.context = context;
                const master = context.createGain();
                master.gain.value = 0.55;
                master.connect(context.destination);
                this.master = master;
                this.sounds = buildSounds(context);
            } catch {
                this.dispose();
                return;
            }
        }
        if (this.context.state === "suspended") void this.context.resume().catch(() => {});
    }

    setMuted(muted: boolean) {
        this.muted = muted;
        if (muted) {
            // Cut even one-shot sounds and queued chimes. A fresh context
            // on unmute cannot replay any part of the previous spin.
            this.master?.disconnect();
            this.dispose();
        } else {
            this.unlock();
        }
        try {
            localStorage.setItem(muteKey, String(muted));
        } catch {
            // Private browsing or a blocked storage policy. Keep the session setting.
        }
    }

    private play(clip: AudioBuffer, pan = 0, loop = false): Voice {
        const master = this.master!;
        const context = master.context;
        const source = context.createBufferSource();
        source.buffer = clip;
        source.loop = loop;
        const volume = context.createGain();
        source.connect(volume);
        if (context.createStereoPanner) {
            const stereo = context.createStereoPanner();
            stereo.pan.value = pan;
            volume.connect(stereo).connect(master);
        } else {
            volume.connect(master);
        }
        if (loop) {
            source.playbackRate.setValueAtTime(0.56, context.currentTime);
            source.playbackRate.exponentialRampToValueAtTime(1 + pan * 0.14, context.currentTime + 0.23);
            volume.gain.setValueAtTime(0, context.currentTime);
            volume.gain.linearRampToValueAtTime(1, context.currentTime + 0.045);
        }
        source.start(0, loop ? 0.5 + pan : 0);
        return { source, volume };
    }

    pull() {
        this.endFanfare();
        if (this.sounds && !this.muted) this.play(this.sounds.lever, 0.35);
    }

    start() {
        this.endFanfare();
        this.stop();
        if (!this.sounds) return;
        for (let i = 0; i < this.sounds.locks.length; ++i) {
            this.reels.set(i, this.play(this.sounds.reel, (i - 1) * 0.36, true));
        }
    }

    private fade(voice: Voice) {
        const now = voice.source.context.currentTime;
        voice.volume.gain.cancelScheduledValues(now);
        voice.volume.gain.setTargetAtTime(0, now, 0.004);
        voice.source.stop(now + 0.025);
    }

    private brake(index: number) {
        const voice = this.reels.get(index);
        if (!voice) return;
        this.fade(voice);
        this.reels.delete(index);
    }

    click(reelIndex: number) {
        this.brake(reelIndex);
        const lock = this.sounds?.locks[reelIndex];
        if (lock && !this.muted) this.play(lock, (reelIndex - 1) * 0.36);
    }

    stop() {
        for (const index of this.reels.keys()) this.brake(index);
    }

    private endFanfare() {
        if (this.fanfare) this.fade(this.fanfare);
        this.fanfare = undefined;
    }

    win(multiplier = 1) {
        if (this.muted) return;
        const reward = this.sounds?.wins.find(({ min }) => multiplier >= min);
        if (!reward) return;
        this.endFanfare();
        const voice = this.play(reward.clip);
        this.fanfare = voice;
        voice.source.onended = () => {
            if (this.fanfare === voice) this.fanfare = undefined;
        };
    }

    dispose() {
        this.stop();
        this.endFanfare();
        if (this.context) void this.context.close().catch(() => {});
        this.sounds = undefined;
        this.master = undefined;
        this.context = undefined;
    }
}
