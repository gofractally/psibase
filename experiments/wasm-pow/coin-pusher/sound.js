// Short, reusable one-shots. Only the playback nodes are created during play.
function makeSounds(ctx) {
  const rate = 32000;
  const wave = (hz, t) => Math.sin(2 * Math.PI * hz * t);
  const noise = () => Math.random() * 2 - 1;
  function sample(seconds, synth) {
    const buffer = ctx.createBuffer(1, Math.ceil(rate * seconds), rate);
    const data = buffer.getChannelData(0);
    for (let i = 0; i < data.length; ++i) {
      const t = i / rate;
      data[i] = synth(t) * Math.min(1, t / 0.001, (seconds - t) / 0.009);
    }
    return buffer;
  }

  // Short, inharmonic partials for the brass, a softer wooden attack for the latch.
  const brass = sample(
    0.24,
    (t) =>
      0.49 * wave(1318, t) * Math.exp(-22 * t) +
      0.26 * wave(3027, t) * Math.exp(-41 * t) +
      0.12 * wave(4740, t) * Math.exp(-63 * t) +
      0.24 * noise() * Math.exp(-340 * t),
  );
  const latch = sample(
    0.095,
    (t) =>
      0.56 * wave(345 - 920 * t, t) * Math.exp(-61 * t) +
      0.27 * wave(793, t) * Math.exp(-96 * t) +
      0.46 * noise() * Math.exp(-202 * t),
  );

  // A little filtered friction under a rising and falling motor pitch.
  let low = 0,
    high = 0,
    phase = 0;
  const shelf = sample(0.64, (t) => {
    const speed = Math.sin((Math.PI * t) / 0.64);
    const n = noise();
    low += 0.025 * (n - low);
    high += 0.15 * (n - high);
    phase += (93 + 47 * speed) / rate;
    return speed * (0.32 * wave(1, phase) + 0.11 * wave(2, phase) + 0.62 * (high - low));
  });

  // A gently detuned pair rings out after the brighter attack fades.
  const bell = sample(
    0.85,
    (t) =>
      (1 - Math.exp(-275 * t)) *
      ((0.52 * wave(523.25, t) + 0.25 * wave(525, t)) * Math.exp(-5.8 * t) +
        0.19 * wave(1046.5, t) * Math.exp(-12 * t) +
        0.09 * wave(2095, t) * Math.exp(-31 * t)),
  );
  return { brass, latch, shelf, bell };
}

export function createSound() {
  let ctx, bank, output;
  let disposed = false,
    muted = false;
  const active = new Set();
  const next = new Map();

  function unlock() {
    if (disposed) return;
    const Audio = globalThis.AudioContext || globalThis.webkitAudioContext;
    if (!Audio) return;
    try {
      if (!ctx) {
        ctx = new Audio();
        output = ctx.createGain();
        output.gain.value = muted ? 0 : 0.22;
        output.connect(ctx.destination);
        bank = makeSounds(ctx);
      }
      if (ctx.state !== "running") return ctx.resume().catch(() => {});
    } catch {
      dispose();
    }
  }

  function setMuted(value) {
    muted = !!value;
    if (!output) return;
    output.gain.value = muted ? 0 : 0.22;
    if (muted) {
      // Cancel scheduled notes too, so an immediate unmute cannot revive them.
      for (const src of active) src.stop();
      active.clear();
      next.clear();
    }
  }

  function dispose() {
    disposed = true;
    setMuted(true);
    output?.disconnect();
    ctx?.close().catch(() => {});
    ctx = bank = output = null;
  }

  // Use the audio clock for both the animation burst limits and the note timing.
  function ready(event, interval) {
    if (muted || !bank || ctx.state === "closed") return false;
    const now = ctx.currentTime;
    if (now < (next.get(event) || 0)) return false;
    next.set(event, now + interval);
    return true;
  }

  function play(buffer, rate, level, delay = 0) {
    const src = ctx.createBufferSource();
    const gain = ctx.createGain();
    src.buffer = buffer;
    src.playbackRate.value = rate;
    gain.gain.value = level;
    src.connect(gain).connect(output);
    src.onended = () => {
      active.delete(src);
      src.disconnect();
      gain.disconnect();
    };
    src.start(ctx.currentTime + delay);
    active.add(src);
  }

  const vary = () => 0.96 + Math.random() * 0.08;

  function drop() {
    if (!ready("drop", 0.09)) return;
    play(bank.latch, vary(), 0.57);
    play(bank.brass, 0.72 * vary(), 0.39, 0.026);
    play(bank.latch, 0.72, 0.26, 0.078);
  }

  function pin(velocity) {
    if (!(velocity > 0) || !ready("pin", 0.036)) return;
    const strength = Math.min(1, velocity / 15);
    play(bank.brass, (0.79 + 0.27 * strength) * vary(), 0.09 + 0.33 * strength);
  }

  function slide() {
    if (!ready("slide", 0.8)) return;
    play(bank.shelf, vary(), 0.19);
    play(bank.latch, 0.53 * vary(), 0.16, 0.59);
  }

  function fall() {
    if (!ready("fall", 0.065)) return;
    const pitch = 0.6 + Math.random() * 0.26;
    play(bank.latch, 0.64 * vary(), 0.32);
    play(bank.brass, pitch, 0.31, 0.009);
    play(bank.brass, 1.37 * pitch, 0.16, 0.039 + Math.random() * 0.026);
  }

  function win(award) {
    if (!(award > 0) || !ready("win", 0.16)) return;
    const melody =
      award >= 1000
        ? [0, 4, 7, 9, 12, 16, 19, 24]
        : award >= 100
          ? [0, 4, 7, 12, 16]
          : award >= 10
            ? [0, 4, 7, 12]
            : [4, 7];
    melody.forEach((note, i) => {
      const time = i * 0.087;
      play(bank.bell, 2 ** (note / 12), 0.43, time);
      if (i === melody.length - 1) play(bank.bell, 0.5, 0.26, time);
    });
  }

  return { unlock, setMuted, drop, pin, slide, fall, win, dispose };
}
