// ACTIVITY (a mock): what this device signed for the person, from every app. Home's, because the dock's signer is the
// one place that sees every app's transactions. A full frame, as Settings is, in the same manner.
//   `activityPage`: the list, newest first, by day; what waits for the person at the top; totals; filters.
//   `entryPage`:    one entry whole: Home's facts, then each action with its service's words, framed.
//   `stagedPage`:   a staged transaction (the system's StagedTx) that waits for the person's answer.
// Home says only what it knows (who sent, who paid, the fuel, the time, the block, the account that got each
// message). What an action MEANS is its service's to say, in a frame (src/settings/describe.ts).
import { type ActionRecord, type ActivityEntry, type ActivityKeeping, type ActivityRow, type Outcome, type Spend, type SpendAll, type Staged, data } from "@/data";

import { actionShown, facts } from "./describe";
import { h, put, why } from "./dom";
import { type IconName, appTile, failed, icon, tile } from "./icons";
import "./activity.css";
import "./parts.css";
import "./settings.css";

type Go = (to: string) => void;

const STATES: Record<Outcome, [IconName, string, string]> = {
    applied: ["applied", "Applied", "ok"],
    "chain-refused": ["failed", "Failed on chain", "bad"],
    "refused-person": ["refused", "You refused", "quiet"],
    "refused-local": ["stopped", "Stopped by Home", "warn"],
    pushed: ["waiting", "Sent, outcome not known yet", "quiet"],
    expired: ["expired", "Expired, never in a block", "warn"],
};
const HOME_ADDS: Record<string, string> = { "keys.publish": "your account key", "vserver.refill": "a fuel refill" };
const added = (a: { service: string; method: string }) => HOME_ADDS[`${a.service}.${a.method}`] ?? `${a.service}.${a.method}`;
/** How it got through: without a press (a standing permission), or by a press of the person's. */
const through = (row: { let_through: ActivityRow["let_through"]; app: string }): [string, boolean] =>
    row.let_through === "budget"
        ? [`No press: within @${row.app}'s budget`, true]
        : row.let_through === "standing"
          ? ["No press: a standing permission", true]
          : row.let_through === "own"
            ? ["No press: Home's own", true]
            : row.let_through === "allow-once"
              ? ["You allowed it once", false]
              : row.let_through === "first-approval"
                ? ["You approved its first", false]
                : ["You approved it on a sheet", false];
/** (What was asked and refused was approved by nobody.) */
const throughOf = (row: ActivityRow | ActivityEntry): [string, boolean] => (row.outcome === "refused-person" ? ["You were asked on a sheet", false] : through(row));

const clock = (ms: number) => new Date(ms).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
const whole = (ms: number) => new Date(ms).toLocaleString([], { year: "numeric", month: "short", day: "numeric", hour: "2-digit", minute: "2-digit", second: "2-digit" });
const dayOf = (ms: number) => {
    const day = new Date(ms).setHours(0, 0, 0, 0);
    const today = new Date().setHours(0, 0, 0, 0);
    return day === today ? "Today" : day === today - 86400000 ? "Yesterday" : new Date(ms).toLocaleDateString([], { weekday: "long", month: "long", day: "numeric" });
};
const short = (hex: string) => `${hex.slice(0, 8)}…${hex.slice(-8)}`;
const state = (outcome: Outcome, cls = "") => h("span", { class: `state ${STATES[outcome][2]}${cls ? ` ${cls}` : ""}` }, icon(STATES[outcome][0]), STATES[outcome][1]);
const frame = (...kids: (Node | false)[]) => h("section", { class: "settings solo" }, h("div", { class: "settings-main" }, ...kids.filter((kid): kid is Node => kid !== false)));
const back = (label: string, press: () => void) => h("button", { class: "settings-back always", type: "button", onclick: press }, icon("back"), label);
const title = (words: string) => h("h3", { class: "group-title" }, words);
const keptLine = (keeping: ActivityKeeping) =>
    h("p", { class: "said" }, keeping.shared ? "Shared between your devices — limits then count across all of them." : "Kept on this device.", ` For ${keeping.days} days or ${keeping.entries.toLocaleString()} entries, whichever comes first.`);

