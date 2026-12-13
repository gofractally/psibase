// WHAT AN APP MAY SPEND OF THE PERSON'S FUEL. A MOCK, for review before anything is built (owner, issue 2531: "a
// hostile app could issue a transaction that would cost a lot of fuel before you even loaded the page"; so the
// server estimates a test run, automatic use is limited, the first transaction of an installed app needs Home's
// approval with the limits in view, and every transaction shows on the fuel bar).
//
// Four things, all the dock's own (no app draws or answers any of them):
//   1. `firstSheet`:  the first transaction of an app: who, what, the estimate, the limits about to be granted;
//   2. `againBar`:    an app reached its limit: a quiet bar, three presses, never a blocking surprise;
//   3. Settings > Fuel limits: src/settings/limits.ts;
//   4. `fuelPage`:    how the bar's fuel line shows transactions, as stills and live.
// The limits are one of Home's settings: `spend: { all, ask_above, default, apps }`. What the dock says of a transaction
// is its own fixed sentences with the facts filled in (the app, the service, the action's name, the estimate):
// never an app's or a schema's prose. An app that has not been approved yet is
// ASKED ABOUT (its first transaction); after that it has its entry, or the default. Everything shown comes
// through src/data.
import { type Fuel, type Pending, type SpendLimit, data } from "@/data";

import { actionAsked, facts } from "../settings/describe";
import { h, put, why } from "../settings/dom";
import { appName, limitFields, pct, periodName, psi, until } from "../settings/limits";

type Go = (to: string) => void;

/**
 * WHAT A TRANSACTION IS, AS HOME KNOWS IT: who sends, who pays, the estimate, and for each action the account that
 * gets the message. What an action means is its service's to say: one row each that the person may open (open
 * already where they chose so in Settings). What Home adds itself is marked.
 */
const txShown = (asked: Pending, sender: string, estimate: string | null, open: boolean) =>
    h(
        "div",
        { class: "tx-shown" },
        facts(["Sender", `@${sender}`], ["Fee payer", `@${sender}`], ["Estimated fuel", estimate === null ? "—" : `${estimate} PSI`], ["Block", "Not sent yet, so in no block"]),
        h("h3", {}, asked.tx.actions.length > 1 ? `${asked.tx.actions.length} actions, in order` : "The action"),
        ...asked.tx.actions.map((action, n) => actionAsked(n + 1, { sender, ...action }, open)),
        ...(asked.tx.publishesKey ? [actionAsked(asked.tx.actions.length + 1, { sender, service: "keys", method: "publish", args: `{"app":"${asked.app}"}` }, open, true)] : []),
        h("p", { class: "dimmed" }, "A service may say nothing of its action. You can still allow it: Home's facts above are what it is judged by."),
    );

/** The dock's sheet, from under the bar, over whatever is in front. */
const sheet = (...kids: (Node | string | false)[]) => h("div", { class: "dock-sheet-back" }, h("div", { class: "dock-sheet", role: "dialog", "aria-modal": "true" }, ...kids.filter((kid): kid is Node | string => kid !== false)));

