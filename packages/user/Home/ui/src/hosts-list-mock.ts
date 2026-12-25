// HOME · THE MOCK'S QUESTION ABOUT A LIST OF SERVERS (launcher-mock.tsx; the rule: hosts-list-core.ts; the sheet:
// hosts-list.tsx). A made-up app is in front and asks, as an app's page would with `dock.hosts.allowList`; what the
// Hosts registry answers is the dummy hooks' (hooks-dummy.ts `claimants`, `myHosts`), and the supervisor's list, its
// allowed lines and its refused ones, is kept here, in memory. THE SHEET IS HOME'S OWN, ON HOME'S OWN RULE: its ticks,
// its keys and its answers do here what they do in Home's page, and what the supervisor would be told to write, allowed
// (`lines`) and refused (`refused`), is noted on the page for whoever reads it (`data-hosts` on the document's element).
//
// THE STATES (a fragment of the address; each also with `-390`: the same state in a frame 390 wide, as on a phone):
//   #host-list         five servers nobody here registered: a wallet's first use
//   #host-list-mix     one registered by others, one with a port, one with a name of 60 characters, a port of the
//                      registered name; and one that has its line already, one kept as "Don't allow" before and
//                      a numbered host (nobody is asked about one), which are no rows: four rows of seven hosts
//   #host-list-one     one server
//   #host-list-inside  a list that mixes a host of the network's own with servers outside it, one of them the
//                      person's own registered host
//   #host-list-again   as #host-list, and the app asks again with NO press after each answer: once at once, and once
//                      just after the hold (hosts-core.ts `ANSWER_HOLD_MS`); how long the browser went on counting
//                      the press on the answer is measured and noted
// In each the address stands for the person's press in the app: the app asks as the state is shown. The app's own
// page (the mock's stand-in) has a press, "Connect", that asks again: a real press, read from the browser as Home reads it.
import { hostListAsked } from "./approvals";
import type { HomeHooks } from "./hooks";
import { ANSWER_HOLD_MS, type OutsideLine, pressedNow } from "./hosts-core";
import { mountHostsSheet } from "./hosts-list";
import { type ListSaid, type ListUp, hostListLookUp, hostListPress, listOf } from "./hosts-list-core";

type El = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs?: Record<string, string>, ...kids: (Node | string)[]) => HTMLElementTagNameMap[K];

/** The made-up app that asks. */
export const HOSTS_ASKER = { app: "pocket-eth", name: "Pocket Wallet" };
/** Where the mock's network is served from, and what it is called. */
const HERE = { host: "home.psibase.example" };
const NETWORK = "Psibase";
/** For this long after the sheet appears its answers take no press (Home's page: main.ts `ASK_HOLD_MS`). */
const HOLD_MS = 1200;
/** A wallet's first use: the servers it reaches a chain through. */
const FIVE = ["ethereum-rpc.publicnode.com", "eth.drpc.org", "1rpc.io", "ethereum-beacon-api.publicnode.com", "lodestar-mainnet.chainsafe.io"];
/** A name of 60 characters. */
const LONG = "mainnet.a-long-name-of-a-server.of-sixty-letters.example.org";
type Sample = { hosts: string[]; registry: Record<string, string[]>; mine: string[]; lines: string[]; refused: string[] };
const SAMPLES: Record<string, Sample> = {
    "": { hosts: FIVE, registry: {}, mine: [], lines: [], refused: [] },
    "-mix": { hosts: ["rpc.hosting-co.example", "node.example.org:8545", LONG, "eth.already.example", "stats.refused-before.example", "10.0.0.7:8545", "rpc.hosting-co.example:8443"], registry: { "rpc.hosting-co.example": ["hosting-co1"] }, mine: ["my-own-host7"], lines: ["eth.already.example"], refused: ["stats.refused-before.example"] },
    "-one": { hosts: ["node.example.org:8545"], registry: {}, mine: [], lines: [], refused: [] },
    "-inside": { hosts: ["rpc.psibase.example", "files.example.org", "eth.drpc.org", "1rpc.io"], registry: { "rpc.psibase.example": ["hosting-co1"], "files.example.org": ["my-own-host7"] }, mine: ["my-own-host7"], lines: [], refused: [] },
    "-again": { hosts: FIVE, registry: {}, mine: [], lines: [], refused: [] },
};