// ---------------------------------------------------------------------------------------------------------------
/** `/#activity`. `preset`: the review's way to open it filtered ("app", "failed", "search"). */
export const activityPage = async (stage: HTMLElement, asked: URLSearchParams, preset: string, go: Go) => {
    let app = asked.get("app") ?? (preset === "app" ? "chat" : "");
    let only = preset === "failed" ? "failed" : "all";
    let typed = preset === "search" ? "tokens" : "";
    const list = h("div", { class: "settings-pane" });
    stage.replaceChildren(frame(h("header", { class: "page-head" }, tile("activity", "pink", "big"), h("div", {}, h("h2", {}, "Activity"), h("p", {}, "Every transaction this device signed for you, from every app."))), list));
    let rows: ActivityRow[];
    let everything: ActivityRow[];
    let keeping: ActivityKeeping;
    let waits: Staged[];
    let every: SpendAll;
    let spends: Spend[];
    let me: string;
    try {
        [everything, keeping, waits, every, spends, me] = await Promise.all([data.activity(null, 100), data.activityKeeping(), data.staged(), data.spendAll(), data.spends(), data.session().then((session) => session.account ?? "")]);
        rows = app ? await data.activity(null, 100, app) : everything;
    } catch (error) {
        return put(list, failed(error, "activity", "Every transaction this device signs for you will be listed here, with the app that asked and the fuel it used. This device does not keep that list yet."));
    }
    const search = h("input", { class: "search-field", type: "search", placeholder: "Search an app, a service or an action", "aria-label": "Search activity", value: typed, autocomplete: "off" });
    search.addEventListener("input", () => ((typed = search.value), draw()));
    const rowOf = (row: ActivityRow) => {
        const [how, quick] = throughOf(row);
        const first = row.actions[0];
        const says = row.outcome === "chain-refused" ? row.refusal?.text : row.outcome === "refused-local" ? row.why?.words : "";
        return h(
            "button",
            { class: "item act-row", type: "button", onclick: () => go(`activity/${row.id}`) },
            appTile(row.app, row.app),
            h(
                "div",
                {},
                h("span", { class: "name" }, `@${row.app}`, row.via !== row.app && h("span", { class: "via" }, `, through @${row.via}`)),
                h("code", {}, first ? `${first.service}.${first.method}` : "", row.actions.length > 1 ? ` and ${row.actions.length - 1} more` : ""),
                h("span", { class: "chips" }, h("span", { class: `chip${quick ? " quick" : ""}` }, quick && icon("quick"), how), ...row.appended.map((a) => h("span", { class: "chip home" }, `Home added: ${added(a)}`))),
                !!says && h("small", { class: "node-said" }, row.outcome === "chain-refused" ? "The chain: " : "", says),
            ),
            h("span", { class: "act-end" }, h("b", {}, row.used ? `${row.used} PSI` : "—"), h("small", {}, clock(row.at_ms)), state(row.outcome, "glyph")),
            icon("chevron", "icon go"),
        );
    };
    const draw = () => {
        const apps = [...new Set(everything.map((row) => row.app))];
        const sum = (of: ActivityRow[]) => of.reduce((total, row) => total + Number(row.used ?? 0), 0);
        // THE TOTALS are what each app has spent of its budget (the same count the limits use), not a sum over this
        // list: clearing the list does not change them.
        const perApp = spends.filter((spend) => Number(spend.spent) > 0).sort((a, b) => Number(b.spent) - Number(a.spent));
        const shown = rows.filter(
            (row) =>
                (only === "all" || (only === "failed" ? row.outcome === "chain-refused" || row.outcome === "expired" : only === "refused" ? row.outcome === "refused-person" || row.outcome === "refused-local" : row.outcome === "pushed")) &&
                (!typed.trim() || [row.app, row.via, row.tx_id ?? "", ...row.actions.map((a) => `${a.service}.${a.method}`)].some((text) => text.includes(typed.trim().toLowerCase()))),
        );
        const days = [...new Set(shown.map((row) => dayOf(row.at_ms)))];
        const mine = waits.filter((one) => one.state === "open" && !one.accepted.includes(me) && !one.rejected.includes(me));
        const chip = (label: string, on: boolean, press: () => void, mark?: Node) => h("button", { class: `filter${on ? " on" : ""}`, type: "button", "aria-pressed": String(on), onclick: press }, mark ?? false, label);
        const pick = async (name: string) => {
            app = name;
            rows = name ? await data.activity(null, 100, name) : everything;
            draw();
        };
        put(
            list,
            ...(mine.length
                ? [
                      title("Waiting for you"),
                      h(
                          "div",
                          { class: "card" },
                          ...mine.map((one) =>
                              h(
                                  "button",
                                  { class: "item act-row", type: "button", onclick: () => go(`activity/staged/${one.id}`) },
                                  appTile(one.proposer, one.proposer),
                                  h("div", {}, h("span", { class: "name" }, `@${one.proposer} proposes a transaction`), h("code", {}, one.actions.map((a) => `${a.service}.${a.method}`).join(", ")), h("small", {}, `${one.accepted.length} of the ${one.needed.length} whose answer counts have accepted. It waits for yours.`)),
                                  h("span", { class: "dot", "aria-hidden": "true" }),
                                  icon("chevron", "icon go"),
                              ),
                          ),
                      ),
                  ]
                : []),
            perApp.length > 0 &&
                h(
                    "div",
                    { class: "gauge totals" },
                    h("div", { class: "total" }, h("small", {}, "Fuel used this period, all apps"), h("b", {}, `${every.spent} PSI`), h("small", {}, `of the ${every.limit.budget} PSI your apps may use together`), h("button", { class: "link", type: "button", onclick: () => go("settings/limits") }, "Fuel limits")),
                    h(
                        "div",
                        { class: "gauge-side" },
                        ...perApp.map((spend) => {
                            const part = spend.limit && !spend.limit.ask && Number(spend.limit.budget) > 0 ? Math.min(1, Number(spend.spent) / Number(spend.limit.budget)) : null;
                            return h(
                                "div",
                                { class: "gauge-app" },
                                appTile(spend.app, spend.name, "small"),
                                h("div", { class: "gauge-words" }, h("span", {}, `@${spend.app}`), h("small", {}, part === null ? `${spend.spent} PSI` : `${spend.spent} of ${spend.limit!.budget} PSI`), part !== null && h("span", { class: `meter${part >= 1 ? " reached" : ""}` }, h("i", { style: `width:${Math.round(part * 100)}%` }))),
                            );
                        }),
                    ),
                ),
            everything.length > 0 &&
                h(
                    "div",
                    { class: "filters" },
                    search,
                    h("div", { class: "filter-row", role: "group", "aria-label": "App" }, chip("All apps", !app, () => void pick("")), ...apps.map((name) => chip(`@${name}`, app === name, () => void pick(name), appTile(name, name, "small")))),
                    h(
                        "div",
                        { class: "seg", role: "radiogroup", "aria-label": "State" },
                        ...[
                            ["all", "All"],
                            ["failed", "Failed"],
                            ["refused", "Refused"],
                            ["open", "Not settled"],
                        ].map(([id, name]) => h("button", { type: "button", role: "radio", "aria-checked": String(only === id), onclick: () => ((only = id), draw()) }, name)),
                    ),
                ),
            ...(everything.length === 0
                ? [h("div", { class: "empty" }, h("span", { class: "empty-icon" }, icon("activity")), h("p", {}, perApp.length ? "Nothing is in the list: it was cleared, or everything in it is past its keeping. What each app has spent of its budget is as it was." : "Nothing signed on this device yet. Every transaction an app sends for you through Home is listed here, with what it used."))]
                : shown.length === 0
                  ? [h("div", { class: "empty" }, h("span", { class: "empty-icon" }, icon("search")), h("p", {}, "Nothing in the log matches."))]
                  : days.flatMap((day) => {
                        const of = shown.filter((row) => dayOf(row.at_ms) === day);
                        return [h("h3", { class: "group-title day" }, h("span", {}, day), h("span", {}, `${sum(of).toFixed(4)} PSI`)), h("div", { class: "card" }, ...of.map(rowOf))];
                    })),
            keptLine(keeping),
        );
        if (document.activeElement !== search && typed && preset !== "search") search.focus();
    };
    draw();
};

