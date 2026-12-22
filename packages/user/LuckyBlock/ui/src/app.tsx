// THE PAGE: the slot machine, the line of what waits to be sent, and three panels. It is a view: every
// figure of the chain here is read from the hook's answers (hooks/use-lucky.ts), and every word about
// what a win is paid follows what the plugin says of the round.
import { type ReactNode, useEffect, useRef, useState } from "react";
import { Activity, CircleHelp, Cpu, Gem, ReceiptText, Target, Trophy, Volume2, VolumeX, X } from "lucide-react";

import { useLucky } from "@/hooks/use-lucky";
import type { LuckyPlugin } from "@/lib/plugin";
import { amount, inRounds } from "@/lib/rounds";
import { MachineAudio } from "@/machine/audio";
import { Cabinet } from "@/machine/cabinet";
import cube from "@/machine/cube.svg";
import { dueAt, expiry } from "@/miner/batch";
import { formatShares, formatStrength, jackpotChance, payTable, rewardUnits, SLOT_COUNT, symbols } from "@/miner/payline";
import { MAX_BATCH } from "@/miner/spin";

type Miner = ReturnType<typeof useLucky>;
type Panel = "How to play" | "Rewards" | "Spin details";
type Props = { plugin: LuckyPlugin | null; signIn?: () => void; accountMenu?: ReactNode };

/** What the network's token is called here; "tokens" until the plugin has said. */
const coin = (m: Miner) => m.state?.label || "tokens";

/** An amount of `token` in words: in the token mining pays now where it is that one, else in its units. */
const paid = (m: Miner, units: bigint, token: number) =>
    m.state && token === m.state.token ? amount(units, m.state.precision, m.state.label) : `${units.toLocaleString("en-US")} units of token ${token}`;

const minutes = (seconds: number) => `${Number((seconds / 60).toFixed(1))} minutes`;

function Instructions({ m }: { m: Miner }) {
    return <>
        <p>Pull the red handle, press <strong>Spin</strong> or hit the space bar. For up to three seconds your browser makes tries in WebAssembly while the reels spin.</p>
        <p>The best try sets the reels. About <strong>12.05% of spins</strong> pay points, and a longer spin pays more.</p>
        <div className="paytable">
            <b>Triple</b><span>60 to 5,000 points per 1,000 tries</span>
            <b>Pair</b><span>Two alike anywhere · 2 to 40 per 1,000</span>
            <b>Mixed</b><span>Three different symbols · no points</span>
        </div>
        {m.inPractice
            ? <p className="notice">Local play makes real tries. It sends nothing and earns no {coin(m)}.</p>
            : <>
                <p>A <strong>lucky block</strong> is a try good enough for the network’s round. Every round’s pot of {coin(m)} is shared among its lucky blocks, a better one counting for more.</p>
                <p>Lucky blocks are sent together: when {MAX_BATCH} wait, a minute after the first, or before their round closes. Keep this tab in view until they are taken.</p>
            </>}
        <p><strong>Auto pull</strong> repeats after each spin. Stop, or hiding the tab, ends a spin at once.</p>
        <p>Points stay on this device and have no value. <strong>Rewards</strong> lists every payout and what you have earned.</p>
    </>;
}

function PayTable() {
    return <section className="ladder">
        <h3>Points</h3>
        <p>Multiply by your tries over 1,000. Pairs can land anywhere.</p>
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
        <p>The frequencies are those of the <a href="https://easy.vegas/games/slots/par_sheets/Blazing7s.pdf" target="_blank" rel="noopener noreferrer">Bally 8200 three-credit table</a>: 44,964 of 373,248 outcomes pay, 2.781 points per 1,000 tries on average. No points are ever taken.</p>
    </section>;
}