/** One ask of the app's, as it is noted: how it came, what the browser said of a press, how long after the last answer, and what came of it. */
type Asked = { n: number; how: "address" | "press" | "again"; pressed: boolean; after?: number; came?: string; rows?: number; said?: ListSaid; allowed?: boolean[] };

/**
 * `page`: what the mock's page gives. `data`: the dummy hooks' sample, whose registry the state sets. `show`: the app
 * is brought to the front. `front`: the app in front. `under`: the sheet is up, or no longer. `draw`: the page is drawn.
 */
export const hostListMock = (page: { el: El; root: HTMLElement; hooks: Pick<HomeHooks, "claimants" | "myHosts">; data: { account: string; claimants: Record<string, string[]>; myHosts: string[] }; show(app: string): void; front(): string | undefined; under(up: boolean): void; draw(): void }) => {
    const { el } = page;
    const sheet = mountHostsSheet(page.root);
    let sample: Sample | undefined;
    let again = false;
    /** The supervisor's list, as it would stand: a line is there once, allowed or refused, as it was last written. */
    let lines: OutsideLine[] = [];
    const written = (host: string, refused: boolean) => void (lines = [...lines.filter((line) => line.host !== host), { app: HOSTS_ASKER.app, via: HOSTS_ASKER.app, host, at: Date.now(), ...(refused ? { refused: true as const } : {}) }]);
    let up: ListUp | undefined;
    let looking = false;
    let answered: number | undefined;
    /** How long after the last answer the browser first said that nobody pressed (ms, to the tenth of a second); undefined: not measured, or it still says so. */
    let activeFor: number | undefined;
    let asks: Asked[] = [];
    let turn = 0;
    const note = () => void (document.documentElement.dataset.hosts = JSON.stringify({ lines: lines.filter((line) => !line.refused).map((line) => line.host), refused: lines.filter((line) => line.refused).map((line) => line.host), asks, activeFor: activeFor ?? null, up: !!up, since: up?.since ?? null }));

    /** The app asks, as its page would: `pressed` is what the browser says of a press, read now. */
    const ask = (how: Asked["how"], pressed: boolean) => {
        if (!sample) return;
        const [mine, at] = [turn, Date.now()];
        const asked: Asked = { n: asks.length + 1, how, pressed, ...(answered === undefined ? {} : { after: at - answered }) };
        asks.push(asked);
        const came = (word: string, allowed?: boolean[]) => {
            if (mine !== turn) return;
            asked.came = word;
            if (allowed) asked.allowed = allowed;
            note();
            page.draw();
            if (how === "again") console.log(`mock: asked again ${asked.n}`);
        };
        const hosts = listOf(sample.hosts);
        if (!hosts) return came("refused");
        void hostListLookUp(
            { app: HOSTS_ASKER.app, hosts, ask: true, pressed, at, as: page.data.account },
            {
                lines: async () => lines,
                claimants: (name) => page.hooks.claimants(name),
                myHosts: () => page.hooks.myHosts(),
                now: () => ({ who: page.data.account, front: page.front(), asking: !!up, looking, answered }),
                looking: (on) => void (looking = on),
                asks: (question) => {
                    up = { ...question, app: HOSTS_ASKER.app, id: asked.n, since: Date.now(), as: page.data.account };
                    asked.rows = question.rows.length;
                    note();
                },
                where: HERE,
            },
        ).then((outcome) => came(outcome.answer, outcome.answer === "answered" ? outcome.allowed : undefined));
    };

    /** The person did something with the sheet. */
    const answer = (said: ListSaid) => {
        const [was, mine] = [up, turn];
        const settled = hostListPress(up, said, { who: page.data.account, now: Date.now(), holdMs: HOLD_MS }, {
            add: async (host) => {
                written(host, false);
                return true;
            },
            refuse: async (host) => {
                written(host, true);
                return true;
            },
            down: () => {
                up = undefined;
                answered = Date.now();
                page.draw();
            },
        });
        if (!was || !settled) return;
        const asked = asks.find((one) => one.n === was.id);
        const since = answered ?? 0;
        void settled.then((allowed) => {
            if (mine !== turn) return;
            if (asked) Object.assign(asked, { said, allowed });
            note();
            page.draw();
        });
        if (!again) return;
        // THE APP ASKS AGAIN WITH NO PRESS OF THE PERSON'S IN IT (the mock's own doing, as a page's script might): at
        // once, and just after the hold. And how long the browser goes on counting the press on the answer is measured.
        activeFor = undefined;
        const measure = window.setInterval(() => {
            if (mine !== turn || answered !== since) return window.clearInterval(measure);
            if (pressedNow(navigator)) return;
            activeFor = Math.round((Date.now() - since) / 100) * 100;
            window.clearInterval(measure);
            note();
        }, 100);
        for (const wait of [300, ANSWER_HOLD_MS + 300]) window.setTimeout(() => mine === turn && answered === since && ask("again", pressedNow(navigator)), wait);
    };

    /** The app's own page, in the mock: its press, and what it was last answered for each host. */
    const appPage = () => {
        const frame = document.querySelector<HTMLElement>(`#mock-frames [data-frame="${HOSTS_ASKER.app}"]`);
        if (!frame || !sample) return document.getElementById("mock-hosts")?.remove();
        const last = [...asks].reverse().find((one) => one.allowed);
        const box = document.getElementById("mock-hosts") ?? el("div", { id: "mock-hosts" });
        box.replaceChildren(
            el("button", { class: "press", type: "button", id: "mock-hosts-connect" }, "Connect"),
            ...(last?.allowed ? [el("ul", { id: "mock-hosts-said", "aria-label": "What the app was answered" }, ...sample.hosts.map((host, n) => el("li", { "data-allowed": String(last.allowed?.[n] === true) }, el("span", {}, host), el("b", {}, last.allowed?.[n] === true ? "allowed" : "not allowed"))))] : []),
        );
        if (box.parentElement !== frame) frame.append(box);
    };
    document.addEventListener("click", (event) => {
        if ((event.target as Element).closest("#mock-hosts-connect")) ask("press", pressedNow(navigator));
    });

    /** The sheet, where its question is up and its app is in front; and the app's own page. */
    const draw = () => {
        appPage();
        const shown = up && page.front() === up.app ? up : undefined;
        sheet.draw(shown ? { which: String(shown.id), asked: hostListAsked(shown, { listed: HOSTS_ASKER.name, where: HERE, network: NETWORK }), mark: { label: HOSTS_ASKER.name }, answer, under: page.under } : undefined);
    };

    return {
        /** The state the fragment names; none of these: the question, and the frame of a phone, are taken away. */
        state(hash: string) {
            turn++;
            const named = /^#host-list(-mix|-one|-inside|-again)?(-390)?$/.exec(hash);
            document.getElementById("mock-phone")?.remove();
            sample = undefined;
            again = false;
            up = undefined;
            looking = false;
            answered = undefined;
            activeFor = undefined;
            asks = [];
            lines = [];
            if (!named) {
                // (No state of these: the sheet goes, and nothing of it is noted on the page.)
                draw();
                return void delete document.documentElement.dataset.hosts;
            }
            const [, word = "", phone] = named;
            // (THE SAME STATE AS ON A PHONE: this page again, in a frame 390 wide and 844 tall, which is to it a window of that size.)
            if (phone) {
                draw();
                return void document.body.append(el("div", { id: "mock-phone" }, el("iframe", { title: "The same state, 390 wide", src: `${location.href.split("#")[0]}#host-list${word}` })));
            }
            sample = SAMPLES[word];
            again = word === "-again";
            lines = [...sample.lines.map((host) => ({ app: HOSTS_ASKER.app, via: HOSTS_ASKER.app, host, at: 1 })), ...sample.refused.map((host) => ({ app: HOSTS_ASKER.app, via: HOSTS_ASKER.app, host, at: 1, refused: true as const }))];
            page.data.claimants = sample.registry;
            page.data.myHosts = sample.mine;
            page.show(HOSTS_ASKER.app);
            ask("address", true);
            note();
        },
        draw,
    };
};
