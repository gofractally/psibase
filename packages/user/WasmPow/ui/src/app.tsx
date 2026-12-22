import { useEffect, useRef, useState, type ReactNode } from "react";
import { Activity, CircleHelp, Cpu, Gem, ReceiptText, Target, Trophy, Volume2, VolumeX, X } from "lucide-react";

import type { WasmPowPlugin } from "@/lib/plugin";
import { useWasmPow } from "@/hooks/use-wasmpow";
import { MachineAudio } from "@/machine/audio";
import { Cabinet } from "@/machine/cabinet";
import cube from "@/machine/cube.svg";
import { additionalPow, expiry, sendAt } from "@/miner/batch";
import { formatShares, formatStrength, jackpotChance, payTable, rewardUnits, SLOT_COUNT, symbols } from "@/miner/payline";
import { MAX_BATCH } from "@/miner/spin";

type Miner = ReturnType<typeof useWasmPow>;
type Panel = "How to play" | "Rewards" | "Proof details";
type Props = { plugin: WasmPowPlugin | null; signIn?: () => void; accountMenu?: ReactNode };

const amount = (text: string): string => {
    const units = BigInt(text || "0");
    const whole = units / 10_000n;
    const fraction = (units % 10_000n).toString().padStart(4, "0").replace(/0+$/, "");
    return `${whole}${fraction ? `.${fraction}` : ""} POW`;
};

function Instructions({ practice }: { practice: boolean }) {
    return <>
        <p>Pull the red handle, press <strong>Spin</strong> or hit the space bar. Your browser tests nonces in WebAssembly for up to three seconds while the reels spin.</p>
        <p>The best hash determines your prize. The reels account for how many attempts you finished, so the odds stay the same across devices. About <strong>12.05% of spins</strong> pay points.</p>
        <div className="paytable">
            <b>Triple</b><span>60 to 5,000 points per 1,000 attempts</span>
            <b>Pair</b><span>Two alike anywhere · 2 to 40 per 1,000</span>
            <b>Mixed</b><span>Three different symbols · no local points</span>
        </div>
        <p>More attempts scale up the prize. With 3,000 attempts, two cherries pay 6 points. Three cherries pay 360. See <strong>Rewards</strong> for every payout and its odds.</p>
        <p><strong>POW jackpot</strong> means the spin also found a network proof, even if all three symbols differ. The chance depends on your speed and the network target. Check Proof details for the odds. Only accepted proofs earn POW. Your local points stay on the meter either way.</p>
        <p><strong>Auto pull</strong> repeats after a spin. Switch it off to finish the current spin. Stop or hide the tab to end mining immediately. Any transaction already sent can still be confirmed.</p>
        {!practice && <p>With a live ticket, the same hashes also compete for network shares. Qualifying proofs share a transaction. If the batch fills, the strongest proofs from this spin take the remaining slots. The batch sends at {MAX_BATCH} proofs or five seconds before the round closes. The lowest accepted hash in each 30-second round links the next round to this one. Every accepted proof earns its share weight. Stop ends mining and leaves automatic submission on. Discard cancels the queued batch. Keep this tab visible until confirmation. Hiding it pauses submission and closing it loses unsent proofs.</p>}
        {practice && <p className="notice">Local play uses real computation. It sends no proofs and earns no POW.</p>}
    </>;
}

function toUnits(input: string) {
    const [whole, frac = ""] = input.split(".");
    return BigInt(whole || "0") * 10_000n + BigInt(frac.padEnd(4, "0"));
}

function BatchValue({ others, sample }: { others: bigint; sample: number }) {
    const [mine, setMine] = useState("0");
    const [batch, setBatch] = useState(String((sample || 56_598) / 10_000));
    const [cost, setCost] = useState("0");
    const extra = additionalPow(toUnits(mine), others * 10_000n, toUnits(batch));
    const net = extra - toUnits(cost);
    const field = (label: string, value: string, update: (s: string) => void) =>
        <label>{label}<input type="text" inputMode="decimal" value={value} onChange={e => {
            if (/^\d{0,12}(?:\.\d{0,4})?$/.test(e.target.value)) update(e.target.value);
        }} /></label>;
    return <section className="ladder">
        <h3>What is another batch worth?</h3>
        <p>Try a batch against the other miners’ shares above. These estimates assume the remaining pool stays fixed and your batch arrives on time.</p>
        {field("Your existing shares", mine, setMine)}
        {field("Additional batch shares", batch, setBatch)}
        {field("Submission cost in POW", cost, setCost)}
        <output className="notice">
            <span>Added payout · {amount(String(extra))}</span>
            <strong>After cost · {net < 0n ? "−" + amount(String(-net)) : amount(String(net))}</strong>
        </output>
        <p>Example only. The miner does not check network prices or use these inputs to send a batch.</p>
    </section>;
}