function Earnings({ m }: { m: Miner }) {
    const { me, state } = m;
    if (!state) return <p role="status">{m.started ? "Reading the network…" : "Mining has not been started on this network."}</p>;
    const round = m.rounds.find((r) => !!r);
    const waiting = inRounds(me ?? undefined, state.token);
    return <>
        <dl className="proof">
            <dt>Earned</dt><dd>{me ? paid(m, me.earned, me.token || state.token) : "…"}</dd>
            <dt title="Your share of rounds still open, as they stand. It falls as others win.">In open rounds</dt>
            <dd>{me ? "≈ " + paid(m, waiting, state.token) : "…"}{me?.more && " and more"}</dd>
            <dt>Each round</dt><dd>{paid(m, state.pot, state.token)} every {minutes(state.windowSeconds)}</dd>
            {round && <><dt>This round</dt><dd>{round.wins.toLocaleString()} lucky {round.wins === 1 ? "block" : "blocks"} so far</dd></>}
        </dl>
        <button className="claim" disabled={!m.canCollect || m.collecting} onClick={() => void m.collect()}>
            {m.collecting ? "Collecting…" : "Collect"}
        </button>
        <p>A round pays once it has closed, {minutes(state.windowSeconds * 2)} after it opened. If the amount does not show in your balance, accept it in the Wallet.</p>
        {!m.followed && <p>This network is not sending changes right now: the figures are as of your last action.</p>}
    </>;
}

function Rewards({ m, signIn }: { m: Miner; signIn?: () => void }) {
    return <>
        {m.inPractice ? <p>Local play sends nothing. Open LuckyBlock on the network and sign in to mine for {coin(m)}.</p> :
            !m.account ? <button className="claim" onClick={signIn}>Sign in to mine for {coin(m)}</button> :
            <Earnings m={m} />}
        {(m.chainIssue || m.networkIssue) && <p role="alert">{m.chainIssue || m.networkIssue}</p>}
        <p className="notice"><strong>{formatShares(m.points)} points this session</strong>
            Points stay on this device and have no value.</p>
        <PayTable />
    </>;
}

function Spin({ m }: { m: Miner }) {
    const spin = m.result;
    if (!spin) return <p>Complete a spin to see its best try.</p>;
    const chance = jackpotChance(spin.attempts, spin.work.difficulty);
    return <>
        <p className="notice"><strong>{formatShares(spin.pointUnits)} points · {spin.reels.map((i) => symbols[i]).join(" · ")}</strong>
            {spin.localOnly ? "Local spin · nothing sent" : "Round " + spin.work.window + " · " + spin.winners.length + " lucky " + (spin.winners.length === 1 ? "block" : "blocks")}</p>
        <dl className="proof">
            <dt>Award</dt><dd>{spin.award.toLocaleString()} pts per 1,000 tries</dd>
            <dt>Tries</dt><dd>{spin.attempts.toLocaleString()}</dd>
            <dt>Outcome</dt><dd>{(spin.slot + 1).toLocaleString()} of {SLOT_COUNT.toLocaleString()}</dd>
            <dt>Nonce</dt><dd>{spin.nonce}</dd>
            <dt>Best hash</dt><dd><code>{spin.digest}</code></dd>
            <dt>Leading zeros</dt><dd>{spin.bits} bits</dd>
            {!spin.localOnly && <>
                <dt>Round’s target</dt><dd>{spin.work.difficulty} bits</dd>
                <dt>Lucky block</dt><dd>{chance > .9999 ? ">99.99%" : (chance * 100).toPrecision(3) + "%"} chance with this many tries</dd>
            </>}
        </dl>
        {spin.winners.length > 0 && <details className="winners">
            <summary>{spin.winners.length} lucky {spin.winners.length === 1 ? "block" : "blocks"} found</summary>
            {spin.winners.map((w) => <div key={w.nonce}><code>{w.nonce}</code>
                <strong>{formatShares(rewardUnits(w.digest, spin.work.difficulty))}×</strong></div>)}
        </details>}
        <p>A try runs the round’s own program on a number made from your account and the nonce, and hashes what it gives. The lower the hash, the better the try.</p>
    </>;
}

