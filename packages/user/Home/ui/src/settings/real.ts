// THE HOOKS OF SETTINGS THAT ARE REAL TODAY: answered from what the dock already holds. The account's settings are
// one sealed file in its own files (`@<account>/apps/home/preferences`, common-lib settings.ts), with a copy on the
// device; a change is written when the person presses, as one transaction of the account's (main.ts `openSettings`).
// What nothing answers yet is in stubs.ts, and nowhere else. No page and no network here: a host is handed in.
import type { Data, Grants, Spend, SpendLimit } from "../data/api";
import { MEDIA_DEFAULT, REACH_DEFAULT, isApp, mayReachClosed, mayUseMedia } from "../desk";
import { isHostDomain, withoutApproval } from "../hosts-core";
import type { SettingsHost } from "./host";
import { KEEP_DEFAULT, type Limit, amountFault, cleanKeep, limitFault, spendOf, withLimit } from "./spend-core";

export type RealHooks = Pick<
    Data,
    | "session"
    | "storeApp"
    | "appearance"
    | "setAppearance"
    | "kept"
    | "forgetPlaces"
    | "grants"
    | "setGrant"
    | "removeHost"
    | "spend"
    | "spends"
    | "setSpend"
    | "spendAll"
    | "setSpendAll"
    | "spendDefault"
    | "setSpendDefault"
    | "activityKeeping"
    | "setActivityKeeping"
    | "describeFirst"
    | "setDescribeFirst"
>;

const plain = (limit: Limit): SpendLimit => ({ budget: limit.budget, per: limit.per, ...(limit.rate !== undefined ? { rate: limit.rate } : {}), ...(limit.ask ? { ask: true } : {}) });

export const realHooks = (hostNow: () => SettingsHost | undefined): RealHooks => {
    const host = (): SettingsHost => {
        const now = hostNow();
        if (!now) throw new Error("Home has not started yet.");
        return now;
    };
    /** The signed-in account's settings; throws where nobody is signed in. */
    const mine = () => {
        const settings = host().who() ? host().settings() : undefined;
        if (!settings) throw new Error("Nobody is signed in.");
        return settings;
    };
    const nameOf = (app: string) => host().apps().find((one) => one.app === app)?.name ?? app;
    const inDock = (app: string) => host().apps().some((one) => one.app === app);
    /** One app's limit as the page shows it. NOTHING COUNTS WHAT AN APP USED YET (stubs.ts): `spent` is null, and no period is under way. */
    const spendOne = (app: string): Spend => {
        const spend = spendOf(mine().get());
        return { app, name: nameOf(app), approved: app in spend.apps, limit: plain(spend.apps[app] ?? spend.default), spent: null, periodEnds: null, lastMinute: 0 };
    };
    return {
        session: async () => ({ account: host().who() ?? null, network: host().network() }),
        // (What the dock's own list says of an app: its name and its picture. The store's other words are not the dock's to say here.)
        storeApp: async (account) => {
            const app = host().apps().find((one) => one.app === account);
            return app ? { account, name: app.name, summary: app.about ?? "", category: "", icon: host().iconOf(account) ?? null, publisher: "", stars: 0, reviews: 0, about: app.about ?? "", installed: true } : null;
        },

        appearance: async () => mine().get().appearance,
        setAppearance: async (appearance) => {
            mine();
            host().choose(appearance);
        },
        kept: async () => host().synced(),
        forgetPlaces: async () => host().forgetPlaces(),

        grants: async (): Promise<Grants> => {
            const now = mine().get();
            const rows = (named: string[], on: (app: string) => boolean) => [...new Set(named)].filter(inDock).sort().map((app) => ({ app, name: nameOf(app), on: on(app) }));
            return {
                reach: rows([...REACH_DEFAULT, ...Object.keys(now.reach ?? {}), ...host().seen()], (app) => mayReachClosed(now, app)),
                // (Ringing is not part of this Home yet: no app has such a switch, and none is drawn.)
                ring: [],
                media: rows([...MEDIA_DEFAULT, ...Object.keys(now.media ?? {})], (app) => mayUseMedia(now, app)),
                hosts: Object.entries(now.hosts ?? {})
                    .sort(([a], [b]) => a.localeCompare(b))
                    .flatMap(([app, domains]) => domains.map((domain) => ({ app, name: nameOf(app), domain }))),
            };
        },
        setGrant: async (kind, app, on) => {
            const settings = mine();
            if (!isApp(app)) throw new Error(`${String(app)} is not an app's account.`);
            if (kind === "ring") throw new Error("Ringing is not part of this Home yet.");
            settings.set({ [kind]: { ...settings.get()[kind], [app]: on } });
            if (kind === "reach") host().granted();
        },
        removeHost: async (app, domain) => {
            const settings = mine();
            if (!isApp(app) || !isHostDomain(domain)) throw new Error("That is not an app and a host.");
            settings.set({ hosts: withoutApproval(settings.get().hosts, app, domain) });
        },

        spend: async (app) => spendOne(app),
        // (Every app of the dock's, and any other the setting names: each has its entry, or the default.)
        spends: async () => {
            const spend = spendOf(mine().get());
            const dock = host().apps().map((one) => one.app);
            return [...dock, ...Object.keys(spend.apps).filter((app) => !dock.includes(app)).sort()].map(spendOne);
        },
        setSpend: async (app, limit) => {
            const settings = mine();
            if (!isApp(app)) throw new Error(`${String(app)} is not an app's account.`);
            const fault = limit ? limitFault(limit) : null;
            if (fault) throw new Error(fault);
            settings.set({ spend: withLimit(spendOf(settings.get()), app, limit ? plain(limit) : null) });
        },
        spendAll: async () => {
            const spend = spendOf(mine().get());
            return { limit: { ...spend.all }, spent: null, periodEnds: null, askAbove: spend.ask_above };
        },
        setSpendAll: async (limit, askAbove) => {
            const settings = mine();
            const fault = limitFault(limit) ?? amountFault(askAbove);
            if (fault) throw new Error(fault);
            settings.set({ spend: { ...spendOf(settings.get()), all: { budget: limit.budget, per: limit.per }, ask_above: askAbove } });
        },
        spendDefault: async () => plain(spendOf(mine().get()).default),
        setSpendDefault: async (limit) => {
            const settings = mine();
            const fault = limitFault(limit);
            if (fault) throw new Error(fault);
            // ("Always ask" is one app's; the default has none.)
            settings.set({ spend: { ...spendOf(settings.get()), default: { budget: limit.budget, per: limit.per, ...(limit.rate !== undefined ? { rate: limit.rate } : {}) } } });
        },

        // (How long the log is to be kept is one of the settings. NO LOG IS KEPT YET (stubs.ts): `held` is null.)
        activityKeeping: async () => ({ ...(mine().get().activity ?? KEEP_DEFAULT), held: null, shared: false }),
        setActivityKeeping: async (days, entries) => {
            const keep = cleanKeep({ days, entries });
            if (!keep) throw new Error("Choose a number of days and a number of entries.");
            mine().set({ activity: keep });
        },
        describeFirst: async () => mine().get().describe_first === true,
        setDescribeFirst: async (on) => mine().set({ describe_first: on === true }),
    };
};
