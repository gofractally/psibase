// One offline surface for every app. This frame is never registered with
// the dock, the Supervisor, the wallet, or the peer broker.
import { ICONS_KEY, originOf, parse, readIcons } from "./desk";
import { appFullscreen } from "./app-fullscreen";
import { offline, type OfflineApp } from "./offline-account";
import { offlineMessage, offlinePath } from "./offline-protocol";
import "./offline-apps.css";

let reconnect: (() => void) | undefined;
export function appOnline(): boolean {
    if (!reconnect) return false;
    reconnect();
    return true;
}

function openApp({ app, name }: OfflineApp, retry: () => void) {
    const origin = originOf(app, location);
    const { account, selected, apps } = offline.snapshot();
    if (reconnect || origin === location.origin || !apps.some((a) => a.app === app)) return;
    const dialog = document.createElement("dialog");
    dialog.className = "offline-app";
    dialog.id = app === "pside" ? "offline-ide" : app === "cryptopoly" ? "offline-game" : "offline-frame";
    dialog.setAttribute("aria-label", "Offline " + name);
    const bar = document.createElement("div");
    const status = document.createElement("span");
    status.setAttribute("role", "status");
    status.textContent = "Opening " + name + " from this device…";
    const back = document.createElement("button");
    back.type = "button";
    back.className = "press quiet";
    back.textContent = "Back to Home";
    const frame = document.createElement("iframe");
    frame.title = "Offline " + name;
    frame.referrerPolicy = "no-referrer";
    frame.setAttribute("sandbox", "allow-scripts allow-same-origin allow-downloads" + (app === "pside" ? " allow-forms" : ""));
    frame.setAttribute("allow", "fullscreen 'none'; camera 'none'; microphone 'none'; display-capture 'none'; geolocation 'none'");
    frame.hidden = true;
    frame.src = origin + offlinePath(app);

    const sameProfile = () => {
        const now = offline.snapshot();
        return now.selected?.join("/") === selected?.join("/") && now.apps.some((a) => a.app === app);
    };
    const here = () => dialog.open && frame.isConnected && sameProfile();
    const unsubscribe = offline.listen(() => {
        if (!sameProfile()) {
            appFullscreen.revoke(frame);
            dialog.close();
        }
    });
    let connected = false;
    const label = () => {
        status.textContent = connected ? "Connected · Return to Home to use the network" :
            name + (account ? " · @" + account : "") + " · Offline";
    };
    reconnect = () => {
        connected = true;
        if (!frame.hidden) label();
    };
    const timeout = window.setTimeout(() => {
        if (!here()) return;
        status.textContent = "Open " + name + " in Home while connected to refresh its offline files.";
        frame.remove();
        unsubscribe();
        offline.missing(app, selected);
    }, 20000);
    const receive = (event: MessageEvent) => {
        if (event.origin !== origin || !frame.contentWindow || event.source !== frame.contentWindow || !here()) return;
        const message = offlineMessage(app, event.data?.type);
        if (message === "open") {
            clearTimeout(timeout);
            frame.hidden = false;
            label();
        } else if (message) {
            // A display hint only. Never send the login path or a session.
            frame.contentWindow.postMessage({ type: message, account }, origin);
        } else {
            appFullscreen.handle(event, {
                frame, app, origin, name, owner: account,
                current: () => here() && !frame.hidden,
            });
        }
    };
    window.addEventListener("message", receive);
    back.onclick = () => dialog.close();
    dialog.onclose = () => {
        appFullscreen.revoke(frame);
        unsubscribe();
        window.removeEventListener("message", receive);
        clearTimeout(timeout);
        reconnect = undefined;
        dialog.remove();
        retry();
    };
    let loaded = false;
    frame.addEventListener("load", () => {
        if (loaded) dialog.close();
        loaded = true;
    });
    bar.append(status, back);
    dialog.append(bar, frame);
    document.body.append(dialog);
    dialog.showModal();
}

export function offerOfflineApps(stage: HTMLElement, retry: () => void) {
    const list = document.createElement("nav");
    list.id = "offline-apps";
    list.setAttribute("aria-label", "Available offline");
    stage.insertBefore(list, stage.querySelector(":scope > button"));
    let icons: Record<string, string> = {};
    try {
        icons = readIcons(localStorage.getItem(ICONS_KEY));
    } catch {
        // An initial works without stored artwork.
    }
    const refresh = () => {
        const { apps } = offline.snapshot();
        list.hidden = !apps.length;
        list.replaceChildren();
        for (const item of apps.sort((a, b) => a.name.localeCompare(b.name))) {
            const { app, name } = item;
            const button = document.createElement("button");
            button.id = (app === "pside" || app === "cryptopoly" ? "offline-" : "offline-launch-") + app;
            button.dataset.offlineApp = app;
            button.type = "button";
            button.setAttribute("aria-label", "Open " + name + " (@" + app + ")");
            const badge = document.createElement("span");
            badge.setAttribute("aria-hidden", "true");
            badge.textContent = name.slice(0, 1).toUpperCase();
            if (Object.hasOwn(icons, app)) {
                const img = new Image();
                img.alt = "";
                img.onload = () => badge.replaceChildren(img);
                img.src = icons[app];
            }
            const title = document.createElement("strong");
            title.textContent = name;
            const id = document.createElement("small");
            id.textContent = "@" + app;
            button.append(badge, title, id);
            button.onclick = () => {
                if (button.isConnected) openApp(item, retry);
            };
            list.append(button);
        }
    };
    refresh();
    offline.listen(refresh);
    const direct = parse(location.pathname);
    const target = offline.snapshot().apps.find((a) => a.app === direct?.app);
    if (target) openApp(target, retry);
}
