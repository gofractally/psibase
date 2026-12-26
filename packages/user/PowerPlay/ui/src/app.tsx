// THE PAGE: the slot machine, the line of what waits to be sent, and three panels. It is a view: every
// figure of the chain here is read from the hook's answers (hooks/use-machine.ts), and every word about
// what a win is paid follows what the plugin says of the round.
//
// TWO THINGS A SPIN CAN WIN, kept apart in every line here:
//   POINTS       the reels' own game, about 12% of spins, on this device only (miner/points.ts).
//   A PROOF      (of work) a try that beats the round's target: an occasional find. It earns SHARES, as many
//                as the times it beats the target (miner/payline.ts, `rewardUnits`: the chain's own weight), and
//                the round's pot is divided by shares. A count of proofs is never shown without their shares.
import { type ReactNode, useEffect, useRef, useState } from "react";
import { Activity, CircleHelp, Cpu, Gem, ReceiptText, Target, Trophy, Volume2, VolumeX, X } from "lucide-react";

import { useMachine } from "@/hooks/use-machine";
import type { PowerPlayPlugin } from "@/lib/plugin";
import { amount, collectedEver, notCollected, readyNow, span } from "@/lib/rounds";
import { MachineAudio } from "@/machine/audio";
import { Cabinet } from "@/machine/cabinet";
import cube from "@/machine/cube.svg";
import { dueAt, expiry } from "@/miner/batch";
import { formatShares, formatStrength, proofChance, payTable, rewardUnits, SLOT_COUNT, symbols } from "@/miner/payline";
import { matchName, PAYING } from "@/miner/points";
import { MAX_BATCH } from "@/miner/spin";

type Miner = ReturnType<typeof useMachine>;
type Panel = "How to play" | "Rewards" | "Spin details";
type Props = { plugin: PowerPlayPlugin | null; signIn?: () => void; accountMenu?: ReactNode };

/** What the network's token is called here; "tokens" until the plugin has said. */
const coin = (m: Miner) => m.state?.label || "tokens";

/** An amount of `token` in words: in the token mining pays now where it is that one, else in its units. */
const paid = (m: Miner, units: bigint, token: number) =>
    m.state && token === m.state.token ? amount(units, m.state.precision, m.state.label) : `${units.toLocaleString("en-US")} units of token ${token}`;

/** The spins in a hundred that land a match by their rank alone. */
const RANK_HITS = PAYING / SLOT_COUNT;

const minutes = (seconds: number) => `${Number((seconds / 60).toFixed(1))} minutes`;

const proofs = (count: number) => `${count.toLocaleString()} ${count === 1 ? "proof" : "proofs"}`;

/** Shares in words. A share is 10,000 units of weight: one proof exactly at the round's target. */
const shares = (units: number | bigint) => formatShares(units) + (BigInt(units) === 10_000n ? " share" : " shares");

const SHARES_ARE = "A proof earns as many shares as the times it beats the round’s target, up to 1,000. The round’s pot is divided by shares.";

/** How often the whole network is steered to find a proof, in seconds. */
const every = (m: Miner) => (m.state?.targetWins ? Math.round(m.state.windowSeconds / m.state.targetWins) : 15);

function Instructions({ m }: { m: Miner }) {
    return <>
        <p>Pull the red handle, press <strong>Spin</strong> or hit the space bar. For up to three seconds your browser makes tries in WebAssembly while the reels spin. A faster WebAssembly engine makes more tries in that time, and finds more.</p>
        <p>The best try sets the reels. About <strong>12.05% of spins</strong> pay points by their rank alone, and a longer spin pays more.</p>
        <div className="paytable">
            <b>Triple</b><span>60 to 5,000 points per 1,000 tries</span>
            <b>Pair</b><span>Two alike anywhere · 2 to 40 per 1,000</span>
            <b>Mixed</b><span>Three different symbols · no points</span>
        </div>
        {m.inPractice
            ? <p className="notice">Local play makes real tries. It sends nothing and earns no {coin(m)}.</p>
            : <>
                <p>A <strong>proof of work</strong> is a try that beats the network’s target for the round. It always lands a match on the reels, a better one the further past the target, and it is an occasional find: the target moves so that the whole network finds about one every {every(m)} seconds.</p>
                <p>A proof earns <strong>shares</strong>: as many as the times it beats the target, up to 1,000. A 3.4172× find and a 1.3× find are 4.7172 shares together. Every round’s pot of {coin(m)} is divided by shares.</p>
                <p>Proofs are sent together: when {MAX_BATCH} wait, a minute after the first, or before their round closes. Keep this tab in view until they are taken. Your points stay on the meter either way.</p>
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

/** A time the chain names, as this device's time of day. */
const timeOfDay = (ms: number) => new Date(ms).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });

