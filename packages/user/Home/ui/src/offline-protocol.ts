// The slot, never the payload, identifies an app. A registration is one bit
// of readiness. A page cannot supply a URL, another account or a permission.
import { isApp } from "./desk";

export const launchable = (app: unknown): app is string => isApp(app) && app !== "home";

export const readiness = (app: string, type: unknown): boolean | undefined => {
    if (!launchable(app)) return;
    if (type === "psibase-offline-ready") return true;
    if (type === "psibase-offline-unavailable") return false;
    // The two existing workers predate the shared protocol.
    if ((app === "pside" || app === "cryptopoly") && type === app + "-offline-ready") return true;
};

export const offlinePath = (app: string) => app === "pside" ? "/__pside_offline__/" : "/__offline__/index.html";

export function offlineMessage(app: string, type: unknown) {
    if (type === "psibase-offline-who") return "psibase-offline-user";
    if (type === "psibase-offline-open" || (app === "pside" && type === "pside-offline-open")) return "open";
    if (app === "cryptopoly") {
        if (type === "cryptopoly-offline-who") return "cryptopoly-offline-user";
        if (type === "cryptopoly-offline-open") return "open";
    }
}
