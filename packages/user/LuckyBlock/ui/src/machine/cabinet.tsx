import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";

import type { useLucky } from "@/hooks/use-lucky";
import { formatStrength } from "@/miner/payline";
import { Award } from "./award";
import { RewardMeter } from "./reward-meter";
import type { MachineAudio } from "./audio";
import backdrop from "./lucky-block.webp";
import type { createTransport } from "./transport";

type Props = {
    miner: ReturnType<typeof useLucky>;
    audio: MachineAudio;
    paused: boolean;
};

const bulbs = [
    [516, 171], [538, 132], [563, 105], [591, 84], [631, 63], [681, 43], [724, 31], [767, 23],
    [812, 20], [857, 20], [902, 25], [947, 33], [990, 45], [1031, 63], [1068, 83], [1098, 106], [1125, 132], [1148, 171],
];

export function Cabinet({ miner, audio, paused }: Props) {
    const { result, busy, spinning, phase, stop, pull, auto, setAuto, points } = miner;
    const canvas = useRef<HTMLCanvasElement>(null);
    const photo = useRef<HTMLImageElement>(null);
    const transport = useRef<Awaited<ReturnType<typeof createTransport>> | null>(null);
    const gesture = useRef<{ y: number; id: number } | null>(null);
    const [ready, setReady] = useState(false);
    const [fault, setFault] = useState(false);
    const [settledUnits, setSettledUnits] = useState(0);
    const settling = phase === "settling";

    useEffect(() => {
        const screen = canvas.current!;
        let dead = false;
        const lost = (e: Event) => {
            e.preventDefault();
            stop();
            setReady(false);
            setFault(true);
        };
        const restore = () => {
            setFault(false);
            setReady(true);
        };
        screen.addEventListener("webglcontextlost", lost);
        screen.addEventListener("webglcontextrestored", restore);
        // The picture of the machine shows first. What draws the reels (three.js, the page's largest
        // part) is fetched only now, behind it.
        void photo.current!.decode().then(() => import("./transport")).then(({ createTransport }) => createTransport(screen, audio)).then((machine) => {
            if (dead) return machine.dispose();
            transport.current = machine;
            setReady(true);
        }).catch(() => setFault(true));
        return () => {
            dead = true;
            screen.removeEventListener("webglcontextlost", lost);
            screen.removeEventListener("webglcontextrestored", restore);
            transport.current?.dispose();
            transport.current = null;
        };
    }, [audio, stop]);

    useLayoutEffect(() => {
        if (!ready) return;
        if (spinning) transport.current?.spin();
        else if (result && settling) transport.current?.settle(result);
        else transport.current?.stop(result);
    }, [ready, spinning, settling, result]);

    useEffect(() => {
        if (!busy) setSettledUnits(points);
    }, [busy, points]);

    const play = useCallback(() => {
        if (paused || !ready) return;
        if (busy) return stop();
        audio.unlock();
        void pull();
    }, [paused, ready, busy, stop, audio, pull]);

    useEffect(() => {
        const key = (e: KeyboardEvent) => {
            if (e.code !== "Space" || e.repeat || e.altKey || e.ctrlKey || e.metaKey || e.defaultPrevented) return;
            if (e.target instanceof HTMLElement && e.target.closest("button, a, input, [role=menu], dialog")) return;
            e.preventDefault();
            play();
        };
        window.addEventListener("keydown", key);
        return () => window.removeEventListener("keydown", key);
    }, [play]);

    const win = !busy && result && (result.award > 0 || result.shareUnits > 0);
    const message = !ready ? "…" : busy ? "STOP" : "SPIN";
    return (
        <section aria-label="LuckyBlock slot machine" className="stage">
            <div className={"scene" + (busy ? " rolling" : win ? " won" : "")}>
                <img ref={photo} src={backdrop} alt="LuckyBlock" draggable="false" />
                <canvas ref={canvas} aria-hidden="true" />
                <div className="bulbs" aria-hidden="true">
                    {bulbs.map(([x, y], i) => <i key={i} style={{ left: x / 16.72 + "%", top: y / 9.41 + "%", animationDelay: -i * .075 + "s" }} />)}
                </div>
                <button
                    type="button"
                    className="grip"
                    aria-label="Pull the handle"
                    disabled={!ready || busy}
                    onPointerDown={(e) => {
                        if (e.button !== 0 || !e.isPrimary) return;
                        e.currentTarget.setPointerCapture(e.pointerId);
                        gesture.current = { id: e.pointerId, y: e.clientY };
                    }}
                    onPointerMove={(e) => {
                        if (gesture.current?.id !== e.pointerId) return;
                        const travel = (e.clientY - gesture.current.y) / (canvas.current!.clientHeight * 448 / 941);
                        transport.current?.drag(Math.min(1, Math.max(0, travel)));
                    }}
                    onPointerCancel={() => {
                        gesture.current = null;
                        transport.current?.drag(0);
                    }}
                    onPointerUp={(e) => {
                        if (gesture.current?.id !== e.pointerId) return;
                        gesture.current = null;
                        if (e.pointerType === "mouse") e.currentTarget.blur();
                        play();
                    }}
                    onClick={(e) => { if (e.detail === 0) play(); }}
                />
                <div className="console">
                    <RewardMeter units={settledUnits} />
                    <button type="button" id={busy ? "stop" : "start"} disabled={!ready} className="play" onClick={play}>
                        <span>{message}</span>
                    </button>
                    <button type="button" role="switch" aria-checked={auto} className="switch" disabled={!ready}
                        onClick={() => setAuto(!auto)}>
                        Auto pull
                        <span className="track" aria-hidden="true"><i /></span>
                    </button>
                </div>
                {win && <Award key={result.digest} units={result.pointUnits} award={result.award} shares={result.shareUnits} />}
                {win && <div key={"coins-" + result.digest} className="celebrate" aria-hidden="true">
                    {Array.from({ length: 34 }, (_, i) => (
                        <i key={i} style={{ left: (21 + (i * 37 % 60)) + "%", animationDelay: (i * 59 % 500) + "ms" }} />
                    ))}
                </div>}
            </div>
            <div className="strength-meter">
                <span>Spin rank</span><strong>{formatStrength(miner.strength)}</strong>
                <div aria-hidden="true"><i style={{ width: Math.min(100, miner.strength) + "%" }} /></div>
            </div>
            {fault && <p className="fault" role="alert">The display stopped. <a href={location.href}>Reload the machine</a></p>}
        </section>
    );
}
