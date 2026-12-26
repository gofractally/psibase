// A FORCED COVER ON A NODE, AS THE PEOPLE IT TOUCHES SEE IT: one engine a run (ENGINE=chromium|webkit), three people.
//
//   LENDER  1280 x 800, light   makes the run's market from the page and holds every share of its pool
//   ONE     1280 x 800, light   borrows: 100 argent from the wallet to Margin, then buys the most the form offers
//   TRADER  390 x 844, dark     sells aurum at the market, go after go, until some of ONE's collateral is sold for her
//
// A file of its own beside the margin walk (ex-walk-margin.mjs), on the same harness: that walk ends with a loan left
// standing and its timings are compared from run to run; this one can be walked alone on a chain that stands.
//
// HOW A COVER COMES ABOUT, AND THE RUN'S ONE SET-UP FIGURE. The exchange tests a loan against the market's AVERAGE
// price, which follows the pool's price over the market's averaging window (ten minutes as a market is made), and
// one market order moves the pool's price no further than the speed limit lets it (about 5% from that average). With
// ten minutes of window a walk would sell for most of an hour. So the run's market, AND NO OTHER, is given a window
// of ONE SECOND by the exchange's own account (`ex.setParams`, sent from the command line as `ex`, signed with the
// producer's account's key: nobody else may), said as set-up in its own step; every other figure of the market is
// the network's. A cover is made inside the next action that names the market once the average has passed the
// loan's price: here an order of TRADER's that rests far from the price and trades nothing.
//
// THE FIGURES. Everything done in the run's market is written down as a vector of the model's, each step at the
// chain's own time of it, and run through `ex-vec write` and `ex-vec owes` (as the margin walk does): how much TRADER
// sells in a go, and whether an action sent now would make a cover, are the model's answers. Nothing here works out
// a loan, a level or a price. WHAT ONE'S PAGE SAYS IS HELD AGAINST THE EXCHANGE'S OWN ANSWER, asked at that moment:
// what she owes (her units of the debt the exchange says), her collateral (`me.margin`: `keeps`) and the forced-cover
// price (`me.coverLine`); the trade list against `public.trades`; the margin level, which the
// exchange has no read of, against the model's. The page asks none of `me.coverLine`, `me.coverLineAfter` and
// `public.payable`: where its own figure differs from them the walk says the pair in a note.
//
// READS AS ONE. The exchange answers `me` to the person alone. The walk asks as ONE with the header her own browser
// sends the exchange: kept in this process's memory for the walk's length, in a place no line of the walk prints
// (no trace, recording or archive of requests is made by this harness), sent to this chain's node only, and cut out
// of whatever an answer or a failure says.
//
// NO LOSS IS EVER BOOKED: the model refuses to write a play in which a cover falls short, and the walk stops there
// with the play kept. THE HAND-OVER comes in the cover's own action here (one borrower: the action that makes the
// cover collects from her margin account at once), and the exchange says it to her alone, once: History's line is
// the plugin's, made from that word and held in memory. It is held against the model's event. Loaded again, the page
// has no line of the cover: that is an OPEN line here (open-lines.mjs).
//
// NOT WALKED: the chart's candles (the strip's figures of the day are held); a loan of aurum (a short); covers that
// wait for a hand-over (many borrowers in one action); the terminal's view.
//
//   EX_VEC=<ex-vec built from this tree>   ENGINE=chromium|webkit   node ex-walk-cover.mjs
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import https from "node:https";
import path from "node:path";
import { CA, HOST, OUT, PORT, ROOT, handOff, keeper, pushAsProducer } from "./chain-lib.mjs";
import { ENGINE, T, check, closeBrowser, counts, frameOf, freeName, homeState, note, notes, person, red, reds, scrolled, shot, signUp, step, until, words } from "./walk-lib.mjs";
import { PB, PQ, PLACES, SCALE, SETUP, addFromStore, answerWallet, atoms, ex, gold, historyLines, namedByHome, offers, own, sends, sent, silver, takeToken, tally, tokens, walletAsk } from "./ex-page.mjs"; // prettier-ignore
import { open, opens } from "./open-lines.mjs";

const EX_VEC = process.env.EX_VEC;
if (!EX_VEC || !fs.existsSync(EX_VEC)) throw new Error("EX_VEC: the model's tool, built from this tree (cargo build -p ex-model --bin ex-vec)");
handOff();
fs.mkdirSync(path.join(OUT, "walk"), { recursive: true });
/** The issue that keeps the walk's open line: a forced cover's line in History is gone once the page is loaded again. */
const HISTORY_ISSUE = 3267;

// ------------------------------------------------------------------ how the page writes a figure (as the margin walk states it)
const tight = (text) => String(text ?? "").replace(/\s/g, "");
const reads = (amount, places) => {
    const v = Number(amount) / 10 ** places;
    const d = Math.max(0, Math.min(places, v > 0 ? 3 - Math.floor(Math.log10(v)) : 0));
    const text = v.toLocaleString("en-US", { minimumFractionDigits: d, maximumFractionDigits: d });
    return text.includes(".") ? text.replace(/0+$/, "").replace(/\.$/, "") : text;
};
const exact = (amount, places) => {
    const v = BigInt(amount), unit = 10n ** BigInt(places); // prettier-ignore
    const part = places ? (v % unit).toString().padStart(places, "0").replace(/0+$/, "") : "";
    return (v / unit).toString().replace(/\B(?=(\d{3})+(?!\d))/g, ",") + (part ? "." + part : "");
};
const pct = (ppm) => `${(ppm / 1e4).toFixed(2)}%`;
const times = (ppm) => `${(Math.floor(ppm / 1e4 + 1e-6) / 100).toFixed(2)}x`;
const priced = (pair, places) => (Number(pair.quote) / Number(pair.base) / SCALE).toLocaleString("en-US", { minimumFractionDigits: places, maximumFractionDigits: places });
/**
 * A time as THE DEVICE writes it, asked of the page's own frame (the zone and the words are the device's, and a frame
 * under the dock need not have the zone the walk asked the browser for): the trade list's, with seconds; a line of
 * History's, a day and a time.
 */
const written = (x, t, options) => x.scope.evaluate(([time, how]) => new Intl.DateTimeFormat(undefined, how).format(new Date(time * 1000)), [t, options]);
const clockText = (x, t) => written(x, t, { hour: "numeric", minute: "2-digit", second: "2-digit" });
const stampText = async (x, t) => `${await written(x, t, { month: "short", day: "numeric" })}, ${await written(x, t, { hour: "numeric", minute: "2-digit" })}`;

