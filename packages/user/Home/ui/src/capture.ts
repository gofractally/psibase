// Only Home talks to the browser capture API. A grant remembers a Home
// decision on this device. It never substitutes for a browser picker.
import "./capture.css";

type Scope = "preview" | "display";
type Duration = "once" | "session" | "quarter" | "always";
type Caller = { app: string; owner: string; origin: string; page: number; current: () => boolean };
type Key = { app: string; owner: string; origin: string; scope: Scope; purpose: string };
type Grant = Key & { duration: Duration; until: number; page?: number };
type RestrictedTrack = MediaStreamTrack & { restrictTo?: (target: object) => Promise<void> };
type Active = { page: number; key: Key; check: () => void; end: (why: string) => void };
const prefix = "home.display.v1.";
const QUARTER = 15 * 60 * 1000;
const lifetimes: Record<Duration, string> = { once: "This share only", session: "Until the app closes", quarter: "15 minutes", always: "Until revoked" };
const grants = new Map<string, Grant>();
let active: Active | undefined;
let nextQuestion = 0;

const purposeOK = (value: unknown): value is string =>
    typeof value === "string" && value.length <= 300 && !!value.trim() && !/[\p{Cc}\u202a-\u202e\u2066-\u2069]/u.test(value);
export function displayRequest(data: Record<string, unknown>) {
    const { id, op, purpose, scope, target } = data;
    if (data.type !== "psibase-display" || op !== "request" || typeof id !== "string" || !id || id.length > 128 || !purposeOK(purpose)) return;
    if (scope === "display" && target === undefined) return { scope, purpose: purpose.trim() } as const;
    if (scope === "preview" && typeof target === "object" && target) {
        const alt = data.alternativePurpose;
        const alternativePurpose = purposeOK(alt) && alt.trim() !== purpose.trim() ? alt.trim() : undefined;
        // A limit can prevent Chromium from rescaling a nested app during
        // Element Capture. It conveys no authority over the target or source.
        const { width, height } = data;
        const limit = (n: unknown): n is number => typeof n === "number" && Number.isInteger(n) && n > 0 && n <= 8192;
        const size = limit(width) && limit(height) ? { width: { max: width }, height: { max: height } } : undefined;
        return { scope, purpose: purpose.trim(), target, alternativePurpose, size } as const;
    }
}
// localStorage is additionally scoped to Home's network origin. A changed
// purpose or scope always constitutes a new request.
export const displayKey = (key: Key) => JSON.stringify([key.owner, key.origin, key.app, key.scope, key.purpose]);
const storedKey = (owner: string) => prefix + owner;
const persisted = (owner: string): Grant[] => {
    try {
        const values: unknown = JSON.parse(localStorage.getItem(storedKey(owner)) ?? "[]");
        if (!Array.isArray(values)) return [];
        return values
            .slice(0, 64)
            .filter(
                (g): g is Grant =>
                    g?.owner === owner &&
                    typeof g.origin === "string" &&
                    typeof g.app === "string" &&
                    purposeOK(g.purpose) &&
                    ["preview", "display"].includes(g.scope) &&
                    ((g.duration === "always" && g.until === 0) || (g.duration === "quarter" && Number.isSafeInteger(g.until) && g.until > Date.now())),
            );
    } catch {
        return [];
    }
};
const remembered = (key: Key, page: number): Grant | undefined => {
    const id = displayKey(key);
    const session = grants.get(id);
    if (session?.page === page) return session;
    return persisted(key.owner).find((g) => displayKey(g) === id);
};
function remember(key: Key, value?: Grant) {
    const id = displayKey(key);
    const existing = persisted(key.owner);
    const keep = existing.filter((g) => displayKey(g) !== id);
    const permanent = value?.duration === "quarter" || value?.duration === "always";
    if (permanent) keep.unshift(value);
    if (permanent || keep.length !== existing.length) {
        if (keep.length > 64) throw Error("Storage limit");
        if (keep.length) localStorage.setItem(storedKey(key.owner), JSON.stringify(keep));
        else localStorage.removeItem(storedKey(key.owner));
    }
    grants.delete(id);
    if (value?.duration === "session") grants.set(id, value);
}
export function displayLifetime(key: Key, page: number, duration: Duration, prior: Grant | undefined, now: number): Grant {
    if (duration === "quarter" && prior?.duration === "quarter" && displayKey(prior) === displayKey(key)) return prior;
    return { ...key, duration, until: duration === "quarter" ? now + QUARTER : 0, ...(duration === "session" ? { page } : {}) };
}
const element = <T extends keyof HTMLElementTagNameMap>(tag: T, cls: string, ...children: (Node | string)[]) => {
    const item = document.createElement(tag);
    item.className = cls;
    item.append(...children);
    return item;
};
const action = (label: string, cls: string, go: () => void) => {
    const b = element("button", cls, label);
    b.type = "button";
    b.addEventListener("click", (e) => {
        if (e.isTrusted && !b.disabled) go();
    });
    return b;
};
const scopeOf = (key: Key) => (key.scope === "preview" ? "Selected element" : "Tab, window or screen");
export function displayRows(owner: string, redraw: () => void): HTMLElement[] {
    const values = [...persisted(owner), ...[...grants.values()].filter((g) => g.owner === owner)];
    if (!values.length) return [];
    return [
        element("div", "head", element("span", "", "Screen sharing on this device")),
        ...values.map((g) => {
            const info = element("small", "", scopeOf(g) + " · " + lifetimes[g.duration] + " · " + g.purpose);
            const button = action("", "item", () => {
                if (active && displayKey(active.key) === displayKey(g)) active.end("Home revoked screen sharing.");
                try {
                    remember(g);
                    redraw();
                } catch {
                    info.textContent = "Sharing stopped. Could not update device settings.";
                }
            });
            button.append(element("div", "", "Revoke sharing for @" + g.app, info));
            return button;
        }),
    ];
}
export function displayGone(page: number) {
    if (active?.page === page) active.end("The requesting page closed.");
    for (const [id, g] of grants) if (g.page === page) grants.delete(id);
}
export function displayRemoved(owner: string, app: string) {
    if (active?.key.owner === owner && active.key.app === app) active.end("The app was removed.");
    for (const g of persisted(owner))
        if (g.app === app)
            try {
                remember(g);
            } catch {
                /* Revocation still ends this stream. */
            }
}
export const checkDisplay = () => active?.check();
export const stopDisplay = () => active?.end("Screen sharing ended.");
export const refuseDisplay = (port: MessagePort, reason: string) => {
    port.postMessage({ type: "stopped", reason });
    port.close();
};

