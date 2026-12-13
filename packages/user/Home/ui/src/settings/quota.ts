// THE QUOTA BAR: while an app that has a fuel limit is in front, a thin bar under its name in the dock's bar, filled
// by the share of its budget used this period. NO BAR where there is no quota to show: the app has no limit (not
// approved yet, or "Always ask"), or nothing counts what it used yet. Green up to the limit; at the limit it is full
// and takes the warning colour. Everything shown comes through src/data (`spend`).
import { data } from "@/data";

import { h } from "./dom";
import "./parts.css";

/** Draws (or takes away) the bar under `here`, the bar's place for the app in front. `app` undefined: no app is in front. */
export const quotaBar = async (here: HTMLElement, app: string | undefined) => {
    const spend = app ? await data.spend(app).catch(() => undefined) : undefined;
    here.querySelector(".quota")?.remove();
    const limit = spend?.limit;
    if (!spend || spend.spent === null || !limit || limit.ask || !(Number(limit.budget) > 0)) return;
    const share = Math.min(1, Number(spend.spent) / Number(limit.budget));
    here.append(
        h(
            "span",
            { class: `quota${share >= 1 ? " reached" : ""}`, role: "meter", "aria-label": `${spend.name} has used ${spend.spent} of ${limit.budget} PSI of its fuel limit`, "aria-valuemin": "0", "aria-valuemax": "100", "aria-valuenow": String(Math.round(share * 100)) },
            h("i", { style: `width:${Math.round(share * 100)}%` }),
        ),
    );
};
