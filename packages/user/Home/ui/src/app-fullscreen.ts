// A Home layout change for one foreground document. No browser permissions,
// persisted grants, window moves, or reparenting of the app's live iframe.
import "./app-fullscreen.css";

type Caller = {
    frame: HTMLIFrameElement;
    origin: string;
    app: string;
    name?: string;
    owner: string | null; // Offline Home has no signed-in identity.
    avatar?: HTMLElement;
    current(): boolean;
};
type Visit = {
    frame: HTMLIFrameElement;
    expanded(): boolean;
    valid(): boolean;
    end(): void;
};

let visit: Visit | undefined;

function revoke(frame?: HTMLIFrameElement) {
    if (visit && (!frame || frame === visit.frame)) visit.end();
}

function check() {
    if (visit && !visit.valid()) visit.end();
}

function reply(port: MessagePort, active: boolean, error?: string) {
    port.postMessage(error ? { ok: false, active, error } : { ok: true, active });
    port.close();
}

function button(id: string, label: string) {
    const b = document.createElement("button");
    b.type = "button";
    b.id = "app-fullscreen-" + id;
    b.textContent = label;
    return b;
}

function exitChip(caller: Caller) {
    const chip = button("exit", "");
    chip.title = "Exit full screen";
    chip.setAttribute("aria-label", chip.title);
    const label = document.createElement("span");
    label.textContent = caller.owner ? "@" + caller.owner : "Home";
    if (caller.avatar) chip.append(caller.avatar);
    const icon = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    icon.setAttribute("viewBox", "0 0 20 20");
    icon.setAttribute("aria-hidden", "true");
    const path = document.createElementNS(icon.namespaceURI, "path");
    path.setAttribute("d", "M7 2v5H2m11-5v5h5M2 13h5v5m6 0v-5h5");
    icon.append(path);
    chip.append(label, icon);
    return chip;
}

function ask(caller: Caller, port: MessagePort) {
    const { frame, owner, origin, app, name } = caller;
    const host = frame.closest("dialog");
    const root = host ?? document.body;
    const prompt = document.createElement("dialog");
    prompt.id = "app-fullscreen-ask";
    const brand = document.createElement("strong");
    brand.textContent = owner ? "Home · @" + owner : "Home · Offline";
    const heading = document.createElement("h2");
    heading.id = "app-fullscreen-title";
    heading.textContent = "Allow @" + app + " to fill this window?";
    prompt.setAttribute("aria-labelledby", heading.id);
    const note = document.createElement("p");
    note.id = "app-fullscreen-note";
    const title = document.createElement("bdi");
    title.textContent = name || "@" + app;
    note.append(title, " will hide the Home toolbar. Select ", owner ? "@" + owner : "Home", " in the top right to exit full screen.");
    prompt.setAttribute("aria-describedby", note.id);
    const actions = document.createElement("footer");
    const deny = button("deny", "Deny");
    deny.className = "press quiet";
    deny.autofocus = true;
    const allow = button("allow", "Allow once");
    allow.className = "press";
    // A click already on its way when the app asked cannot grant permission.
    allow.disabled = true;
    actions.append(deny, allow);
    prompt.append(brand, heading, note, actions);
    const chip = exitChip(caller);
    let active = false;
    const signal = new AbortController();
    const options = { signal: signal.signal };
    const observer = new MutationObserver(check);
    const hold = window.setTimeout(() => { allow.disabled = false; }, 500);
    const timeout = window.setTimeout(() => end("The request timed out."), 90_000);
    const dismiss = () => {
        clearTimeout(hold);
        clearTimeout(timeout);
        prompt.close();
        prompt.remove();
    };
    const changed = (value: boolean) => frame.contentWindow?.postMessage({ type: "psibase-fullscreen-changed", active: value }, origin);
    const end = (reason = "Full screen was declined.") => {
        if (visit !== mine) return;
        visit = undefined;
        signal.abort();
        observer.disconnect();
        if (!active) {
            dismiss();
            reply(port, false, reason);
            return;
        }
        chip.remove();
        root.removeAttribute("data-app-fullscreen");
        frame.removeAttribute("data-app-fullscreen");
        changed(false);
    };
    // A Home approval, another modal, a different document, or a changed
    // account ends even a request that is still waiting for its first click.
    const valid = () => caller.current() && frame.isConnected && !frame.hidden && !frame.inert &&
        document.visibilityState === "visible" && (!host || host.open) &&
        (active ? chip.isConnected : prompt.open) &&
        ![...document.querySelectorAll("dialog[open]")].some((dialog) => dialog !== host && dialog !== prompt);
    const mine: Visit = { frame, valid, expanded: () => active, end };
    visit = mine;
    const cancel = (event: Event) => {
        event.preventDefault();
        end();
    };
    deny.onclick = () => end();
    prompt.oncancel = cancel;
    prompt.onclose = () => { if (!active) end(); };
    allow.onclick = (event) => {
        if (visit !== mine || active || !event.isTrusted || allow.disabled) return;
        if (!valid()) return end("The app is no longer in front.");
        active = true;
        dismiss();
        root.setAttribute("data-app-fullscreen", "");
        frame.setAttribute("data-app-fullscreen", "");
        root.append(chip);
        chip.focus({ preventScroll: true });
        changed(true);
        reply(port, true);
    };
    chip.onclick = () => end();
    host?.addEventListener("cancel", cancel, options);
    window.addEventListener("keydown", (event) => {
        if (event.key === "Escape") cancel(event);
    }, { ...options, capture: true });
    window.addEventListener("pagehide", () => end(), options);
    window.addEventListener("popstate", () => end(), options);
    frame.addEventListener("load", () => end(), options);
    document.addEventListener("visibilitychange", check, options);
    document.body.append(prompt);
    try {
        prompt.showModal();
    } catch {
        return end("Home could not ask for permission.");
    }
    // Other Home dialogs (passes, credentials, screen sharing) are managed
    // independently. Leave full screen before any of them covers the chip.
    observer.observe(document.body, { subtree: true, childList: true, attributeFilter: ["open", "inert", "hidden"] });
    check();
}

function handle(event: MessageEvent, caller: Caller): boolean {
    const { frame, origin } = caller;
    if (event.data?.type !== "psibase-fullscreen" || !frame.contentWindow || event.source !== frame.contentWindow || event.origin !== origin) return false;
    const port = event.ports[0];
    if (!port || event.ports.length !== 1) return true;
    check();
    const mine = visit?.frame === frame && visit.expanded();
    if (event.data.op === "exit") {
        revoke(frame);
        reply(port, false);
    } else if (event.data.op !== "request") {
        reply(port, mine, "Unknown full screen operation.");
    } else if (!caller.current() || !frame.isConnected || frame.hidden || frame.inert || document.visibilityState !== "visible") {
        reply(port, false, "Open the app in Home first.");
    } else if (mine) {
        reply(port, true);
    } else if (visit || [...document.querySelectorAll("dialog[open]")].some((dialog) => !dialog.contains(frame))) {
        reply(port, false, "Home is busy. Try again shortly.");
    } else {
        ask(caller, port);
    }
    return true;
}

export const appFullscreen = { handle, revoke, check };
