import { formatShares } from "@/miner/payline";
import "./award.css";

type Props = { units: number; award: number; shares: number };

// What a spin won, over the machine: its points, and a lucky block with how many times it beats the round's
// target (its shares). A spin can win either or both, and neither hides the other.
export function Award({ units, award, shares }: Props) {
    const amount = formatShares(units);
    const caption = award >= 5000 ? "TOP WIN" : award >= 60 ? "BIG WIN" : "WIN";
    const tier = shares ? "jackpot" : award >= 60 ? "big" : "win";
    return (
        <div className="award" data-tier={tier}>
            <div className="award-face" data-wide={amount.length > 7 || shares > 0} data-both={shares > 0 && units > 0}>
                <div className="award-lines">
                    {shares > 0 && <p><span>LUCKY BLOCK</span> {formatShares(shares)}×</p>}
                    {units > 0 && <p><span>+{amount} pts</span> {caption}</p>}
                </div>
            </div>
        </div>
    );
}
