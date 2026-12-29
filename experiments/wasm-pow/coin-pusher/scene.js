import { DROP_MS } from "./layout.js";
import { createRounds } from "./rounds.js";
import { createTrayDisplay } from "./tray-display.js";
import { cabinet } from "./cabinet";
import { pileShadows } from "./occlusion";
import { studio } from "./studio";
import { keyboardAim, rig } from "./camera";
import { createSound } from "./sound";
import { mechanism } from "./physics";
import { createTokens } from "./tokens";
import { buildMarquee } from "./marquee";
import * as T from "three";
import { localPayline, practiceWork } from "./preview/score.js";
const stage = document.getElementById("stage"),
  go = document.getElementById("go"),
  auto = document.getElementById("auto"),
  msg = document.getElementById("msg");
async function start() {
  const R = (await import("/rapier.mjs")).default;
  await R.init();
  const scene = new T.Scene(),
    camera = new T.PerspectiveCamera(39, 1, 0.06, 165);
  const renderer = new T.WebGLRenderer({ antialias: true, powerPreference: "high-performance" });
  renderer.shadowMap.enabled = true;
  renderer.shadowMap.type = T.PCFSoftShadowMap;
  renderer.toneMapping = T.ACESFilmicToneMapping;
  renderer.toneMappingExposure = 0.94;
  stage.appendChild(renderer.domElement);
  const glow = studio(renderer, scene);
  const { carriage, tray, pointer, pinHeads, surfaces } = cabinet(scene, glow);
  const sign = buildMarquee(scene);
  const updateTrayDisplay = createTrayDisplay(scene);
  const sound = createSound();
  const coins = createTokens(scene);
  const shade = pileShadows([...coins.materials, ...surfaces]);
  const format = new Intl.NumberFormat(undefined, { maximumFractionDigits: 3 }).format;
  const pointsText = document.getElementById("pts"),
    countText = document.getElementById("falls");
  const machine = mechanism(R, {
    pinHeads,
    carriage,
    tray,
    sound,
    onFall(total) {
      countText.textContent = format(total);
    },
  });
  const { bodies, timestep } = machine;
  let pointUnits = 0,
    muted = false,
    fault = false,
    autoplay = false,
    lastResult = "";
  function syncPlay() {
    const blocked = fault || document.hidden || (!autoplay && (rounds.mining || machine.busy));
    if (go.disabled !== blocked) go.disabled = blocked;
    const name = fault
      ? "Unavailable"
      : autoplay
        ? "Stop auto"
        : rounds.mining
          ? "Mining…"
          : machine.busy
            ? "Dropping…"
            : "Drop coin";
    if (label.textContent !== name) label.textContent = name;
  }
  function setAuto(enabled) {
    autoplay = enabled;
    rounds.setAuto(enabled);
    auto.setAttribute("aria-checked", String(enabled));
    go.classList.toggle("stopping", enabled);
    syncPlay();
  }
  const lane = document.getElementById("lane"),
    label = document.getElementById("label");
  const mute = document.getElementById("mute"),
    full = document.getElementById("full");
  function aim(x) {
    lane.value = Math.round(x * 100);
    pointer.position.x = Number(lane.value) / 100;
  }
  lane.oninput = () => aim(Number(lane.value) / 100);
  const aimKeys = keyboardAim((delta) => aim(pointer.position.x + delta));
  window.addEventListener("keydown", aimKeys.down);
  window.addEventListener("keyup", aimKeys.up);
  window.addEventListener("blur", aimKeys.reset);
  const cameraUpdate = rig(stage, renderer, camera, pointer, aim);
  let last = performance.now(),
    owed = 0;
  function draw(now) {
    const dt = Math.max(0, (now - last) / 1000);
    last = now;
    if (!document.hidden) {
      const elapsed = Math.min(0.075, dt);
      aimKeys.step(elapsed);
      owed += elapsed;
      while (owed >= timestep) {
        machine.step();
        owed -= timestep;
      }
      rounds.pump();
      syncPlay();
      for (const pin of pinHeads) {
        const t = machine.time - (pin.last ?? -10);
        pin.flare.material.opacity = 0.21 + 0.79 * Math.exp(-7 * t);
        pin.flare.scale.setScalar(0.88 + 1.78 * Math.exp(-7 * t));
      }
      shade(bodies);
      updateTrayDisplay(machine.trayCount, machine.trayOpen);
      coins.update(bodies, machine.player);
      cameraUpdate(dt);
      if (typeof sign === "function") sign(now / 1000);
      renderer.render(scene, camera);
    }
    requestAnimationFrame(draw);
  }
  requestAnimationFrame(draw);
  try {
    muted = localStorage.getItem("pusher-muted") === "true";
  } catch {}
  function syncMute() {
    sound.setMuted(muted || document.hidden);
    mute.classList.toggle("muted", muted);
    mute.title = muted ? "Unmute sound" : "Mute sound";
    mute.setAttribute("aria-label", mute.title);
  }
  syncMute();
  mute.onclick = () => {
    muted = !muted;
    syncMute();
    if (!muted) sound.unlock();
    try {
      localStorage.setItem("pusher-muted", String(muted));
    } catch {}
  };
  if (!document.fullscreenEnabled) full.style.display = "none";
  full.onclick = () =>
    document.fullscreenElement ? document.exitFullscreen() : document.documentElement.requestFullscreen();
  window.onkeydown = (e) => {
    if (e.code === "Space" && !e.repeat && e.target.tagName !== "BUTTON") {
      e.preventDefault();
      go.click();
    }
  };
  const miner = new Worker("/miner.js" + new URL(import.meta.url).search, { type: "module" });
  const rounds = createRounds({
    worker: miner,
    ticket: () => practiceWork().ticket,
    release() {
      if (fault || document.hidden || !machine.drop(pointer.position.x)) return false;
      if (!muted) sound.unlock();
      sound.drop();
      if (!autoplay) lastResult = "";
      msg.textContent = "Mining…" + lastResult;
      return true;
    },
    error(message) {
      msg.textContent = message;
      setAuto(false);
    },
    progress(d) {
      msg.textContent = "Mining · " + format(d.attempts) + " attempts" + (autoplay ? lastResult : "");
    },
    result(d) {
      // Mining controls the return tray. It never chooses how many coins fall.
      const scored = localPayline(d.digest, d.attempts);
      pointUnits += scored.pointUnits;
      pointsText.textContent = format(pointUnits / 10000);
      const value = format(scored.pointUnits / 10000);
      if (scored.award) {
        document.getElementById("lastwin").textContent = "Last win +" + value;
        machine.openTray();
        sound.win(scored.award);
        const pop = document.getElementById("reward");
        pop.textContent = "+" + value + " pts";
        pop.hidden = false;
        pop.onanimationend = () => (pop.hidden = true);
      }
      lastResult = "\nLast drop · " + d.bits + " zeros · +" + value + " pts";
      msg.textContent = rounds.mining
        ? "Mining…" + lastResult
        : d.bits + " leading zeros · " + format(d.attempts) + " attempts · +" + value + " pts";
      syncPlay();
    },
  });
  rounds.setHidden(document.hidden);
  miner.onerror = () => {
    fault = true;
    rounds.cancel();
    msg.textContent = "Miner unavailable. Reload to retry.";
    auto.disabled = true;
    setAuto(false);
  };
  auto.disabled = false;
  auto.onclick = () => setAuto(!autoplay);
  go.onclick = () => {
    if (autoplay) setAuto(false);
    else {
      rounds.start();
      syncPlay();
    }
  };
  document.onvisibilitychange = () => {
    aimKeys.reset();
    syncMute();
    if (document.hidden && rounds.mining) {
      lastResult = "";
      msg.textContent = "Mining paused";
    }
    last = performance.now();
    rounds.setHidden(document.hidden);
    syncPlay();
  };
  syncPlay();
  msg.textContent = `Drag or use ← → to aim. Each drop mines for ${DROP_MS / 1000}s. Wins open the tray.`;
}
start().catch((e) => {
  msg.textContent = e.message;
  console.error(e);
});
