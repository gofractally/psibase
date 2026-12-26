import { symbols } from "@/miner/payline";
import { SETTLE_MS, type SpinResult } from "@/miner/spin";
import type { MachineAudio } from "./audio";
import { createDisplay } from "./display";

const initial = [1, 0, 2];
const velocity = [17, 18.6, 20.2]; // symbols per second
const stops = [SETTLE_MS - 800, SETTLE_MS - 475, SETTLE_MS - 135];

export async function createTransport(canvas: HTMLCanvasElement, audio: MachineAudio) {
    const display = await createDisplay(canvas);
    const reduced = window.matchMedia("(prefers-reduced-motion: reduce)");
    const positions = [...initial];
    const speeds = [0, 0, 0];
    let start = [...positions];
    let destinations: number[] = [];
    let resting = initial;
    let pull = 0;
    let pulledFrom = 0;
    let frame = 0;
    let began = 0;
    let settling = false;
    let weight = 0;
    let locked = 0;

    const draw = () => display.draw(positions, speeds, pull);
    const resize = new ResizeObserver(() => {
        const scale = Math.min(2, window.devicePixelRatio);
        canvas.width = Math.round(canvas.clientWidth * scale);
        canvas.height = Math.round(canvas.clientHeight * scale);
        draw();
    });
    resize.observe(canvas);

    function tick(now: number) {
        const elapsed = Math.max(0, now - began);
        const rate = reduced.matches ? 0.16 : 1;
        if (!settling) {
            // The grip follows the player's hand, then springs back to rest.
            const t = Math.min(1, elapsed / 152);
            const recoil = Math.max(0, elapsed - 165) / 139;
            pull = reduced.matches ? 0 : (pulledFrom + (1 - pulledFrom) * t * t)
                * Math.exp(-recoil) * (0.55 + 0.45 * Math.cos(recoil * 2));
            const ramp = 0.12;
            const seconds = elapsed / 1000;
            const progress = seconds - ramp * (1 - Math.exp(-seconds / ramp));
            velocity.forEach((v, i) => {
                positions[i] = start[i] + progress * v * rate;
                speeds[i] = rate * Math.min(1, seconds / 0.3);
            });
        } else {
            stops.forEach((ms, i) => {
                const t = Math.min(1, elapsed / ms);
                const delta = destinations[i] - start[i];
                const slope = Math.min(delta * 2.7, velocity[i] * rate * ms / 1000);
                // Hermite easing keeps velocity continuous into the brake.
                const bounce = Math.max(0, elapsed - ms) / 120;
                const spring = bounce < 1 ? .07 * Math.sin(bounce * Math.PI * 2) * (1 - bounce) : 0;
                positions[i] = start[i] + delta * t * t * (3 - 2 * t) + slope * t * (1 - t) ** 2 + spring;
                speeds[i] = rate * (1 - t) ** 2;
                if (elapsed >= ms && locked === i) {
                    audio.click(i);
                    locked++;
                    if (i === 2 && weight > 0) audio.win(weight);
                }
            });
        }
        draw();
        frame = settling && elapsed >= SETTLE_MS ? 0 : requestAnimationFrame(tick);
    }

    function animate(braking: boolean) {
        cancelAnimationFrame(frame);
        start = [...positions];
        settling = braking;
        began = performance.now();
        frame = requestAnimationFrame(tick);
    }

    function stop(result: SpinResult | null) {
        cancelAnimationFrame(frame);
        frame = 0;
        audio.stop();
        resting = result?.reels ?? initial;
        positions.splice(0, 3, ...resting);
        speeds.fill(0);
        pull = 0;
        draw();
    }

    return {
        drag(value: number) {
            if (frame) return;
            pull = value;
            draw();
        },
        spin() {
            pulledFrom = pull;
            audio.pull();
            audio.start();
            animate(false);
        },
        settle(result: SpinResult) {
            locked = 0;
            pull = 0;
            weight = result.shareUnits ? 5000 : result.award;
            const rate = reduced.matches ? 0.16 : 1;
            destinations = result.reels.map((index, i) => {
                const coast = stops[i] * velocity[i] * rate / 2000;
                const turns = Math.round((positions[i] + coast - index) / symbols.length);
                const end = index + symbols.length * turns;
                return end > positions[i] ? end : end + symbols.length;
            });
            animate(true);
        },
        stop,
        dispose() {
            cancelAnimationFrame(frame);
            resize.disconnect();
            audio.stop();
            display.dispose();
        },
    };
}