// ---------------------------------------------------------------------------------------------------------------
// 1. THE FIRST TRANSACTION OF AN APP.
export const firstSheet = async (stage: HTMLElement, asked: Pending, pulse: () => void) => {
    const [estimate, proposed, fuel, every, session, open] = await Promise.all([data.estimate(asked.tx), data.spendDefault(), data.fuel(), data.spendAll(), data.session(), data.describeFirst()]);
    const who = appName(asked);
    const said = h("div", { class: "limit-said", "aria-live": "polite" });
    const fault = h("p", { class: "bad", role: "alert" });
    const says = (limit: SpendLimit) => {
        const budget = Number(limit.budget);
        const one = estimate.fuel === null ? null : Number(estimate.fuel);
        put(
            said,
            !(budget > 0) && h("p", { class: "bad" }, "Type a budget above zero, or press Not now."),
            one !== null && budget > 0 && one > budget && h("p", { class: "bad" }, `This one transaction is estimated at more than that budget, so it would not be sent.`),
            one !== null && budget > 0 && one <= budget && one >= 0.1 * budget && h("p", { class: "bad" }, `This one transaction is about ${pct(one, budget)}% of that budget: about ${Math.max(1, Math.floor(budget / one))} like it each ${periodName(limit.per)}.`),
            one !== null && one > Number(every.askAbove) && h("p", { class: "bad" }, `It is estimated above ${every.askAbove} PSI. One that large always asks first, whatever the budget.`),
            budget > Number(fuel.held) && h("p", { class: "bad" }, `You hold ${fuel.held} PSI of fuel, less than this budget. An app can never use more than you hold; when fuel runs out everything waits until you buy more.`),
        );
    };
    const fields = limitFields("first", proposed, says);
    const close = (line?: string) => {
        back.remove();
        if (line) stage.prepend(h("div", { class: "carried", role: "status" }, h("p", {}, line)));
    };
    const allow = h(
        "button",
        {
            class: "press",
            type: "button",
            onclick: () => {
                const limit = fields.read();
                if (!(Number(limit.budget) > 0)) return says(limit);
                allow.disabled = true;
                void data
                    .setSpend(asked.app, limit)
                    .then(() => data.answer(asked.id, "allow"))
                    .then(() => (close(), pulse()))
                    .catch((error) => ((allow.disabled = false), (fault.textContent = why(error))));
            },
        },
        "Allow",
    );
    const back = sheet(
        h("div", { class: "by" }, "Psinet asks · not the app"),
        h("h2", {}, `${who} wants to send its first transaction`),
        txShown(asked, session.account ?? "", estimate.fuel, open),
        h(
            "p",
            { class: "tx-estimate" },
            estimate.fuel === null ? h("b", {}, "The network gave no estimate for this one.") : "",
            estimate.fuel === null ? " It is sent only if you allow it, and it is still held to the limit below." : "An estimate only gates; what is counted is what it really uses.",
        ),
        h("h3", {}, `What ${who} may use without asking again`),
        fields.node,
        h("p", { class: "dimmed" }, `A proposal: change it here, or later in Settings › Fuel limits. Past it, the app waits and you are asked. All your apps together are held to ${every.limit.budget} PSI each ${periodName(every.limit.per)}. Counted on this device, from the fuel each transaction really used.`),
        said,
        fault,
        h(
            "div",
            { class: "acts" },
            h("button", { class: "press quiet", type: "button", onclick: () => void data.answer(asked.id, "refuse").then(() => close(`Nothing was sent. ${who} will ask again when it next has something to send.`)) }, "Not now"),
            allow,
        ),
    );
    stage.append(back);
    says(proposed);
};