function status(m: Miner) {
    if (m.failure) return m.failure;
    if (m.phase === "preparing") return "Preparing the next spin…";
    if (m.phase === "mining") return m.localOnly ? "Mining locally…" : `Mining for points and ${coin(m)}…`;
    if (m.phase === "settling") return "Reels slowing…";
    if (!m.result) return m.auto ? "Spin to start auto pull" : m.attempts ? "Spin stopped" : "Pull the handle or press Spin";
    const score = m.result.pointUnits ? "+" + formatShares(m.result.pointUnits) + " points" : "No match";
    if (m.result.shareUnits) {
        const found = m.result.winners.length;
        return (m.result.pointUnits ? score + "  ·  " : "") + (found === 1 ? "Lucky block found" : found + " lucky blocks found");
    }
    if (!m.result.pointUnits) return "No match  ·  " + formatStrength(m.strength) + " spin rank";
    return score + "  ·  " + formatShares(m.points) + " total";
}

const blocks = (count: number) => `${count.toLocaleString()} lucky ${count === 1 ? "block" : "blocks"}`;

/** What waits to be sent, and when it goes. */
function Waiting({ m }: { m: Miner }) {
    const [now, setNow] = useState(Date.now);
    const batch = m.pending;
    useEffect(() => {
        if (!batch) return;
        setNow(Date.now());
        const timer = setInterval(() => setNow(Date.now()), 250);
        return () => clearInterval(timer);
    }, [batch]);
    const issue = m.networkIssue || m.chainIssue;
    if (!batch && issue) return <div className="batch-line" role="alert">{issue}</div>;
    if (!batch) return m.accepted > 0 && <div className="batch-line"><strong>{blocks(m.accepted)} taken</strong> this session</div>;
    const seconds = Math.max(0, Math.ceil(((batch.retry ? expiry(batch.work) : dueAt(batch)) - now) / 1000));
    return <div className="batch-line">
        <div><strong>{blocks(batch.winners.length)} waiting</strong>
            {batch.retry && issue && <span role="alert">{issue}</span>}
            <span>{m.sending ? "Sending…" : batch.retry ? `Round closes in ${seconds}s` : `Sends in ${seconds}s`}</span></div>
        <button disabled={m.sending || m.spinning} onClick={m.sendNow}>{batch.retry ? "Send again" : "Send now"}</button>
        <button disabled={m.sending || m.spinning} onClick={m.discard}>Discard</button>
    </div>;
}

function Readout({ icon, label, value }: { icon: ReactNode; label: string; value: string }) {
    return <div className="readout">{icon}<div><span>{label}</span><strong>{value}</strong></div></div>;
}

export function App({ plugin, signIn, accountMenu }: Props) {
    const m = useLucky(plugin, !plugin);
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
                {!m.inPractice && <Waiting m={m} />}
                <div className="instruments">
                    <Readout icon={<Cpu />} label="Tries" value={m.attempts.toLocaleString()} />
                    <Readout icon={<Activity />} label={m.rate && !m.busy ? "Last rate" : "Rate"} value={Math.round(m.rate).toLocaleString() + " / s"} />
                    <div className={"message" + ((m.result?.award || m.result?.shareUnits) && !m.busy ? " success" : "")} role="status">
                        <Gem aria-hidden="true"/><span>{status(m)}</span><Gem aria-hidden="true"/>
                    </div>
                    <Readout icon={<Target />} label="Hit rate" value="12.05%" />
                    <button className="details" onClick={() => open("Spin details")}><ReceiptText/>Spin details</button>
                </div>
            </footer>

            <dialog ref={dialog} aria-labelledby="panel-name" onClose={() => setPanel(null)}
                onClick={(e) => { if (e.target === dialog.current) dialog.current.close(); }}>
                <article>
                    <div className="panel-head">
                        <h2 id="panel-name">{panel}</h2>
                        <button className="close" onClick={() => dialog.current?.close()} aria-label="Close"><X/></button>
                    </div>
                    {panel === "How to play" && <Instructions m={m} />}
                    {panel === "Rewards" && <Rewards m={m} signIn={signIn && (() => { dialog.current?.close(); signIn(); })} />}
                    {panel === "Spin details" && <Spin m={m} />}
                </article>
            </dialog>
        </main>
    );
}