function PayTable({ m }: { m: Miner }) {
    const [other, setOther] = useState("10000");
    const others = BigInt(other || "0");
    const sample = m.pending?.units ?? m.result?.shareUnits ?? 0;
    return <section className="ladder">
        <h3>Local points</h3>
        <p>Multiply the award by your attempts divided by 1,000. Pairs can land anywhere. Each row shows its combined chance per spin.</p>
        <table>
            <thead><tr><th>Match</th><th>Pts / 1k</th><th>Per spin</th></tr></thead>
            <tbody>{payTable.map(({ award, count, matches, stops }) => {
                const name = stops.map((pos) => symbols[pos]).join(" or ");
                return <tr key={award}>
                    <td title={name} aria-label={matches + " matching " + name}>{matches} × {stops.map((pos) =>
                        <i key={pos} style={{ backgroundPosition: (pos % 3 * 50) + "% " + (Math.floor(pos / 3) * 50) + "%" }} />)}</td>
                    <td>{award.toLocaleString()}</td><td>{Number((count / SLOT_COUNT * 100).toFixed(5))}%</td>
                </tr>;
            })}</tbody>
        </table>
        <p>The <a href="https://easy.vegas/games/slots/par_sheets/Blazing7s.pdf" target="_blank" rel="noopener noreferrer">Bally 8200 three-credit table</a> pays on 44,964 of 373,248 outcomes. LuckyBlock uses those frequencies and averages 2.781 points per 1,000 attempts. No points are deducted.</p>
        <h3>Network shares</h3>
        <p>Network proofs have a separate target. Each earns its target multiple, rounded down to four decimals and capped at 1,000 shares. A 3.4172× proof and a 1.3× proof earn 4.7172 shares together.</p>
        <label>Other miners’ shares in five minutes
            <input type="text" inputMode="numeric" value={other} maxLength={12}
                onChange={(e) => { if (/^\d*$/.test(e.target.value)) setOther(e.target.value); }} />
        </label>
        <BatchValue others={others} sample={sample} />
    </section>;
}

function Rewards({ m, signIn }: { m: Miner; signIn?: () => void }) {
    const [claiming, setClaiming] = useState(false);
    const reward = m.reward;
    return <>
        <p className="notice"><strong>{formatShares(m.points)} points this session</strong>
            Local points stay on this device and have no token value.</p>
        <p>Every five-minute epoch with accepted shares splits <strong>100 POW</strong> in proportion to each account’s reward shares. Claim after the epoch closes and its three-second grace period ends.</p>
        {m.inPractice ? <p>Local play sends no proofs. Open LuckyBlock on Psibase and sign in to mine for POW.</p> :
            !m.account ? <button className="claim" onClick={signIn}>Sign in to mine for POW</button> : <>
            <div className="notice">
                <strong>{formatShares(m.sessionUnits)} shares this session</strong>
                <span>{formatShares(m.credits)} confirmed · {formatShares(m.pending?.units ?? 0)} queued</span>
            </div>
            <p>{m.accepted.toLocaleString()} confirmed {m.accepted === 1 ? "proof" : "proofs"} this session{m.work && " · Ticket epoch " + m.work.epoch}</p>
            <form className="lookup" onSubmit={(e) => { e.preventDefault(); void m.readReward(m.rewardEpoch); }}>
                <label>Epoch<input type="text" inputMode="numeric" pattern="[0-9]+" required value={m.rewardEpoch}
                    onChange={(e) => m.setRewardEpoch(e.target.value)} /></label>
                <button type="submit" disabled={!m.rewardEpoch}>Check reward</button>
            </form>
            {reward && <p>{reward.available
                ? `You earned ${formatShares(reward.shares)} of ${formatShares(reward.total_shares)} shares. ` +
                  (reward.claimed ? "Already claimed." : reward.closed ? amount(reward.claimable_units) + " available." : "Epoch still open.")
                : "No shares for your account in this epoch."}</p>}
            {reward?.available && reward.closed && !reward.claimed && BigInt(reward.claimable_units) > 0n &&
                <button className="claim" disabled={claiming} onClick={() => {
                    setClaiming(true);
                    void m.claim().finally(() => setClaiming(false));
                }}>Claim {amount(reward.claimable_units)}</button>}
            <p>If you require deposit approval, accept the pending transfer in Tokens.</p>
            {m.networkIssue && <p role="alert">{m.networkIssue}</p>}
        </>}
        <PayTable m={m} />
    </>;
}

