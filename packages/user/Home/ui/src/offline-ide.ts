// Home stores one availability bit, and no project names, sources or credentials.
// Only the actual installed @pside slot can set it (main.ts). The offline frame
// stays on PsiDE's own origin and never enters Home's page or supervisor maps.
import { originOf } from "./desk";
import "./offline-ide.css";

const key = "home.offline.pside.v1";
export function markOfflineIDE(ready: boolean) {
    try {
        if (ready) localStorage.setItem(key, "1");
        else localStorage.removeItem(key);
    } catch {
        // Private browsing and storage limits may disable offline startup.
    }
}
const origin = () => originOf("pside", location);
let current: HTMLDialogElement | undefined;
let reconnected: (() => void) | undefined;

// A live connection can return while an edit is in progress. Wait for the
// person to leave the editor before reloading the Home shell.
export function editorOnline(): boolean {
    if (!current) return false;
    reconnected?.();
    return true;
}

export function offerOfflineIDE(stage: HTMLElement, retry: () => void) {
    try {
        if (localStorage.getItem(key) !== "1") return;
    } catch {
        return;
    }
    const button = document.createElement("button");
    button.id = "offline-pside";
    button.className = "press";
    button.textContent = "Open PsiDE";
    button.type = "button";
    stage.insertBefore(button, stage.querySelector("button"));
    const open = () => {
        if (current || !stage.isConnected || origin() === location.origin) return;
        const dialog = document.createElement("dialog");
        current = dialog;
        dialog.id = "offline-ide";
        dialog.setAttribute("aria-label", "Offline PsiDE");
        const bar = document.createElement("div");
        const status = document.createElement("span");
        status.setAttribute("role", "status");
        status.textContent = "Opening PsiDE from this device…";
        const back = document.createElement("button");
        back.type = "button";
        back.className = "press";
        back.textContent = "Back to Home";
        const frame = document.createElement("iframe");
        frame.title = "Offline PsiDE workspace";
        frame.setAttribute("sandbox", "allow-scripts allow-same-origin allow-forms allow-downloads");
        frame.setAttribute("allow", "camera 'none'; microphone 'none'; display-capture 'none'; geolocation 'none'");
        frame.hidden = true;
        frame.src = origin() + "/__pside_offline__/";
        const timer = window.setTimeout(() => {
            status.textContent = "PsiDE could not open its local copy. Reopen PsiDE in Home when connected to prepare it again.";
            frame.remove();
            markOfflineIDE(false);
        }, 20000);
        let online = false;
        const label = () => {
            status.textContent = online ? "Connected · Return to Home to use the network" : "Offline · Projects and Git on this device";
        };
        reconnected = () => {
            online = true;
            if (!frame.hidden) label();
        };
        const receive = (event: MessageEvent) => {
            if (event.origin !== origin() || event.source !== frame.contentWindow || event.data?.type !== "pside-offline-open") return;
            clearTimeout(timer);
            frame.hidden = false;
            label();
        };
        window.addEventListener("message", receive);
        back.onclick = () => dialog.close();
        dialog.onclose = () => {
            window.removeEventListener("message", receive);
            clearTimeout(timer);
            reconnected = undefined;
            current = undefined;
            dialog.remove();
            retry();
        };
        bar.append(status, back);
        dialog.append(bar, frame);
        document.body.append(dialog);
        dialog.showModal();
    };
    button.onclick = open;
    if (/^\/@pside(?:\/|$)/.test(location.pathname)) open();
}
