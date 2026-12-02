// The strip a page shows while it waits for the supervisor.
//
//   ◐ Loading…  fetching components (9 so far)
//
// Drawn by default for every page that uses `getSupervisor()`, from the
// same reports any page can listen to (`Supervisor.onProgress`). A page
// that draws its own turns this one off: `getSupervisor({ progress: false })`.
//
// The rules it keeps:
//   - nothing on a fast load: it appears only when the page has waited
//     300 ms, and goes when what the page first asked for has come back
//     (calls made one after another count as one wait). After that it does
//     not come back: a page's later calls have their own buttons and
//     spinners;
//   - it moves nothing: it lies over the top edge of the page, takes no
//     clicks, and is removed from the document when it has faded;
//   - it follows the page's theme: dark when the page says so (a `dark`
//     class or `data-theme="dark"` on <html>, as the shared UI sets), else
//     what the browser prefers;
//   - it costs nothing when idle: no element, no style sheet and no timer
//     exist until a wait has lasted 300 ms, and none after it has gone;
//   - its spinner turns on the compositor, so it keeps turning while the
//     supervisor's plugins hold the page's thread.
// Its styles are a constructed sheet in a shadow root: the page's styles do
// not reach it, and no content policy has to allow an inline style.
import type { SupervisorProgress } from "./messaging/progress";

/** What a page is told: the supervisor's reports, and when the page starts and stops waiting. */
export type Progress = SupervisorProgress | { step: "waiting" } | { step: "idle" };

/** How long a page waits before the strip is shown. */
export const SHOW_AFTER_MS = 300;
/** Calls that follow each other within this are one wait. */
export const SETTLE_MS = 150;
const FADE_MS = 200;

/** The words for a report. */
export const describe = (p: Progress | undefined): string => {
    if (!p) return "";
    if (p.step === "components") return `fetching components (${p.done} so far)`;
    if (p.step === "asking") return `asking ${p.service}`;
    if (p.step === "vault") return "waiting for your vault";
    return "";
};

const CSS = `
:host { all: initial; position: fixed; top: 0; left: 0; right: 0; z-index: 2147483000; pointer-events: none; contain: layout style; }
.strip { display: flex; align-items: center; gap: 8px; height: 26px; padding: 0 12px; box-sizing: border-box;
  font: 12px/1 system-ui, -apple-system, "Segoe UI", sans-serif; letter-spacing: 0.01em;
  color: #3f3f46; background: rgba(250, 250, 250, 0.94); border-bottom: 1px solid rgba(0, 0, 0, 0.08);
  opacity: 0; transition: opacity ${FADE_MS}ms ease; white-space: nowrap; overflow: hidden; }
.strip.dark { color: #d4d4d8; background: rgba(24, 24, 27, 0.94); border-bottom-color: rgba(255, 255, 255, 0.1); }
.strip.on { opacity: 1; }
.ring { flex: none; width: 10px; height: 10px; border-radius: 50%; border: 2px solid currentColor; border-right-color: transparent;
  opacity: 0.7; animation: turn 0.9s linear infinite; will-change: transform; }
.label { font-weight: 600; }
.detail { opacity: 0.75; overflow: hidden; text-overflow: ellipsis; }
@keyframes turn { to { transform: rotate(360deg); } }
@media (prefers-reduced-motion: reduce) { .ring { animation-duration: 2.4s; } }
`;

const pageIsDark = (): boolean => {
    const root = document.documentElement;
    const said = root.dataset.theme ?? "";
    if (root.classList.contains("dark") || said === "dark") return true;
    if (root.classList.contains("light") || said === "light") return false;
    return window.matchMedia?.("(prefers-color-scheme: dark)").matches ?? false;
};

/**
 * Follows a page's wait and draws the strip. `listen` gives it the reports;
 * it returns the function that stops it.
 */
export const drawProgress = (listen: (listener: (p: Progress) => void) => () => void): (() => void) => {
    let host: HTMLElement | undefined;
    let strip: HTMLElement | undefined;
    let detail: HTMLElement | undefined;
    let showTimer: ReturnType<typeof setTimeout> | undefined;
    let over = false;
    let latest: Progress | undefined;

    const remove = () => {
        host?.remove();
        host = strip = detail = undefined;
    };
    const show = () => {
        showTimer = undefined;
        if (over || host || !document.body) return;
        host = document.createElement("psibase-progress");
        host.setAttribute("aria-hidden", "true");
        const shadow = host.attachShadow({ mode: "open" });
        const sheet = new CSSStyleSheet();
        sheet.replaceSync(CSS);
        shadow.adoptedStyleSheets = [sheet];
        strip = document.createElement("div");
        strip.className = pageIsDark() ? "strip dark" : "strip";
        strip.setAttribute("role", "status");
        const ring = document.createElement("span");
        ring.className = "ring";
        const label = document.createElement("span");
        label.className = "label";
        label.textContent = "Loading…";
        detail = document.createElement("span");
        detail.className = "detail";
        detail.textContent = describe(latest);
        strip.append(ring, label, detail);
        shadow.append(strip);
        document.body.append(host);
        // On in the next frame, so that it fades in.
        requestAnimationFrame(() => strip?.classList.add("on"));
    };
    const end = () => {
        if (over) return;
        over = true;
        clearTimeout(showTimer);
        stop();
        if (!strip) return;
        strip.classList.remove("on");
        setTimeout(remove, FADE_MS + 50);
    };
    const stop = listen((p) => {
        if (over) return;
        if (p.step === "waiting") {
            if (!host && showTimer === undefined) showTimer = setTimeout(show, SHOW_AFTER_MS);
            return;
        }
        if (p.step === "idle") return end();
        latest = p;
        if (detail) detail.textContent = describe(p);
    });
    return () => {
        over = true;
        clearTimeout(showTimer);
        stop();
        remove();
    };
};

/**
 * Turns the calls a page has under way into its waits: `waiting` when the
 * first one starts, `idle` when none has been under way for SETTLE_MS (so
 * that calls made one after another are one wait).
 */
export class Waits {
    private under = 0;
    private waiting = false;
    private settle: ReturnType<typeof setTimeout> | undefined;

    private tell: (p: Progress) => void;

    constructor(tell: (p: Progress) => void) {
        this.tell = tell;
    }

    /** A call starts; the function returned says it is over (once). */
    begin(): () => void {
        this.under += 1;
        clearTimeout(this.settle);
        this.settle = undefined;
        if (!this.waiting) {
            this.waiting = true;
            this.tell({ step: "waiting" });
        }
        let ended = false;
        return () => {
            if (ended) return;
            ended = true;
            this.under -= 1;
            if (this.under > 0) return;
            this.settle = setTimeout(() => {
                this.settle = undefined;
                this.waiting = false;
                this.tell({ step: "idle" });
            }, SETTLE_MS);
        };
    }
}
