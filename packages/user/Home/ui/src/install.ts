// WHY THE BROWSER HAS NOT OFFERED TO INSTALL THE DOCK: the facts, found by this page (install-core.ts `diagnose`
// concludes from them; how.ts shows it). Every one is something the page SEES: nothing is guessed.
//   - the manifest is asked for as the browser asks for it, read, and its two icons asked for;
//   - the worker: the registration, whether it controls this page, and whether it ANSWERED the manifest's request
//     (the browser's own timing of that request says when a worker took it);
//   - installed already: the browser's answer (`navigator.getInstalledRelatedApps`).
import { type Facts, type IconFact, ICON_SIZES, iconOf } from "./install-core";

type Related = { platform?: string };
type Icon = IconFact & { src: string };

const manifestFacts = async (): Promise<{ manifest: Facts["manifest"]; answered: boolean | null }> => {
    const link = document.querySelector<HTMLLinkElement>('link[rel="manifest"]');
    const none = { icons: [] as IconFact[] };
    if (!link?.href) return { manifest: { linked: false, fetched: "failed", ...none }, answered: null };
    let reply: Response;
    try {
        reply = await fetch(link.href, { cache: "no-store" });
    } catch {
        return { manifest: { linked: true, fetched: "failed", status: 0, ...none }, answered: null };
    }
    // (When a worker took the request the browser notes the moment; without one it is 0.)
    const timing = performance.getEntriesByName(link.href, "resource").pop() as PerformanceResourceTiming | undefined;
    const answered = timing ? timing.workerStart > 0 : null;
    if (!reply.ok) return { manifest: { linked: true, fetched: "failed", status: reply.status, ...none }, answered };
    let said: { name?: unknown; short_name?: unknown; start_url?: unknown; display?: unknown; display_override?: unknown; icons?: unknown; prefer_related_applications?: unknown };
    try {
        said = (await reply.json()) as typeof said;
        if (!said || typeof said !== "object") throw new Error("not an object");
    } catch {
        return { manifest: { linked: true, fetched: "not-json", ...none }, answered };
    }
    const text = (value: unknown) => (typeof value === "string" ? value : undefined);
    const icons: Icon[] = (Array.isArray(said.icons) ? (said.icons as { src?: unknown; sizes?: unknown; type?: unknown; purpose?: unknown }[]) : [])
        .filter((icon) => typeof icon?.src === "string")
        .map((icon) => ({ src: String(icon.src), sizes: text(icon.sizes) ?? "", type: text(icon.type), purpose: text(icon.purpose), loaded: null }));
    await Promise.all(
        ICON_SIZES.map(async (size) => {
            const icon = iconOf(icons, size);
            if (!icon) return;
            try {
                const got = await fetch(new URL(icon.src, link.href).href);
                icon.loaded = got.ok && (got.headers.get("Content-Type") ?? "").startsWith("image/");
            } catch {
                icon.loaded = false;
            }
        }),
    );
    return {
        manifest: {
            linked: true,
            fetched: "ok",
            name: text(said.name),
            shortName: text(said.short_name),
            startUrl: text(said.start_url),
            display: text(said.display),
            displayOverride: Array.isArray(said.display_override) ? said.display_override.filter((one): one is string => typeof one === "string") : undefined,
            icons: icons.map(({ sizes, type, purpose, loaded }) => ({ sizes, type, purpose, loaded })),
            preferRelated: said.prefer_related_applications === true,
        },
        answered,
    };
};

/** How long a worker that is registered is waited for to take this page (the first worker of a browser claims it a moment after it is installed). */
const CONTROL_WAIT_MS = 3000;
const workerFacts = async (): Promise<Omit<Facts["worker"], "answers">> => {
    const workers = navigator.serviceWorker;
    if (!workers) return { supported: false, registered: false, controlling: false };
    let made: ServiceWorkerRegistration | undefined;
    try {
        made = await workers.getRegistration("/");
    } catch {
        return { supported: false, registered: false, controlling: false };
    }
    if (made && !workers.controller)
        await new Promise<void>((done) => {
            const end = () => {
                workers.removeEventListener("controllerchange", end);
                done();
            };
            workers.addEventListener("controllerchange", end);
            setTimeout(end, CONTROL_WAIT_MS);
        });
    return { supported: true, registered: !!made, controlling: !!workers.controller };
};

const relatedFacts = async (): Promise<Facts["related"]> => {
    const ask = (navigator as { getInstalledRelatedApps?: () => Promise<Related[]> }).getInstalledRelatedApps;
    if (typeof ask !== "function") return "unknown";
    try {
        return (await ask.call(navigator)).some((app) => app?.platform === "webapp") ? "installed" : "none";
    } catch {
        return "unknown";
    }
};

/** Everything, found now. (The worker first: the manifest's request is then timed under it.) */
export const gather = async (): Promise<Facts> => {
    const worker = await workerFacts();
    const [{ manifest, answered }, related] = await Promise.all([manifestFacts(), relatedFacts()]);
    return { secure: window.isSecureContext, manifest, worker: { ...worker, answers: worker.controlling ? answered : null }, related };
};
