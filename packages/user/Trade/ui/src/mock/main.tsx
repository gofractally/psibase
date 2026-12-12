// The page over the mock: `?user=alice` signs in, `?bot` keeps somebody
// trading, `?theme=dark`, `?levels=N` seeds a deeper book. `window.mock`
// is the mock plugin (its `service` is the mock service) and
// `window.perf` the measurements (./perf.ts).
import type { Root } from "react-dom/client";

import { App } from "../app";
import { frames } from "../lib/chart";
import { measure, measureCharts } from "./perf";
import { type MockPlugin, bot, seeded } from "./plugin";

declare global {
    interface Window {
        mock: MockPlugin;
        perf: typeof measure;
        perfCharts: typeof measureCharts;
        chartFrames: typeof frames;
    }
}

export const start = (root: Root) => {
    const params = new URLSearchParams(location.search);
    const plugin = seeded(Number(params.get("levels") ?? 12));
    plugin.user = params.get("user") ?? "";
    plugin.walletAsksOnce = params.has("wallet-asks");
    const theme = params.get("theme") ?? (matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light");
    document.documentElement.classList.toggle("dark", theme === "dark");
    if (params.has("bot")) bot(plugin);
    window.mock = plugin;
    window.perf = measure;
    window.perfCharts = measureCharts;
    window.chartFrames = frames;
    const Chrome = () =>
        plugin.user ? (
            <button type="button" className="trade-link" id="mock-user" onClick={() => plugin.signIn("")}>
                @{plugin.user}
            </button>
        ) : null;
    root.render(<App plugin={plugin} chrome={<Chrome />} signIn={() => plugin.signIn("alice")} />);
};
