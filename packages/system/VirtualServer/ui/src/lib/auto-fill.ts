// AUTO-FILL IS THE ACCOUNT'S OWN SETTING ON THIS DEVICE: whether the client fills the fuel, below what percent of
// the top-up level, and that level. It is kept where the plugin reads it when a transaction is signed: the table the
// host holds for this device (the plugin's `AutoFill`). Changing it sends no transaction.
//
// The page reaches it through a small helper of this package's own (./device-settings.ts: the shared library's first
// settings helper as it stood, which the page used before; the library's own leaves it), with THE DEVICE as the
// store. Of the three places a setting may be kept (the provider's own store, the network's Files, the device
// alone) this is the third: the "file" is the plugin's row (the live query `autoFill` says it, `set_auto_fill` writes it); its
// seal seals nothing (`DEVICE_SEAL`: nothing leaves the device, so the vault is not asked); and the page's own copy
// lasts only as long as the page (`pageCache`). So the device holds ONE copy, the plugin's, and no `localStorage`
// beside it that could say otherwise.
import { type Settings, type SettingsCache, type SettingsFile, type SettingsSeal, openDeviceSettings } from "./device-settings";
import type { AutoFillSetting, ResourcesPlugin } from "./plugin";

/** The seal of a store that is on the device: the bytes as they are. */
const DEVICE_SEAL: SettingsSeal = { seal: async (plain) => plain, open: async (sealed) => sealed };

/** A copy that lasts as long as the page, and no longer. */
const pageCache = (): SettingsCache => {
    let text: string | null = null;
    return { read: () => text, write: (next) => void (text = next) };
};

/** The setting, as the settings document holds it. */
export type AutoFill = {
    on: boolean;
    /** Filled when below this many percent of the top-up level: 1 to 100. */
    thresholdPercent: number;
    /** The account's own top-up level, in the billing token's smallest unit, as digits; "": its initial amount. */
    topUp: string;
};

/** With nothing kept on a device: on, below 20 percent, up to the account's initial amount (the plugin's own defaults). */
export const DEFAULTS: AutoFill = { on: true, thresholdPercent: 20, topUp: "" };

/** The percent moves by this much a press. */
export const PERCENT_STEP = 5;

const clean = (values: Record<string, unknown>): Partial<AutoFill> => {
    const taken: Partial<AutoFill> = {};
    if (typeof values.on === "boolean") taken.on = values.on;
    const percent = values.thresholdPercent;
    if (typeof percent === "number" && Number.isInteger(percent) && percent >= 1 && percent <= 100) taken.thresholdPercent = percent;
    if (typeof values.topUp === "string" && /^(|[1-9]\d{0,19})$/.test(values.topUp)) taken.topUp = values.topUp;
    return taken;
};

/**
 * The device's store: the plugin's row, as the document the helper keeps. No row: no file. `kept`: the row AS
 * THE PLUGIN'S LIVE QUERY LAST ANSWERED IT (`autoFill`): reading the store asks the plugin nothing.
 */
export const pluginStore = (plugin: ResourcesPlugin, kept: () => AutoFillSetting): SettingsFile => ({
    read: async () => {
        const row = kept();
        if (Number(row.at) === 0) return null;
        const kept_ = row;
        const values: AutoFill = { on: kept_.on, thresholdPercent: kept_.threshold_percent, topUp: kept_.top_up };
        return new TextEncoder().encode(JSON.stringify({ v: 1, at: Number(kept_.at), values }));
    },
    write: async (bytes) => {
        const said = JSON.parse(new TextDecoder().decode(bytes)) as { at: number; values: Record<string, unknown> };
        const values = { ...DEFAULTS, ...clean(said.values) };
        await plugin.call("set_auto_fill", { on: values.on, threshold_percent: values.thresholdPercent, top_up: values.topUp, at: said.at });
    },
});

/** The account's auto-fill setting on this device. A change is kept at once (`flush` says whether it was). */
export const openAutoFill = (plugin: ResourcesPlugin, account: string, kept: () => AutoFillSetting): Settings<AutoFill> =>
    openDeviceSettings<AutoFill>({ account, app: "vserver", name: "auto-fill", defaults: DEFAULTS, clean, cache: pageCache(), seal: DEVICE_SEAL, store: pluginStore(plugin, kept), debounceMs: 0 });

/** What a fill brings the fuel to, in the smallest unit: the account's own level, or its initial amount (0: neither is known). */
export const levelOf = (setting: AutoFill, initial: bigint): bigint => (setting.topUp ? BigInt(setting.topUp) : initial);

/** The fuel under which a fill is made: that percent of the level (the plugin's own rule: fuel < level * percent / 100). */
export const fillBelow = (level: bigint, percent: number): bigint => (level * BigInt(percent)) / 100n;

/** An amount as typed ("40", "40.5") in the token's smallest unit, for a token of `decimals` places; null: not one. */
export const typedUnits = (typed: string, decimals: number): bigint | null => {
    const text = typed.trim().replace(/,/g, "");
    const [whole, fraction = ""] = text.split(".");
    if (!/^\d+$/.test(whole ?? "") || !/^\d*$/.test(fraction) || fraction.length > decimals || text.split(".").length > 2) return null;
    const units = BigInt(whole + fraction.padEnd(decimals, "0"));
    return units < 2n ** 64n ? units : null;
};

/** The next percent a press gives: by `PERCENT_STEP`, held to 5 … 100. */
export const stepped = (percent: number, up: boolean): number => {
    const next = up ? Math.floor(percent / PERCENT_STEP) * PERCENT_STEP + PERCENT_STEP : Math.ceil(percent / PERCENT_STEP) * PERCENT_STEP - PERCENT_STEP;
    return Math.min(100, Math.max(PERCENT_STEP, next));
};
