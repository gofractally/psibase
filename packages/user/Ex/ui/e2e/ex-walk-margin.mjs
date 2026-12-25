// MARGIN ON A NODE, WALKED AS A PERSON WOULD: one engine a run (ENGINE=chromium|webkit), three people.
//
//   LENDER  1280 x 800, light   makes the run's market from the page, then enters its pool with more
//   ONE     1280 x 800, light   borrows: funds from the wallet to Margin, a margin order, pays back, takes all out
//   TWO     390 x 844, dark     the same, narrow and dark, with the market's other token put in
//
// WHAT IS NOT IN THE SERVICE, AND IS NOT WALKED HERE:
//   FORCED COVERS. The service sells nobody's collateral: nothing happens when the price reaches the price the page
//   calls "Liq. price". The page says that price and this walk holds the figure against the model's; that a cover is
//   made at it is not walked, for nothing makes one.
//   A LEND ORDER. There is none in the service (stage 2): nobody places an order to lend. THE POOL LENDS: what a
//   borrower owes comes out of the market's pool, and whoever holds its shares is the lender. Step 2 is therefore "a
//   person enters the pool", and what the page says to that person of loans and rates is read and said as it is.
//
// WHO OPENS MARGIN, AND BY WHAT ACTION (step 1). The exchange's own account, `ex`, and nobody else: its action
// `setOpen(bits)`, here bits 3 (margin, and the pool's speed limit, which margin needs). A part once open is never
// closed again. On the walk's chain the action is sent from the command line as `ex`, signed with the producer's
// account's key, and said as set-up; where the chain refuses it because `ex` holds no fuel, the producer's account
// sends `ex` fuel first, and that is said too. A market made after that has margin: nothing is opened a market.
//
// THE STEPS (the job's numbers):
//   1  a market with margin open: LENDER makes it from the page, and its form offers Spot and Margin
//   2  LENDER enters the pool; what the Pool tab and the Pool chart say then, and again while a loan stands: under
//      "Lent out" what is owed of each token, the part of the pool that is, and the rate; what that pays the pool a
//      day, and the lender's part of it. Each borrower opens the same tab while their own loan stands
//   3  a borrower moves funds from the wallet to Margin with the Transfer dialog (which stands beside Limit and
//      Market), then buys with a margin order; the page says what is owed, the collateral, the interest
//      ("@ x% APR"), the margin level and the forced-cover price
//   4  an order the 1.25x rule refuses: the button is off before any press and says why; nothing is sent. MAX AND
//      THE PARTS OF IT (25%, 50%, 75%) are worked out at the press: over an empty amount each fills in a figure the
//      model takes, Max the most it takes (one unit more it refuses); with nothing in Margin a press of Max fills in
//      nothing and the form says why. ONE ORDER OF A PRESSED PART GOES TO THE CHAIN, as the run's last act (the loan
//      it opens stands when the walk ends): the last person puts 10 aurum into Margin again, presses 50% of a sale
//      and sells what it fills in
//   5  the borrower pays back, part and then all, and moves everything out of Margin to the wallet: the last unit.
//      That is ONE transaction of the person's (the exchange moves it to the exchange balance, the person's own
//      transfer takes it home), with ONE question of the wallet's, and it is in the wallet's balance at once: the
//      walk holds the wallet's own balance to the last unit and that nothing waits there to be accepted. Before it,
//      a NO to the wallet's question: nothing has moved, nothing was sent
//   6  every figure of 3 to 5 is the model's (below)
//   7  a reload in the middle of 3 and of 5 shows the same; the address says the view after each move, and Home's own
//      address says the same; Back returns to the view before and Forward to the one after, within one loading of
//      the window, and Back returns for moves made after a reload, as far as the view the window was loaded again at.
//      NOT HELD HERE: Back once more, to the view before the reload. That is another loading of the exchange's
//      frame, and what the tab does with it is Home's (issue 3082): the walk presses it, says what it saw in a note
//      (neither red nor green), and where Home then covers the exchange's place it loads the window again to go on
// EVERY PRESS is made where the thing is drawn (walk-lib.mjs); THE WALLET'S QUESTIONS ARE COUNTED at each action: one
// question for one action is the rule, and letting the exchange read the wallet is a question of its own, once a person.
//
// THE FIGURES ARE THE MODEL'S (6). Everything the three do in the run's market is written down as a vector of the
// model's, each step WITH THE CHAIN'S OWN TIME OF IT (the market's clock, read from the node after the step:
// interest runs by that time), and run through `ex-vec write` and `ex-vec owes`. Nothing here computes a loan, a
// level or a price. What an order or a transfer WOULD do is the model's answer to that step at the time of the last
// one (the page says it before any block). HOW THE PAGE WRITES A FIGURE is stated here and held:
//   an amount owed, borrowed or repaid         four digits that say something, never more places than the token
//                                              has, TO THE NEAREST (so it may read a little more or less than is there)
//   WHAT A PERSON HOLDS: Balances (Spot,
//   Margin, In wallet); the margin balance in
//   the form's head; a position's collateral
//   and a long's size, which is that
//   collateral; and in the Transfer dialog
//   what the place funds leave has
//   ("Available") and Max                      to the last unit, exact: a person types from these, and a figure
//                                              rounded for reading could say more than is there. The same figure
//                                              reads the same wherever it stands
//   a rate                                     per cent a year, two places, to the nearest: "@ 5.00% APR"
//   the part of a pool that is lent            per cent, two places, CUT: it never says more than is lent; under a
//                                              hundredth of a per cent of something lent it says "<0.01%"
//   a margin level                             two places, ROUNDED DOWN: 1.249 is "1.24x"
//   a price                                    the places of the market's price line (three from 1 to under 100),
//                                              to the nearest; a forced-cover price after "≈"
//
//   EX_VEC=<ex-vec built from this tree>   ENGINE=chromium|webkit   [EX_WHO=one|two]   node ex-walk-margin.mjs
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { CHAIN, OUT, handOff, keeper, pushAsProducer } from "./chain-lib.mjs";
import { ENGINE, STOP, T, check, closeBrowser, counts, frameOf, freeName, homeState, note, notes, openApp, person, press, red, reds, scrolled, shot, signUp, step, until, words } from "./walk-lib.mjs";
import { verdict } from "./walk-rules.mjs";
import { PB, PQ, PLACES, SCALE, SETUP, addFromStore, answerWallet, atoms, ex, gold, historyLines, inWallet, moved, movedAll, namedByHome, offers, own, sends, sent, sentence, sentences, silver, takeToken, tally, together, tokens, walletAsk } from "./ex-page.mjs"; // prettier-ignore

const EX_VEC = process.env.EX_VEC;
if (!EX_VEC || !fs.existsSync(EX_VEC)) throw new Error("EX_VEC: the model's tool, built from this tree (cargo build -p ex-model --bin ex-vec)");
handOff();
fs.mkdirSync(path.join(OUT, "walk"), { recursive: true });
const WHO = (process.env.EX_WHO ?? "one,two").split(",");
// (WHERE THE RUN IS TO STOP, if anywhere: one of THIS walk's places, held to its name before anything was asked of a
// chain (walk-lib.mjs `STOP`, walk-rules.mjs `MARGIN_STOPS`). A run that stopped there is not the whole walk: `verdict`.)
const stopHere = (name) => STOP === name;
const stopped = () => Object.assign(new Error("stopped where asked"), { stopped: true });
/** The place the run was stopped at as asked; none: it was walked to its end, or failed on the way. */
let stoppedAt;

// ------------------------------------------------------------------ how the page writes a figure
const tight = (text) => String(text ?? "").replace(/\s/g, "");
/** An amount for reading: four digits that say something, never more places than the token has, to the nearest. */
const reads = (amount, places) => {
    const v = Number(amount) / 10 ** places;
    const d = Math.max(0, Math.min(places, v > 0 ? 3 - Math.floor(Math.log10(v)) : 0));
    const text = v.toLocaleString("en-US", { minimumFractionDigits: d, maximumFractionDigits: d });
    return text.includes(".") ? text.replace(/0+$/, "").replace(/\.$/, "") : text;
};
/** An amount to its last unit, as the page writes a balance: grouped, no zeros at the end. */
const exact = (amount, places) => {
    const v = BigInt(amount), unit = 10n ** BigInt(places); // prettier-ignore
    const part = places ? (v % unit).toString().padStart(places, "0").replace(/0+$/, "") : "";
    return (v / unit).toString().replace(/\B(?=(\d{3})+(?!\d))/g, ",") + (part ? "." + part : "");
};
const pct = (ppm) => `${(ppm / 1e4).toFixed(2)}%`;
const times = (ppm) => `${(Math.floor(ppm / 1e4 + 1e-6) / 100).toFixed(2)}x`;
/** A price (argent atoms an aurum atom, as two amounts) with the market's places. */
const priced = (pair, places) => (Number(pair.quote) / Number(pair.base) / SCALE).toLocaleString("en-US", { minimumFractionDigits: places, maximumFractionDigits: places });

// ------------------------------------------------------------------ the chain, asked as the admin
const chain = async (query) => {
    const said = await keeper({ cmd: "ask", service: "ex", target: "/graphql", method: "POST", headers: { "Content-Type": "application/graphql" }, body: query });
    const answer = JSON.parse(said.text);
    check(answer.data && !answer.errors, `the exchange answered ${said.status} ${said.text.slice(0, 300)} to ${query.slice(0, 120)}`);
    return answer.data;
};
const PARAMS = "speedPpm slowWindow exitRatePpm exitDay exitGapCap exitGenerationsMax surchargeCapPpm deviationFloorPpm openMarginPpm maintMarginPpm penaltyPpm debtLimitPpm stepCapPpm stepsMax minBorrow ratePeriod rateGainPpm rateMaxStepPpm rateTargetPpm rateFloorPpm rateCeilingPpm rateInitialPpm rateCatchupMax coverMin chaseWindow";
const config = async () => (await chain(`{ public { config { open built marginOpen maxLevels minTake defaults { ${PARAMS} } } } }`)).public.config;

// D: A SIGN-UP THAT FAILS IS NOT TRIED AGAIN. The time is said, and the node's own lines of that minute and the one
// before that mention the invite or the sign-up (none that holds a token, a key or a cookie).
const signUpLines = (from, to) => {
    const log = path.join(CHAIN, "node.log");
    if (!fs.existsSync(log)) return [`(no node log at ${log})`];
    const stamp = (line) => Date.parse(line.slice(1, 25));
    return fs.readFileSync(log, "utf8").split("\n").filter((line) => /invite|sign-?up/i.test(line) && !/token|key|secret|cookie|authorization/i.test(line) && stamp(line) >= from - 60000 && stamp(line) <= to + 1000); // prettier-ignore
};