// ---------------------------------------------------------------------------------------------------------------
// 2. AN APP REACHED ITS LIMIT: a quiet bar under the dock's bar. The app's transaction waits; nothing is hidden.
export const againBar = async (stage: HTMLElement, asked: Pending, go: Go, pulse: () => void) => {
    const [spend, estimate, every, session, open] = await Promise.all([data.spend(asked.app), data.estimate(asked.tx), data.spendAll(), data.session(), data.describeFirst()]);
    const limit = spend.limit;
    if (!limit) return;
    // (The app in front has a limit: the quota bar under it is drawn by review.ts, and stays.)
    const who = appName(asked);
    const period = periodName(limit.per);
    const left = Math.max(0, Number(limit.budget) - Number(spend.spent));
    const ends = spend.periodEnds ? ` The ${period} ends in ${until(spend.periodEnds)}.` : "";
    const words =
        asked.reason === "all"
            ? [`Your apps together have used ${every.spent} of ${every.limit.budget} PSI this ${periodName(every.limit.per)}.`, ` ${who}'s next transaction waits.${every.periodEnds ? ` The ${periodName(every.limit.per)} ends in ${until(every.periodEnds)}.` : ""}`]
            : asked.reason === "ask-above"
              ? [`${who} wants to send a transaction estimated at ${estimate.fuel ?? "an unknown amount of"} PSI.`, ` One above ${every.askAbove} PSI always asks first. It has used ${spend.spent} of ${limit.budget} PSI this ${period}.`]
              : asked.reason === "rate"
            ? [`${who} sent ${spend.lastMinute} transactions in the last minute, its limit.`, ` Its next one waits. It has used ${spend.spent} of ${limit.budget} PSI this ${period}.`]
            : asked.reason === "over-left"
              ? [`${who} wants to send a transaction estimated at ${estimate.fuel ?? "an unknown amount of"} PSI.`, ` Only ${psi(left)} PSI is left of its ${limit.budget} PSI this ${period}, so it waits.${ends}`]
              : [`${who} has used ${spend.spent} of ${limit.budget} PSI this ${period}.`, ` Its next transaction waits.${ends}`];
    const bar = h("div", { class: "carried spend-bar", role: "status" });
    // WHAT WAITS: shut, one press away; open already where one transaction is what is asked about, or the person chose so.
    const shown = h("div", { class: "spend-shown" }, txShown(asked, session.account ?? "", estimate.fuel, open));
    shown.hidden = !(open || asked.reason === "ask-above");
    const more = h("button", { class: "press quiet spend-more", type: "button", "aria-expanded": String(!shown.hidden), onclick: () => ((shown.hidden = !shown.hidden), more.setAttribute("aria-expanded", String(!shown.hidden)), (more.textContent = shown.hidden ? "What it sends" : "Hide what it sends")) }, shown.hidden ? "What it sends" : "Hide what it sends");
    const answer = (how: "once" | "refuse", line: string) => void data.answer(asked.id, how).then(() => (put(bar, h("p", {}, line)), how === "once" && pulse()));
    put(
        bar,
        h("p", { class: "grow" }, h("b", {}, words[0]), words[1]),
        more,
        h(
            "div",
            { class: "spend-acts" },
            h("button", { class: "press quiet", type: "button", onclick: () => answer("refuse", `Refused. ${who} was told that this transaction was not sent.`) }, "Refuse"),
            h("button", { class: "press quiet", type: "button", onclick: () => answer("once", `Sent, this once. ${who}'s limit is as it was.`) }, "Allow once"),
            h("button", { class: "press", type: "button", onclick: () => go(asked.reason === "all" || asked.reason === "ask-above" ? "settings/limits" : `settings/limits?app=${asked.app}`) }, "Raise the limit"),
        ),
    );
    bar.append(shown);
    stage.prepend(bar);
};

// ---------------------------------------------------------------------------------------------------------------
// 4. THE FUEL LINE OF THE BAR. Every transaction that goes through Home shows on it; nothing slides out unless one
// transaction is LARGE. The states, each as stills (so that they can be judged without motion) and, in the bar at
// the top of this page, live.
export type FuelState = "idle" | "one" | "burst" | "draining" | "limit";
const STATES: { state: FuelState; name: string; words: string; frames: { level: number; glow: number; low?: boolean; held?: boolean }[] }[] = [
    { state: "idle", name: "Idle", words: "Nothing is being sent. The line is still.", frames: [{ level: 72, glow: 0 }] },
    { state: "one", name: "One transaction", words: "One soft pulse of the line, about half a second, as the level steps down.", frames: [{ level: 72, glow: 0 }, { level: 72, glow: 1 }, { level: 71, glow: 0.4 }, { level: 71, glow: 0 }] },
    { state: "burst", name: "A burst", words: "Three or more within ten seconds: the line breathes slowly for as long as they keep coming. One pulse per breath, not one per transaction.", frames: [{ level: 70, glow: 0.3 }, { level: 69, glow: 1 }, { level: 68, glow: 0.3 }, { level: 67, glow: 1 }] },
    { state: "draining", name: "Draining fast", words: "More than a twentieth of the fuel held went within a minute: the line turns to the warning colour and breathes faster.", frames: [{ level: 52, glow: 0.3, low: true }, { level: 47, glow: 1, low: true }, { level: 42, glow: 0.3, low: true }, { level: 37, glow: 1, low: true }] },
    { state: "limit", name: "An app's limit reached", words: "The line stops moving and is outlined; the quiet bar under the dock's bar says which app waits.", frames: [{ level: 37, glow: 0, low: true, held: true }] },
];
const chip = (frame: { level: number; glow: number; low?: boolean; held?: boolean }) =>
    h("span", { class: "fuel-still" }, h("b", {}, "alice"), h("span", { class: `fuel${frame.low ? " low" : ""}${frame.held ? " held" : ""}`, style: `--glow:${frame.glow}` }, h("i", { style: `width:${frame.level}%` })));