function Proof({ m }: { m: Miner }) {
    const proof = m.result;
    if (!proof) return <p>Complete a spin to see the best hash, nonce and gas used by its WebAssembly program.</p>;
    const chance = jackpotChance(proof.attempts, proof.work.difficulty);
    return <>
        <p className="notice"><strong>{formatShares(proof.pointUnits)} points · {proof.reels.map((i) => symbols[i]).join(" · ")}</strong>
            {proof.localOnly ? "Local spin · no submission" : "Round " + proof.work.round + " · " + formatShares(proof.shareUnits) + " network shares found"}</p>
        <dl className="proof">
            <dt>Award</dt><dd>{proof.award.toLocaleString()} pts per 1,000 attempts</dd>
            <dt>Attempts</dt><dd>{proof.attempts.toLocaleString()}</dd>
            <dt>Outcome</dt><dd>{(proof.slot + 1).toLocaleString()} of {SLOT_COUNT.toLocaleString()}</dd>
            <dt>Gas used</dt><dd>{proof.gas.toLocaleString()}</dd>
            <dt>Nonce</dt><dd>{proof.nonce}</dd>
            <dt>Work ticket</dt><dd><code>{proof.work.ticket}</code></dd>
            <dt>Best hash</dt><dd><code>{proof.digest}</code></dd>
            <dt>Leading zeros</dt><dd>{proof.bits} bits</dd>
            {!proof.localOnly && <>
                <dt>Network target</dt><dd>{proof.work.difficulty} bits</dd>
                <dt>POW jackpot</dt><dd>{chance > .9999 ? ">99.99%" : (chance * 100).toPrecision(3) + "%"} chance with this many attempts</dd>
            </>}
            <dt>Checkpoints</dt><dd>2 × 64 KiB SHA-256 per attempt</dd>
        </dl>
        {proof.winners.length > 0 && <details className="winners">
            <summary>POW jackpot · {proof.winners.length} network {proof.winners.length === 1 ? "proof" : "proofs"} found</summary>
            {proof.winners.map(w => <div key={w.nonce}><code>{w.nonce}</code>
                <strong>{formatShares(rewardUnits(w.digest, proof.work.difficulty))}×</strong></div>)}
        </details>}
        <p>The best hash and number of attempts determine your outcome. Lower numbers earn bigger awards. Network shares use the ticket’s own target. Check Rewards for confirmed totals.</p>
    </>;
}

function status(m: Miner) {
    if (m.failure) return m.failure;
    if (m.phase === "preparing") return "Preparing the next spin…";
    if (m.phase === "mining") return m.localOnly ? "Mining locally…" : "Mining for points and POW…";
    if (m.phase === "settling") return "Reels slowing…";
    if (!m.result) return m.auto ? "Spin to start auto pull" : m.attempts ? "Spin stopped" : "Pull the handle or press Spin";
    const score = m.result.pointUnits ? "+" + formatShares(m.result.pointUnits) + " points" : "No match";
    if (m.result.shareUnits) {
        const bonus = formatShares(m.result.shareUnits) + " shares found";
        return (m.result.pointUnits ? score : "POW jackpot") + "  ·  " + bonus;
    }
    if (!m.result.pointUnits) return "No match  ·  " + formatStrength(m.strength) + " spin rank";
    return score + "  ·  " + formatShares(m.points) + " total";
}