/** What is kept of an action's description: the stored words, or which of the three ways there are none. */
const saidOf = (a: ActionRecord) => (a.described ? { by: a.described_by.service, html: a.described.html } : a.described_state === "pending" ? ("pending" as const) : a.described_state === "gone" ? ("gone" as const) : null);
/**
 * Under the frame, quietly: whose plugin and which one (the content id of the wasm that was compiled, shortened), and
 * whether the person saw the description before the press. Pressed: both ids whole, each with a copy.
 */
const versionLine = (a: ActionRecord) => {
    if (a.described_state === "none") return false;
    const { service, plugin, plugin_plain } = a.described_by;
    const copyOf = (id: string, what: string) => {
        const done = h("button", { type: "button", "aria-label": `Copy ${what}`, onclick: () => void navigator.clipboard?.writeText(id).then(() => (done.lastChild!.textContent = "Copied")) }, icon("copy"), h("span", {}, "Copy"));
        return done;
    };
    const detail = h(
        "dl",
        { class: "plugin-ids" },
        h("div", {}, h("dt", {}, "Compiled"), h("dd", {}, h("code", {}, plugin_plain), copyOf(plugin_plain, "the id of the compiled plugin"))),
        h("div", {}, h("dt", {}, "In Files (of the stored bytes)"), h("dd", {}, plugin ? h("code", {}, plugin) : "Not kept in Files", plugin ? copyOf(plugin, "the id of the stored bytes") : false)),
    );
    detail.hidden = !new URLSearchParams(location.search).get("scenario")?.startsWith("plugin-");
    const press = h("button", { type: "button", "aria-expanded": String(!detail.hidden), onclick: () => ((detail.hidden = !detail.hidden), press.setAttribute("aria-expanded", String(!detail.hidden))) }, h("span", {}, `${plugin_plain.slice(0, 4)}…${plugin_plain.slice(-4)}`));
    return h("div", { class: "version-wrap" }, h("p", { class: "version" }, `Described by @${service}'s plugin ·`, press, a.described ? h("span", {}, a.shown_before ? "· You saw this before approving" : "· Described after signing") : false), detail);
};

