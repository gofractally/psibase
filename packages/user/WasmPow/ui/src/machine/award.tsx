import { formatShares } from "@/miner/payline";
import "./award.css";

type Props = { units: number; award: number; shares: number };

export function Award({ units, award, shares }: Props) {
    const amount = formatShares(units);
    const caption = award >= 5000 ? "TOP WIN" : award >= 60 ? "BIG WIN" : "WIN";
    const tier = shares ? "jackpot" : award >= 60 ? "big" : "win";
    return (
        <div className="award" data-tier={tier}>
            <div className="award-face" data-wide={amount.length > 7}>
                {shares > 0 ? <span>POW JACKPOT</span> : <><span>+{amount} pts</span> {caption}</>}
            </div>
        </div>
    );
}