// ------------------------------------------------------------------ the walk
const from = Date.now();
const people = [];
try {
    const kept = await tokens();
    const { base: GOLD, quote: SILVER } = kept;
    PLACES.set(GOLD, PB).set(SILVER, PQ);
    kept.runs += 1;
    fs.writeFileSync(SETUP, JSON.stringify(kept));
    const FEE = 2000 + 100 * kept.runs; // (the run's own market: a fee no other market of the pair has)
    const feeText = (FEE / 1e4).toFixed(2);
    console.log(`the margin walk: ${ENGINE}; tokens ${GOLD} (aurum, ${PB} places) and ${SILVER} (argent, ${PQ} places); run ${kept.runs} on this chain, its market at ${feeText}%; borrowers: ${WHO.join(", ")}`);

    const lender = await person("lender", { width: 1280, height: 800, scheme: "light" });
    const one = WHO.includes("one") ? await person("one", { width: 1280, height: 800, scheme: "light" }) : null;
    const two = WHO.includes("two") ? await person("two", { width: 390, height: 844, scheme: "dark" }) : null;
    people.push(...[lender, one, two].filter(Boolean));

    // ---------------------------------------------------------------- 1: margin open on the network (set-up)
    let cfg;
    await step(lender, "1 set-up: margin is open on the network: only the exchange's own account may open it, by its action setOpen (command line, as ex, signed with the producer's account's key)", async () => {
        cfg = await config();
        const before = `open ${cfg.open} of built ${cfg.built}`;
        let how = "it was open already on this chain: nothing sent";
        if (cfg.open !== 3) {
            const open = () => pushAsProducer([{ sender: "ex", service: "ex", method: "setOpen", data: { bits: 3 } }]);
            const first = await open().then(() => null, (e) => String(e.message)); // prettier-ignore
            how = "ex.setOpen(bits 3) was taken";
            if (first !== null) {
                // (An account pays for its own action with its own fuel, and `ex` was given none when the chain was made.)
                check(/insufficient resource balance/.test(first), `the chain refused ex.setOpen: ${first.slice(-400)}`);
                await pushAsProducer([{ sender: "prod", service: "tokens", method: "transfer", data: { token_id: 1, from: own("prod"), to: { trustee: "vserver", beneficiary: "ex", kind: 31, tag: "0" }, amount: { value: String(100n * 10000n) }, memo: "fuel", data: "", flags: 0, terms: 0 } }]);
                await open();
                how = `the chain refused ex.setOpen at first ("${first.replace(/\s+/g, " ").slice(-90)}"): ex held no fuel; the producer's account sent ex 100 psi of fuel, and ex.setOpen(bits 3) was then taken`;
            }
            cfg = await until("the exchange says margin is open", async () => {
                const now = await config();
                return now.open === 3 ? now : undefined;
            }, 20000);
        }
        check(cfg.marginOpen === true && cfg.open === 3, `the exchange says ${JSON.stringify({ open: cfg.open, built: cfg.built, marginOpen: cfg.marginOpen })}`);
        return `before: ${before}; ${how}; the exchange now says open ${cfg.open}, marginOpen ${cfg.marginOpen}; a loan needs a margin level of ${times(cfg.defaults.openMarginPpm)}, the rate starts at ${pct(cfg.defaults.rateInitialPpm)} a year`;
    });

    // ---------------------------------------------------------------- the people (D: no sign-up is tried twice)
    const names = { lender: freeName("lend"), one: freeName("one"), two: freeName("two") };
    for (const p of people) {
        await step(p, `a new account from the network's front page: ${names[p.label]}`, async () => {
            p.markPrompts();
            const asked = Date.now();
            await signUp(p, names[p.label]).catch((e) => {
                const lines = signUpLines(asked, Date.now());
                throw new Error(`THE SIGN-UP FAILED AND IS NOT TRIED AGAIN (asked at ${new Date(asked).toISOString()}, failed ${((Date.now() - asked) / 1000).toFixed(1)} s later): ${e.message.split("\n")[0]}; the node's lines of that time that mention the invite or the sign-up: ${lines.length ? lines.join(" || ") : "none"}`);
            });
            p.name = names[p.label];
            return `first try, ${((Date.now() - asked) / 1000).toFixed(1)} s; passkey asked: ${p.prompts().join(", ") || "nothing"}`;
        });
    }

    // SET-UP: the tokens, sent by the producer's account and taken in the wallet as a person takes them.
    const POOL = { gold: gold("1000000"), silver: silver("2000000") }; // the run's market: one aurum is 2 argent
    const MORE = { gold: gold("1000"), silver: silver("2000") }; // what LENDER enters the pool with afterwards
    const sentTo = { lender: { gold: POOL.gold + MORE.gold + gold("10"), silver: POOL.silver + MORE.silver + silver("10") }, one: { gold: gold("100"), silver: silver("1000") }, two: { gold: gold("100"), silver: silver("1000") } };
    // (What each wallet holds as the walk goes: taken off as it is paid in, put back as it comes out, and compared with what the pages say is in the wallet.)
    const purse = Object.fromEntries(people.map((p) => [p.label, { ...sentTo[p.label] }]));
    // (What each took out of the exchange balance into the wallet: the wallet's transfer, no step of the model's, so it is taken off the model's figure of that balance.)
    const taken = Object.fromEntries(people.map((p) => [p.label, { gold: 0n, silver: 0n }]));
    await step(lender, "set-up: the producer's account sends each person both tokens (command line)", async () => {
        await pushAsProducer(people.flatMap((p) => [sent(GOLD, own("prod"), own(p.name), sentTo[p.label].gold), sent(SILVER, own("prod"), own(p.name), sentTo[p.label].silver)]));
    });
    for (const p of people) {
        await step(p, "set-up: the person takes both tokens in the wallet (they wait there until taken)", async () => {
            for (const token of [GOLD, SILVER]) await takeToken(p, token);
        });
    }
    if (stopHere("tokens")) throw stopped();

    // ---------------------------------------------------------------- the model's record of the run's market
    const funds = [], steps = []; // prettier-ignore
    const MM = 1; // the run's market in the model (its tokens: 1 aurum, 2 argent; its shares: 3)
    let M = 0, last = 0; // the run's market on the chain, and the chain's time of the last step in it
    const theirs = (token) => (token === GOLD ? 1 : 2);
    /** Paid in from the wallet: the model has it as funds at the exchange. */
    const paidIn = (who, token, amount) => void funds.push({ account: who, token: theirs(token), spot: String(amount) });
    /**
     * The model's answer to the steps taken (and to `extra` after them, at the time of the last one, with `more` paid in
     * from the wallet for them): the vector with its answers, and what each account owes after each step.
     */
    const play = (extra = [], more = []) => {
        const file = path.join(OUT, "walk", `margin-${ENGINE}.vec.json`);
        const params = Object.fromEntries(PARAMS.split(" ").map((name) => [name, cfg.defaults[name]]));
        const vector = {
            v: 1, name: `margin-walk-${ENGINE}`, rules: [], note: "the node walk's margin market, as the pages were pressed, each step at the chain's time of it",
            config: { max_levels: cfg.maxLevels, min_take: String(cfg.minTake), params, open: cfg.open },
            tokens: [{ id: 1, precision: PB, listable: true }, { id: 2, precision: PQ, listable: true }],
            accounts: ["lender", "one", "two"], funds: [...funds, ...more], steps: [...steps, ...extra.map((s) => ({ time: last, ...s }))].map((s) => ({ ...s, expect: {} })), final: {},
        }; // prettier-ignore
        fs.writeFileSync(file, JSON.stringify(vector));
        const said = execFileSync(EX_VEC, ["write", file], { encoding: "utf8" });
        check(!/FAIL/.test(said), `the model refused the walk's vector: ${said}`);
        const written = JSON.parse(fs.readFileSync(file, "utf8"));
        const owes = JSON.parse(execFileSync(EX_VEC, ["owes", file], { encoding: "utf8" }));
        return {
            vector: written, answer: written.steps.at(-1)?.expect,
            row: (address, token) => BigInt(written.final.rows.find((r) => r.address === address && r.token === theirs(token))?.amount ?? "0"),
            /** What `who` holds in the market's margin account and owes there, after the last step. */
            of: (who) => owes.steps.at(-1)?.accounts[who]?.[String(MM)] ?? { held: ["0", "0"], owes: null },
        };
    };
    /** A step that was taken on the chain: written down with the chain's own time of it (the market's clock made its step in that block). */
    const did = async (sender, action, args) => {
        const time = await until("the chain's time of the action", async () => {
            const now = (await chain(`{ public { market(id: ${M}) { clock { time } } } }`)).public.market?.clock?.time ?? 0;
            return now > last ? now : undefined;
        }, 30000);
        steps.push({ time, sender, action, args });
        last = time;
        const answer = play().answer;
        check(answer.refused === null, `THE MODEL REFUSES WHAT THE CHAIN TOOK (${sender} ${action} ${JSON.stringify(args)} at ${time}): ${answer.refused}`);
        return answer;
    };
    /** A red line: said, counted, and the walk goes on. */
    const hold = (p, ok, what) => void (ok || red(p.tag, what));
    /** A figure the page shows is the model's, as the page writes one (waited for no longer than 20 s: the page hears a block a moment after it). Red, and the walk goes on. */
    const shows = async (p, what, read, want) => {
        let shown = "";
        const ok = await until(what, async () => tight((shown = await read())) === tight(want), 20000).catch(() => false);
        if (!ok) red(p.tag, `(6) ${what}: the page says "${shown}"; the model's figure, as the page writes one, is "${want}"`);
        return shown;
    };
    let called = ["", ""]; // what the page calls the market's two tokens
    // (what an account holds is written to the last unit, as Balances writes it: a position's collateral, the head's balance)
    const held = ([base, quote]) => [[BigInt(base), PB, called[0]], [BigInt(quote), PQ, called[1]]].filter(([v]) => v > 0n).map(([v, places, name]) => `${exact(v, places)} ${name}`).join(" · ") || "—"; // prettier-ignore
    /** What the margin form's head says an account holds: BOTH tokens of the market, a line each (here joined), one it has none of as 0. */
    const inHead = ([base, quote]) => [[BigInt(base), PB, called[0]], [BigInt(quote), PQ, called[1]]].map(([v, places, name]) => `${exact(v, places)} ${name}`).join(" · "); // prettier-ignore
    const addressOf = (x) => x.scope.evaluate(() => location.search);
    const asks = (search) => Object.fromEntries(new URLSearchParams(search));
    /** The exchange's frame under the dock, as Home has it now (a reload, Back and Forward may make it anew). */
    const again = async (x) => {
        x.scope = await until("the exchange under the dock", async () => ((await homeState(x.page)).active === "ex" ? frameOf(x.page, "ex") : undefined), 30000);
        await x.scope.locator("#strip #pair").waitFor({ timeout: T });
    };
    /** What Home says where the exchange's page should be, when it has covered it ("" while the page is shown). */
    const covered = (p) => p.page.evaluate(() => (window.__home?.slots?.ex?.cover === "left" ? (document.querySelector("#note")?.innerText ?? "").replace(/\s+/g, " ").trim() || "(covered, no words)" : "")).catch(() => "");
    /**
     * BALANCES ARE RIGHT: of both tokens, Spot and Margin to the last unit (the model's rows) and, where the column is
     * drawn (wide), In wallet (what was sent, less what was paid in, plus what came out).
     */
    const balances = async (p, x, who, when) => {
        const m = play();
        const want = [[GOLD, "gold", PB, "aurum"], [SILVER, "silver", PQ, "argent"]].map(([token, key, places, name]) => ({ token, places, name, spot: m.row(`ex.${who}.16.0`, token) - taken[who][key], margin: m.row(`ex.${who}.17.${MM}`, token), wallet: purse[who][key] })); // prettier-ignore
        await x.atab("balances");
        const is = (rows) => want.every((w) => {
            const r = rows.find((row) => row.token === w.token);
            return !!r && atoms(r.available, w.places) === w.spot && r.margin !== null && /^[\d,.]+$/.test(r.margin) && atoms(r.margin, w.places) === w.margin && (x.narrow || (/^[\d,.]+$/.test(r.wallet) && atoms(r.wallet, w.places) === w.wallet));
        });
        const rows = await until("the balances are the model's", async () => {
            const now = await x.rows();
            return is(now) ? now : undefined;
        }, 20000).catch(() => x.rows());
        const shown = want.map((w) => {
            const r = rows.find((row) => row.token === w.token);
            return `${w.name}: Spot ${r?.available ?? "(no row)"}, Margin ${r?.margin ?? "(no column)"}${x.narrow ? "" : `, In wallet ${r?.wallet ?? ""}`}`;
        });
        if (!is(rows)) red(p.tag, `(6) BALANCES ${when}: the page says ${shown.join("; ")}; the model and the wallet: ${want.map((w) => `${w.name}: Spot ${w.spot}, Margin ${w.margin}, in wallet ${w.wallet} atoms`).join("; ")}`);
        return `Balances: ${shown.join("; ")}`;
    };
    /** The margin form's head, as it stands. */
    const head = async (x) => {
        await x.section("order");
        // (the balance: its two lines, a token each, joined as the walk's lines write them)
        const coll = (await x.scope.locator("#mcoll .of").evaluateAll((lines) => lines.map((line) => line.textContent.replace(/\s+/g, " ").trim()))).join(" · ");
        return { label: await x.text("#l-mcoll"), coll, owed: await x.text("#mowed [data-owed]"), apr: await x.text("#mowed [data-apr]"), level: await x.text("#mlevel b"), liq: await x.text("#mliqnow"), go: await x.text("#go") };
    };
    /** The places of the market's price line. */
    const places = async (x) => ((await x.text("#last")).split(".")[1] ?? "").length;

    // ---------------------------------------------------------------- 1: the market, made by LENDER from the page
    const xl = { x: null };
    await step(lender, "set-up: LENDER adds the exchange in Home's store and opens it under the dock", async () => {
        lender.markPrompts();
        const pushes = lender.pushes.length;
        const frame = await addFromStore(lender).catch(async (e) => {
            // (A network with no market yet: the exchange's page has no strip, and says so with its one button.)
            const now = frameOf(lender.page, "ex");
            if (now && (await now.locator("#firstmarket").count())) return now;
            throw e;
        });
        xl.x = ex(lender, lender.page, frame);
        return tally(lender, pushes);
    });
    await step(lender, `1 LENDER makes the run's market from the page: 1,000,000 aurum and 2,000,000 argent, fee ${feeText}%, paid in from the wallet with the market; its form offers Spot and Margin`, async () => {
        const x = xl.x, { page } = lender; // prettier-ignore
        lender.markPrompts();
        const pushes = lender.pushes.length;
        const first = (await x.count("#firstmarket")) > 0;
        if (first) await x.press("#firstmarket", "the page's one button: New market");
        else {
            await x.section("chart");
            await x.press("#pick", "the market's name");
            await x.press("#newmk", "the picker: New market");
        }
        await x.scope.locator("#dlg").waitFor({ timeout: T });
        // THE WALLET IS ASKED TO LET THE EXCHANGE READ, where it has not: the sheet's tokens are the wallet's.
        const ready = async () => (await x.text("#ok")) === "Create" && !!(await x.chosen("#m-base")) && !!(await x.chosen("#m-quote"));
        // (the press that opened a sheet with no two tokens to list is the person's ask: the wallet's page comes at once)
        const read = await until("the sheet's tokens, or the wallet's question", async () => ((await ready()) ? "ready" : walletAsk(page) ? "asked" : undefined));
        let readSays = "";
        if (read !== "ready") {
            await namedByHome(page);
            readSays = await answerWallet(lender, page, /^Let @ex read these$/, "the wallet's page: Let @ex read these");
            await until("the sheet's tokens", ready);
        }
        for (const [selector, token, what] of [["#m-base", GOLD, "Token"], ["#m-quote", SILVER, "Priced in"]]) {
            if ((await x.chosen(selector)) === String(token)) continue;
            await x.press(selector, `the sheet: ${what}`);
            await x.press(`${selector}-list [data-v="${token}"]`, `the sheet: ${what}, the token in its list`);
        }
        await until("the two tokens are chosen", async () => (await x.chosen("#m-base")) === String(GOLD) && (await x.chosen("#m-quote")) === String(SILVER));
        await x.type("#m-b", "1000000", "the sheet: the token's amount");
        await x.type("#m-q", "2000000", "the sheet: the priced-in amount");
        await x.type("#m-fee", feeText, "the sheet: the fee");
        check([await x.chosen("#m-base"), await x.chosen("#m-quote")].join() === [GOLD, SILVER].join(), `the sheet's tokens changed under what was typed: ${await x.text("#m-base .hd")} priced in ${await x.text("#m-quote .hd")}`);
        check(atoms(await x.value("#m-b"), PB) === POOL.gold && atoms(await x.value("#m-q"), PQ) === POOL.silver, `the sheet's amounts are "${await x.value("#m-b")}" and "${await x.value("#m-q")}"`);
        await x.send("#ok", "the sheet: Create");
        const asked = await sends(lender, x, "Market created");
        purse.lender.gold -= POOL.gold;
        purse.lender.silver -= POOL.silver;
        paidIn("lender", GOLD, POOL.gold);
        paidIn("lender", SILVER, POOL.silver);
        M = await until("the new market is shown", async () => ((await x.text("#feestat")) === `${feeText}%` ? x.shown() : 0));
        await did("lender", "createMarket", { base: 1, quote: 2, baseAmount: String(POOL.gold), quoteAmount: String(POOL.silver), feePpm: FEE });
        const share = Number(((await x.scope.locator("#detailtext").textContent()) ?? "").match(/shares of token (\d+)/)?.[1] ?? 0);
        check(share > SILVER, `the market's share token is ${share}`);
        PLACES.set(share, PB);
        called = await x.names();
        // THE MARKET HAS MARGIN: its form offers the two, and opens on Spot (a network's page does).
        await x.section("order");
        const modes = await x.scope.locator("#form #modes button").evaluateAll((all) => all.map((b) => `${b.textContent.trim()}${b.getAttribute("aria-pressed") === "true" ? " (on)" : ""}`));
        hold(lender, modes.join(", ") === "Spot (on), Margin", `(1) THE FORM OF A MARKET MADE WITH MARGIN OPEN DOES NOT OFFER SPOT AND MARGIN, OPEN ON SPOT: it has "${modes.join(", ")}"`);
        hold(lender, asks(await addressOf(x)).market === String(M), `(7) THE ADDRESS DOES NOT SAY THE MARKET JUST MADE (${M}): "${await addressOf(x)}"`);
        // ONE QUESTION FOR ONE ACTION (issue 3230): the wallet's one page lists the market's two transfers in the
        // order they are made, the aurum first, each in a payment's own sentence under its line that they go
        // together; and Home does not offer to block the exchange after it, for nothing was asked again.
        const forMarket = asked.length, named = forMarket === 1 ? movedAll(asked[0]) : []; // prettier-ignore
        hold(lender, forMarket === 1 && named.length === 2 && named[0][0] === "aurum" && atoms(named[0][1], PB) === POOL.gold && named[1][0] === "argent" && atoms(named[1][1], PQ) === POOL.silver && asked[0].includes(together(2)), `(1) THE WALLET DID NOT ASK ONCE FOR THE MARKET'S TWO TRANSFERS, 1,000,000 aurum then 2,000,000 argent, TOGETHER: it asked ${forMarket} time${forMarket === 1 ? "" : "s"}: ${asked.map(sentences).join(" then ") || "nothing"}`);
        hold(lender, asked.offered === 0, `(1) HOME OFFERED TO BLOCK THE EXCHANGE AFTER THE ONE QUESTION OF A NEW MARKET: "${offers.at(-1)}"`);
        check(lender.pushes.length - pushes === 1, `${lender.pushes.length - pushes} transactions left the page for the one market`);
        return `market ${M}, "${await x.text("#strip")}"; the page calls its tokens ${called.join(" and ")}; its form: ${modes.join(", ")}; the address: "${await addressOf(x)}"; THE WALLET'S QUESTIONS: ${readSays ? "1 to let the exchange read, " : ""}${forMarket} for the market (${asked.map(sentences).join(" then ")})${asked.offered ? "; Home's bar offered to block the app for asking again at once: Not now" : ""}; ${tally(lender, pushes)}`;
    });
    if (stopHere("market")) throw stopped();

    // ---------------------------------------------------------------- 2: a person enters the pool (the pool lends)
    /** What the page says to one who is in the pool: the Pool tab's figures, and the Pool chart's line of rates. */
    const poolSays = async (x) => {
        await x.atab("pool");
        const tab = await x.scope.locator("#acct .pool .stat").evaluateAll((all) => all.map((s) => s.innerText.replace(/\s+/g, " ").trim()));
        await x.section("chart");
        if ((await x.scope.locator("#mode button:nth-child(3)").getAttribute("aria-pressed")) !== "true") await x.press("#mode button:nth-child(3)", "the chart: Pool");
        const rates = await until("the Pool chart", async () => ((await x.count("#plot")) ? ((await x.text("#brates")) || "(no line of rates)") : undefined), 15000).catch(() => "(no Pool chart)"); // prettier-ignore
        return { tab, rates };
    };
    /** How the page writes the part of a pool that is lent: per cent, two places, CUT (never more than is lent); under a hundredth of a per cent of something lent, "<0.01%". */
    const cut2 = (lent, has) => { const ppm = Number((lent * 1000000n) / has); return lent > 0n && ppm < 100 ? "<0.01%" : `${(Math.floor(ppm / 100) / 100).toFixed(2)}%`; }; // prettier-ignore
    /**
     * WHAT THE POOL TAB SAYS TO WHOEVER LENDS, held. Under "Lent out" a line a token: what is owed of it now (the
     * model's figure of the one loan that stands, `owes`; none: 0), the part that is of what the pool has of the token
     * (the node's own figures of the pool: its side and the fees kept beside it), and the rate after @ (the model's, of
     * the token owed). Then "Interest a day": what that loan pays a day, the model's own figure of it; and "Your part"
     * of it, by the person's shares (`all`: they hold every share; else none).
     */
    const lentSays = async (p, x, owes, all, picture) => {
        const N = p.label.toUpperCase();
        await x.atab("pool");
        await until("the Pool tab's lines of what is lent", async () => (await x.count("#lent [data-lent]")) > 0, 20000).catch(() => {});
        if (!(await x.count("#lent [data-lent]"))) {
            hold(p, false, `(2) THE POOL TAB SAYS NOTHING OF WHAT THE POOL LENDS to ${N}: "${words(await x.scope.locator("#acct").innerText()).slice(0, 300)}"`);
            return "no line of what is lent";
        }
        const pool = (await chain(`{ public { market(id: ${M}) { pool { base quote feeBase feeQuote } } } }`)).public.market.pool;
        const said = [];
        for (const [side, at, places, has] of [["quote", 1, PQ, BigInt(pool.quote) + BigInt(pool.feeQuote)], ["base", 0, PB, BigInt(pool.base) + BigInt(pool.feeBase)]]) {
            const mine = owes && owes.token === at + 1 ? owes : null; // (the model's tokens: 1 aurum, 2 argent)
            const lent = mine ? BigInt(mine.amount) : 0n;
            const want = `${reads(lent, places)} ${called[at]} · ${cut2(lent, has)} @ `;
            const line = await until(`the line of ${called[at]}`, async () => { const s = await x.text(`#lent [data-lent="${side}"]`); return tight(s).startsWith(tight(want)) ? s : undefined; }, 20000).catch(() => x.text(`#lent [data-lent="${side}"]`)); // prettier-ignore
            hold(p, tight(line).startsWith(tight(want)), `(6) THE POOL TAB'S LINE OF ${called[at]} LENT OUT, to ${N}: the page says "${line}"; the model has ${lent} atoms owed, of ${has} the pool has of it (the node): "${want}..." is how the page writes that`);
            const rate = /@ ([\d.]+)% APR$/.exec(line.trim())?.[1];
            if (mine) hold(p, `${rate}%` === pct(mine.ratePpm), `(6) THE RATE OF THE ${called[at]} LENT, to ${N}: the page says "${line}"; the model's rate is ${pct(mine.ratePpm)}`);
            else hold(p, !!rate, `(2) THE LINE OF ${called[at]} SAYS NO RATE, to ${N}: "${line}"`);
            const tips = await x.scope.locator(`#lent [data-lent="${side}"] [data-part]`).evaluateAll((all) => all.map((e) => e.getAttribute("title") ?? ""));
            hold(p, tips.length === 3 && tips.every(Boolean) && new Set(tips).size === 3, `(2) THE THREE FIGURES OF THE LINE OF ${called[at]} DO NOT EACH HAVE A TIP OF THEIR OWN, to ${N}: ${JSON.stringify(tips)}`);
            said.push(line.replace(/\s+/g, " ").trim());
        } // prettier-ignore
        // (the tab's figures are said in argent unless the person chose aurum beside the tabs: nobody here does)
        const day = owes ? (owes.token === 2 ? BigInt(owes.interestDay) : null) : 0n;
        let interest = "(not held: the loan is of aurum, said in argent at the pool's price)";
        if (day !== null) {
            const want = `≈ ${reads(day, PQ)} ${called[1]}`;
            interest = await shows(p, `the Pool tab's Interest a day, to ${N}`, () => x.text("#interestday"), want);
            const part = await x.text("#myinterest");
            hold(p, tight(part) === tight(all ? want : `≈ 0 ${called[1]}`), `(6) ${N}'S PART OF THE INTEREST A DAY: the page says "${part}"; ${all ? `they hold every share, and the pool's is "${want}"` : "they hold no share"}`);
            interest += `, Your part ${part}`;
        }
        if (picture) await shot(p, p.page, picture);
        return `Lent out: ${said.join(" | ")}; Interest a day ${interest}`;
    };
    await step(lender, "2 LENDER enters the pool (the pool lends: there is no Lend order): 1,000 aurum and 2,000 argent deposited from the wallet, then Enter pool; what the page says to a lender", async () => {
        const x = xl.x;
        lender.markPrompts();
        const pushes = lender.pushes.length;
        const questions = [];
        for (const [token, key, places, name, text] of [[GOLD, "gold", PB, "aurum", "1000"], [SILVER, "silver", PQ, "argent", "2000"]]) {
            await x.atab("balances");
            await until("the balances", async () => (await x.count(`#acct tr[data-token="${token}"] [data-fund="deposit"]`)) > 0);
            await x.press(`#acct tr[data-token="${token}"] [data-fund="deposit"]`, `Balances: Deposit on ${name}`);
            await x.scope.locator("#dlg").waitFor({ timeout: T });
            await until("the dialog says what is in the wallet", async () => (await x.count("#mv-avail")) > 0 && atoms((await x.text("#mv-avail")).split(" ")[0], places) === purse.lender[key]);
            await x.type("#mv-amt", text, "the dialog: the amount");
            await x.send("#ok", "the dialog: Transfer");
            const asked = await sends(lender, x, "Transferred");
            questions.push(asked.length);
            check(moved(asked[0], name, places) === atoms(text, places), `the wallet's page said ${asked.map(sentence).join(" then ") || "nothing"}`);
            purse.lender[key] -= atoms(text, places);
            paidIn("lender", token, atoms(text, places));
        } // prettier-ignore
        await x.atab("pool");
        const before = await x.text("#myshares");
        await x.press('[data-pool="join"]', "the pool: Enter pool");
        await x.scope.locator("#dlg").waitFor({ timeout: T });
        await x.type("#p-base", "1000", "the sheet: aurum");
        await x.type("#p-quote", "2000", "the sheet: argent");
        check(atoms(await x.value("#p-base"), PB) === MORE.gold && atoms(await x.value("#p-quote"), PQ) === MORE.silver, `the sheet's amounts are "${await x.value("#p-base")}" and "${await x.value("#p-quote")}"`);
        await until("the sheet says the shares", async () => /\d/.test(await x.text("#p-shares")));
        const sheet = words(await x.scope.locator("#dlg").innerText());
        await x.send("#ok", "the sheet: its button");
        const asked = await sends(lender, x, "Entered pool");
        questions.push(asked.length);
        const answer = await did("lender", "enterPool", { market: MM, base: String(MORE.gold), quote: String(MORE.silver), atLeast: "0" });
        // (the model's shares are its token 3, held at the exchange)
        const shares = BigInt(play().vector.final.rows.find((r) => r.address === "ex.lender.16.0" && r.token === 3)?.amount ?? "0");
        await x.atab("pool");
        const mine = await until("the Pool tab says the shares", async () => (atoms((await x.text("#myshares")).split("·")[0], PB) === shares ? x.text("#myshares") : undefined), 20000).catch(() => x.text("#myshares"));
        hold(lender, atoms(mine.split("·")[0], PB) === shares, `(6) LENDER'S SHARES: the Pool tab says "${mine}"; the model gives ${shares} atoms`);
        const says = await poolSays(x);
        const lent = await lentSays(lender, x, null, true, null);
        hold(lender, questions.join() === "1,1,0", `THE WALLET'S QUESTIONS for two deposits and the pool's entry were ${questions.join(", ")}: one each for a deposit and none for the entry is the rule`);
        return `before: "${before}"; the sheet: "${sheet.slice(0, 260)}"; the model: ${JSON.stringify(answer.result)}; THE POOL TAB SAYS: ${says.tab.join(" | ")}; THE POOL CHART'S LINE OF RATES: "${says.rates}"; with nothing lent yet, ${lent}; THE WALLET'S QUESTIONS: ${questions[0]} and ${questions[1]} for the two deposits, ${questions[2]} for the entry; ${tally(lender, pushes)}`;
    });
    if (stopHere("pool")) throw stopped();

    // ---------------------------------------------------------------- 3 to 7: a borrower
    /** The worst price of the walk's one sale at the market (the market stands near 2). */
    const FLOOR = "1.9";
    const PLANS = {
        // ONE puts in the token the dialog proposes (argent, which the order pays with): part of the purchase is his own.
        one: { put: [SILVER, "silver", PQ, "argent", "100"], buy: "100", worst: "2.1", refused: "200", part: "40", all: "100", by: "position" },
        // TWO puts in the other token (aurum): the whole purchase is borrowed, close to the most the rule lets through.
        two: { put: [GOLD, "gold", PB, "aurum", "50"], buy: "100", worst: "2.1", refused: "100", part: "80", all: "150", by: "form" },
    };
    /** The run's last act, of each person (made in `borrower`, beside the row's helper): one order of a pressed part, sent. */
    const sells = {};
    const borrower = async (p, who) => {
        const plan = PLANS[who], N = who.toUpperCase(); // prettier-ignore
        let x, d = 3; // the page; the places of a price
        /** THE TRANSFER DIALOG, opened by `open`, between the wallet and Margin: its two places, and the wallet's figure. */
        const dialog = async (open, what) => {
            const before = await addressOf(x);
            await open();
            await x.scope.locator("#dlg").waitFor({ timeout: T });
            await until("the dialog's places", async () => !!(await x.scope.locator("#dlg #mv").getAttribute("data-from")));
            hold(p, (await x.text("#dlg h3")) === "Transfer", `(3) ${what} OPENS "${await x.text("#dlg h3")}", NOT THE ONE TRANSFER DIALOG`);
            hold(p, (await addressOf(x)) === before, `(7) A DIALOG WROTE THE ADDRESS: "${before}" became "${await addressOf(x)}" when ${what} opened it`);
        };
        const places2 = async () => [await x.scope.locator("#dlg #mv").getAttribute("data-from"), await x.scope.locator("#dlg #mv").getAttribute("data-to")].join(" to ");
        /** The wallet's figure in the dialog: where the wallet has not let the exchange read, "Show" stands for it, and its one question is answered. Questions asked. */
        const walletShown = async (key, places) => {
            let asked = 0;
            await until("the dialog's line of the wallet", async () => (await x.count("#mv-read")) + (await x.count("#mv-avail")) > 0);
            if (await x.count("#mv-read")) {
                await x.press("#mv-read", "the dialog: Show");
                await namedByHome(p.page);
                await answerWallet(p, p.page, /^Let @ex read these$/, "the wallet's page: Let @ex read these");
                asked = 1;
            }
            const shown = await until("the dialog says what is in the wallet", async () => ((await x.count("#mv-avail")) > 0 && atoms((await x.text("#mv-avail")).split(" ")[0], places) === purse[who][key] ? x.text("#mv-avail") : undefined), 30000).catch(() => x.text("#mv-avail"));
            hold(p, atoms(shown.split(" ")[0], places) === purse[who][key], `(6) THE DIALOG'S FIGURE OF THE WALLET: it says "${shown}"; the wallet has ${purse[who][key]} atoms`);
            return asked;
        };
        /** The dialog's button is pressed and the transfer is in: the wallet's questions, counted and held to `rule`. */
        const transferred = async (rule, what) => {
            await x.send("#dlg #ok", "the dialog: Transfer");
            const asked = await sends(p, x, "Transferred");
            hold(p, asked.length === rule, `THE WALLET ASKED ${asked.length} TIMES for ${what}: ${rule === 1 ? "ONE question for one action is the rule" : "none is the rule: the funds are the exchange's to move"} (${asked.map(sentence).join(" then ") || "nothing asked"})`);
            await until("the dialog has gone", async () => (await x.count("#dlg")) === 0, 15000).catch(() => hold(p, false, `THE DIALOG STAYED OPEN after ${what}`));
            return asked;
        };

        /**
         * 7: THE ADDRESS DECIDES THE VIEW. The person goes to one tab of the account and then to another (two moves, each
         * an entry of the browser's): Back is the first tab and Forward the second again. Then the window is loaded again:
         * the same market, Margin, the same tab, and what it showed (`look`: what the tab shows, read with no press).
         * And Back goes on returning to the view before: from a move made after the reload, to the view of the reload, and
         * to the view before it.
         * After each move the exchange's own address says the view, and Home's, which the browser shows, says the same.
         */
        const reloads = async (when, [first, second], look) => {
            const tabOf = (address) => asks(address).atab ?? "orders";
            const at = async (tab) => {
                const address = await addressOf(x);
                return asks(address).market === String(M) && asks(address).form === "margin" && tabOf(address) === tab && (await x.scope.locator(`#atabs [data-atab="${tab}"]`).getAttribute("aria-pressed")) === "true" ? address : undefined;
            };
            const home = async (address) => {
                const says = await until("Home's address says the exchange's", async () => (new URL(p.page.url()).search === address ? p.page.url() : undefined), 10000).catch(() => p.page.url());
                hold(p, new URL(says).search === address, `(7) HOME'S ADDRESS DOES NOT SAY WHAT THE EXCHANGE'S DOES ${when}: Home is at ${says.slice(0, 160)}; the exchange at "${address}"`);
                return says;
            };
            await x.atab(first);
            const one = await until(`the address says ${first}`, () => at(first), 10000).catch(() => addressOf(x));
            hold(p, !!(await at(first)), `(7) THE ADDRESS DOES NOT SAY THE VIEW ${when}: at the tab ${first} of Margin of market ${M} it is "${one}"`);
            await home(one);
            await x.atab(second);
            const two = await until(`the address says ${second}`, () => at(second), 10000).catch(() => addressOf(x));
            hold(p, !!(await at(second)), `(7) THE ADDRESS DOES NOT SAY THE VIEW ${when}: at the tab ${second} of Margin of market ${M} it is "${two}"`);
            const homeSays = await home(two);
            const was = await until("what the tab shows", async () => (await look()) || undefined, 20000);
            // BACK is the view before; FORWARD the view after it again.
            const NOT_THERE = "(not there)";
            const goes = async (way, tab, after) => {
                await (way === "Back" ? p.page.goBack() : p.page.goForward()).catch(() => {});
                let cover = "";
                const got = await until(`${way}: the tab ${tab}`, async () => {
                    if ((cover = await covered(p))) return "covered";
                    await again(x);
                    return at(tab);
                }, 15000).catch(() => null);
                const there = got === "covered" ? null : got;
                hold(p, there !== null, `(7) ${way.toUpperCase()}${after} ${when} IS NOT THE VIEW ${way === "Back" ? "BEFORE" : "AFTER"} (Margin of market ${M} at the tab ${tab}): ${cover ? `HOME COVERS THE EXCHANGE'S PLACE AND SAYS "${cover}"; ` : ""}Home is at ${p.page.url().slice(0, 160)}; the exchange's frame ${frameOf(p.page, "ex") ? `at "${await addressOf(x).catch(() => "?")}"` : "is not in front"}`);
                if (there !== null) await home(there);
                return there ?? (cover ? `Home's cover: ${cover}` : NOT_THERE);
            };
            const back = await goes("Back", first, "");
            const forward = await goes("Forward", second, "");
            hold(p, !forward.startsWith("?") || (await look()) === was, `(7) FORWARD ${when} DOES NOT SHOW WHAT THE TAB SHOWED: "${await look().catch(() => "")}" (it showed "${was}")`);
            // THE WINDOW IS LOADED AGAIN.
            await p.page.reload();
            await again(x);
            const now = await until("the same view after the reload", async () => ((await at(second)) && (await look()) === was ? addressOf(x) : undefined), 30000).catch(() => null);
            hold(p, now !== null, `(7) AFTER A RELOAD ${when} THE PAGE IS NOT AS IT WAS: the address "${await addressOf(x)}" (was "${two}"), market ${await x.shown()}, the form "${await x.scope.locator("#form").getAttribute("data-mode")}", and the tab shows "${await look().catch(() => "")}" (it showed "${was}")`);
            // AFTER THE RELOAD the person goes to the first tab and to the second again (two more entries), and presses
            // Back three times: a move made after the reload; the view the window was loaded again at; the view before it.
            await x.atab(first);
            await until(`the address says ${first}`, () => at(first), 10000).catch(() => {});
            await x.atab(second);
            await until(`the address says ${second}`, () => at(second), 10000).catch(() => {});
            const after = [
                await goes("Back", first, ", FROM A MOVE MADE AFTER THE RELOAD,"),
                await goes("Back", second, ", TO THE VIEW THE WINDOW WAS LOADED AGAIN AT,"),
            ];
            // BACK ONCE MORE, TO THE VIEW BEFORE THE RELOAD: NOT HELD HERE. The exchange's page before the reload is
            // another loading of its frame, and what the tab does with it is Home's (issue 3082). What is seen is said,
            // neither red nor green.
            await p.page.goBack().catch(() => {});
            const saw = await until("what Back across the reload shows", async () => {
                const cover = await covered(p);
                if (cover) return `Home covers the exchange's place and says "${cover}"`;
                await again(x);
                return (await at(first)) ? `the view before the reload: the exchange at "${await addressOf(x)}"` : undefined;
            }, 8000).catch(async () => `the exchange still at "${await addressOf(x).catch(() => "?")}", Home at ${p.page.url().slice(0, 160)}`);
            note(p.tag, `NOT HELD HERE (Home's, issue 3082): Back once more ${when}, to the view before the reload: ${saw}`);
            // (the walk's own way on, no step of a person's: where Home covers the place, the window is loaded again)
            if (await covered(p)) {
                await p.page.reload();
                await again(x);
            }
            return `the address at ${first}: "${one}"; at ${second}: "${two}" (Home's own: ${homeSays.slice(0, 150)}); the tab shows "${was}"; Back: "${back}"; Forward: "${forward}"; after the reload: ${now === null ? "NOT the same" : `"${now}", the same`}; then ${first}, ${second}, and Back twice: "${after.join('", "')}"; NOT HELD HERE, Back once more: ${saw}`;
        };

        /** Whatever Back and Forward did, the walk goes on from Margin of the run's market. */
        const atMargin = () =>
            step(p, `${N} is at Margin of the run's market again`, async () => {
                x.scope = await openApp(p, "ex");
                await x.scope.locator("#strip #pair").waitFor({ timeout: T });
                const came = await addressOf(x);
                await x.market(M);
                await x.section("order");
                if ((await x.scope.locator("#form").getAttribute("data-mode")) !== "margin") await x.press("#form #modes button:nth-child(2)", "the form: Margin");
                await until("the margin form", async () => (await x.scope.locator("#form").getAttribute("data-mode")) === "margin");
                return `the exchange stood at "${came}"`;
            });

        await step(p, `set-up: ${N} adds the exchange in Home's store, opens it under the dock and picks the run's market: the address says the market`, async () => {
            p.markPrompts();
            const pushes = p.pushes.length;
            x = ex(p, p.page, await addFromStore(p));
            // (the market the page opens on with nothing picked: a bare address says that one, and no pick is made for it)
            const opened = await until("the page shows a market", async () => (await x.shown()) || undefined, 30000).catch(() => 0);
            await x.market(M);
            d = await places(x);
            const address = await addressOf(x);
            hold(p, opened === M ? [undefined, String(M)].includes(asks(address).market) : asks(address).market === String(M), `(7) THE ADDRESS DOES NOT SAY THE MARKET PICKED (${M}): "${address}"${opened === M ? " (the page opened on it)" : ""}`);
            await x.section("order");
            const mode = await x.scope.locator("#form").getAttribute("data-mode");
            hold(p, mode !== "margin" && asks(address).form === undefined, `(7) A NETWORK'S PAGE DID NOT OPEN ON SPOT: the form is "${mode}", the address "${address}"`);
            return `market ${M}${opened === M ? " (the page opened on it: nothing was picked)" : ""}; the address: "${address}"; Home's own: ${p.page.url().slice(0, 140)}; the form opens on ${mode === "margin" ? "Margin" : "Spot"}; a price is written with ${d} places ("${await x.text("#last")}"); ${tally(p, pushes)}`;
        });

        // ------------------------------------------------------------ 3: funds to Margin, by the Transfer dialog
        await step(p, `3 ${N} goes to Margin: the form's head says the margin account is empty, and Transfer stands beside Limit and Market`, async () => {
            await x.section("order");
            await x.press("#form #modes button:nth-child(2)", "the form: Margin");
            await until("the margin form", async () => (await x.scope.locator("#form").getAttribute("data-mode")) === "margin");
            const address = await addressOf(x);
            hold(p, asks(address).form === "margin" && asks(address).market === String(M), `(7) THE ADDRESS DOES NOT SAY MARGIN OF MARKET ${M}: "${address}"`);
            await until("the form knows the person", async () => !["", "Sign in"].includes(await x.text("#go")), 30000);
            const row = await x.scope.locator("#form .types button").evaluateAll((all) => all.map((b) => b.textContent.trim()));
            // (in a window 700 px wide or narrower the row ends with the press Advanced; a wider one has the fold on its own line)
            const kinds = (p.page.viewportSize()?.width ?? 1280) <= 700 ? "Limit, Market, Transfer, Advanced" : "Limit, Market, Transfer";
            hold(p, row.join(", ") === kinds && (await x.count("#form .types #mmove")) === 1, `(3) TRANSFER DOES NOT STAND BESIDE LIMIT AND MARKET: the row of the kinds of order is "${row.join(", ")}", and "${kinds}" is what this window has`);
            // (until the account is said the balance's lines say a dash before each token: the head is read once it is)
            const h = await until("the head says the margin account", async () => ((await head(x)).coll.includes("—") ? undefined : head(x)), 30000).catch(() => head(x));
            hold(p, h.label === "Margin balance" && h.coll === inHead([0n, 0n]) && h.owed === "" && h.go === "Add funds", `(3) THE HEAD OF AN EMPTY MARGIN ACCOUNT: "${h.label}" "${h.coll}", owed "${h.owed}", the button "${h.go}"`);
            return `the address: "${address}"; the kinds of order: ${row.join(", ")}; the head: ${h.label} ${h.coll}; the button: "${h.go}"`;
        });
        const [putToken, putKey, putPlaces, putName, putText] = plan.put;
        await step(p, `3 ${N} moves ${putText} ${putName} from the wallet to Margin with the Transfer dialog: the wallet is asked ONCE, and the head and Balances have it`, async () => {
            p.markPrompts();
            const pushes = p.pushes.length;
            await dialog(() => x.press("#form #mmove", "the form: Transfer"), "the form's Transfer");
            hold(p, (await places2()) === "WALLET to MARGIN", `(3) THE DIALOG, OPENED FOR AN EMPTY MARGIN ACCOUNT, IS NOT FROM THE WALLET TO MARGIN: ${await places2()}`);
            // (the dialog proposes the token an order pays with; the other is one press)
            const proposed = await x.scope.locator('#mv-token button[aria-pressed="true"]').getAttribute("data-v");
            if (proposed !== String(putToken)) await x.press(`#mv-token [data-v="${putToken}"]`, `the dialog: ${putName}`);
            const read = await walletShown(putKey, putPlaces);
            await x.type("#mv-amt", putText, "the dialog: the amount");
            const says = words(await x.scope.locator("#dlg").innerText());
            await shot(p, p.page, "3-transfer-dialog");
            const asked = await transferred(1, `the transfer of ${putText} ${putName} from the wallet to Margin`);
            const amount = atoms(putText, putPlaces);
            hold(p, moved(asked[0], putName, putPlaces) === amount, `(3) THE WALLET'S PAGE DID NOT SAY THE ${putText} ${putName} TYPED: ${sentence(asked[0])}`);
            purse[who][putKey] -= amount;
            paidIn(who, putToken, amount);
            await did(who, "toMargin", { market: MM, token: theirs(putToken), amount: String(amount) });
            const now = play().of(who);
            const coll = await shows(p, `${N}'s margin balance in the form's head after the transfer`, async () => (await head(x)).coll, inHead(now.held));
            hold(p, (await head(x)).label === "Margin balance", `(3) THE HEAD OF AN ACCOUNT THAT OWES NOTHING SAYS "${(await head(x)).label}", not "Margin balance"`);
            const table = await balances(p, x, who, `after ${N}'s transfer to Margin`);
            return `the dialog: "${says.slice(0, 200)}" (it proposed ${proposed === String(SILVER) ? "argent" : "aurum"}); the wallet: ${sentence(asked[0])}; THE WALLET'S QUESTIONS: ${read ? "1 to let the exchange read (once a person), " : ""}${asked.length} for the transfer; the head: Margin balance ${coll}; ${table}; ${tally(p, pushes)}`;
        });
        if (stopHere(`${who}-in`)) throw stopped();

        // ------------------------------------------------------------ 7: a reload in the middle of 3, and Back
        await step(p, `7 in the middle of 3, ${N} goes from Open orders to Balances and loads the window again: the same market, Margin, tab and figures; Back is Open orders, Forward is Balances again`, () => reloads("in the middle of 3", ["orders", "balances"], async () => (await x.rows()).map((r) => `${r.token}: ${r.available} / ${r.margin}`).join(", ")), { fatal: false });
        await atMargin();

        // ------------------------------------------------------------ 3: the margin order, under the 1.25x rule
        const order = (units) => ({ market: MM, mode: 1, side: 0, amount: String(units), worstPrice: { quote: String(Math.round(Number(plan.worst) * SCALE)), base: "1" }, atLeast: "0" });
        await step(p, `3 ${N} buys ${plan.buy} aurum at the market on margin, no worse than ${plan.worst}: before the press the form says what is borrowed, at what rate, what is owed after, the level after and the forced-cover price; after it the head and the position say them`, async () => {
            p.markPrompts();
            const pushes = p.pushes.length;
            await x.order({ side: "BUY", kind: "market", amount: plan.buy, worst: plan.worst });
            // WHAT THE ORDER WOULD DO: the model's answer to it now.
            const would = play([{ sender: who, action: "take", args: order(gold(plan.buy)) }]);
            check(would.answer.refused === null, `the walk's own order is refused by the model: ${would.answer.refused}`);
            const after = would.of(who).owes, result = would.answer.result; // prettier-ignore
            const before = {
                borrows: await shows(p, `${N}'s order: Borrows`, () => x.text("#borrows [data-owed]"), `${reads(result.borrowed, PQ)} ${called[1]}`),
                rate: await shows(p, `${N}'s order: the rate of what it borrows`, () => x.text("#borrows [data-apr]"), `@ ${pct(after.ratePpm)} APR`),
                owed: await shows(p, `${N}'s order: Owed after`, () => x.text("#owedafter [data-owed]"), `≈ ${reads(after.amount, PQ)} ${called[1]}`),
                level: await shows(p, `${N}'s order: Margin level after`, () => x.text("#mafter b"), times(after.levelBefore)),
                liq: await shows(p, `${N}'s order: Liq. price`, () => x.text("#mliq"), `≈ ${priced(after.at, d)}`),
                avg: await shows(p, `${N}'s order: Avg. price`, () => x.text("#avg"), priced(result, d)),
            };
            // (what the order pays and its fee are written to the last unit)
            const pays = await x.text("#est"), fee = await x.text("#fee"); // prettier-ignore
            hold(p, /^≈ [\d,.]+ /.test(pays) && atoms(pays.split(" ")[1], PQ) === BigInt(result.quote) + BigInt(result.fee), `(6) ${N}'s order: You pay "${pays}"; the model's order pays ${BigInt(result.quote) + BigInt(result.fee)} atoms of argent (${result.quote} and the fee)`);
            hold(p, atoms(fee.split(" ")[0], PQ) === BigInt(result.fee), `(6) ${N}'s order: the fee "${fee}"; the model's is ${result.fee} atoms of argent`);
            const lines = await x.text("#mlines");
            const button = x.scope.locator("#go");
            hold(p, !(await button.isDisabled()) && /^Buy /.test(await x.text("#go")), `(3) THE BUTTON IS OFF for an order the rule lets through (level after ${times(after.levelBefore)}): it says "${await x.text("#go")}"`);
            await shot(p, p.page, "3-form-before-the-order");
            await x.send("#go", "the form's button");
            await x.toast("Bought");
            const toast = await x.text("#toast");
            const answer = await did(who, "take", order(gold(plan.buy)));
            hold(p, tight(toast).includes(tight(`Bought ${reads(answer.result.base, PB)} ${called[0]}`)), `(6) THE PAGE SAID "${toast}"; the model's purchase is ${answer.result.base} atoms of aurum`);
            hold(p, p.pushes.length - pushes === 1, `(3) ${p.pushes.length - pushes} TRANSACTIONS left the page for the one order`);
            return `the form's lines: "${lines}"; held: Borrows ${before.borrows} ${before.rate}, Owed after ${before.owed}, Margin level after ${before.level}, Liq. price ${before.liq}, Avg. price ${before.avg}, You pay ${pays}, fee ${fee}; the page: "${toast}"; the model: ${JSON.stringify(answer.result)}; the wallet was not asked; ${tally(p, pushes)}`;
        });
        /** THE POSITION AND THE HEAD ARE THE MODEL'S: what is owed, the rate, the collateral, the level, the forced-cover price. */
        const stands = async (when, picture) => {
            const m = play(), now = m.of(who), o = now.owes; // prettier-ignore
            check(o, `the model has no loan of ${N}'s ${when}`);
            const said = {};
            said.owed = await shows(p, `${N}'s head ${when}: Borrowed`, async () => (await head(x)).owed, `${reads(o.amount, PQ)} ${called[1]}`);
            said.apr = await shows(p, `${N}'s head ${when}: the loan's rate`, async () => (await head(x)).apr, `@ ${pct(o.ratePpm)} APR`);
            hold(p, /^@ \d+\.\d\d% APR$/.test(said.apr), `(3) THE LOAN LINE DOES NOT READ "@ x% APR": "${said.owed} ${said.apr}"`);
            said.coll = await shows(p, `${N}'s head ${when}: Collateral`, async () => `${(await head(x)).label} ${(await head(x)).coll}`, `Collateral ${inHead(now.held)}`);
            said.level = await shows(p, `${N}'s head ${when}: Margin level`, async () => (await head(x)).level, times(o.level));
            said.liq = await shows(p, `${N}'s head ${when}: Liq. price`, async () => (await head(x)).liq, `≈ ${priced(o.at, d)}`);
            await x.atab("positions");
            const row = `#positions [data-pos="${M}"]`;
            const pool = m.vector.final.queries.map((q) => q.answer?.public?.market?.pool).find((q) => q?.base);
            const pos = {
                way: await shows(p, `${N}'s position ${when}: its way and size`, async () => `${await x.text(`${row} [data-dir]`)} ${await x.text(`${row} [data-size]`)}`, `Long ${exact(o.collateral, PB)} ${called[0]}`),
                owed: await shows(p, `${N}'s position ${when}: Borrowed`, async () => `${await x.text(`${row} [data-borrowed] [data-owed]`)} ${await x.text(`${row} [data-borrowed] [data-apr]`)}`, `${reads(o.amount, PQ)} ${called[1]} @ ${pct(o.ratePpm)} APR`),
                coll: await shows(p, `${N}'s position ${when}: Collateral`, () => x.text(`${row} [data-coll]`), held(now.held)),
                level: await shows(p, `${N}'s position ${when}: Margin level`, () => x.text(`${row} .plevel .lvl b`), times(o.level)),
                liq: await shows(p, `${N}'s position ${when}: Liq. price`, () => x.text(`${row} [data-liq]`), `≈ ${priced(o.at, d)}`),
                drift: await shows(p, `${N}'s position ${when}: the Liq. price a day on`, () => x.text(`${row} [data-drift]`), `≈ ${priced(o.inADay, d)} after a day's interest`),
                entry: await shows(p, `${N}'s position ${when}: Entry price`, () => x.text(`${row} [data-entry]`), priced({ quote: o.principal, base: o.cost }, d)),
                price: pool ? await shows(p, `${N}'s position ${when}: Price (the pool's)`, async () => (await x.scope.locator(`${row} .pgrid .stat`).evaluateAll((all) => all.map((s) => [s.querySelector("small")?.textContent, s.querySelector("b")?.textContent]).find(([name]) => name === "Price")?.[1])) ?? "", priced(pool, d)) : "(the model's pool was not read)",
            };
            if (picture) await shot(p, p.page, picture);
            const table = await balances(p, x, who, when);
            return `the head: Borrowed ${said.owed} ${said.apr}, ${said.coll}, Margin level ${said.level}, Liq. price ${said.liq}; the position: ${pos.way}, Borrowed ${pos.owed}, Collateral ${pos.coll}, Margin level ${pos.level}, Liq. price ${pos.liq} (${pos.drift}), Entry price ${pos.entry}, Price ${pos.price}; ${table}; the model: owes ${o.amount} atoms of argent at ${o.ratePpm} ppm a year (${o.interestDay} atoms a day), level ${o.level}, held ${now.held.join(" and ")}`;
        };
        await step(p, `3 what ${N} owes, the collateral, the interest, the margin level and the forced-cover price, in the head and in the position: the model's`, () => stands("after the order", "3-position-after-the-order"));
        if (stopHere(`${who}-order`)) throw stopped();

        // ------------------------------------------------------------ 4: an order the rule refuses
        await step(p, `4 ${N} types a purchase of ${plan.refused} aurum more, which the 1.25x rule refuses: the button is off before any press and says why; nothing is sent; the most the page offers is the most the model lets through`, async () => {
            const pushes = p.pushes.length;
            await x.order({ side: "BUY", kind: "market", amount: plan.refused, worst: plan.worst });
            const would = play([{ sender: who, action: "take", args: order(gold(plan.refused)) }]);
            check(would.answer.refused !== null, `the walk's own "refused" order is taken by the model: ${JSON.stringify(would.answer.result)}`);
            const button = x.scope.locator("#go");
            // (while the page asks whether the order would pass, the button is off and says "Checking the order": a person
            // waits for what it says after that)
            await until("the button says why", async () => (await button.isDisabled()) && !/^(Buy |Sell |Checking the order$)/.test(await x.text("#go")), 20000).catch(() => {});
            const off = await button.isDisabled(), why = await x.text("#go"), under = await x.text("#msg"); // prettier-ignore
            hold(p, off, `(4) THE BUTTON IS ON FOR AN ORDER THE RULE REFUSES (the model: "${would.answer.refused}"): it says "${why}"; a press would be refused afterwards`);
            // THE REASON IS THE BUTTON'S OWN WORDS: how much more collateral the order needs. The figure is written with
            // four digits, to the nearest: with a thousandth more than it says put in, the model takes the order; with a
            // thousandth less, it refuses it.
            const needs = new RegExp(`^([\\d,.]+) (${called[0]}|${called[1]}) more collateral needed$`).exec(why);
            hold(p, !!needs, `(4) THE BUTTON DOES NOT SAY WHY (how much more collateral the order needs): it says "${why}", and the line under it "${under}"`);
            let figure = "";
            if (needs) {
                const [token, places] = needs[2] === called[0] ? [1, PB] : [2, PQ];
                const said = atoms(needs[1], places), with_ = (amount) => play([{ sender: who, action: "toMargin", args: { market: MM, token, amount: String(amount) } }, { sender: who, action: "take", args: order(gold(plan.refused)) }], [{ account: who, token, spot: String(amount) }]).answer.refused; // prettier-ignore
                const [less, more] = [with_((said * 999n) / 1000n), with_((said * 1001n) / 1000n)];
                hold(p, less !== null && more === null, `(6) THE BUTTON SAYS "${why}"; the model ${less === null ? "takes the order with a thousandth LESS than that put in" : `refuses the order with a thousandth MORE than that put in ("${more}")`}`);
                figure = `; with ${needs[1]} ${needs[2]} less a thousandth put in the model refuses the order, with a thousandth more it takes it`;
            }
            const offer = await x.text("#offers");
            // (the picture is of the form with its reason: the page's word of the order before, which it takes away
            // itself, would stand over the button on a narrow page)
            await until("the page's last word has gone", async () => (await x.count("#toast")) === 0, 15000);
            await shot(p, p.page, "4-refused-order");
            // THE MOST THE PAGE OFFERS: a press fills the amount with it; the model takes that order, and refuses one unit more.
            let most = "(no offer)";
            if (await x.count("#o-most")) {
                const borrows = await x.text("#o-borrows");
                await x.press("#o-most", "the offer: Max");
                const filled = await until("the amount is filled", async () => ((await x.value("#amount")) !== plan.refused ? x.value("#amount") : undefined), 10000).catch(() => x.value("#amount"));
                const at = gold(filled), passes = play([{ sender: who, action: "take", args: order(at) }]), over = play([{ sender: who, action: "take", args: order(at + 1n) }]); // prettier-ignore
                hold(p, passes.answer.refused === null, `(4) THE MOST THE PAGE OFFERS (${filled} aurum) IS REFUSED BY THE MODEL: ${passes.answer.refused}`);
                hold(p, over.answer.refused !== null, `(4) THE PAGE'S MOST (${filled} aurum) IS NOT THE MOST: the model takes one unit more`);
                if (passes.answer.refused === null) hold(p, tight(borrows) === tight(`borrows ${reads(passes.answer.result.borrowed, PQ)} ${called[1]}`), `(6) THE OFFER SAYS "${borrows}"; the model's order of ${filled} aurum borrows ${passes.answer.result.borrowed} atoms of argent`);
                await until("the button is on for the most", async () => !(await button.isDisabled()) && /^Buy /.test(await x.text("#go")), 20000).catch(async () => hold(p, false, `(4) WITH THE MOST FILLED IN (${filled}) THE BUTTON IS STILL OFF: "${await x.text("#go")}"`));
                most = `"${offer}": pressed, the amount is ${filled}, which the model takes (level after ${times(passes.of(who).owes.levelBefore)}) and one unit more it refuses ("${over.answer.refused}")`;
            } else hold(p, false, `(4) NOTHING IS OFFERED beside the refusal: "${offer}"`);
            await x.type("#amount", "", "the form: the amount, emptied");
            hold(p, p.pushes.length === pushes, `(4) ${p.pushes.length - pushes} TRANSACTIONS left the page for an order that was never pressed`);
            return `the model refuses it: "${would.answer.refused}"; THE BUTTON, off: "${why}"${figure}; under it: "${under}"; the offer: ${most}; transactions: ${p.pushes.length - pushes}`;
        });
        // ------------------------------------------------------------ 4: Max and the parts of it, worked out at the press
        /** A press of the row under Amount (25, 50, 75; 100: Max) over an empty amount: what it fills in ("": nothing). */
        const part = async (pct) => {
            const name = pct === 100 ? "Max" : `${pct}%`;
            await x.type("#amount", "", "the form: the amount, emptied");
            await x.press(`#form .pct [data-pct="${pct}"]`, `the form: ${name}`);
            return until(`${name} fills the amount`, async () => (await x.value("#amount")) || undefined, 15000).catch(() => "");
        };
        /**
         * A FIGURE THE ROW FILLED IN GOES TO THE CHAIN, as the run's last act: called after the last person's last step,
         * because an order of a part of the most borrows (a sale sells more than is held), and the loan it opens stands
         * when the walk ends; nothing of the walk comes after it. 10 aurum go from the wallet to Margin again, 50% is
         * pressed over an empty amount of a sale at the market, and what it fills in is sold.
         */
        sells[who] = () =>
            step(p, `4 at the end, ${N} moves 10 aurum from the wallet to Margin again, presses 50% over an empty amount of a sale at the market, no worse than ${FLOOR}, and sells what it fills in: the chain takes the order; Balances are the model's`, async () => {
                p.markPrompts();
                const pushes = p.pushes.length;
                const put = gold("10");
                await x.section("order");
                await dialog(() => x.press("#form #mmove", "the form: Transfer"), "the form's Transfer");
                hold(p, (await places2()) === "WALLET to MARGIN", `(3) THE DIALOG, OPENED FOR AN EMPTY MARGIN ACCOUNT, IS NOT FROM THE WALLET TO MARGIN: ${await places2()}`);
                if ((await x.scope.locator('#mv-token button[aria-pressed="true"]').getAttribute("data-v")) !== String(GOLD)) await x.press(`#mv-token [data-v="${GOLD}"]`, "the dialog: aurum");
                await x.type("#mv-amt", "10", "the dialog: the amount");
                const asked = await transferred(1, "the transfer of 10 aurum from the wallet to Margin");
                hold(p, moved(asked[0], "aurum", PB) === put, `(3) THE WALLET'S PAGE DID NOT SAY THE 10 aurum TYPED: ${sentence(asked[0])}`);
                purse[who].gold -= put;
                paidIn(who, GOLD, put);
                await did(who, "toMargin", { market: MM, token: theirs(GOLD), amount: String(put) });
                const before = p.pushes.length;
                const sale = (units) => ({ market: MM, mode: 1, side: 1, amount: String(units), worstPrice: { quote: String(Math.round(Number(FLOOR) * SCALE)), base: "1" }, atLeast: "0" });
                await x.order({ side: "SELL", kind: "market", amount: "", worst: FLOOR });
                const half = await part(50);
                check(half !== "", `50% fills in nothing for a sale while ${N} holds ${play().of(who).held[0]} atoms of aurum in Margin: the form says "${await x.text("#msg")}"`);
                const would = play([{ sender: who, action: "take", args: sale(gold(half)) }]);
                hold(p, would.answer.refused === null, `(4) 50% FILLS IN ${half} aurum, WHICH THE MODEL REFUSES TO SELL: ${would.answer.refused}`);
                await x.send("#go", "the form's button");
                await x.toast("Sold");
                const toast = await x.text("#toast");
                const answer = await did(who, "take", sale(gold(half)));
                // (the page writes the amount of a done order to its last unit)
                hold(p, tight(toast).includes(tight(`Sold ${exact(answer.result.base, PB)} ${called[0]}`)), `(6) THE PAGE SAID "${toast}"; the model's sale is ${answer.result.base} atoms of aurum`);
                hold(p, p.pushes.length - before === 1, `(4) ${p.pushes.length - before} TRANSACTIONS left the page for the one sale`);
                await x.atab("balances");
                return `10 aurum into Margin (the wallet: ${sentence(asked[0])}); 50% fills in ${half}; the page: "${toast}"; the model: ${JSON.stringify(answer.result)}; ${await balances(p, x, who, "after the sale of the half")}; ${tally(p, pushes)}`;
            }, { fatal: false });
        await step(p, `4 ${N} presses 25%, 50%, 75% and Max over an empty amount of a purchase at the market, no worse than ${plan.worst}: each fills in a figure the model takes, Max the most it takes (one unit more it refuses); nothing is sent`, async () => {
            const pushes = p.pushes.length;
            await x.order({ side: "BUY", kind: "market", amount: "", worst: plan.worst });
            const said = [], filled = {}; // prettier-ignore
            for (const pct of [25, 50, 75, 100]) {
                const name = pct === 100 ? "Max" : `${pct}%`;
                filled[pct] = await part(pct);
                if (!filled[pct]) {
                    hold(p, false, `(4) ${name.toUpperCase()} FILLS IN NOTHING while a purchase can be had: the form says "${await x.text("#msg")}"`);
                    continue;
                }
                const passes = play([{ sender: who, action: "take", args: order(gold(filled[pct])) }]);
                hold(p, passes.answer.refused === null, `(4) ${name.toUpperCase()} FILLS IN ${filled[pct]} aurum, WHICH THE MODEL REFUSES: ${passes.answer.refused}`);
                said.push(`${name} fills in ${filled[pct]}`);
            }
            if (filled[100]) {
                const most = gold(filled[100]), over = play([{ sender: who, action: "take", args: order(most + 1n) }]); // prettier-ignore
                hold(p, over.answer.refused !== null, `(4) MAX (${filled[100]} aurum) IS NOT THE MOST: the model takes one unit more`);
                // (each press asks anew, and interest runs between two presses: a part may be a unit or two off the part of the Max pressed last)
                const slack = most / 10000n > 2n ? most / 10000n : 2n;
                for (const pct of [25, 50, 75]) {
                    if (!filled[pct]) continue;
                    const want = (most * BigInt(pct)) / 100n, got = gold(filled[pct]); // prettier-ignore
                    hold(p, (got > want ? got - want : want - got) <= slack, `(4) ${pct}% FILLS IN ${filled[pct]} aurum; ${pct}% of the most (${filled[100]}) is ${exact(want, PB)}`);
                }
                const button = x.scope.locator("#go");
                await until("the button is on for Max", async () => !(await button.isDisabled()) && /^Buy /.test(await x.text("#go")), 20000).catch(async () => hold(p, false, `(4) WITH MAX FILLED IN (${filled[100]}) THE BUTTON IS OFF: "${await x.text("#go")}"`));
                said.push(`all four the model takes; one unit more than Max it refuses ("${over.answer.refused}")`);
            }
            await shot(p, p.page, "4-max-filled-in");
            await x.type("#amount", "", "the form: the amount, emptied");
            hold(p, p.pushes.length === pushes, `(4) ${p.pushes.length - pushes} TRANSACTIONS left the page for presses that only fill in an amount`);
            return `${said.join("; ")}; transactions: ${p.pushes.length - pushes}`;
        });
        if (stopHere(`${who}-refused`)) throw stopped();

        // ------------------------------------------------------------ 2, again: what LENDER's page says while a loan stands
        if (who === WHO[0]) {
            await step(lender, `2 while ${N}'s loan stands: what the page says to LENDER, who is in the pool that lent it`, async () => {
                const xls = xl.x;
                const says = await poolSays(xls);
                const o = play().of(who).owes;
                hold(lender, tight(says.rates).includes(tight(`${pct(o.ratePpm)} ${called[1]}`)), `(6) THE POOL CHART'S RATE OF ARGENT: "${says.rates}"; the model's rate of the argent lent is ${o.ratePpm} ppm a year (${pct(o.ratePpm)})`);
                const lent = await lentSays(lender, xls, o, true, "2-lender-pool-tab-while-a-loan-stands");
                return `${lent}; THE POOL CHART'S LINE OF RATES: "${says.rates}"; the model: ${o.amount} atoms of argent are owed to this pool now, at ${pct(o.ratePpm)} a year, ${o.interestDay} atoms a day; THE POOL TAB SAYS: ${(await poolSays(xls)).tab.join(" | ")}`;
            }, { fatal: false });
        }

        await step(p, `2 ${N}, who holds no share, opens the Pool tab while the loan stands: what the pool lends now, what part of the pool that is, at what rate, and what it pays the pool a day`, async () => {
            const said = await lentSays(p, x, play().of(who).owes, false, "2-pool-tab-while-a-loan-stands");
            await x.atab("positions");
            return said;
        }, { fatal: false });

        // ------------------------------------------------------------ 5: pays back, part and then all
        const open = plan.by === "position"
            ? async () => { await x.atab("positions"); await dialog(() => x.press(`#positions [data-add="${M}"]`, "the position: Add collateral"), "the position's Add collateral"); }
            : async () => { await x.section("order"); await dialog(() => x.press("#form #mmove", "the form: Transfer"), "the form's Transfer"); }; // prettier-ignore
        const pays = async (text, all) => {
            p.markPrompts();
            const pushes = p.pushes.length;
            await open();
            hold(p, (await places2()) === "WALLET to MARGIN", `(5) THE DIALOG IS NOT FROM THE WALLET TO MARGIN: ${await places2()}`);
            const token = await x.scope.locator('#mv-token button[aria-pressed="true"]').getAttribute("data-v");
            if (token !== String(SILVER)) await x.press(`#mv-token [data-v="${SILVER}"]`, "the dialog: argent");
            await walletShown("silver", PQ);
            await x.type("#mv-amt", text, "the dialog: the amount");
            const amount = silver(text), args = { market: MM, token: 2, amount: String(amount) }; // prettier-ignore
            const would = play([{ sender: who, action: "toMargin", args }], [{ account: who, token: 2, spot: String(amount) }]);
            check(would.answer.refused === null, `the model refuses the walk's own payment: ${would.answer.refused}`);
            const repaid = would.answer.transfers.find((t) => t.memo === "Margin repayment")?.amount ?? "0", after = would.of(who).owes; // prettier-ignore
            const said = { repays: await shows(p, `${N}'s payment of ${text}: Repays`, () => x.text("#mv-repays"), `≈ ${reads(repaid, PQ)} ${called[1]} of your loan`) };
            if (all) hold(p, after === null && (await x.count("#mv-owed")) === 0, `(5) A PAYMENT OF ALL THAT IS OWED STILL SAYS "Owed after ${await x.text("#mv-owed")}" (the model: ${after ? `${after.amount} atoms owed after` : "nothing owed after"})`);
            else {
                said.owed = await shows(p, `${N}'s payment of ${text}: Owed after`, () => x.text("#mv-owed"), `≈ ${reads(after.amount, PQ)} ${called[1]}`);
                said.level = await shows(p, `${N}'s payment of ${text}: Margin level after`, () => x.text("#mv-after b"), times(after.levelBefore));
            }
            const says = words(await x.scope.locator("#dlg").innerText());
            if (!all) await shot(p, p.page, "5-transfer-from-the-wallet-says-what-it-repays");
            const asked = await transferred(1, `the payment of ${text} argent from the wallet`);
            hold(p, moved(asked[0], "argent", PQ) === amount, `(5) THE WALLET'S PAGE DID NOT SAY THE ${text} argent TYPED: ${sentence(asked[0])}`);
            purse[who].silver -= amount;
            paidIn(who, SILVER, amount);
            const answer = await did(who, "toMargin", args);
            return `the dialog: "${says.slice(0, 220)}"; held: Repays ${said.repays}${all ? ", and no Owed after" : `, Owed after ${said.owed}, Margin level after ${said.level}`}; the wallet: ${sentence(asked[0])}; THE WALLET'S QUESTIONS: ${asked.length}; the model repaid ${answer.transfers.find((t) => t.memo === "Margin repayment")?.amount ?? "0"} atoms of argent; ${tally(p, pushes)}`;
        };
        await step(p, `5 ${N} pays back part: ${plan.part} argent from the wallet to Margin, by ${plan.by === "position" ? "the position's Add collateral" : "the form's Transfer"} (the one dialog): it says what is repaid and what is owed after; the wallet is asked ONCE`, () => pays(plan.part, false));
        await step(p, `5 the position and Balances after the part payment: the model's`, () => stands("after paying back part", "5-position-after-paying-back-part"));
        if (stopHere(`${who}-part`)) throw stopped();

        // ------------------------------------------------------------ 7: a reload in the middle of 5, and Back
        await step(p, `7 in the middle of 5, ${N} goes from Balances to Positions and loads the window again: the same position; Back is Balances, Forward is Positions again`, () => reloads("in the middle of 5", ["balances", "positions"], async () => `${await x.text(`#positions [data-pos="${M}"] [data-borrowed]`)} | ${await x.text(`#positions [data-pos="${M}"] [data-coll]`)} | ${await x.text(`#positions [data-pos="${M}"] [data-liq]`)}`), { fatal: false });
        await atMargin();

        await step(p, `5 ${N} pays back all: ${plan.all} argent, more than is owed: the dialog says what is repaid and no longer what is owed after; the wallet is asked ONCE`, () => pays(plan.all, true));
        await step(p, `5 nothing is owed: no position, the head says Margin balance again with what is left, and Balances are the model's`, async () => {
            const now = play().of(who);
            check(now.owes === null, `the model still has a loan of ${N}'s: ${JSON.stringify(now.owes)}`);
            await x.atab("positions");
            const none = await until("no open position", async () => ((await x.count("#positions")) === 0 ? x.text("#nopos") : undefined), 20000).catch(() => "");
            hold(p, none === "No open position", `(5) WITH ALL PAID BACK THE POSITIONS TAB STILL SHOWS A POSITION: "${await x.text("#positions")}"`);
            await shot(p, p.page, "5-after-paying-back-all");
            const coll = await shows(p, `${N}'s head after paying back all`, async () => `${(await head(x)).label} ${(await head(x)).coll}`, `Margin balance ${inHead(now.held)}`);
            const h = await head(x);
            hold(p, h.owed === "" && h.level === "" && h.liq === "", `(5) WITH NOTHING OWED THE HEAD STILL SAYS a loan: Borrowed "${h.owed}", level "${h.level}", Liq. price "${h.liq}"`);
            await shot(p, p.page, "5-form-after-paying-back-all");
            return `Positions: "${none}"; the head: ${coll}; ${await balances(p, x, who, "after paying back all")}`;
        });
        if (stopHere(`${who}-all`)) throw stopped();

        // ------------------------------------------------------------ 5: everything back to the wallet, to the last unit
        // OUT OF MARGIN TO THE WALLET is ONE transaction of the person's: the exchange moves the amount from the margin
        // account to the exchange balance (the model's toSpot: what a loan needs cannot leave), and the person's own
        // transfer takes it from there into their balance. The wallet asks its ONE question for it ("Take ... out of
        // your account at @ex into your balance"), and it is in the wallet's balance at once: nothing waits there.
        const takes = (said, name, places) => {
            const m = new RegExp(`Take ([\\d.,]+) prod\\.${name} out of your account at @ex into your balance`).exec(said ?? "");
            return m ? atoms(m[1], places) : null;
        };
        const asksToTake = (said) => `"${(said ?? "").slice(Math.max(0, (said ?? "").indexOf("Take")), Math.max(0, (said ?? "").indexOf("Take")) + 100)}"`;
        /** The Transfer dialog, turned round: From Margin, To the wallet, the token chosen. */
        const outDialog = async (token, name) => {
            await x.section("order");
            await dialog(() => x.press("#form #mmove", "the form: Transfer"), "the form's Transfer");
            await x.press("#mv-swap", "the dialog: Swap From and To");
            await until("From is Margin", async () => (await x.scope.locator("#dlg #mv").getAttribute("data-from")) === "MARGIN");
            if ((await x.scope.locator("#dlg #mv").getAttribute("data-to")) !== "WALLET") await x.press('#mv-place [data-v="WALLET"]', "the dialog: To, Wallet");
            await until("To is the wallet", async () => (await x.scope.locator("#dlg #mv").getAttribute("data-to")) === "WALLET");
            if ((await x.scope.locator('#mv-token button[aria-pressed="true"]').getAttribute("data-v")) !== String(token)) await x.press(`#mv-token [data-v="${token}"]`, `the dialog: ${name}`);
        };
        /** What the wallet's own page says it holds of the two tokens, and what its Activity says is waiting (the words; "" where nothing waits). */
        const walletSays = async () => {
            const has = [await inWallet(p, GOLD), await inWallet(p, SILVER)];
            const frame = await openApp(p, "tokens");
            await press(p, p.page, frame, frame.locator('[data-testid="tabbar"]').getByRole("link", { name: "Activity", exact: true }).first(), "the wallet: Activity");
            await frame.locator("main").waitFor({ timeout: T });
            await until("the wallet's Activity is drawn", async () => words(await frame.locator("main").innerText()).length > 0, 15000).catch(() => {});
            const waiting = frame.locator('main [data-testid="waiting-for-you"]');
            const waits = (await waiting.count()) ? words(await waiting.first().innerText()) : "";
            x.scope = await openApp(p, "ex");
            await x.scope.locator("#strip #pair").waitFor({ timeout: T });
            return { has, waits };
        };
        await step(p, `5 ${N} asks to move 1 aurum from Margin to the wallet and says NO to the wallet's question: nothing has moved (it is still in Margin, none of it in the exchange balance), and nothing was sent`, async () => {
            p.markPrompts();
            const pushes = p.pushes.length;
            await outDialog(GOLD, "aurum");
            await x.type("#mv-amt", "1", "the dialog: the amount");
            await x.send("#dlg #ok", "the dialog: Transfer");
            // (the wallet's question; or, where the wallet is never asked, the exchange's own word that it is done)
            const first = await until("the wallet's question, or the exchange's word of the transfer", async () => (walletAsk(p.page) ? "asked" : /Transferred/.test(await x.text("#toast").catch(() => "")) ? "done" : undefined), 60000);
            if (first !== "asked") {
                hold(p, false, `(5) THE WALLET WAS NOT ASKED for a transfer out of Margin to the wallet: the exchange says "Transferred", and no question of the wallet's came`);
                return `the wallet was not asked; ${await balances(p, x, who, "after a transfer to the wallet that the wallet was not asked about")}`;
            }
            await namedByHome(p.page);
            await until("the wallet's question is drawn", async () => (await walletAsk(p.page)?.getByRole("button", { name: /^Decline$/ }).first().isVisible().catch(() => false)) || undefined, 30000).catch(() => {});
            await shot(p, p.page, "5-the-wallets-one-question-margin-to-wallet");
            const said = await answerWallet(p, p.page, /^Decline$/, "the wallet's page: Decline");
            hold(p, takes(said, "aurum", PB) === gold("1"), `(5) THE WALLET'S PAGE DID NOT ASK TO TAKE THE 1 aurum TYPED OUT OF THE ACCOUNT AT THE EXCHANGE: ${asksToTake(said)}`);
            await until("the wallet's page has gone", async () => !walletAsk(p.page), 30000);
            // (what the exchange's page says of a No: its dialog's line, or its toast)
            const says = await until("the exchange's page says the No", async () => [await x.text("#dmsg").catch(() => ""), await x.text("#toast").catch(() => "")].filter(Boolean).join(" | ") || undefined, 15000).catch(() => "(nothing)");
            hold(p, !/Transferred/.test(says), `(5) AFTER A NO TO THE WALLET'S QUESTION THE EXCHANGE SAYS "${says}"`);
            if (await x.count("#dlg")) await x.press("#dlg .foot .ghost", "the dialog: Cancel");
            await until("the dialog has gone", async () => (await x.count("#dlg")) === 0, 15000);
            hold(p, p.pushes.length === pushes, `(5) ${p.pushes.length - pushes} TRANSACTIONS LEFT THE PAGE for a transfer the person said no to`);
            // NOTHING HAS MOVED: the model was given no step, and the page's Balances are still its figures.
            const table = await balances(p, x, who, "after a No to the wallet's question (nothing may have moved)");
            return `the wallet asked ${asksToTake(said)}: Decline; the exchange then says "${says}"; ${table}; transactions: ${p.pushes.length - pushes}`;
        });
        await step(p, `5 ${N} moves everything out of Margin to the wallet with the Transfer dialog, each token with Max: the last unit leaves; the wallet asks ONE question for each transfer; Balances are the model's`, async () => {
            p.markPrompts();
            const pushes = p.pushes.length;
            const said = [];
            for (const [token, key, places, name, at] of [[GOLD, "gold", PB, "aurum", 0], [SILVER, "silver", PQ, "argent", 1]]) {
                const has = BigInt(play().of(who).held[at]);
                if (has === 0n) continue;
                await outDialog(token, name);
                const most = await shows(p, `${N}'s dialog, Margin to the wallet: Available of ${name}`, () => x.text("#mv-avail"), exact(has, places));
                await x.press("#mv-max", "the dialog: Max");
                const filled = await until("Max fills the amount", async () => (await x.value("#mv-amt")) || undefined, 10000).catch(() => "");
                hold(p, atoms(filled, places) === has, `(5) MAX DOES NOT FILL IN ALL THAT IS THERE, TO THE LAST UNIT: the amount is "${filled}"; the margin account holds ${has} atoms of ${name}`);
                const sentBefore = p.pushes.length;
                const asked = await transferred(1, `the transfer of ${name} from Margin to the wallet`);
                const out = atoms(filled, places);
                hold(p, takes(asked[0], name, places) === out, `(5) THE WALLET'S PAGE DID NOT ASK TO TAKE THE ${filled} ${name} OUT OF THE ACCOUNT AT THE EXCHANGE: ${asksToTake(asked[0])}`);
                hold(p, p.pushes.length - sentBefore === 1, `(5) ${p.pushes.length - sentBefore} TRANSACTIONS left the page for the one transfer of ${name} to the wallet`);
                // THE MODEL: the exchange's part is its toSpot; the person's own transfer out of the exchange balance is
                // the wallet's, and no step of the model's: it is taken off the model's figure of that balance.
                const answer = await did(who, "toSpot", { market: MM, token: theirs(token), amount: String(out) });
                taken[who][key] += out;
                purse[who][key] += out;
                // THE TRANSFERS OF THE ONE TRANSACTION, counted in what the node answered to it, beside the model's.
                const made = (p.pushes.at(-1)?.text.match(/"method"\s*:\s*"(transfer|credit|debit)"/g) ?? []).length;
                said.push(`${name}: Available "${most}", Max fills "${filled}", the wallet's questions: ${asked.length} (${asksToTake(asked[0])}); the model's toSpot makes ${answer.transfers.length} transfer${answer.transfers.length === 1 ? "" : "s"}, the transaction on the chain ${made || "(not read)"} (the person's own transfer into their balance is the one more)`);
                if (made && made !== answer.transfers.length + 1) note(p.tag, `THE TRANSFERS OF MARGIN TO THE WALLET (${name}): the chain's transaction made ${made}; the model's toSpot makes ${answer.transfers.length}, and the person's own transfer is one more`);
            } // prettier-ignore
            const now = play().of(who);
            hold(p, now.held.join() === "0,0", `(5) THE MODEL STILL HAS ${now.held.join(" and ")} atoms in ${N}'s margin account after everything was moved out`);
            const table = await balances(p, x, who, "after everything was moved out of Margin");
            const h = await until("the head of the emptied account", async () => ((await head(x)).coll === inHead([0n, 0n]) ? head(x) : undefined), 30000).catch(() => head(x));
            hold(p, h.label === "Margin balance" && h.coll === inHead([0n, 0n]) && h.go === "Add funds", `(5) THE HEAD OF THE EMPTIED ACCOUNT: "${h.label}" "${h.coll}", the button "${h.go}"`);
            await shot(p, p.page, "5-everything-back-in-the-wallet");
            return `${said.join("; ")}; ${table}; the head: ${h.label} ${h.coll}, the button "${h.go}"; ${tally(p, pushes)}`;
        });
        await step(p, `4 with nothing in Margin, ${N} presses Max of a purchase at the market: the amount stays empty and the form says why; nothing is sent`, async () => {
            const pushes = p.pushes.length;
            await x.order({ side: "BUY", kind: "market", amount: "", worst: plan.worst });
            await x.press('#form .pct [data-pct="100"]', "the form: Max");
            const why = await until("the form says why", async () => (await x.text("#msg")) || undefined, 15000).catch(() => "");
            const amount = await x.value("#amount");
            const one = play([{ sender: who, action: "take", args: order(gold("1")) }]).answer.refused;
            check(one !== null, `the model takes a purchase of 1 aurum from ${N}'s empty margin account`);
            hold(p, amount === "", `(4) MAX WITH NOTHING IN MARGIN FILLS IN "${amount}" (the model refuses a purchase of 1 aurum: "${one}")`);
            hold(p, why !== "", `(4) MAX WITH NOTHING IN MARGIN FILLS IN NOTHING AND SAYS NOTHING (the model refuses a purchase of 1 aurum: "${one}")`);
            hold(p, p.pushes.length === pushes, `(4) ${p.pushes.length - pushes} TRANSACTIONS left the page for a press of Max`);
            await shot(p, p.page, "4-max-with-nothing-in-margin");
            return `the amount stays empty; the form says "${why}"; the model refuses a purchase of 1 aurum: "${one}"; transactions: ${p.pushes.length - pushes}`;
        }, { fatal: false });
        await step(p, `5 what ${N} moved to the wallet is in the wallet's own balance, to the last unit, and nothing waits there to be accepted`, async () => {
            const want = [purse[who].gold, purse[who].silver];
            const { has, waits } = await walletSays();
            hold(p, has.join() === want.join(), `(5) THE WALLET'S BALANCE IS NOT WHAT WAS SENT, LESS WHAT WAS PAID IN, PLUS WHAT CAME BACK, TO THE LAST UNIT: its own page says ${has.join(" and ")} atoms; that sum is ${want.join(" and ")}`);
            hold(p, waits === "", `(5) SOMETHING WAITS IN THE WALLET TO BE ACCEPTED after the transfers out of Margin: "${waits.slice(0, 300)}"`);
            return `the wallet's own page: ${has[0]} atoms of aurum and ${has[1]} of argent, as sent, less what was paid in, plus what came back; waiting to be accepted: ${waits ? `"${waits.slice(0, 160)}"` : "nothing"}; back at the exchange, ${await balances(p, x, who, "with everything back in the wallet")}`;
        }, { fatal: false });
        // WHAT THE PERSON DID, AS THE HISTORY SAYS IT. What moved between the wallet, the exchange balance and Margin is
        // read from the wallet's record of the person's own transfers; a loan made and a loan paid back are the
        // exchange's own lines. A transfer from the wallet to Margin is two transfers on the chain and reads as two
        // lines (Deposit, then Moved to margin); one from Margin to the wallet as two (Moved to spot, then Withdraw).
        await step(p, `8 History says what ${N} did: each transfer into Margin (${putText} ${putName}, then ${plan.part} and ${plan.all} argent) as Deposit and Moved to margin, the purchase with what it borrowed, the loan paid back in two parts that come to it and its interest, and each token out as Moved to spot and Withdraw`, async () => {
            const lines = (await historyLines(x)).reverse(); // oldest first
            hold(p, (await x.count("#acct #unread")) === 0, `(8) THE HISTORY IS NOT READ: it is marked "${await x.text("#acct .badge").catch(() => "")}"`);
            // (Under a line, on lines of their own: what it borrowed, and how much of what it paid was interest.)
            const under = await x.scope.locator("#hlines tr").evaluateAll((rows) => {
                const by = {};
                let seq = null;
                for (const row of rows) {
                    if (row.dataset.seq) seq = row.dataset.seq;
                    else if (seq) (by[seq] ??= []).push((row.innerText ?? "").replace(/\s+/g, " ").trim());
                }
                return by;
            });
            const NAMES = { ARGENT: PQ, AURUM: PB };
            const amount = (text) => {
                const m = String(text ?? "").match(/([\d,]+(?:\.\d+)?)\s+(ARGENT|AURUM)$/);
                return m ? [m[2], atoms(m[1], NAMES[m[2]])] : ["?", -1n];
            };
            const read = (l) => [l.cells[1], ...amount(l.cells[3])].join(" ");
            const kinds = (list) => ["DEPOSIT", "MOVE", "FILL", "REPAY", "WITHDRAW"].map((what) => `${list.filter((l) => l.what === what).length} ${what}`).join(", ");
            hold(p, kinds(lines) === "3 DEPOSIT, 5 MOVE, 1 FILL, 2 REPAY, 2 WITHDRAW" && lines.length === 13, `(8) THE HISTORY'S LINES ARE NOT THE THIRTEEN OF WHAT ${N} DID: ${lines.length} lines (${kinds(lines)}): ${lines.map((l) => l.cells[1]).join(", ")}`);
            // The person's own transfers, in the order they were made.
            const own = lines.filter((l) => ["DEPOSIT", "MOVE", "WITHDRAW"].includes(l.what)).map(read);
            const into = [[putName.toUpperCase(), atoms(putText, putPlaces)], ["ARGENT", silver(plan.part)], ["ARGENT", silver(plan.all)]].flatMap(([name, n]) => [`Deposit ${name} ${n}`, `Moved to margin ${name} ${n}`]);
            hold(p, own.slice(0, 6).join(" | ") === into.join(" | "), `(8) THE THREE TRANSFERS INTO MARGIN ARE NOT EACH A DEPOSIT AND A MOVE TO MARGIN OF WHAT WAS TYPED: the history says ${own.slice(0, 6).join(" | ") || "nothing"}; typed: ${into.join(" | ")}`);
            const out = own.slice(6);
            const pairs = [0, 2].map((i) => [out[i] ?? "", out[i + 1] ?? ""]);
            const paired = pairs.every(([moved, taken]) => moved.startsWith("Moved to spot ") && taken === moved.replace("Moved to spot ", "Withdraw ") && !moved.endsWith(" -1") && !moved.endsWith(" 0"));
            hold(p, out.length === 4 && paired && pairs.map(([moved]) => moved.split(" ")[3]).sort().join() === "ARGENT,AURUM", `(8) WHAT LEFT MARGIN FOR THE WALLET IS NOT, FOR EACH TOKEN, A MOVE TO SPOT AND A WITHDRAWAL OF THE SAME: ${out.join(" | ") || "nothing"}`);
            // The loan: what the purchase borrowed is what the two payments paid back, less the interest in them.
            const figureOf = (l, word) => {
                const text = (under[l.seq] ?? []).find((t) => t.startsWith(`${word} `));
                return text ? amount(text) : ["ARGENT", 0n];
            };
            const bought = lines.find((l) => l.what === "FILL");
            const borrowed = bought ? figureOf(bought, "Borrowed") : ["?", -1n];
            const paid = lines.filter((l) => l.what === "REPAY").map((l) => ({ word: l.cells[1], repaid: amount(l.cells[3]), interest: figureOf(l, "of which interest") }));
            const sum = (list) => list.reduce((n, [, a]) => n + a, 0n);
            hold(p, borrowed[0] === "ARGENT" && borrowed[1] > 0n && paid.length === 2 && paid.every((r) => r.word === "Repaid" && r.repaid[0] === "ARGENT" && r.repaid[1] > 0n) && sum(paid.map((r) => r.repaid)) === borrowed[1] + sum(paid.map((r) => r.interest)), `(8) THE TWO PAYMENTS DO NOT COME TO THE LOAN AND ITS INTEREST: borrowed ${borrowed.join(" ")}; paid back: ${paid.map((r) => `"${r.word}" ${r.repaid.join(" ")}, of which interest ${r.interest[1]}`).join("; ") || "no line"}`);
            await shot(p, p.page, "8-history");
            return `${lines.length} lines (${kinds(lines)}); into Margin: ${into.filter((_, i) => i % 2).join(", ")}; borrowed ${borrowed[1]} atoms of argent, paid back ${paid.map((r) => `${r.repaid[1]} (interest ${r.interest[1]})`).join(" and ")}; out: ${pairs.map(([moved]) => moved.replace("Moved to spot ", "")).join(", ")}`;
        }, { fatal: false });
    };
    for (const [p, who] of [[one, "one"], [two, "two"]]) if (p) await borrower(p, who); // prettier-ignore
    // (the run's last act, by the last person: what it leaves standing is in nobody's way)
    await sells[two ? "two" : "one"]?.();
} catch (e) {
    if (e?.stopped) stoppedAt = STOP;
    else {
        counts.fail += 1;
        console.log(`FAIL the walk itself: ${e?.stack ?? e}`);
    }
} finally {
    for (const p of people) if (p.outside.length) red(p.tag, `REQUESTS TO A NAME THAT IS NOT THE CHAIN'S: ${[...new Set(p.outside)].slice(0, 5).join(", ")}`);
    await closeBrowser();
    const refused = (await keeper({ cmd: "refused" }).catch(() => ({ refused: [] }))).refused ?? [];
    if (refused.length) red(`[${ENGINE}]`, `the keeper's proxy refused ${refused.length} request(s) to other names: ${refused.slice(0, 3).join(" | ")}`);
    for (const n of notes) console.log(`note ${n}`);
    if (offers.length) console.log(`note Home offered to block the exchange for asking again at once, ${offers.length} time${offers.length > 1 ? "s" : ""}, answered Not now: ${offers.join("; ")}`);
    if (scrolled.size) console.log(`note reached by scrolling the page, as a long page is: ${[...scrolled].join("; ")}`);
    for (const r of reds) console.log(`red  ${r}`);
    // (HOW THE RUN ENDS is the rule every walk that can be stopped ends by: a stopped run says it is not the whole walk, and exits 3)
    const end = verdict({ walk: "ex margin node walk", engine: ENGINE, ok: counts.ok, fail: counts.fail, reds: reds.length, seconds: ((Date.now() - from) / 1000).toFixed(0), stopped: stoppedAt });
    console.log(end.line);
    process.exitCode = end.code;
}
