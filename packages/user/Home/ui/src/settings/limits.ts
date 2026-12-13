// SETTINGS > FUEL LIMITS: what each app may use of the person's fuel without asking. The limits are one of Home's
// settings, `spend: { all, ask_above, default, apps }` (src/settings/spend-core.ts). An app is named by its account.
// Everything shown comes through src/data.
import { type Spend, type SpendAll, type SpendLimit, data } from "@/data";

import { h, put, why } from "./dom";
import { appTile, icon, tile } from "./icons";
import { amountFault, limitFault } from "./spend-core";

type Go = (to: string) => void;

export const PERIODS: [number, string][] = [
    [3600, "hour"],
    [86400, "day"],
    [604800, "week"],
];
export const periodName = (per: number) => PERIODS.find(([seconds]) => seconds === per)?.[1] ?? `${per} seconds`;
/** An app is named by its ACCOUNT first, then by what its listing calls it: two apps can share a name, never an account. */
export const appName = (at: { app: string; name: string }) => (at.name && at.name !== at.app ? `@${at.app} ("${at.name}")` : `@${at.app}`);
export const psi = (n: number) => (n >= 0.01 ? n.toFixed(2) : n.toFixed(4));
export const pct = (part: number, whole: number) => (whole > 0 ? Math.round((100 * part) / whole) : 0);
export const until = (ms: number) => {
    const minutes = Math.max(1, Math.round((ms - Date.now()) / 60000));
    return minutes < 60 ? `${minutes} min` : minutes < 2880 ? `${Math.round(minutes / 60)} h` : `${Math.round(minutes / 1440)} days`;
};

/** The three fields of a limit, editable in place. `changed` is told on every keystroke. */
export const limitFields = (id: string, limit: SpendLimit, changed: (now: SpendLimit) => void) => {
    const budget = h("input", { id: `${id}-budget`, type: "text", inputmode: "decimal", value: limit.budget, "aria-label": "Budget in PSI", autocomplete: "off" });
    const per = h("select", { id: `${id}-per`, "aria-label": "Period" }, ...PERIODS.map(([seconds, name]) => h("option", { value: String(seconds), selected: seconds === limit.per }, `each ${name}`)));
    const rate = h("input", { id: `${id}-rate`, type: "text", inputmode: "numeric", value: String(limit.rate ?? ""), "aria-label": "Transactions a minute", autocomplete: "off" });
    // (An empty rate is no rate limit. Anything else typed there is read as it stands, and refused if it is no whole number.)
    const read = (): SpendLimit => ({ budget: budget.value.trim() || "0", per: Number(per.value), ...(rate.value.trim() ? { rate: Number(rate.value.trim()) } : {}) });
    for (const field of [budget, per, rate]) field.addEventListener("input", () => changed(read()));
    return { node: h("div", { class: "limit-fields" }, h("label", {}, h("span", {}, "Budget"), h("span", { class: "with-unit" }, budget, h("i", {}, "PSI")), per), h("label", {}, h("span", {}, "At most"), h("span", { class: "with-unit" }, rate, h("i", {}, "transactions a minute")))), read };
};