// ------------------------------------------------------------------ the chain, asked as the admin, and as a person
const chain = async (query) => {
    const said = await keeper({ cmd: "ask", service: "ex", target: "/graphql", method: "POST", headers: { "Content-Type": "application/graphql" }, body: query });
    const answer = JSON.parse(said.text);
    check(answer.data && !answer.errors, `the exchange answered ${said.status} ${said.text.slice(0, 300)} to ${query.slice(0, 120)}`);
    return answer.data;
};
// THE HEADERS A PERSON'S OWN BROWSER SIGNS ITS READS WITH, kept here and nowhere else: not on the person (whose fields
// a failed step may print), in no file, in no line. The exchange's own reads go over the supervisor's socket, which no
// header is seen of; the browser signs its other reads of the chain's services with a header, and `askAs` asks the
// exchange with the newest of those that the exchange takes as that person's (kept then as the one). It is sent to
// this chain's node and to nothing else.
const SIGNED = new WeakMap();
const keepsHeader = (p) => {
    SIGNED.set(p, []);
    p.context.on("request", (r) => {
        let host = "";
        try {
            host = new URL(r.url()).hostname;
        } catch {
            return;
        }
        if (host !== HOST && !host.endsWith(`.${HOST}`)) return;
        const header = r.headers().authorization, known = SIGNED.get(p); // prettier-ignore
        if (!header || known[0] === header) return;
        SIGNED.set(p, [header, ...known.filter((h) => h !== header)].slice(0, 12));
    });
};
const askWith = (header, query) =>
    new Promise((resolve) => {
        const clean = (text) => header.split(/\s+/).reduce((t, piece) => (piece.length > 8 ? t.split(piece).join("(cut)") : t), String(text));
        const ask = https.request({ host: "127.0.0.1", port: PORT, servername: `ex.${HOST}`, path: "/graphql", method: "POST", ca: fs.readFileSync(path.join(CA, "ca.pem")), headers: { Host: `ex.${ROOT}`, "Content-Type": "application/graphql", Accept: "application/json", Authorization: header } }, (reply) => {
            let text = "";
            reply.on("data", (chunk) => (text += chunk));
            reply.on("end", () => {
                let answer = null;
                try {
                    answer = JSON.parse(text);
                } catch {
                    /* said below */
                }
                resolve(reply.statusCode === 200 && answer?.data && !answer.errors ? { data: answer.data } : { refused: `${reply.statusCode} "${clean(text).slice(0, 300)}"` });
            });
        }); // prettier-ignore
        ask.on("error", (e) => resolve({ refused: `no answer from the node (${e.code ?? "no code"})` }));
        ask.end(query);
    });
