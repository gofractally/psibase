// The page over the mock: `?user=alice` signs in, `?bot` keeps somebody
// trading, `?theme=dark`, `?levels=N` seeds a deeper book, `?dock` draws
// the page as in a frame of the dock (no header, no sign-in of its own). `window.mock`
// is the mock plugin (its `service` is the mock service) and
// `window.perf` the measurements (./perf.ts).
import type { Root } from "react-dom/client";

import { App } from "../app";
import { AccountName } from "../components/account-name";
import { frames } from "../lib/chart";
import { Store } from "../lib/store";
import { measure, measureCharts } from "./perf";
import { type MockPlugin, bot, seeded } from "./plugin";

declare global {
    interface Window {
        mock: MockPlugin;
        perf: typeof measure;
        perfCharts: typeof measureCharts;
        chartFrames: typeof frames;
        store: () => Store;
    }
}

export const start = (root: Root) => {
    const params = new URLSearchParams(location.search);
    // (`?history=N`: N candles' worth of past trades at one minute, with gaps; `?no-candles`: a service without the query.)
    const plugin = seeded(Number(params.get("levels") ?? 12), Number(params.get("history") ?? 240));
    plugin.noCandles = params.has("no-candles");
    plugin.user = params.get("user") ?? "";
    plugin.walletAsksOnce = params.has("wallet-asks");
    // (`?gate`: a network that lets nobody in unidentified; `?as-before`: the plugin as it was before the visitor's fault was mended.)
    // (`?no-collect`: a build of the service from before Amendment 15: the plugin's claims go in front, out of sight.)
    plugin.service.collects = !params.has("no-collect");
    // (`?no-16`: a build with Amendment 15 and without 16: orders are listed a market at a time, no history over
    // every market, no best prices of a market, no block on an entry. A build without 15 has none of 16 either.)
    plugin.service.sixteen = !params.has("no-16") && !params.has("no-collect");
    // (`?no-17`: every take's history entry is of kind 8, as before Amendment 17. Built with 15 and 16: a build without those has none of it.)
    plugin.service.seventeen = plugin.service.sixteen && !params.has("no-17");
    plugin.service.fourIntervals = params.has("four-intervals");
    plugin.gate = params.has("gate");
    plugin.asksWalletForVisitor = params.has("as-before");
    plugin.noTime = params.has("no-time");
    plugin.blockTimes = !params.has("no-block-times");
    const theme = params.get("theme") ?? (matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light");
    document.documentElement.classList.toggle("dark", theme === "dark");
    if (params.has("bot")) bot(plugin);
    window.mock = plugin;
    window.perf = measure;
    window.perfCharts = measureCharts;
    window.chartFrames = frames;
    window.store = () => Store.last!;
    const Chrome = () =>
        plugin.user ? (
            <button type="button" className="trade-link" id="mock-user" onClick={() => plugin.signIn("")}>
                <AccountName name={plugin.user} />
            </button>
        ) : null;
    // (`?session-early`: the supervisor tells of the session while the page's first read is still on its way, as
    // it does after a sign-in's round: the market the address names must still be the one opened.)
    if (params.has("session-early")) setTimeout(() => plugin.signIn(plugin.user), 0);
    root.render(<App plugin={plugin} ownTab={!params.has("dock")} chrome={<Chrome />} signIn={() => plugin.signIn("alice")} />);
};