function Earnings({ m }: { m: Miner }) {
    const { me, state } = m;
    if (!state) return <p role="status">{m.started ? "Reading the network…" : "Mining has not been started on this network."}</p>;
    const round = m.rounds.find((r) => !!r);
    const total = notCollected(me ?? undefined, state.token);
    const collected = collectedEver(me ?? undefined, state.token);
    return <>
        <dl className="proof">
            <dt title="Your share of every round you found a proof in and have not collected yet, as the rounds stand. A round's pot is shared among its proofs by size.">Not yet collected</dt>
            <dd>{me ? "≈ " + paid(m, total, state.token) : "…"}{me?.more && " and more"}</dd>
            <dt title="The part of it in rounds the network has said are closed. Collect pays every round that has closed, also one it has not yet said.">Ready now</dt>
            <dd>{me ? "≈ " + paid(m, readyNow(me, state.token), state.token) : "…"}</dd>
            {me && m.closes !== undefined && <>
                <dt title="A round takes proofs through the window after its own, and can be collected from then. The network decides when it has closed.">Next round closes</dt>
                <dd>{timeOfDay(m.closes)}</dd>
            </>}
            <dt title="Everything Collect has paid this account, as the network keeps it.">Collected so far</dt>
            <dd>{me ? paid(m, collected, state.token) : "…"}</dd>
            <dt title="Collected so far, plus what is not yet collected.">Lifetime earnings</dt>
            <dd>{me ? (total ? "≈ " : "") + paid(m, collected + total, state.token) : "…"}</dd>
            <dt>Each round</dt><dd>{paid(m, state.pot, state.token)} every {minutes(state.windowSeconds)}</dd>
            {round && <>
                <dt title={SHARES_ARE}>Your shares</dt>
                <dd>{formatShares(round.mine?.weight ?? 0n)} of {formatShares(round.weight)} this round</dd>
                <dt title="A try beats the target if its hash begins with this many zero bits.">This round</dt>
                <dd>{proofs(round.wins)} so far · target {round.difficulty} bits</dd>
            </>}
        </dl>
        <button className="claim" disabled={!m.canCollect || m.collecting} onClick={() => void m.collect()}>
            {m.collecting ? "Collecting…" : "Collect"}
        </button>
        <p>{SHARES_ARE}</p>
        {m.tooEarly && <p role="status" className="early">Not yet: none of your rounds has closed{m.closes !== undefined && <>. The first closes at {timeOfDay(m.closes)}</>}. Nothing was taken.</p>}
        <p>Collect asks the network, which pays every round of yours that has closed, {minutes(state.windowSeconds * 2)} after it opened. If the amount does not show in your balance, accept it in the Wallet.</p>
        {!m.followed && <p>This network is not sending changes right now: the figures are as of your last action.</p>}
    </>;
}

function Rewards({ m, signIn }: { m: Miner; signIn?: () => void }) {
    return <>
        {m.inPractice ? <p>Local play sends nothing. Open PoWer Play on the network and sign in to mine for {coin(m)}.</p> :
            !m.account ? <button className="claim" onClick={signIn}>Sign in to mine for {coin(m)}</button> :
            <Earnings m={m} />}
        {(m.chainIssue || m.networkIssue) && <p role="alert">{m.chainIssue || m.networkIssue}</p>}
        <p className="notice"><strong>{formatShares(m.points)} points {m.account ? "on this device" : "this visit"}</strong>
            Points stay on this device and have no value.</p>
        <PayTable />
    </>;
}