/** Sets the live bar's fuel line: its level, and how it moves. */
export const showFuel = (fuel: Fuel, state: FuelState) => {
    for (const line of document.querySelectorAll<HTMLElement>("#me .fuel")) {
        line.className = `fuel${state === "draining" || state === "limit" || fuel.low ? " low" : ""}${state === "limit" ? " held" : ""}${state === "burst" ? " breathe" : state === "draining" ? " breathe fast" : ""}`;
        (line.firstElementChild as HTMLElement).style.width = `${Math.min(100, Math.round((100 * Number(fuel.held)) / Number(fuel.capacity)))}%`;
    }
};
/** One pulse of the live bar's fuel line (nothing moves for a person who asked for reduced motion: the level alone changes). */
export const pulseFuel = () => {
    for (const line of document.querySelectorAll<HTMLElement>("#me .fuel")) {
        line.classList.remove("pulse");
        void line.offsetWidth;
        line.classList.add("pulse");
    }
};

let stop: (() => void) | undefined;
export const stopFuel = () => (stop?.(), (stop = undefined));

export const fuelPage = async (stage: HTMLElement, scenario: string) => {
    const page = h("section", { class: "page fuel-page" });
    stage.replaceChildren(page);
    const notice = h("div", { class: "fuel-notice", role: "status", hidden: true });
    stage.append(notice);
    put(
        page,
        h("h1", {}, "The fuel line, as transactions go through"),
        h("p", { class: "lead" }, "The bar at the top of this page is live in this scenario. Below, each state as stills. For a person who asked for reduced motion nothing pulses: the level and the colour change, and that is all."),
        ...STATES.map((s) => h("div", { class: `fuel-state${s.state === scenario || (scenario === "typical" && s.state === "idle") ? " now" : ""}` }, h("div", { class: "fuel-words" }, h("b", {}, s.name), h("small", {}, s.words)), h("div", { class: "fuel-frames" }, ...s.frames.map(chip)))),
        h(
            "div",
            { class: `fuel-state${scenario === "large" ? " now" : ""}` },
            h("div", { class: "fuel-words" }, h("b", {}, "One large transaction"), h("small", {}, "The only time anything slides out: one transaction that really used more than the amount that always asks (0.1 PSI). You were asked about it, or its estimate was too low. A short notice under the bar, gone in six seconds; it names the app and what was used.")),
            h("div", { class: "fuel-frames" }, h("span", { class: "fuel-notice still" }, h("b", {}, '@psitube ("PsiTube") used 0.42 PSI of fuel'), h("small", {}, "in one transaction · you allowed it once"))),
        ),
    );
    stopFuel();
    const state: FuelState = scenario === "burst" ? "burst" : scenario === "draining" ? "draining" : scenario === "limit" ? "limit" : scenario === "one" || scenario === "large" ? "one" : "idle";
    showFuel(await data.fuel(), state);
    stop = data.onTransaction((sent) => {
        void data.fuel().then((fuel) => showFuel(fuel, state));
        if (state === "one") pulseFuel();
        if (sent.large) {
            put(notice, h("b", {}, `${appName(sent)} used ${sent.fuel} PSI of fuel`), h("small", {}, "in one transaction"));
            notice.hidden = false;
            window.setTimeout(() => (notice.hidden = true), 6000);
        }
    });
};
