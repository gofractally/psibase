import { useEffect, useRef, useState } from "react";

import { formatShares, WEIGHT_SCALE } from "@/miner/payline";

type Props = { units: number };

export function RewardMeter({ units }: Props) {
    const [shown, setShown] = useState(units);
    const current = useRef(units);
    useEffect(() => {
        const from = current.current;
        if (units <= from || window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
            current.current = units;
            setShown(units);
            return;
        }

        const start = performance.now();
        let frame: number;
        const tick = (now: number) => {
            const t = Math.max(0, Math.min(1, (now - start) / 650));
            current.current = units - Math.ceil((units - from) * (1 - t) ** 3);
            setShown(current.current);
            if (t < 1) frame = requestAnimationFrame(tick);
        };
        frame = requestAnimationFrame(tick);
        return () => cancelAnimationFrame(frame);
    }, [units]);

    const whole = String(Math.floor(shown / WEIGHT_SCALE));
    const fraction = String(shown % WEIGHT_SCALE).padStart(4, "0");
    const title = "Points on this device";
    return <div className="meter" title={title}>
        <span>Points</span>
        <output className="counter" aria-live="off" aria-label={title + " " + formatShares(units)}>
            <b aria-hidden="true" style={{ fontSize: Math.min(3.1, 17.5 / (whole.length + 3.7)) + "cqw" }}>
                {whole}<small>.{fraction}</small>
            </b>
        </output>
    </div>;
}
