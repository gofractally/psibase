import { appNamePattern } from "../../../../shared-ui/lib/account-form";

export const audiences = ["contacts", "everyone", "nobody"] as const;
export const decisions = ["ask", "allowed", "denied"] as const;
export const features = ["receive", "presence", "receipts", "notify"] as const;
export type Audience = (typeof audiences)[number];
export type Decision = (typeof decisions)[number];
export type Feature = (typeof features)[number];
export type Exceptions = { blocked: boolean } & Partial<Record<Feature, boolean>>;
// A page is a separate opt-in. Undefined means the app has not asked to keep
// its page open. A refusal stays false until the user changes it in Settings.
export type AppAccess = { decision: Decision; reason: string; notify: boolean; retain?: boolean };
export type Privacy = Record<Feature, Audience> & {
    quiet: boolean;
    desktop: boolean;
    away: boolean;
    apps: Map<string, AppAccess>;
    people: Map<string, Exceptions>;
};
export type Access = { contact?: boolean; receive: boolean; presence: "online" | "away" | "hidden"; receipts: boolean; notify: boolean };
export const never: Access = Object.freeze({ receive: false, presence: "hidden", receipts: false, notify: false });
export const maxApps = 256;
export const maxPeople = 4096;

export const defaults = (): Privacy => ({
    quiet: false, desktop: false, away: false,
    receive: "contacts", presence: "contacts", receipts: "nobody", notify: "contacts",
    apps: new Map(), people: new Map(),
});

export function access(p: Privacy, app: string, account: string, contact: boolean, self = false): Access {
    if (self) return { ...never, receive: true };
    const person = p.people.get(account);
    const allowed = (key: Feature) => person?.[key] ?? (p[key] === "everyone" || (contact && p[key] === "contacts"));
    if (person?.blocked || !allowed("receive")) return never;
    return {
        receive: true,
        presence: allowed("presence") ? p.away ? "away" : "online" : "hidden",
        receipts: allowed("receipts"),
        notify: !p.quiet && p.apps.get(app)?.notify !== false && allowed("notify"),
    };
}

export const status = (p: Privacy, app: string): Decision => p.apps.get(app)?.decision ?? "ask";
export const backgroundApps = (p: Privacy, installed: readonly string[]) => installed.filter(app => status(p, app) === "allowed");
export const reasonValid = (why: unknown): why is string =>
    typeof why === "string" && why.length <= 320 && [...why].length <= 160 && !!why.trim() && !/[\p{Cc}\p{Zl}\p{Zp}\p{Bidi_Control}]/u.test(why);

export function consent(p: Privacy, app: string, why: unknown) {
    if (!appNamePattern.test(app) || !reasonValid(why) || (!p.apps.has(app) && p.apps.size >= maxApps)) return "unavailable";
    const current = status(p, app);
    return current === "ask" ? "prompt" : current;
}
export function decide(p: Privacy, app: string, why: string, decision: Decision) {
    if (consent(p, app, why) !== "prompt") throw new Error("The permission request is no longer current.");
    p.apps.set(app, { reason: why.trim(), decision, notify: p.apps.get(app)?.notify ?? true });
}
export function grant(p: Privacy, app: string, allowed: boolean) {
    const request = p.apps.get(app);
    if (!request) throw new Error("The app must request access first.");
    request.decision = allowed ? "allowed" : "denied";
    if (!allowed && request.retain) request.retain = false;
}