function Spin({ m }: { m: Miner }) {
    const spin = m.result;
    if (!spin) return <p>Complete a spin to see its best try.</p>;
    const chance = proofChance(spin.attempts, spin.work.difficulty);
    return <>
        <p className="notice"><strong>{formatShares(spin.pointUnits)} points · {spin.reels.map((i) => symbols[i]).join(" · ")}</strong>
            {spin.localOnly ? "Local spin · nothing sent" : "Round " + spin.work.window + " · " + (spin.shareUnits ? proofs(spin.winners.length) + " · " + shares(spin.shareUnits) : "no proof")}</p>
        <dl className="proof">
            <dt>Award</dt><dd>{spin.award.toLocaleString()} pts per 1,000 tries</dd>
            <dt>Tries</dt><dd>{spin.attempts.toLocaleString()}</dd>
            <dt>Outcome</dt><dd>{(spin.slot + 1).toLocaleString()} of {SLOT_COUNT.toLocaleString()}</dd>
            <dt>Nonce</dt><dd>{spin.nonce}</dd>
            <dt>Best hash</dt><dd><code>{spin.digest}</code></dd>
            <dt>Leading zeros</dt><dd>{spin.bits} bits</dd>
            {!spin.localOnly && <>
                <dt>Round’s target</dt><dd>{spin.work.difficulty} bits</dd>
                <dt>Proof of work</dt><dd>{chance > .9999 ? ">99.99%" : (chance * 100).toPrecision(3) + "%"} chance with this many tries</dd>
            </>}
        </dl>
        {spin.winners.length > 0 && <details className="winners">
            <summary>{proofs(spin.winners.length)} found · how many times each beats the target</summary>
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
    // (A paying spin says what it landed, as the pay table writes it: any pair pays, three of a kind more.)
    const score = m.result.pointUnits ? matchName(m.result.reels) + "  ·  +" + formatShares(m.result.pointUnits) + " points" : "No match";
    if (m.result.shareUnits) {
        const found = m.result.winners.length;
        return (m.result.pointUnits ? score + "  ·  " : "") + (found === 1 ? "Proof of work" : found + " proofs of work") + "  ·  " + shares(m.result.shareUnits);
    }
    if (!m.result.pointUnits) return "No match  ·  " + formatStrength(m.strength) + " spin rank";
    return score + "  ·  " + formatShares(m.points) + " total";
}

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
    if (!batch) return m.accepted > 0 && <div className="batch-line"><strong>{shares(m.credits)} taken</strong> · {proofs(m.accepted)} from this device</div>;
    // (A countdown for the person, by the device's clock, to the chain's figure. It decides nothing: what
    // waits goes on the chain's word or the person's.)
    const seconds = Math.max(0, Math.ceil(((batch.retry ? expiry(batch.work) : dueAt(batch)) - now) / 1000));
    return <div className="batch-line">
        <div><strong>{shares(batch.units)} waiting</strong>
            <span>{proofs(batch.winners.length)}</span>
            {batch.retry && issue && <span role="alert">{issue}</span>}
            <span>{m.sending ? "Sending…" : !batch.retry ? `Sends in ${seconds}s` : seconds > 0 ? `Round closes in ${seconds}s` : "Send again to ask the network"}</span></div>
        <button disabled={m.sending || m.spinning} onClick={m.sendNow}>{batch.retry ? "Send again" : "Send now"}</button>
        <button disabled={m.sending || m.spinning} onClick={m.discard}>Discard</button>
    </div>;
}

/**
 * THE PERSON'S OWN FROM MINING, ON THE MACHINE'S FACE: what their proofs are worth as the rounds stand
 * (it grows as rounds they found a proof in are added), when it can be collected, and Collect.
 */
function Purse({ m, more }: { m: Miner; more: () => void }) {
    const { me, state } = m;
    if (m.inPractice || !m.account || !me || !state) return null;
    const mine = notCollected(me, state.token);
    const lifetime = collectedEver(me, state.token) + mine;
    const now = readyNow(me, state.token);
    // (How long a proof takes to find, on average: one try in 2^target is one, at the tries a second this
    // device last made.)
    const target = m.rounds.find((r) => !!r)?.difficulty;
    const every = target !== undefined && m.pace > 0 ? 2 ** target / m.pace : undefined;
    const note = m.tooEarly ? <span role="status" className="early">Not yet{m.closes !== undefined && <>: your round closes at {timeOfDay(m.closes)}</>}. Nothing was taken.</span> :
        m.collected && !mine ? <span role="status">Paid to your Wallet. If it shows there as waiting, accept it.</span> :
        !m.canCollect ? <span>Find a proof to share {paid(m, state.pot, state.token)} every {minutes(state.windowSeconds)}</span> :
        m.closes === undefined ? <span>ready to collect</span> :
        <span>{now > 0n ? `≈ ${paid(m, now, state.token)} ready · next ` : ""}round closes {timeOfDay(m.closes)}</span>;
    return <div className="batch-line purse">
        <div><strong title="What your proofs are worth as the rounds stand, not yet collected. A round's pot is shared among its proofs by size: it falls as others find proofs, and grows by a round's share for each new round you find one in.">Not yet collected: ≈ {paid(m, mine, state.token)}</strong>
            <span className="pace" title="Everything this account has earned mining here: what Collect has paid so far, plus what is not yet collected.">lifetime {mine ? "≈ " : ""}{paid(m, lifetime, state.token)}</span>
            {every !== undefined && target !== undefined && <span className="pace" title={`At the round's target of ${target} bits one try in ${(2 ** target).toLocaleString("en-US")} is a proof. At ${Math.round(m.pace).toLocaleString("en-US")} tries a second that is one about every ${span(every)} of mining, on average.`}>next proof ≈ {span(every)}</span>}
            {note}</div>
        <button className="claim" disabled={!m.canCollect || m.collecting} onClick={() => void m.collect()}>{m.collecting ? "Collecting…" : "Collect"}</button>
        <button className="more" aria-label="Rewards: the figures in full" title="The figures in full" onClick={more}>i</button>
    </div>;
}