// ---------------------------------------------------------------------------------------------------------------
/** `/#activity/<id>` ("first": the newest, for the review). */
export const entryPage = async (stage: HTMLElement, id: string, go: Go) => {
    const list = h("div", { class: "settings-pane" });
    stage.replaceChildren(frame(back("Activity", () => go("activity")), list));
    let entry: ActivityEntry | null;
    let explorer = false;
    let keeping: ActivityKeeping;
    try {
        const found = id === "first" ? (await data.activity(null, 1))[0]?.id : id;
        [entry, explorer, keeping] = await Promise.all([found ? data.activityEntry(found) : null, data.storeApp("explorer").then((one) => !!one), data.activityKeeping()]);
    } catch (error) {
        return put(list, failed(error, "activity", "This device does not keep the list of what it signed yet."));
    }
    if (!entry) return put(list, h("div", { class: "empty" }, h("span", { class: "empty-icon" }, icon("empty")), h("p", {}, "This entry is not kept any more.")));
    const one = entry;
    // (What the schema of now reads of the kept arguments: asked for when the entry is looked at, never stored with it.)
    const readable = new Map<ActionRecord, string | null>();
    await Promise.all([...one.actions, ...one.appended].map(async (a) => readable.set(a, a.args === null ? null : await data.readArgs(a.service, a.method, a.args).catch(() => null))));
    const withArgs = (a: ActionRecord) => ({ ...a, args_json: readable.get(a) ?? null });
    const [how] = throughOf(one);
    const copied = h("span", { class: "copied", role: "status" });
    const copy = h("button", { class: "link", type: "button", "aria-label": "Copy the transaction id", onclick: () => void navigator.clipboard?.writeText(one.tx_id ?? "").then(() => (copied.textContent = "Copied")) }, icon("copy"), "Copy");
    const block =
        one.block !== null
            ? h("span", {}, `Included in block ${one.block.toLocaleString()}`, one.block_id ? ` (id ${short(one.block_id)})` : "", one.proof && h("span", { class: "state ok proof" }, icon("proof"), "proof kept"))
            : one.outcome === "pushed"
              ? "Not known yet. Home asks the network again when it is next open."
              : one.outcome === "expired"
                ? `Never in a block. It expired at ${clock(one.expires_s * 1000)}.`
                : "Not sent, so in no block.";
    put(
        list,
        h("header", { class: "settings-head entry-head" }, appTile(one.app, one.app, "big"), h("h2", {}, `@${one.app}`, one.via !== one.app ? `, through @${one.via}` : ""), h("p", {}, whole(one.at_ms)), state(one.outcome, "pill")),
        ...(one.refusal ? [title("The chain refused it, in its words"), h("div", { class: "card" }, h("div", { class: "item words mono" }, one.refusal.text))] : []),
        ...(one.outcome === "refused-local" && one.why ? [title("Home did not send it"), h("div", { class: "card" }, h("div", { class: "item words" }, one.why.words))] : []),
        title("From Home"),
        h(
            "div",
            { class: "card padded" },
            facts(
                ["Sender", `@${one.account}`],
                ["Fee payer", `@${one.payer}`],
                ["Fuel used", one.used ? `${one.used} PSI` : "—"],
                ["Estimated before", one.estimate ? `${one.estimate} PSI` : "—"],
                ["CPU charged", one.cpu_us !== null ? `${one.cpu_us.toLocaleString()} µs` : "—"],
                ["Time", whole(one.at_ms)],
                ["Signed on", one.device],
                ["Let through", h("span", {}, how, one.why && one.outcome !== "refused-local" ? h("small", {}, one.why.words) : false)],
                one.tx_id !== null && ["Transaction", h("span", { class: "tx-id" }, h("code", {}, short(one.tx_id)), copy, copied)],
                ["Block", block],
            ),
        ),
        explorer && one.tx_id !== null && h("div", { class: "card" }, h("button", { class: "item", type: "button" }, tile("out", "blue", "small"), h("div", {}, "Open in Explorer"), icon("chevron", "icon go"))),
        title(one.actions.length > 1 ? `${one.actions.length} actions, in order` : "The action"),
        h(
            "div",
            { class: "card padded" },
            ...one.actions.map((a, n) => h("div", { class: "action-wrap" }, actionShown(n + 1, withArgs(a), saidOf(a), { stored: true }), versionLine(a))),
        ),
        ...(one.appended.length ? [title("Added by Home"), h("div", { class: "card padded" }, ...one.appended.map((a, n) => h("div", { class: "action-wrap" }, actionShown(one.actions.length + n + 1, withArgs(a), saidOf(a), { stored: true, added: true }), versionLine(a))))] : []),
        keptLine(keeping),
    );
    // (The review's way to show "Describe with the current version" pressed.)
    if (new URLSearchParams(location.search).get("scenario") === "current-version") list.querySelector<HTMLButtonElement>(".said-by.none .said-more")?.click();
};