// No caller receives the original track, even after restriction. The receiver
// could otherwise remove the restriction or clone an unrestricted stream.
export async function isolateDisplay(stream: MediaStream, target?: object): Promise<MediaStreamTrack> {
    const tracks = stream.getTracks();
    const track = tracks[0] as RestrictedTrack | undefined;
    try {
        if (tracks.length !== 1 || !track || track.kind !== "video" || track.readyState !== "live") throw Error("One live video track is required.");
        if (target) {
            if (track.getSettings().displaySurface !== "browser" || typeof track.restrictTo !== "function")
                throw Error("Select this Home tab in a browser that supports Element Capture.");
            await track.restrictTo(target);
            if (track.readyState !== "live") throw Error("The selected video ended.");
        }
        return track;
    } catch (e) {
        for (const t of tracks) t.stop();
        throw e;
    }
}

export function requestDisplay(caller: Caller, data: Record<string, unknown>, port: MessagePort) {
    const request = displayRequest(data);
    if (!request || !caller.current() || document.visibilityState !== "visible") return refuseDisplay(port, "Open the requesting app first.");
    if (!navigator.mediaDevices?.getDisplayMedia) return refuseDisplay(port, "This browser does not support screen sharing.");
    if (active || performance.now() < nextQuestion || document.querySelector("dialog[open]")) return refuseDisplay(port, "Home is busy. Try again shortly.");
    const { app, owner, origin, page } = caller;
    const { scope, purpose } = request;
    const key: Key = { app, owner, origin, scope, purpose };
    const alternative = request.scope === "preview" ? request.alternativePurpose : undefined;
    if (alternative) {
        // Prefer the open page's grants, then the last saved choice on this device.
        const options = new Set([displayKey(key), displayKey({ ...key, purpose: alternative })]);
        const choices = [...[...grants.values()].reverse().filter((g) => g.page === page), ...persisted(key.owner)];
        key.purpose = choices.find((g) => options.has(displayKey(g)))?.purpose ?? purpose;
    }
    let prior = remembered(key, page);
    let permission = prior;
    let stream: MediaStream | undefined;
    let track: MediaStreamTrack | undefined;
    let sending = false;
    let reading = false;
    let ended = false;
    let lastFrame = 0;
    let hold: number | undefined;
    const expires = performance.now() + 120000;
    const choose = element("select", "display-lifetime");
    for (const [value, label] of Object.entries(lifetimes)) choose.add(new Option(label, value));
    choose.value = prior?.duration ?? "once";
    const title = scope === "preview" ? "Share part of this tab?" : "Share your screen?";
    const head = element("h1", "", title);
    head.id = "display-heading";
    const details = element(
        "p",
        "display-note",
        scope === "preview"
            ? "Choose this Home tab. Check the area selected by @" + app + " before you share it."
            : "Choose a tab, window or screen. Everything visible there, including messages and notifications, can be shared.",
    );
    const video = element("video", "display-sample");
    video.hidden = true;
    video.muted = true;
    video.playsInline = true;
    const choiceStatus = () =>
        prior ? "Home remembers this choice. Your browser asks you to select a source each time." : "You can revoke a remembered choice in Home Settings → Apps.";
    const status = element("p", "display-note", choiceStatus());
    status.setAttribute("role", "status");
    const dialog = element("dialog", "display-ask");
    dialog.setAttribute("aria-labelledby", head.id);
    const stop = action("Stop sharing with @" + app, "display-stop", () => end("Stopped by the user."));
    const indicator = element("aside", "display-active", stop);
    const share = action("Start sharing", "display-primary", () => start(false));
    const pick = action(scope === "preview" ? "Choose this tab" : "Choose a source", "display-primary", openPicker);
    const approved = () => scope === "display" && !!prior && prior.duration === choose.value;
    if (scope === "display" && prior) {
        const update = () => {
            pick.textContent = approved() ? "Choose and share" : "Choose a source";
            status.textContent = approved()
                ? "You already approved this purpose. Choosing a source shares it immediately with @" + app + "."
                : "Review the source before sharing under the new permission.";
        };
        choose.addEventListener("change", update);
        update();
    }
    const cancel = action("Cancel", "display-secondary", () => end("Screen sharing declined."));
    share.hidden = true;
    const identity = element("strong", "display-identity", "@" + app + " is asking @" + owner);
    const reason = element("div", "display-reason");
    const purposeInputs: HTMLInputElement[] = [];
    if (alternative) {
        for (const value of [purpose, alternative]) {
            const radio = element("input", "");
            radio.type = "radio";
            radio.name = "display-purpose";
            radio.value = value;
            radio.checked = key.purpose === value;
            purposeInputs.push(radio);
            const text = element("span", "", value);
            text.dir = "auto";
            reason.append(element("label", "display-option", radio, text));
            radio.addEventListener("change", () => {
                if (!radio.checked || radio.disabled) return;
                key.purpose = value;
                prior = remembered(key, page);
                permission = prior;
                choose.value = prior?.duration ?? "once";
                status.textContent = choiceStatus();
            });
        }
    } else {
        reason.textContent = purpose;
        reason.dir = "auto";
    }
    dialog.append(
        head,
        identity,
        details,
        element("small", "", (alternative ? "Choose what @" : "Reason supplied by @") + app + (alternative ? " may do" : "")),
        reason,
        element("p", "display-note", "Video only. This app can save images or send them elsewhere."),
        element("label", "display-choice", "Remember this decision", choose),
        video,
        status,
        pick,
        share,
        cancel,
    );
    function wait(button: HTMLButtonElement) {
        button.disabled = true;
        hold = window.setTimeout(() => {
            button.disabled = false;
        }, 1000);
    }
    function end(why: string) {
        if (ended) return;
        ended = true;
        if (active?.page === page) active = undefined;
        nextQuestion = performance.now() + 1200;
        window.clearInterval(timer);
        window.clearTimeout(hold);
        window.removeEventListener("storage", checkDisplay);
        window.removeEventListener("pagehide", stopDisplay);
        document.removeEventListener("visibilitychange", checkDisplay);
        stream?.getTracks().forEach((t) => t.stop());
        video.srcObject = null;
        video.remove();
        indicator.remove();
        dialog.close();
        dialog.remove();
        refuseDisplay(port, why);
    }
    function valid() {
        if (ended) return false;
        if (!caller.current() || (scope === "preview" && document.visibilityState !== "visible")) end("The requesting app is no longer active.");
        else if (!sending && performance.now() > expires) end("The request timed out.");
        else if (track && track.readyState !== "live") end("The browser stopped sharing.");
        else if (permission && permission.duration !== "once") {
            const current = remembered(key, page);
            if (!current || current.duration !== permission.duration || current.until !== permission.until || (permission.until && permission.until <= Date.now()))
                end("Permission expired or was revoked.");
        }
        return !ended;
    }
    function openPicker() {
        if (!valid() || stream || !document.hasFocus() || document.visibilityState !== "visible") return;
        const resume = approved();
        for (const radio of purposeInputs) radio.disabled = true;
        choose.disabled = true;
        pick.disabled = true;
        status.textContent = "Waiting for the browser. No images have been sent.";
        const options = {
            video: request?.scope === "preview" && request.size ? request.size : true,
            audio: false,
            surfaceSwitching: "exclude",
            ...(scope === "preview" ? { preferCurrentTab: true, selfBrowserSurface: "include", monitorTypeSurfaces: "exclude" } : {}),
        };
        // Invoke synchronously on Home's trusted click to preserve activation.
        try {
            void navigator.mediaDevices
                .getDisplayMedia(options)
                .then(async (result) => {
                    if (!valid()) {
                        result.getTracks().forEach((t) => t.stop());
                        return;
                    }
                    stream = result;
                    track = await isolateDisplay(result, request?.target);
                    if (!valid()) return;
                    track.addEventListener("ended", () => end("The browser stopped sharing."), { once: true });
                    video.srcObject = result;
                    video.hidden = false;
                    await video.play();
                    if (!valid()) return;
                    // The trusted "Choose and share" click covers this exact
                    // display grant. Always review caller-selected elements.
                    if (resume && approved()) return start(true);
                    details.textContent =
                        scope === "preview"
                            ? "The selected element is shown below. Its contents may change during sharing."
                            : "Confirm that you want to share this source and future changes.";
                    status.textContent = "Check the image, then start sharing.";
                    pick.hidden = true;
                    share.hidden = false;
                    wait(share);
                    cancel.focus();
                })
                .catch(() =>
                    end(
                        scope === "preview"
                            ? "The browser could not isolate this element. Choose this Home tab in a supported browser."
                            : "The browser did not grant screen sharing.",
                    ),
                );
        } catch {
            end("Screen sharing is unavailable.");
        }
    }
    function start(resume: boolean) {
        if (!valid() || !track || sending) return;
        if (!resume && (!document.hasFocus() || document.visibilityState !== "visible")) return;
        if (video.readyState < 2 || !video.videoWidth) return end("No video from the selected source.");
        const decision = displayLifetime(key, page, choose.value as Duration, prior, Date.now());
        try {
            remember(key, decision);
        } catch {
            return end("Home could not save that permission. Try a one-time share.");
        }
        permission = decision;
        sending = true;
        // Detached video elements can freeze on the first captured image.
        // Keep the restricted video attached beside Home's stop control.
        document.body.append(indicator);
        indicator.prepend(video);
        dialog.close();
        dialog.remove();
        void video
            .play()
            .then(() => {
                if (valid()) port.postMessage({ type: "ready", purpose: key.purpose });
            })
            .catch(() => end("Home could not play the selected source."));
    }
    function frame() {
        if (!sending || reading || !valid() || !track) return;
        if (track.muted || !video.videoWidth || video.readyState < 2) return end("The captured source is unavailable.");
        reading = true;
        const scale = Math.min(1, 1920 / video.videoWidth, 1200 / video.videoHeight);
        const canvas = document.createElement("canvas");
        canvas.width = Math.max(1, Math.round(video.videoWidth * scale));
        canvas.height = Math.max(1, Math.round(video.videoHeight * scale));
        try {
            const ctx = canvas.getContext("2d", { alpha: false });
            if (!ctx) return end("Could not prepare a frame.");
            ctx.drawImage(video, 0, 0, canvas.width, canvas.height);
            canvas.toBlob(
                (blob) => {
                    reading = false;
                    if (!valid()) return;
                    if (!blob || blob.type !== "image/jpeg") return end("Could not encode the frame.");
                    lastFrame = performance.now();
                    port.postMessage({ type: "frame", blob });
                },
                "image/jpeg",
                0.86,
            );
        } catch {
            end("The browser blocked this frame.");
        }
    }
    active = { key, page, check: valid, end };
    const timer = window.setInterval(valid, 500);
    window.addEventListener("storage", checkDisplay);
    window.addEventListener("pagehide", stopDisplay);
    document.addEventListener("visibilitychange", checkDisplay);
    dialog.oncancel = () => end("Screen sharing declined.");
    dialog.onclose = () => {
        if (!sending) end("Screen sharing declined.");
    };
    port.onmessageerror = () => end("Unreadable sharing request.");
    let queued = false;
    port.onmessage = (event) => {
        if (event.data?.op === "stop") return end("Stopped by the app.");
        if (event.data?.op !== "frame" || !sending || reading || queued || !valid()) return;
        queued = true;
        window.setTimeout(
            () => {
                queued = false;
                frame();
            },
            Math.max(0, 120 + lastFrame - performance.now()),
        );
    };
    document.body.append(dialog);
    try {
        dialog.showModal();
        if (scope === "preview" && data.ack === true) port.postMessage({ type: "pending" });
        wait(pick);
        cancel.focus();
    } catch {
        end("Home cannot show the permission request.");
    }
}