const askAs = async (p, query) => {
    const known = SIGNED.get(p) ?? [];
    check(known.length > 0, `${p.label}'s browser has signed no read of the chain yet`);
    let last = "";
    for (const header of known) {
        const said = await askWith(header, query);
        if (said.data) {
            SIGNED.set(p, [header, ...known.filter((h) => h !== header)]);
            return said.data;
        }
        last = said.refused;
        // (only a refusal to say whose read it is makes the next header worth asking with)
        if (!/permission denied|401|403/.test(last)) break;
    }
    throw new Error(`the exchange answered ${last} to a read as ${p.label} (${known.length} header(s) of the browser's tried)`);
};
const PARAMS = "speedPpm slowWindow exitRatePpm exitDay exitGapCap exitGenerationsMax surchargeCapPpm deviationFloorPpm openMarginPpm maintMarginPpm penaltyPpm debtLimitPpm stepCapPpm stepsMax minBorrow ratePeriod rateGainPpm rateMaxStepPpm rateTargetPpm rateFloorPpm rateCeilingPpm rateInitialPpm rateCatchupMax coverMin chaseWindow sweep roundingAtoms roundingDebt collectMost";
const config = async () => (await chain(`{ public { config { open built marginOpen maxLevels minTake defaults { ${PARAMS} } } } }`)).public.config;
/** An action of the exchange's own account (command line, signed with the producer's account's key). `ex` pays for it with its own fuel: where it has none the producer's account sends it some, and that is said. */
const asEx = async (actions) => {
    const first = await pushAsProducer(actions).then(() => null, (e) => String(e.message)); // prettier-ignore
    if (first === null) return "taken";
    check(/insufficient resource balance/.test(first), `the chain refused ${actions.map((a) => `${a.service}.${a.method}`).join(", ")}: ${first.slice(-400)}`);
    await pushAsProducer([{ sender: "prod", service: "tokens", method: "transfer", data: { token_id: 1, from: own("prod"), to: { trustee: "vserver", beneficiary: "ex", kind: 31, tag: "0" }, amount: { value: String(100n * 10000n) }, memo: "fuel", data: "", flags: 0, terms: 0 } }]);
    await pushAsProducer(actions);
    return "refused at first, ex holding no fuel; the producer's account sent ex 100 psi of fuel, and it was then taken";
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
    console.log(`the forced-cover walk: ${ENGINE}; tokens ${GOLD} (aurum, ${PB} places) and ${SILVER} (argent, ${PQ} places); run ${kept.runs} on this chain, its market at ${feeText}%`);

    const lender = await person("lender", { width: 1280, height: 800, scheme: "light" });
    const one = await person("one", { width: 1280, height: 800, scheme: "light" });
    const trader = await person("trader", { width: 390, height: 844, scheme: "dark" });
    people.push(lender, one, trader);
    keepsHeader(one);

    let cfg;
    await step(lender, "set-up: margin is open on the network (the exchange's own account opens it, by its action setOpen)", async () => {
        cfg = await config();
        let how = "it was open already on this chain: nothing sent";
        if (cfg.open !== 3) {
            how = `ex.setOpen(bits 3): ${await asEx([{ sender: "ex", service: "ex", method: "setOpen", data: { bits: 3 } }])}`;
            cfg = await until("the exchange says margin is open", async () => { const now = await config(); return now.open === 3 ? now : undefined; }, 20000); // prettier-ignore
        }
        check(cfg.marginOpen === true && cfg.open === 3, `the exchange says ${JSON.stringify({ open: cfg.open, built: cfg.built, marginOpen: cfg.marginOpen })}`);
        return `${how}; a new market's figures: averaging window ${cfg.defaults.slowWindow} s, speed limit ${pct(cfg.defaults.speedPpm)}, a loan opens at a level of ${times(cfg.defaults.openMarginPpm)}`;
    });

    const names = { lender: freeName("lend"), one: freeName("one"), trader: freeName("trad") };
    for (const p of people) {
        await step(p, `a new account from the network's front page: ${names[p.label]}`, async () => {
            await signUp(p, names[p.label]);
            p.name = names[p.label];
        });
    }
    const POOL = { gold: gold("100000"), silver: silver("200000") }; // the run's market: one aurum is 2 argent
    const OWN = "100", STOCK = "30000"; // ONE's own argent; the aurum TRADER deposits
    const sentTo = { lender: { gold: POOL.gold + gold("10"), silver: POOL.silver + silver("10") }, one: { gold: gold("10"), silver: silver("1000") }, trader: { gold: gold("40000"), silver: silver("10") } };
    await step(lender, "set-up: the producer's account sends each person both tokens (command line), and each takes them in the wallet", async () => {
        await pushAsProducer(people.flatMap((p) => [sent(GOLD, own("prod"), own(p.name), sentTo[p.label].gold), sent(SILVER, own("prod"), own(p.name), sentTo[p.label].silver)]));
        for (const p of people) for (const token of [GOLD, SILVER]) await takeToken(p, token);
    });

    // ---------------------------------------------------------------- the model's record of the run's market
    const funds = [], steps = []; // prettier-ignore
    const MM = 1; // the run's market in the model (its tokens: 1 aurum, 2 argent; its shares: 3)
    let M = 0, last = 0; // the run's market on the chain, and the chain's time of the last step in it
    const theirs = (token) => (token === GOLD ? 1 : 2);
    const paidIn = (who, token, amount) => void funds.push({ account: who, token: theirs(token), spot: String(amount) });
    /**
     * The model's answer to the steps taken, and to `extra` after them at the time `at` (not given: the last step's),
     * with `more` paid in for them. A PLAY THE MODEL REFUSES TO WRITE (its own check that every loan is covered and no
     * loss is booked) STOPS THE WALK, the play kept beside the walk's other files.
     */
    const play = (extra = [], { more = [], at = last } = {}) => {
        const file = path.join(OUT, "walk", `cover-${ENGINE}.vec.json`);
        const vector = {
            v: 1, name: `cover-walk-${ENGINE}`, rules: [], note: "the node walk's forced cover, as the pages were pressed, each step at the chain's time of it",
            config: { max_levels: cfg.maxLevels, min_take: String(cfg.minTake), params: cfg.defaults, open: cfg.open },
            tokens: [{ id: 1, precision: PB, listable: true }, { id: 2, precision: PQ, listable: true }],
            accounts: ["lender", "one", "trader"], funds: [...funds, ...more], steps: [...steps, ...extra.map((s) => ({ time: at, ...s }))].map((s) => ({ ...s, expect: {} })), final: {},
        }; // prettier-ignore
        fs.writeFileSync(file, JSON.stringify(vector));
        try {
            execFileSync(EX_VEC, ["write", file], { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
        } catch (e) {
            fs.copyFileSync(file, path.join(OUT, "walk", `cover-${ENGINE}.refused.vec.json`));
            throw new Error(`THE MODEL'S OWN CHECKS DO NOT HOLD ${extra.length ? "for an action the walk asked about and did not send" : "for what the chain took"} (the play is kept: cover-${ENGINE}.refused.vec.json): ${words(String(e.stdout || e.message)).slice(0, 700)}`);
        }
        const written = JSON.parse(fs.readFileSync(file, "utf8"));
        const owes = JSON.parse(execFileSync(EX_VEC, ["owes", file], { encoding: "utf8" }));
        return {
            vector: written, answer: written.steps.at(-1)?.expect,
            events: (name) => (written.steps.at(-1)?.expect?.events ?? []).filter((e) => e.name === name).map((e) => e.fields),
            row: (address, token) => BigInt(written.final.rows.find((r) => r.address === address && r.token === token)?.amount ?? "0"),
            of: (who) => owes.steps.at(-1)?.accounts[who]?.[String(MM)] ?? { held: ["0", "0"], owes: null },
        };
    };
    /** A step that was taken on the chain: written down with the chain's own time of it. The model's play after it. */
    const did = async (sender, action, args) => {
        const time = await until("the chain's time of the action", async () => {
            const now = (await chain(`{ public { market(id: ${M}) { clock { time } } } }`)).public.market?.clock?.time ?? 0;
            return now > last ? now : undefined;
        }, 30000);
        steps.push({ time, sender, action, args });
        last = time;
        const m = play();
        check(m.answer.refused === null, `THE MODEL REFUSES WHAT THE CHAIN TOOK (${sender} ${action} ${JSON.stringify(args)} at ${time}): ${m.answer.refused}`);
        return m;
    };
    /** The time the next action can have: a second after the last step's at the least, and not before the clock on the wall a moment on. */
    const soon = () => Math.max(last + 1, Math.floor(Date.now() / 1000) + 2);
    const hold = (p, ok, what) => void (ok || red(p.tag, what));
    /** A figure the page shows is `want`, as the page writes one: waited for no longer than 20 s (the page hears a block a moment after it), NOTHING RELOADED. Red, and the walk goes on. */
    const shows = async (p, what, read, want) => {
        let shown = "";
        const ok = await until(what, async () => tight((shown = await read())) === tight(want), 20000).catch(() => false);
        if (!ok) red(p.tag, `${what}: the page says "${shown}"; it is "${want}" as the page writes it`);
        return shown;
    };
    let called = ["", ""], d = 3; // what the page calls the market's two tokens; the places of a price
    const inHead = ([base, quote]) => [[BigInt(base), PB, called[0]], [BigInt(quote), PQ, called[1]]].map(([v, places, name]) => `${exact(v, places)} ${name}`).join(" · "); // prettier-ignore
    const held = ([base, quote]) => [[BigInt(base), PB, called[0]], [BigInt(quote), PQ, called[1]]].filter(([v]) => v > 0n).map(([v, places, name]) => `${exact(v, places)} ${name}`).join(" · ") || "—"; // prettier-ignore
    const again = async (x) => {
        x.scope = await until("the exchange under the dock", async () => ((await homeState(x.page)).active === "ex" ? frameOf(x.page, "ex") : undefined), 30000);
        await x.scope.locator("#strip #pair").waitFor({ timeout: T });
    };
    const head = async (x) => {
        await x.section("order");
        const coll = (await x.scope.locator("#mcoll .of").evaluateAll((lines) => lines.map((line) => line.textContent.replace(/\s+/g, " ").trim()))).join(" · ");
        return { label: await x.text("#l-mcoll"), coll, owed: await x.text("#mowed [data-owed]"), apr: await x.text("#mowed [data-apr]"), level: await x.text("#mlevel b"), liq: await x.text("#mliqnow"), go: await x.text("#go") };
    };
    /** The exchange's frame of a new person, at the run's market. */
    const arrives = async (p) => {
        const x = ex(p, p.page, await addFromStore(p));
        await until("the page shows a market", async () => (await x.shown()) || undefined, 30000);
        await x.market(M);
        return x;
    };
    /** The Transfer dialog's line of the wallet: where the wallet has not let the exchange read, "Show" stands for it and its one question is answered. */
    const walletShown = async (p, x) => {
        await until("the dialog's line of the wallet", async () => (await x.count("#mv-read")) + (await x.count("#mv-avail")) > 0);
        if (await x.count("#mv-read")) {
            await x.press("#mv-read", "the dialog: Show");
            await namedByHome(p.page);
            await answerWallet(p, p.page, /^Let @ex read these$/, "the wallet's page: Let @ex read these");
        }
        await until("the dialog says what is in the wallet", async () => (await x.count("#mv-avail")) > 0 && /\d/.test(await x.text("#mv-avail")), 30000);
    };
    /** The dialog that stands is sent, the wallet's one question answered, and it goes. */
    const transferred = async (p, x) => {
        await x.send("#dlg #ok", "the dialog: Transfer");
        const asked = await sends(p, x, "Transferred");
        await until("the dialog has gone", async () => (await x.count("#dlg")) === 0, 15000);
        return asked.length;
    };

    // ---------------------------------------------------------------- the market, made by LENDER from the page
    const xs = {};
    await step(lender, `set-up: LENDER adds the exchange and makes the run's market from the page: 100,000 aurum and 200,000 argent, fee ${feeText}%`, async () => {
        const { page } = lender;
        const frame = await addFromStore(lender).catch(async (e) => {
            const now = frameOf(page, "ex"); // (a network with no market yet: the page has no strip, and says so with its one button)
            if (now && (await now.locator("#firstmarket").count())) return now;
            throw e;
        });
        const x = (xs.lender = ex(lender, page, frame));
        if (await x.count("#firstmarket")) await x.press("#firstmarket", "the page's one button: New market");
        else {
            await x.section("chart");
            await x.press("#pick", "the market's name");
            await x.press("#newmk", "the picker: New market");
        }
        await x.scope.locator("#dlg").waitFor({ timeout: T });
        const ready = async () => (await x.text("#ok")) === "Create" && !!(await x.chosen("#m-base")) && !!(await x.chosen("#m-quote"));
        if ((await until("the sheet's tokens, or the wallet's question", async () => ((await ready()) ? "ready" : walletAsk(page) ? "asked" : undefined))) !== "ready") {
            await namedByHome(page);
            await answerWallet(lender, page, /^Let @ex read these$/, "the wallet's page: Let @ex read these");
            await until("the sheet's tokens", ready);
        }
        for (const [selector, token, what] of [["#m-base", GOLD, "Token"], ["#m-quote", SILVER, "Priced in"]]) {
            if ((await x.chosen(selector)) === String(token)) continue;
            await x.press(selector, `the sheet: ${what}`);
            await x.press(`${selector}-list [data-v="${token}"]`, `the sheet: ${what}, the token in its list`);
        }
        await until("the two tokens are chosen", async () => (await x.chosen("#m-base")) === String(GOLD) && (await x.chosen("#m-quote")) === String(SILVER));
        await x.type("#m-b", "100000", "the sheet: the token's amount");
        await x.type("#m-q", "200000", "the sheet: the priced-in amount");
        await x.type("#m-fee", feeText, "the sheet: the fee");
        check(atoms(await x.value("#m-b"), PB) === POOL.gold && atoms(await x.value("#m-q"), PQ) === POOL.silver, `the sheet's amounts are "${await x.value("#m-b")}" and "${await x.value("#m-q")}"`);
        await x.send("#ok", "the sheet: Create");
        await sends(lender, x, "Market created");
        paidIn("lender", GOLD, POOL.gold);
        paidIn("lender", SILVER, POOL.silver);
        M = await until("the new market is shown", async () => ((await x.text("#feestat")) === `${feeText}%` ? x.shown() : 0));
        await did("lender", "createMarket", { base: 1, quote: 2, baseAmount: String(POOL.gold), quoteAmount: String(POOL.silver), feePpm: FEE });
        called = await x.names();
        d = ((await x.text("#last")).split(".")[1] ?? "").length;
        return `market ${M}, "${await x.text("#strip")}"; the page calls its tokens ${called.join(" and ")}; a price is written with ${d} places`;
    });
    await step(lender, "SET-UP, THE RUN'S ONE FIGURE THAT IS NOT THE NETWORK'S: the run's market alone is given an averaging window of 1 second (ex.setParams, command line, as ex, signed with the producer's account's key); every other figure stays", async () => {
        const now = (await chain(`{ public { market(id: ${M}) { params { ${PARAMS} } } } }`)).public.market.params;
        const params = { ...now, slowWindow: 1 };
        // (the tested design: the level at which a cover starts stands 1.1 times the speed limit over break-even; kept)
        check(params.maintMarginPpm * 10 >= params.speedPpm * 11, `the market's figures do not keep the cover's start 1.1 times the speed limit over break-even: ${params.maintMarginPpm} and ${params.speedPpm}`);
        const how = await asEx([{ sender: "ex", service: "ex", method: "setParams", data: { market: M, params } }]);
        await until("the market's averaging window is 1 s", async () => (await chain(`{ public { market(id: ${M}) { params { slowWindow } } } }`)).public.market.params.slowWindow === 1, 20000);
        await did("ex", "setParams", { market: MM, params });
        return `${how}; the window was ${now.slowWindow} s and is 1 s; speed limit ${pct(params.speedPpm)}, a cover starts at ${pct(params.maintMarginPpm)} over break-even, its charge ${pct(params.penaltyPpm)}`;
    });

    // ---------------------------------------------------------------- what the exchange itself says of ONE's loan, asked as ONE
    const up32 = (v) => (v + (1n << 32n) - 1n) >> 32n;
    const service = async () => {
        const said = await askAs(one, `{ me(user: "${one.name}") { margin(first: 8) { edges { node { market token units principal cost keeps owes covers seq time repaid charge } } } coverLine(market: ${M}) { token at { base quote } inADay { base quote } dueAt } } public { market(id: ${M}) { pool { base quote feeBase feeQuote } clock { time } last { m x } debts { token sd shares rate } } payable(market: ${M}, token: ${SILVER}) { holds now onceAll } } }`);
        const pos = said.me.margin.edges.map((e) => e.node).find((n) => n.market === M) ?? null;
        const debt = said.public.market.debts.find((row) => row.token === SILVER) ?? null;
        const [sd, shares] = debt ? [BigInt(debt.sd), BigInt(debt.shares)] : [0n, 0n];
        // (what her units owe: her part of the debt, rounded up twice, as the exchange pays one back)
        const owed = pos && shares > 0n ? up32((BigInt(pos.units) * sd + shares - 1n) / shares) : 0n;
        return { pos, line: said.me.coverLine, owed, all: up32(sd), market: said.public.market, payable: said.public.payable };
    };
    const lastOf = (market) => (market.last ? ((market.last.m * 2 ** market.last.x) / SCALE).toLocaleString("en-US", { minimumFractionDigits: d, maximumFractionDigits: d }) : "—");
    const x1 = { x: null };
    /**
     * ONE'S HEAD AND POSITION, NOTHING RELOADED: Borrowed is what the exchange says her units owe; Collateral what it
     * says stays hers (`keeps`: what covers sold is not in it); Liq. price its own forced-cover price; the margin
     * level the model's. Said with the exchange's and the model's own figures beside what the page shows.
     */
    const stands = async (when, picture) => {
        const x = x1.x, s = await service(), m = play().of("one"), o = m.owes; // prettier-ignore
        check(s.pos && BigInt(s.pos.units) > 0n && s.line && o, `ONE has no loan ${when}: the exchange says ${JSON.stringify(s.pos)}, line ${JSON.stringify(s.line)}; the model ${JSON.stringify(o)}`);
        const mine = [s.pos.keeps, m.held[1]];
        const said = {
            owed: await shows(one, `(C1) ONE's head ${when}: Borrowed`, async () => (await head(x)).owed, `${reads(s.owed, PQ)} ${called[1]}`),
            coll: await shows(one, `(C1) ONE's head ${when}: Collateral`, async () => `${(await head(x)).label} ${(await head(x)).coll}`, `Collateral ${inHead(mine)}`),
            level: await shows(one, `(C1) ONE's head ${when}: Margin level (the model's)`, async () => (await head(x)).level, times(o.level)),
            liq: await shows(one, `(C1) ONE's head ${when}: Liq. price`, async () => (await head(x)).liq, `≈ ${priced(s.line.at, d)}`),
        };
        await x.atab("positions");
        const row = `#positions [data-pos="${M}"]`;
        const pos = {
            way: await shows(one, `(C1) ONE's position ${when}: its way and size`, async () => `${await x.text(`${row} [data-dir]`)} ${await x.text(`${row} [data-size]`)}`, `Long ${exact(s.pos.keeps, PB)} ${called[0]}`),
            owed: await shows(one, `(C1) ONE's position ${when}: Borrowed`, () => x.text(`${row} [data-borrowed] [data-owed]`), `${reads(s.owed, PQ)} ${called[1]}`),
            coll: await shows(one, `(C1) ONE's position ${when}: Collateral`, () => x.text(`${row} [data-coll]`), held(mine)),
            level: await shows(one, `(C1) ONE's position ${when}: Margin level (the model's)`, () => x.text(`${row} .plevel .lvl b`), times(o.level)),
            liq: await shows(one, `(C1) ONE's position ${when}: Liq. price`, () => x.text(`${row} [data-liq]`), `≈ ${priced(s.line.at, d)}`),
        };
        const price = (await x.scope.locator(`${row} .pgrid .stat`).evaluateAll((all) => all.map((cell) => [cell.querySelector("small")?.textContent, cell.querySelector("b")?.textContent]).find(([name]) => name === "Price")?.[1])) ?? "";
        if (picture) await shot(one, one.page, picture);
        // (where the model's own figure of the same thing is another, to the page's writing of it: said)
        if (reads(o.amount, PQ) !== reads(s.owed, PQ)) note(one.tag, `owed ${when}: the exchange ${s.owed} atoms, the model ${o.amount}`);
        if (priced(o.at, d) !== priced(s.line.at, d)) note(one.tag, `Liq. price ${when}: the exchange's read ${s.line.at.quote}/${s.line.at.base}, the model's ${o.at.quote}/${o.at.base}`);
        return `the head: Borrowed ${said.owed}, ${said.coll}, Margin level ${said.level}, Liq. price ${said.liq}; the position: ${pos.way}, Borrowed ${pos.owed}, Collateral ${pos.coll}, Margin level ${pos.level}, Liq. price ${pos.liq}, Price ${price}; THE EXCHANGE, asked as ONE: owes ${s.owed} atoms of argent, keeps ${s.pos.keeps} of aurum, covers that wait ${s.pos.covers} (sold ${s.pos.owes}, repaid ${s.pos.repaid}, charge ${s.pos.charge}, at ${s.pos.time}), Liq. price ${(Number(s.line.at.quote) / Number(s.line.at.base) / SCALE).toFixed(6)}, the pool's argent holds ${s.payable?.holds} and ${s.payable?.onceAll} once all have handed over; THE MODEL: owes ${o.amount}, level ${o.level}, holds ${m.held.join(" and ")}, Liq. price ${(Number(o.at.quote) / Number(o.at.base) / SCALE).toFixed(6)}`;
    };
    /** HISTORY'S LINES OF A FORCED COVER, each with the lines under it. */
    const coverLines = async (x) => {
        const lines = (await historyLines(x)).filter((l) => l.what === "FORCED_COVER");
        const under = await x.scope.locator("#hlines tbody tr").evaluateAll((rows) => {
            const by = {};
            let seq = "";
            for (const row of rows) {
                if (row.dataset.seq) seq = row.dataset.seq;
                else if (seq) (by[seq] ??= []).push((row.innerText ?? "").replace(/\s+/g, " ").trim());
            }
            return by;
        });
        return lines.map((l) => ({ ...l, under: under[l.seq] ?? [] }));
    };
    const figureOf = (text, places) => atoms((String(text ?? "").match(/[\d,]+(?:\.\d+)?/) ?? ["0"])[0], places);
    const named = (text, name) => String(text ?? "").toLowerCase().includes(name.toLowerCase());
    /**
     * HISTORY SAYS THE COVER: ONE line, "Forced cover", at the cover's own time; its amount what was sold of her
     * aurum, the charge in it; under it "Repaid", what that paid of her loan, and "Charge"; its price the one over the
     * other. Each figure to its last unit. `want`: the exchange's (or, after the hand-over, the model's event's) figures.
     */
    const historySays = async (when, want) => {
        const x = x1.x, tag = `(C2) HISTORY ${when}`; // prettier-ignore
        const lines = await until("History's line of the cover", async () => { const now = await coverLines(x); return now.length ? now : undefined; }, 20000).catch(() => []); // prettier-ignore
        if (lines.length !== 1) {
            hold(one, false, `${tag}: ${lines.length} lines of a forced cover, and ONE is what a person is shown for the covers of one loan: ${lines.map((l) => l.cells.join(" | ")).join(" || ") || "none"}`);
            return `${lines.length} lines`;
        }
        const [l] = lines, find = (word) => l.under.find((text) => text.startsWith(`${word} `)) ?? ""; // prettier-ignore
        const repaid = find("Repaid"), charge = find("Charge"); // prettier-ignore
        hold(one, l.cells[1] === "Forced cover", `${tag}: the line's word is "${l.cells[1]}", not "Forced cover"`);
        hold(one, figureOf(l.cells[3], PB) === BigInt(want.sold) && named(l.cells[3], called[0]), `${tag}: the line's amount is "${l.cells[3]}"; what was sold of her collateral is ${exact(want.sold, PB)} ${called[0]}`);
        hold(one, figureOf(repaid.replace("Repaid", ""), PQ) === BigInt(want.repaid) && named(repaid, called[1]), `${tag}: under the line "${repaid || "(no line Repaid)"}"; it paid ${exact(want.repaid, PQ)} ${called[1]} of her loan`);
        hold(one, figureOf(charge.replace("Charge", ""), PB) === BigInt(want.charge) && named(charge, called[0]), `${tag}: under the line "${charge || "(no line Charge)"}"; the charge is ${exact(want.charge, PB)} ${called[0]}`);
        const at = await stampText(x, want.time);
        hold(one, tight(l.cells[0]) === tight(at), `${tag}: the line's time is "${l.cells[0]}"; the cover's own time is "${at}" on this device`);
        hold(one, tight(l.cells[4]) === tight(priced({ quote: want.repaid, base: want.sold }, d)), `${tag}: the line's price is "${l.cells[4]}"; what it paid over what it sold is ${priced({ quote: want.repaid, base: want.sold }, d)}`);
        return `"${l.cells.join(" | ")}" with under it "${l.under.join('", "')}"`;
    };
    /**
     * THE TRADE LIST, to everybody: every row the exchange says (`public.trades`), by its number, with its side's
     * arrow, its amount to the last unit, its price and its time; and the words "Forced cover" on the rows of a cover
     * and on no other.
     */
    const tapeSays = async (p, when) => {
        const x = xs[p.label];
        const want = (await chain(`{ public { trades(market: ${M}, last: 40) { seq side base quote time cover } } }`)).public.trades;
        await x.section("trades");
        const rows = () => x.scope.locator("#traderows .tr").evaluateAll((all) => all.map((row) => ({ seq: row.dataset.seq, cells: [...row.querySelectorAll(":scope > span:not([data-cover])")].map((cell) => cell.textContent.replace(/\s+/g, " ").trim()), mark: row.querySelector("[data-cover]")?.textContent.trim() ?? "" })));
        const now = await until("the trade list has the exchange's rows", async () => { const got = await rows(); return want.every((t) => got.some((row) => row.seq === String(t.seq))) ? got : undefined; }, 20000).catch(() => rows()); // prettier-ignore
        const wrong = [], marks = []; // prettier-ignore
        for (const t of want) {
            const row = now.find((r) => r.seq === String(t.seq)), at = await clockText(x, t.time); // prettier-ignore
            const is = `${t.side === "SELL" ? "▼" : "▲"} ${priced(t, d)} | ${exact(t.base, PB)} | ${at}`;
            if (!row) wrong.push(`no row ${t.seq} (${is})`);
            else if (tight(row.cells[0]) !== tight(`${t.side === "SELL" ? "▼" : "▲"} ${priced(t, d)}`) || figureOf(row.cells[1], PB) !== BigInt(t.base) || tight(row.cells[2]) !== tight(at)) wrong.push(`"${row.cells.join(" | ")}" is "${is}"`);
            if (row && row.mark !== (t.cover ? "Forced cover" : "")) marks.push(`"${row.cells.join(" | ")}" ${row.mark ? `says "${row.mark}"` : "says nothing"}, and is ${t.cover ? "a forced cover's" : "a trade"}`);
        }
        for (const row of now) if (!want.some((t) => String(t.seq) === row.seq)) wrong.push(`a row the exchange does not say: "${row.cells.join(" | ")}"`);
        hold(p, wrong.length === 0, `(C3) THE TRADE LIST ${when}, to ${p.label.toUpperCase()}, IS NOT THE EXCHANGE'S: ${wrong.join("; ")}`);
        hold(p, marks.length === 0, `(C3) "Forced cover" DOES NOT STAND ON THE COVERS' ROWS AND ON NO OTHER ${when}, to ${p.label.toUpperCase()}: ${marks.join("; ")}`);
        const covers = now.filter((r) => r.mark);
        return `${p.label.toUpperCase()}: ${now.length} rows, ${covers.length} marked "Forced cover"${covers.length ? ` ("${covers.map((r) => r.cells.join(" | ")).join('", "')}")` : ""}`;
    };
    /** The strip's figures as they stand: the last price, and (wide) the day's high, low and volume. */
    const strip = async (x) => ({ last: await x.text("#last"), day: x.narrow ? "" : [await x.text("#hi"), await x.text("#lo"), await x.text("#vol")].join(" / ") });
    /** WHAT THE POOL TAB SAYS TO LENDER: her shares, every one of the pool's; under "Lent out" what is owed of argent, the exchange's own figure. */
    const lenderSees = async (when) => {
        const x = xs.lender, shares = play().row("ex.lender.16.0", 3), all = (await chain(`{ public { market(id: ${M}) { debts { token sd } } } }`)).public.market.debts.find((row) => row.token === SILVER); // prettier-ignore
        await x.atab("pool");
        const mine = await shows(lender, `(C4) LENDER's shares ${when}`, () => x.text("#myshares"), `${exact(shares, PB)} · 100.00%`);
        const lent = await shows(lender, `(C4) the Pool tab's argent lent out ${when}`, async () => (await x.text('#lent [data-lent="quote"]')).split("·")[0], `${reads(up32(BigInt(all?.sd ?? "0")), PQ)} ${called[1]}`);
        return `Your shares ${mine}; Lent out ${lent}; Pool size ${await x.text("#poolsize")}, Worth ${await x.text("#myworth")}, Interest a day ${await x.text("#interestday")}`;
    };

    // ---------------------------------------------------------------- ONE borrows
    await step(one, `ONE adds the exchange, goes to Margin of the run's market and moves ${OWN} argent from the wallet to Margin`, async () => {
        const x = (x1.x = xs.one = await arrives(one));
        await x.section("order");
        await x.press("#form #modes button:nth-child(2)", "the form: Margin");
        await until("the margin form", async () => (await x.scope.locator("#form").getAttribute("data-mode")) === "margin");
        await until("the form knows the person", async () => !["", "Sign in"].includes(await x.text("#go")), 30000);
        await x.press("#form #mmove", "the form: Transfer");
        await x.scope.locator("#dlg").waitFor({ timeout: T });
        if ((await x.scope.locator('#mv-token button[aria-pressed="true"]').getAttribute("data-v")) !== String(SILVER)) await x.press(`#mv-token [data-v="${SILVER}"]`, "the dialog: argent");
        await walletShown(one, x);
        await x.type("#mv-amt", OWN, "the dialog: the amount");
        const asked = await transferred(one, x);
        paidIn("one", SILVER, silver(OWN));
        await did("one", "toMargin", { market: MM, token: 2, amount: String(silver(OWN)) });
        return `the wallet asked ${asked} time(s); the head: ${(await head(x)).label} ${(await head(x)).coll}`;
    });
    const WORST = "2.1";
    const buys = (units) => ({ market: MM, mode: 1, side: 0, amount: String(units), worstPrice: { quote: String(Math.round(Number(WORST) * SCALE)), base: "1" }, atLeast: "0" });
    await step(one, `ONE buys the most the form offers at the market on margin (Max), no worse than ${WORST}: the page says her loan, as the exchange has it`, async () => {
        const x = x1.x;
        await x.order({ side: "BUY", kind: "market", amount: "", worst: WORST });
        await x.press('#form .pct [data-pct="100"]', "the form: Max");
        const filled = await until("Max fills the amount", async () => (await x.value("#amount")) || undefined, 15000);
        const would = play([{ sender: "one", action: "take", args: buys(gold(filled)) }]);
        check(would.answer.refused === null, `Max fills in ${filled} aurum, which the model refuses: ${would.answer.refused}`);
        await until("the form says the price a cover would start at", async () => /\d/.test(await x.text("#mliq")), 20000);
        // (the page's own figure before the press, beside the exchange's read of the same order: a pair for the report)
        const form = await x.text("#mliq");
        const after = await askAs(one, `{ me(user: "${one.name}") { coverLineAfter(market: ${M}, action: { take: { mode: MARGIN, side: BUY, amount: ${gold(filled)}, worstPrice: { quote: ${Math.round(Number(WORST) * SCALE)}, base: 1 }, atLeast: 0 } }) { refused line { at { base quote } } } } }`).then((said) => said.me.coverLineAfter, (e) => ({ failed: e.message })); // prettier-ignore
        const theirsIs = after.line ? `≈ ${priced(after.line.at, d)}` : JSON.stringify(after);
        if (tight(form) !== tight(theirsIs)) note(one.tag, `THE FORM'S LIQ. PRICE BEFORE THE ORDER: the page says "${form}"; the exchange's read of the same order (me.coverLineAfter) says "${theirsIs}"`);
        await x.send("#go", "the form's button");
        await x.toast("Bought");
        const toast = await x.text("#toast");
        const m = await did("one", "take", buys(gold(filled)));
        return `Max filled in ${filled}; the form's Liq. price before the press "${form}", the exchange's read of that order "${theirsIs}"; the page: "${toast}"; the model: ${JSON.stringify(m.answer.result)}; ${await stands("after her order", "c1-position")}`;
    });
    await step(lender, "LENDER, with ONE's loan standing: the Pool tab says her shares and what is lent", () => lenderSees("while the loan stands"));

    // ---------------------------------------------------------------- TRADER moves the price
    await step(trader, `TRADER adds the exchange and deposits ${STOCK} aurum from the wallet`, async () => {
        const x = (xs.trader = await arrives(trader));
        await x.atab("balances");
        await until("the balances", async () => (await x.count(`#acct tr[data-token="${GOLD}"] [data-fund="deposit"]`)) > 0);
        await x.press(`#acct tr[data-token="${GOLD}"] [data-fund="deposit"]`, "Balances: Deposit on aurum");
        await x.scope.locator("#dlg").waitFor({ timeout: T });
        await walletShown(trader, x);
        await x.type("#mv-amt", STOCK, "the dialog: the amount");
        await x.send("#ok", "the dialog: Transfer");
        await sends(trader, x, "Transferred");
        paidIn("trader", GOLD, gold(STOCK));
        return `Balances: ${(await x.balances()).map((r) => `${r.token}: ${r.available}`).join(", ")}`;
    });
    const sale = (units) => ({ market: MM, mode: 0, side: 1, amount: String(units), worstPrice: { quote: String(SCALE), base: "1" }, atLeast: "0" });
    const RESTS = { order: { market: MM, mode: 0, side: 1, amount: String(gold("1")), limit: { quote: String(9 * SCALE), base: "1" }, kind: 0 } };
    /** The most one sale sells now: what the model's sale of everything sells before the speed limit stops it. */
    const most = (at) => BigInt(play([{ sender: "trader", action: "take", args: sale(gold("25000")) }], { at }).answer.result?.base ?? "0");
    let cover = null, before = null; // the covers made and the hand-over, by the model's events, and whether their action traded nothing; the strips before them
    for (let go = 1; go <= 12 && !cover; go += 1) {
        // (a person waits a moment between two orders: here until the model's average has followed the last one)
        await until("the average has followed the price", async () => { const at = soon(), now = most(at), later = most(at + 600); return now > 0n && (later - now) * 1000n <= now && (now - later) * 1000n <= now; }, 30000).catch(() => {}); // prettier-ignore
        const due = play([{ sender: "trader", action: "placeLimit", args: RESTS }], { at: soon() }).events("coverMade").length > 0;
        if (due) {
            await step(one, "ONE, with the average price past her Liq. price and nothing sent since: her page says the loan as the exchange has it; no cover yet", async () => `${await stands("with the price past her Liq. price")}; History: ${(await coverLines(x1.x)).length} lines of a forced cover`);
            before = { lender: await strip(xs.lender), one: await strip(xs.one), trader: await strip(xs.trader) };
        }
        await step(trader, due ? `go ${go}: TRADER places an order that rests far from the price (1 aurum at 9) and trades nothing: the exchange covers ONE's loan in that action` : `go ${go}: TRADER sells at the market what the speed limit lets through`, async () => {
            const x = xs.trader;
            let m, said;
            if (due) {
                await x.order({ side: "SELL", kind: "limit", price: "9", amount: "1" });
                await x.send("#go", "the form's button");
                await x.toast("Order placed");
                m = await did("trader", "placeLimit", RESTS);
                said = "the order rests";
            } else {
                const units = ((most(soon()) * 97n) / 100n / 10000n) * 10000n; // whole aurum, a little under the most
                check(units > 0n, "the model lets no sale through now");
                await x.order({ side: "SELL", kind: "market", amount: exact(units, PB).replace(/,/g, ""), worst: "1" });
                // (the form's own figures once it has asked what the order does: its button is on then; beside them the exchange's read of the same order, for the report)
                await until("the form's button is on", async () => !(await x.scope.locator("#go").isDisabled()) && /^Sell /.test(await x.text("#go")), 20000);
                const form = `${await x.text("#est")}, fee ${await x.text("#fee")}`;
                const theirsIs = await chain(`{ public { quote(order: { market: ${M}, side: SELL, amount: ${units}, limit: { quote: ${SCALE}, base: 1 } }, atLeast: 0) { base quote fee surcharge refused } } }`).then((said) => JSON.stringify(said.public.quote), (e) => `(not read: ${e.message.slice(0, 200)})`); // prettier-ignore
                await x.send("#go", "the form's button");
                await x.toast("Sold");
                m = await did("trader", "take", sale(units));
                const r = m.answer.result;
                said = `sold ${exact(r.base, PB)} aurum for ${exact(r.quote, PQ)} argent (the form before the press: ${form}; the exchange's read of the same order before it, public.quote: ${theirsIs}; the model's sale at the chain's time: fee ${r.fee}, of which over the market's fee ${r.surcharge})`;
            }
            const made = m.events("coverMade");
            if (made.length) cover = { made, quiet: due, handed: m.events("covered").filter((f) => f[0] === "one") };
            const pool = (await chain(`{ public { market(id: ${M}) { pool { base quote } clock { time slow } } } }`)).public.market;
            return `${said}; the pool's price ${priced(pool.pool, 4)} at ${pool.clock.time}; the model: ONE's level ${m.of("one").owes?.level ?? "none"}${made.length ? `; A COVER, by the model: ${made.map((f) => `bought ${f[4]} argent atoms, sold ${f[5]} aurum atoms (fee ${f[6]}, charge ${f[7]}), part ${f[10]} ppm, at ${f[3]}`).join("; ")}` : ""}`;
        });
    }
    check(cover, "twelve goes of TRADER's made no cover, by the model");

    // ---------------------------------------------------------------- the cover, seen
    // THE MARGIN ACCOUNT HANDS OVER IN THE COVER'S OWN ACTION here (one borrower: the action that makes the cover
    // collects from her at once), and the exchange says it to her alone, once: the model's event of that is what
    // History's line is held against, for the exchange keeps no read of a cover that was handed over.
    const [word] = cover.handed;
    check(word, `the action that made the cover did not hand over for ONE, by the model (its events: ${cover.made.length} covers): covers that wait for a hand-over are not walked here`);
    const handed = { sold: word[3], repaid: word[4], charge: word[5], covers: word[6], time: word[7] };
    await step(one, "THE COVER, TO ONE, NOTHING RELOADED: what she owes, her collateral, the margin level and the Liq. price are the exchange's after it", async () => {
        const s = await service(), rows = (await chain(`{ public { trades(market: ${M}, last: 40) { base quote cover } } }`)).public.trades.filter((t) => t.cover); // prettier-ignore
        const sum = (key) => rows.reduce((n, t) => n + BigInt(t[key]), 0n);
        return `the exchange's word to her, by the model: ${handed.covers} cover(s), ${exact(handed.sold, PB)} aurum left her margin account (the charge, ${exact(handed.charge, PB)}, in it) and paid ${exact(handed.repaid, PQ)} argent of her loan; the exchange's own rows of the covers: ${exact(sum("base"), PB)} aurum sold for ${exact(sum("quote"), PQ)} argent; covers that wait for a hand-over, asked as ONE: ${s.pos?.covers}; ${await stands("after the cover, nothing reloaded", "c2-position-after-the-cover")}`;
    });
    await step(one, "THE COVER IN ONE'S HISTORY, NOTHING RELOADED: one line, Forced cover, with what was sold, what it repaid, the charge, its time and its price", async () => {
        const said = await historySays("after the cover, nothing reloaded", handed);
        await shot(one, one.page, "c2-history-after-the-cover");
        return said;
    }, { fatal: false });
    for (const p of people) await step(p, `THE COVER IN THE TRADE LIST, to ${p.label.toUpperCase()}: its own row, marked; the last price${xs[p.label].narrow ? "" : " and the day's high, low and volume"} not moved by it`, async () => {
        const x = xs[p.label], rows = await tapeSays(p, "after the cover"); // prettier-ignore
        const now = await strip(x), is = lastOf((await chain(`{ public { market(id: ${M}) { last { m x } } } }`)).public.market); // prettier-ignore
        hold(p, tight(now.last) === tight(is), `(C3) THE LAST PRICE after the cover, to ${p.label.toUpperCase()}: the page says "${now.last}"; the exchange's last price is "${is}"`);
        if (cover.quiet) hold(p, now.last === before[p.label].last && now.day === before[p.label].day, `(C3) THE COVER MOVED THE STRIP, to ${p.label.toUpperCase()}: last price "${before[p.label].last}" then "${now.last}"; the day's high / low / volume "${before[p.label].day}" then "${now.day}"; no trade was made between the two`);
        else note(p.tag, "the cover was made in an action that traded: the strip before and after it is not compared");
        await shot(p, p.page, "c3-trades-after-the-cover");
        return `${rows}; the strip: last ${now.last}${x.narrow ? "" : `, high / low / volume ${now.day}`}`;
    }, { fatal: false }); // prettier-ignore
    await step(lender, "THE COVER, TO LENDER: her shares are every share still, and what is lent is what ONE still owes", () => lenderSees("after the cover"), { fatal: false });
    await step(one, "ONE loads the window again: the loan as the exchange has it; whether History still has the cover's line", async () => {
        const x = x1.x;
        await one.page.reload();
        await again(x);
        await x.market(M);
        const loan = await stands("after the cover and a reload");
        const lines = await until("a line of the cover", async () => { const now = await coverLines(x); return now.length ? now : undefined; }, 8000).catch(() => []); // prettier-ignore
        open(one.tag, HISTORY_ISSUE, lines.length > 0, "once the window is loaded again after a forced cover, History has no line of it");
        return `${loan}; History's lines of a forced cover: ${lines.length}`;
    }, { fatal: false });
} catch (e) {
    if (!e?.stopped) {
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
    for (const o of opens) console.log(`open ${o}`);
    for (const r of reds) console.log(`red  ${r}`);
    console.log(`ex cover node walk ${ENGINE}: ${counts.ok} passed, ${counts.fail + (reds.length ? 1 : 0)} failed (${reds.length} red, ${opens.length} open), ${((Date.now() - from) / 1000).toFixed(0)} s`);
    process.exitCode = counts.fail || reds.length ? 1 : 0;
}