function Readout({ icon, label, value }: { icon: ReactNode; label: string; value: string }) {
    return <div className="readout">{icon}<div><span>{label}</span><strong>{value}</strong></div></div>;
}

export function App({ plugin, signIn, accountMenu }: Props) {
    const m = useMachine(plugin, !plugin);
    const [audio] = useState(() => new MachineAudio());
    // Whether the person wants the machine silent is kept for them by the plugin (`m.muted`): the machine
    // is told when it is known. (Not in a press: sound itself starts at the person's next press, the only
    // place a browser allows it.)
    const muted = m.muted;
    useEffect(() => {
        if (audio.isMuted !== muted) audio.setMuted(muted, false);
    }, [audio, muted]);
    const soundAction = muted ? "Unmute sound" : "Mute sound";
    const [panel, setPanel] = useState<Panel | null>(null);
    const dialog = useRef<HTMLDialogElement>(null);
    useEffect(() => () => audio.dispose(), [audio]);
    // How often a spin like the last lands a match: by its rank alone, or by a proof where, with that
    // many tries at the round's target, one is the likelier.
    const [hits, setHits] = useState(RANK_HITS);
    const last = m.result;
    useEffect(() => {
        if (last) setHits(last.localOnly ? RANK_HITS : Math.max(RANK_HITS, proofChance(last.attempts, last.work.difficulty)));
    }, [last]);
    function open(next: Panel) {
        m.stop();
        setPanel(next);
        dialog.current?.showModal();
    }
    return (
        <main aria-label="PoWer Play" className="arcade">
            <header className="mast">
                {window.top === window && (
                    <h1>
                        <img src={cube} width="29" height="32" alt="" />
                        PoWer Play
                    </h1>
                )}
                <span className="mode">{m.localOnly ? "Local" : "Live"}</span>
                <nav aria-label="Machine">
                    <button aria-label="How to play" onClick={() => open("How to play")}><CircleHelp /><span>How to play</span></button>
                    <button aria-label="Rewards" onClick={() => open("Rewards")}><Trophy /><span>Rewards</span></button>
                    <button type="button" className="sound" data-muted={muted} aria-label={soundAction} title={soundAction}
                        onClick={() => {
                            audio.setMuted(!muted);
                            if (muted && m.spinning) audio.start();
                            m.setMuted(!muted);
                        }}>
                        {muted ? <VolumeX aria-hidden="true" /> : <Volume2 aria-hidden="true" />}
                        <span>{muted ? "Unmute" : "Mute"}</span>
                    </button>
                    {accountMenu}
                </nav>
            </header>

            <Cabinet miner={m} audio={audio} paused={!!panel} />

            <footer>
                <Purse m={m} more={() => open("Rewards")} />
                {!m.inPractice && <Waiting m={m} />}
                <div className="instruments">
                    <Readout icon={<Cpu />} label="Tries" value={m.attempts.toLocaleString()} />
                    <Readout icon={<Activity />} label={m.rate && !m.busy ? "Last rate" : "Rate"} value={Math.round(m.rate).toLocaleString() + " / s"} />
                    <div className={"message" + ((m.result?.award || m.result?.shareUnits) && !m.busy ? " success" : "")} role="status">
                        <Gem aria-hidden="true"/><span>{status(m)}</span><Gem aria-hidden="true"/>
                    </div>
                    <Readout icon={<Target />} label="Hit rate" value={(hits * 100).toFixed(2) + "%"} />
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