// ---------------------------------------------------------------------------------------------------------------
/** A press that must be HELD: a slip of the finger answers nothing. */
const hold = (label: string, cls: string, done: () => void) => {
    const button = h("button", { class: `hold ${cls}`, type: "button" }, h("i", { "aria-hidden": "true" }), h("span", {}, label));
    let timer = 0;
    const start = () => {
        if (timer) return;
        button.classList.add("held");
        timer = window.setTimeout(() => (stop(), done()), 900);
    };
    const stop = () => {
        window.clearTimeout(timer);
        timer = 0;
        button.classList.remove("held");
    };
    button.addEventListener("pointerdown", start);
    for (const end of ["pointerup", "pointerleave", "pointercancel", "blur"]) button.addEventListener(end, stop);
    button.addEventListener("keydown", (event) => (event as KeyboardEvent).key === " " && start());
    button.addEventListener("keyup", stop);
    return button;
};

/** `/#activity/staged/<id>`: a staged transaction that names the person among those whose answer counts. */
export const stagedPage = async (stage: HTMLElement, id: number, go: Go) => {
    const list = h("div", { class: "settings-pane" });
    stage.replaceChildren(frame(back("Activity", () => go("activity")), list));
    const draw = async () => {
        let one: Staged | null;
        let me: string;
        try {
            [one, me] = await Promise.all([data.stagedOne(id), data.session().then((session) => session.account ?? "")]);
        } catch (error) {
            return put(list, failed(error, "activity", "Proposals that wait for your answer will be shown here. Home cannot read them yet."));
        }
        if (!one) return put(list, h("div", { class: "empty" }, h("span", { class: "empty-icon" }, icon("empty")), h("p", {}, "This proposal is no longer staged: it was executed, rejected, or removed by its proposer.")));
        const staged = one;
        const said = await Promise.all(staged.actions.map((a) => data.describe(a.service, a.method, a.args).catch(() => "failed" as const)));
        const mine = staged.accepted.includes(me) ? { accepted: true } : staged.rejected.includes(me) ? { accepted: false } : undefined;
        const fault = h("p", { class: "said relay-error", role: "alert" });
        const answer = (how: "accept" | "reject") => void data.answerStaged(staged.id, how).then(draw, (error) => (fault.textContent = why(error)));
        const [glyph, words, tone]: [IconName, string, string] =
            staged.state === "executed"
                ? ["applied", "Executed", "ok"]
                : staged.state === "rejected"
                  ? ["failed", "Rejected, and removed", "bad"]
                  : staged.enough
                    ? ["waiting", "Enough have accepted. It waits to be executed", "quiet"]
                    : mine
                      ? ["waiting", `You ${mine.accepted ? "accepted" : "rejected"}. It waits for the others`, "quiet"]
                      : ["waiting", "It waits for your answer", "warn"];
        put(
            list,
            h("header", { class: "settings-head entry-head" }, appTile(staged.proposer, staged.proposer, "big"), h("h2", {}, `@${staged.proposer} proposes a transaction`), h("p", {}, `Staged ${whole(staged.propose_date_ms)}, in block ${staged.propose_block.toLocaleString()}`), h("span", { class: `state pill ${tone}` }, icon(glyph), words)),
            title(`Whose acceptance can count: ${staged.accepted.length} of ${staged.needed.length} have accepted${staged.enough ? ", which is enough" : ", not enough yet"}`),
            h(
                "div",
                { class: "card" },
                ...staged.needed.map((account) => {
                    const response = staged.accepted.includes(account) ? { accepted: true } : staged.rejected.includes(account) ? { accepted: false } : undefined;
                    return h(
                        "div",
                        { class: "item" },
                        appTile(account, account),
                        h("div", {}, `@${account}`, account === me ? " (you)" : "", account === staged.proposer && h("small", {}, "Proposed it: a proposal is also an acceptance")),
                        response ? h("span", { class: `state ${response.accepted ? "ok" : "bad"}` }, icon(response.accepted ? "applied" : "failed"), response.accepted ? "Accepted" : "Rejected") : h("span", { class: "state quiet" }, icon("waiting"), "No answer yet"),
                    );
                }),
            ),
            title("From Home"),
            h(
                "div",
                { class: "card padded" },
                facts(
                    ["Proposer", `@${staged.proposer}`],
                    ["Senders of its actions", [...new Set(staged.actions.map((a) => `@${a.sender}`))].join(", ")],
                    ["Staged transaction", h("span", { class: "tx-id" }, h("code", {}, `#${staged.id} · ${short(staged.txid)}`))],
                    ["When enough accept", staged.auto_exec ? "It executes by itself" : "Somebody must execute it"],
                    ["Fuel", "Your answer is one transaction of yours. The staged actions use fuel when they execute."],
                    ["Block", staged.state === "executed" ? "Executed. Its block is in the history of the staging service." : "Not executed, so in no block"],
                ),
            ),
            title(staged.actions.length > 1 ? `${staged.actions.length} actions, frozen as proposed, in order` : "The action, frozen as proposed"),
            h("div", { class: "card padded" }, ...staged.actions.map((a, n) => actionShown(n + 1, { service: a.service, method: a.method, sender: a.sender, args_json: a.args }, said[n]))),
            h("p", { class: "said" }, "What the services say is shown before your answer here, because you are approving what somebody else wrote."),
            fault,
            staged.state === "open" && !staged.enough && !mine && h("div", { class: "hold-row" }, hold("Hold to reject", "quiet", () => answer("reject")), hold("Hold to accept", "strong", () => answer("accept"))),
            staged.state === "open" && !staged.enough && !!mine && h("p", { class: "said" }, `You ${mine.accepted ? "accepted" : "rejected"} it. You can change your answer while it is staged.`),
            staged.state === "open" && !staged.enough && !!mine && h("div", { class: "hold-row" }, hold(mine.accepted ? "Hold to reject instead" : "Hold to accept instead", "quiet", () => answer(mine.accepted ? "reject" : "accept"))),
        );
    };
    await draw();
};