function Submission({ m }: { m: Miner }) {
    const [now, setNow] = useState(Date.now);
    const batch = m.pending;
    useEffect(() => {
        if (!batch) return;
        setNow(Date.now());
        const timer = setInterval(() => setNow(Date.now()), 250);
        return () => clearInterval(timer);
    }, [batch]);
    if (!batch && m.networkIssue) return <div className="batch-line" role="alert">{m.networkIssue}</div>;
    if (!batch) return m.accepted > 0 && <div className="batch-line">
        <strong>{formatShares(m.credits)} shares confirmed</strong> · {m.accepted} {m.accepted === 1 ? "proof" : "proofs"} this session
    </div>;
    const when = batch.retry ? expiry(batch.work) : sendAt(batch.work);
    const seconds = Math.max(0, Math.ceil((when - now) / 1000));
    return <div className="batch-line">
        <div><strong>{formatShares(batch.units)} shares queued</strong>
            <span>{formatShares(m.credits)} confirmed</span>
            {batch.retry && m.networkIssue && <span role="alert">{m.networkIssue}</span>}
            <span>{m.sending ? "Sending…" : batch.retry ? `Expires in ${seconds}s` : `Auto send in ${seconds}s`}</span></div>
        <button disabled={m.sending || m.spinning} onClick={m.sendNow}>{batch.retry ? "Retry" : "Send now"}</button>
        <button disabled={m.sending || m.spinning} onClick={m.discard}>Discard</button>
    </div>;
}

function Readout({ icon, label, value }: { icon: ReactNode; label: string; value: string }) {
    return <div className="readout">{icon}<div><span>{label}</span><strong>{value}</strong></div></div>;
}

export function App({ plugin, signIn, accountMenu }: Props) {
    const m = useWasmPow(plugin, !plugin);
    const [audio] = useState(() => new MachineAudio());
    const [muted, setMuted] = useState(audio.isMuted);
    const soundAction = muted ? "Unmute sound" : "Mute sound";
    const [panel, setPanel] = useState<Panel | null>(null);
    const dialog = useRef<HTMLDialogElement>(null);
    useEffect(() => () => audio.dispose(), [audio]);
    function open(next: Panel) {
        m.stop();
        setPanel(next);
        dialog.current?.showModal();
    }
    return (
        <main className="arcade">
            <header className="mast">
                <h1>
                    <img src={cube} width="29" height="32" alt="" />
                    LuckyBlock
                </h1>
                <span className="mode">{m.localOnly ? "Local" : "Live"}</span>
                <nav aria-label="Machine">
                    <button aria-label="How to play" onClick={() => open("How to play")}><CircleHelp /><span>How to play</span></button>
                    <button aria-label="Rewards" onClick={() => open("Rewards")}><Trophy /><span>Rewards</span></button>
                    <button type="button" className="sound" data-muted={muted} aria-label={soundAction} title={soundAction}
                        onClick={() => {
                            audio.setMuted(!muted);
                            if (muted && m.spinning) audio.start();
                            setMuted(audio.isMuted);
                        }}>
                        {muted ? <VolumeX aria-hidden="true" /> : <Volume2 aria-hidden="true" />}
                        <span>{muted ? "Unmute" : "Mute"}</span>
                    </button>
                    {accountMenu}
                </nav>
            </header>

            <Cabinet miner={m} audio={audio} paused={!!panel} />

            <footer>
                {!m.inPractice && <Submission m={m} />}
                <div className="instruments">
                    <Readout icon={<Cpu />} label="Attempts" value={m.attempts.toLocaleString()} />
                    <Readout icon={<Activity />} label={m.rate && !m.busy ? "Last rate" : "Hash rate"} value={Math.round(m.rate).toLocaleString() + " H/s"} />
                    <div className={"message" + ((m.result?.award || m.result?.shareUnits) && !m.busy ? " success" : "")} role="status">
                        <Gem aria-hidden="true"/><span>{status(m)}</span><Gem aria-hidden="true"/>
                    </div>
                    <Readout icon={<Target />} label="Hit rate" value="12.05%" />
                    <button className="details" onClick={() => open("Proof details")}><ReceiptText/>Proof details</button>
                </div>
            </footer>

            <dialog ref={dialog} aria-labelledby="panel-name" onClose={() => setPanel(null)}
                onClick={(e) => { if (e.target === dialog.current) dialog.current.close(); }}>
                <article>
                    <div className="panel-head">
                        <h2 id="panel-name">{panel}</h2>
                        <button className="close" onClick={() => dialog.current?.close()} aria-label="Close"><X/></button>
                    </div>
                    {panel === "How to play" && <Instructions practice={m.inPractice} />}
                    {panel === "Rewards" && <Rewards m={m} signIn={signIn && (() => { dialog.current?.close(); signIn(); })} />}
                    {panel === "Proof details" && <Proof m={m} />}
                </article>
            </dialog>
        </main>
    );
}