// ---------------------------------------------------------------------------------------------------------------
export const limitsPanel = async (panel: HTMLElement, opened: string | null, go: Go) => {
    const head = h("div", { class: "head" }, h("span", {}, "Fuel limits"), h("button", { class: "link", type: "button", onclick: () => go("settings") }, "Back"));
    put(panel, head, h("p", { class: "said" }, "…"));
    let spends: Spend[];
    let proposed: SpendLimit;
    let every: SpendAll;
    /** Whether anything counts what apps use and holds them to these limits. Until it does the page says so, and shows no figure of use. */
    let enforced: boolean;
    try {
        [spends, proposed, every, enforced] = await Promise.all([data.spends(), data.spendDefault(), data.spendAll(), data.limitsEnforced()]);
    } catch (error) {
        return put(panel, head, h("p", { class: "said", role: "alert" }, why(error)));
    }
    let open = opened;
    const again = async () => {
        spends = await data.spends();
        draw();
    };
    const draw = () => {
        const row = (spend: Spend) => {
            const asks = spend.limit?.ask === true;
            const limit = asks ? null : spend.limit;
            const reached = !!limit && spend.spent !== null && Number(spend.spent) >= Number(limit.budget);
            const used = limit && spend.spent !== null ? `${spend.spent} of ${limit.budget} PSI this ${periodName(limit.per)}` : limit ? `${limit.budget} PSI each ${periodName(limit.per)}` : "";
            const line = limit ? `${used}${spend.periodEnds ? ` · ends in ${until(spend.periodEnds)}` : ""}${limit.rate ? ` · ${limit.rate} a minute` : ""}` : "Always ask: every transaction is shown to you first";
            const top = h(
                "button",
                { class: "item", type: "button", "aria-expanded": String(open === spend.app), onclick: () => ((open = open === spend.app ? null : spend.app), draw()) },
                appTile(spend.app, spend.name),
                h("span", { class: "grow" }, h("span", { class: "name" }, appName(spend)), h("small", { class: reached ? "relay-bad" : "" }, reached ? `Limit reached. ${line}` : line)),
                icon("chevron", `icon go${open === spend.app ? " down" : ""}`),
            );
            if (open !== spend.app) return h("div", { class: "limit-row" }, top);
            const fields = limitFields(`row-${spend.app}`, limit ?? proposed, () => undefined);
            const fault = h("p", { class: "relay-error", role: "alert" });
            const save = (next: SpendLimit | null) => {
                const bad = next ? limitFault(next) : null;
                if (bad) return void (fault.textContent = bad);
                void data.setSpend(spend.app, next).then(again, (error) => (fault.textContent = why(error)));
            };
            return h(
                "div",
                { class: "limit-row open" },
                top,
                fields.node,
                fault,
                h(
                    "div",
                    { class: "relay-acts" },
                    h("button", { class: "link", type: "button", onclick: () => go(`activity?app=${spend.app}`) }, "This app's activity"),
                    h("button", { class: "link", type: "button", onclick: () => save(null) }, "Reset to default"),
                    h("button", { class: "link", type: "button", disabled: asks, onclick: () => save({ ...(spend.limit ?? proposed), ask: true }) }, "Always ask"),
                    h("button", { class: "link strong", type: "button", onclick: () => save(fields.read()) }, "Save"),
                ),
            );
        };
        const fresh = limitFields("default", proposed, () => undefined);
        const allBudget = h("input", { id: "all-budget", type: "text", inputmode: "decimal", value: every.limit.budget, "aria-label": "Budget for all apps together, in PSI", autocomplete: "off" });
        const allPer = h("select", { id: "all-per", "aria-label": "Period" }, ...PERIODS.map(([seconds, name]) => h("option", { value: String(seconds), selected: seconds === every.limit.per }, `each ${name}`)));
        const above = h("input", { id: "ask-above", type: "text", inputmode: "decimal", value: every.askAbove, "aria-label": "Ask about one transaction above, in PSI", autocomplete: "off" });
        const allReached = every.spent !== null && Number(every.spent) >= Number(every.limit.budget);
        const allFault = h("p", { class: "relay-error", role: "alert" });
        const freshFault = h("p", { class: "relay-error", role: "alert" });
        const saveAll = () => {
            const next = { budget: allBudget.value.trim(), per: Number(allPer.value) };
            const bad = limitFault(next) ?? amountFault(above.value.trim());
            if (bad) return void (allFault.textContent = bad);
            void data.setSpendAll(next, above.value.trim()).then(async () => ((every = await data.spendAll()), draw()), (error) => (allFault.textContent = why(error)));
        };
        const saveFresh = () => {
            const next = fresh.read();
            const bad = limitFault(next);
            if (bad) return void (freshFault.textContent = bad);
            void data.setSpendDefault(next).then(async () => ((proposed = await data.spendDefault()), (spends = await data.spends()), draw()), (error) => (freshFault.textContent = why(error)));
        };
        // THE METER: all apps together as a ring (used of the budget), and each app with a limit as a bar, the most used first.
        const share = Math.min(1, Number(every.limit.budget) > 0 ? Number(every.spent) / Number(every.limit.budget) : 0);
        const ring = document.createElementNS("http://www.w3.org/2000/svg", "svg");
        ring.setAttribute("viewBox", "0 0 120 120");
        ring.setAttribute("class", `ring${allReached ? " reached" : ""}`);
        ring.setAttribute("role", "img");
        ring.setAttribute("aria-label", `All apps together have used ${every.spent} of ${every.limit.budget} PSI this ${periodName(every.limit.per)}`);
        // (A round cap draws a dot for a line of no length: nothing used draws no line at all.)
        ring.innerHTML = `<circle class="ring-track" cx="60" cy="60" r="52"/>${share > 0 ? `<circle class="ring-used" cx="60" cy="60" r="52" pathLength="100" stroke-dasharray="${(share * 100).toFixed(1)} 100" transform="rotate(-90 60 60)"/>` : ""}`;
        const bars = spends
            .filter((spend) => spend.spent !== null && spend.limit && !spend.limit.ask && Number(spend.limit.budget) > 0)
            .sort((a, b) => Number(b.spent) - Number(a.spent))
            .map((spend) => {
                const part = Math.min(1, Number(spend.spent) / Number(spend.limit!.budget));
                return h("div", { class: "gauge-app" }, appTile(spend.app, spend.name, "small"), h("div", { class: "gauge-words" }, h("span", {}, spend.name), h("small", {}, `${spend.spent} of ${spend.limit!.budget} PSI`), h("span", { class: `meter${part >= 1 ? " reached" : ""}` }, part > 0 && h("i", { style: `width:${Math.round(part * 100)}%` }))));
            });
        const gauge = h(
            "div",
            { class: "gauge" },
            h("div", { class: "gauge-ring" }, ring, h("div", { class: "gauge-figure" }, h("b", {}, every.spent ?? ""), h("small", {}, `of ${every.limit.budget} PSI`))),
            h("div", { class: "gauge-side" }, h("b", {}, allReached ? "All apps together: limit reached" : `All apps together, this ${periodName(every.limit.per)}`), h("small", {}, every.periodEnds ? `The ${periodName(every.limit.per)} ends in ${until(every.periodEnds)}.` : "Nothing has been sent in it yet."), ...bars),
        );
        put(
            panel,
            head,
            // (No figure of use where nothing counts it: the limits are shown as what they are, saved.)
            enforced && every.spent !== null ? gauge : h("p", { class: "said", id: "limits-not-yet" }, h("b", {}, "Not in force yet. "), "What you set here is kept with your settings. Home does not yet count what each app uses or hold an app to its limit, so nothing here shows use, and no app is stopped or asked about by these limits yet."),
            enforced && h("button", { class: "item", type: "button", onclick: () => go("activity") }, tile("activity", "pink", "small"), h("div", {}, "See activity", h("small", {}, "Every transaction this device signed, with what it used")), icon("chevron", "icon go")),
            enforced && h("p", { class: "said" }, "Past its limit an app waits and you are asked: no app can use more than you set here. While an app with a limit is in front, a thin bar under its name in the bar at the top shows how much of it is used."),
            h("div", { class: "head" }, h("span", {}, "All apps together")),
            h("div", { class: "limit-fields" }, h("label", {}, h("span", {}, "Budget"), h("span", { class: "with-unit" }, allBudget, h("i", {}, "PSI")), allPer), h("label", {}, h("span", {}, "Ask above"), h("span", { class: "with-unit" }, above, h("i", {}, "PSI in one transaction")))),
            allFault,
            h("div", { class: "relay-acts" }, h("button", { class: "link strong", id: "all-save", type: "button", onclick: saveAll }, "Save")),
            h("p", { class: "said" }, enforced ? "One transaction estimated above that always asks first, whatever its app's budget." : "One transaction estimated above that is to ask first, whatever its app's budget."),
            h("div", { class: "rule" }),
            h("div", { class: "head" }, h("span", {}, "Each app")),
            ...(spends.length ? spends.map(row) : [h("div", { class: "empty" }, h("span", { class: "empty-icon" }, icon("limits")), h("p", {}, enforced ? "None of your apps has sent a transaction yet. Each asks before its first." : "You have no apps yet."))]),
            h("div", { class: "rule" }),
            h("div", { class: "head" }, h("span", {}, "For a new app")),
            h("p", { class: "said" }, enforced ? "A new app always asks before its first transaction. The question then proposes this, and an app you never set a limit for has it:" : "An app you never set a limit for has this:"),
            fresh.node,
            freshFault,
            h("div", { class: "relay-acts" }, h("button", { class: "link strong", id: "default-save", type: "button", onclick: saveFresh }, "Save")),
            h("p", { class: "said" }, enforced ? "Counted on this device, from the fuel each transaction really used. A transaction several apps take part in counts for the app whose page started it. The limits are kept in your files with your other settings." : "The limits are kept with your other settings."),
        );
    };
    draw();
};

