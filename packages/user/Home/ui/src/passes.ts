// A sealed pass is a narrow exception to the offline shell. No app code runs
// in Home. The page may request a display but cannot read the QR or sign
// arbitrary bytes. The QR encoder is shared with Invite, in raw byte mode.
import { qrElement } from "../../../Invite/ui/src/qr";
import { remaining } from "./pass-crypto";
import { shellKept } from "./how";
import { type Access, type Details, type Ticket, PASS_SLOT, createStore, currentSlot, display, forgetPasses, keyFor, list, reconcile, remove, savedFor, status, sync, unlock } from "./pass-store";
import "./passes.css";

const item = <K extends keyof HTMLElementTagNameMap>(tag: K, cls: string, ...children: (Node | string)[]) => {
    const el = document.createElement(tag);
    el.className = cls;
    el.append(...children);
    return el;
};
const action = (label: string, go: () => void, cls = "pass-primary") => {
    const button = item("button", cls, label);
    button.type = "button";
    button.onclick = go;
    return button;
};

let dialog: HTMLDialogElement | undefined;
let access: Access | undefined;
let timeout = 0;
let expires = 0;
let epoch = 0;
let showing: Ticket | undefined;
const waiting = new Map<number, Details>();
const close = () => {
    dialog?.close();
    dialog?.remove();
    dialog = undefined;
    showing = undefined;
};
const lock = () => {
    epoch++;
    access = undefined;
    window.clearTimeout(timeout);
    close();
};
const touch = () => {
    expires = Date.now() + 120000;
    window.clearTimeout(timeout);
    timeout = window.setTimeout(lock, 120000);
};

window.addEventListener("pagehide", lock);
window.addEventListener("storage", (event) => {
    if (event.key === PASS_SLOT || event.key === null) {
        waiting.clear();
        lock();
    }
});
document.addEventListener("visibilitychange", () => {
    if (document.hidden || (access && Date.now() >= expires)) lock();
});

export const passOwner = (account: string | null) => {
    waiting.clear();
    lock();
    // No answer while offline never comes here. A confirmed sign-out or
    // switch revokes the slot for all tabs, even before IndexedDB closes.
    const slot = currentSlot();
    if (!slot) return;
    if (!account) return void forgetPasses().catch(() => undefined);
    void savedFor(account).then((saved) => {
        if (!saved && currentSlot() === slot) return forgetPasses();
    }).catch(() => undefined);
};

const panel = (title: string, label = "Tickets") => {
    close();
    const box = item("dialog", "pass-dialog");
    box.setAttribute("aria-label", title);
    const done = action("Close", () => box.close(), "pass-close");
    box.append(item("div", "pass-top", item("strong", "pass-mark", label), done));
    box.onclose = () => {
        if (dialog === box) close();
        box.remove();
    };
    document.body.append(box);
    dialog = box;
    return box;
};
const words = (error: unknown) => error instanceof Error && !(error instanceof DOMException) ? error.message : "Couldn’t open your saved tickets on this device.";
const cancelled = "Closed without unlocking My Tickets.";

// The passcode is entered here, never in the requesting app's frame. Even
// online it has nothing to do with signing in to the network.
const enter = async (account: string | undefined, current: () => boolean): Promise<Access> => {
    if (access && access.id === currentSlot() && Date.now() < expires) {
        touch();
        return access;
    }
    const mine = epoch;
    const saved = await savedFor(account);
    if (currentSlot() && !saved && account) {
        // The browser can evict IndexedDB while retaining a stale slot.
        // Never replace a record belonging to a different signed-in user.
        if (!(await savedFor())) await forgetPasses();
    }
    if (!saved && (!account || currentSlot())) throw new Error("No saved tickets here. Open Tickets online first.");
    if (!current() || epoch !== mine) throw new Error(cancelled);
    const title = saved ? "Unlock My Tickets" : "Set a ticket passcode";
    const box = panel(title);
    const body = item("form", "pass-body");
    const field = (label: string) => {
        const input = item("input", "pass-input");
        input.type = "password";
        input.inputMode = "numeric";
        input.autocomplete = "off";
        input.required = true;
        input.minLength = 6;
        input.maxLength = 16;
        input.pattern = "[0-9]{6,16}";
        body.append(item("label", "pass-field", label, input));
        return input;
    };
    body.append(item("h1", "", title), item("p", "pass-note", saved ? "Enter your ticket passcode for this device." : "Choose 6 to 16 digits to protect your tickets offline. Signing out or switching accounts removes them from this device."));
    const pin = field("Ticket passcode");
    const confirm = saved ? undefined : field("Confirm passcode");
    const error = item("p", "pass-error");
    error.setAttribute("role", "alert");
    const submit = item("button", "pass-primary", saved ? "Unlock" : "Save passcode");
    error.hidden = true;
    body.append(error, submit);
    box.append(body);
    box.showModal();
    pin.focus();
    return new Promise<Access>((resolve, reject) => {
        box.addEventListener("close", () => reject(new Error(cancelled)), { once: true });
        body.onsubmit = async (event) => {
            event.preventDefault();
            if (submit.disabled) return;
            submit.disabled = true;
            try {
                const valid = () => box.open && current() && mine === epoch;
                if (!valid()) throw new Error(cancelled);
                if (confirm && confirm.value !== pin.value) throw new Error("The two passcodes don’t match.");
                const latest = await savedFor(account);
                if (saved?.id !== latest?.id) throw new Error("Please reopen My Tickets.");
                const next = latest ? await unlock(latest, pin.value) : await createStore(account!, pin.value, valid);
                if (!valid()) throw new Error(cancelled);
                access = next;
                touch();
                resolve(next);
                close();
            } catch (reason) {
                error.hidden = false;
                error.textContent = words(reason);
                pin.value = "";
                if (confirm) confirm.value = "";
                pin.focus();
                submit.disabled = false;
            }
        };
    });
};

const syncedAt = (ticket: Ticket) => new Date(ticket.synced).toLocaleString(undefined, { dateStyle: "short", timeStyle: "short" });
const heading = (ticket: Ticket) => item("div", "pass-head",
    item("span", "pass-stub", `ADMISSION   /   #${ticket.nftId}`),
    item("h1", "", ticket.title),
    item("p", "pass-time", ticket.when),
    item("p", "pass-place", ticket.venue),
);
const show = async (nftId: number, session: Access, offline: boolean, current: () => boolean) => {
    const store = await savedFor();
    if (!store || session !== access || !current()) throw new Error(cancelled);
    const { ticket, payload, issuedAt } = await display(store, session, nftId);
    if (access !== session || !current()) throw new Error(cancelled);
    const qr = qrElement(payload, "Entry code for " + ticket.title);
    if (!qr) throw new Error("Couldn’t draw your entry code.");
    const box = panel("Entry code");
    showing = ticket;
    touch();
    const countdown = item("p", "pass-clock");
    countdown.setAttribute("role", "timer");
    const picture = item("div", "pass-picture", qr);
    const urgent = item("p", "pass-hint");
    urgent.setAttribute("role", "status");
    const online = !offline && navigator.onLine;
    const again = action("Refresh code", () => {
        if (again.disabled) return;
        again.disabled = true;
        void show(nftId, session, offline, current).catch((reason) => {
            urgent.textContent = words(reason);
            again.disabled = false;
        });
    });
    const body = item("div", "pass-body", heading(ticket), picture, countdown, urgent, again);
    if (offline) body.append(action("My Tickets", () => void browse(), "pass-back"));
    const note = item("small", "pass-sync", (online ? "Last synced " : "Offline · Last synced ") + syncedAt(ticket));
    box.append(body, note);
    const started = performance.now();
    const tick = () => {
        if (!box.open) return;
        const now = Date.now();
        const left = remaining(issuedAt, now);
        const changed = Math.abs(now - issuedAt * 1000 - (performance.now() - started)) > 4000;
        countdown.classList.toggle("pass-short", left <= 10 || changed);
        if (!left || changed) {
            picture.replaceChildren(item("strong", "pass-expired", "Code expired"));
            countdown.hidden = true;
            urgent.textContent = changed ? "Check your clock, then refresh." : "Refresh for a new entry code.";
            return;
        }
        countdown.textContent = "Expires in " + (left === 60 ? "1:00" : "0:" + String(left).padStart(2, "0"));
        const line = left <= 10 ? "Still waiting? Refresh code." : "Show this code to the usher.";
        if (urgent.textContent !== line) urgent.textContent = line;
        window.setTimeout(tick, 1000 - (now % 1000));
    };
    countdown.tabIndex = -1;
    box.showModal();
    countdown.focus({ preventScroll: true });
    tick();
};

const browse = async () => {
    if (!currentSlot()) return;
    const current = () => !!document.getElementById("pwa-offline");
    try {
        const session = await enter(undefined, current);
        const store = await savedFor();
        if (!store) return;
        const tickets = await list(store, session);
        if (access !== session || !current()) return;
        const box = panel("My Tickets");
        const body = item("div", "pass-body", item("h1", "", "My Tickets"),
            item("p", "pass-note", tickets.length ? "Offline · Your usher checks each ticket when you enter." : "No saved passes. Open Tickets online to prepare a ticket."));
        for (const ticket of tickets) {
            const open = action("Show entry code", () => {
                void show(ticket.nftId, session, true, current).catch((reason) => {
                    open.textContent = words(reason);
                });
            });
            body.append(item("section", "pass-row", heading(ticket), item("small", "", "Last synced " + syncedAt(ticket)), open));
        }
        body.append(action("Lock", lock, "pass-back"));
        box.append(body);
        box.showModal();
    } catch (reason) {
        if (words(reason) === cancelled || !current()) return;
        const box = panel("My Tickets");
        box.append(item("div", "pass-body", item("h1", "", "My Tickets"), item("p", "pass-note", words(reason))));
        box.showModal();
    }
};

export const offerPasses = (stage: HTMLElement) => {
    if (!currentSlot()) return;
    const button = action("My Tickets", () => void browse(), "press");
    button.id = "offline-tickets";
    stage.insertBefore(button, stage.querySelector("button"));
};

export const cameraQuestion = (app: string): Promise<boolean> => {
    if (dialog) return Promise.resolve(false);
    const box = panel("Allow camera?", "Home");
    const answer = new Promise<boolean>((resolve) => {
        const yes = action("Allow camera", () => {
            resolve(true);
            close();
        });
        const no = action("Cancel", close, "pass-back");
        box.append(item("div", "pass-body", item("h1", "", "Allow camera?"), item("p", "pass-note", `@${app} wants to use your camera. This opens the app again with camera access until you close it. Your browser may also ask permission.`), yes, no));
        box.addEventListener("close", () => resolve(false), { once: true });
    });
    box.showModal();
    return answer;
};

const validate = (raw: Record<string, unknown>, nftId: number): Details => {
    const field = (name: string, limit: number) => {
        const value = raw[name];
        if (typeof value !== "string" || !value.trim() || value.length > limit) throw new Error("Incomplete ticket " + name + ".");
        return value;
    };
    const publicKey = field("publicKey", 66).toLowerCase();
    const context = field("context", 64).toLowerCase();
    if (!/^0[23][0-9a-f]{64}$/.test(publicKey) || !/^[0-9a-f]{64}$/.test(context)) throw new Error("Invalid ticket binding.");
    return {
        nftId, publicKey, context,
        title: field("title", 256),
        when: field("when", 256),
        venue: field("venue", 1024),
        ...(Number.isSafeInteger(raw.block) ? { block: Number(raw.block) } : {}),
        ...(typeof raw.revision === "string" && /^\d{1,20}$/.test(raw.revision) ? { revision: raw.revision } : {}),
    };
};

const request = async (account: string, raw: Record<string, unknown>, current: () => boolean) => {
    const { op, nftId } = raw;
    const validId = (id: unknown): id is number => typeof id === "number" && Number.isInteger(id) && id >= 0 && id <= 0xffffffff;
    const store = await savedFor(account);
    if (!current()) throw new Error("Open Tickets as yourself.");
    if (op === "reconcile") {
        const { ids, block } = raw;
        if (!Array.isArray(ids) || ids.length > 10000 || !ids.every(validId) || typeof block !== "number" || !Number.isSafeInteger(block) || block < 1) throw new Error("Invalid ownership snapshot.");
        if (!store) return { removed: 0 };
        const removed = await reconcile(store, ids, block);
        if (removed) {
            const held = new Set(ids);
            for (const [id, details] of waiting) if (!held.has(id) && (details.block ?? 0) <= block) waiting.delete(id);
            if (showing && !held.has(showing.nftId) && (showing.block ?? 0) <= block) close();
        }
        return { removed };
    }
    if (!validId(nftId)) throw new Error("Invalid ticket number.");
    const local = store ? await status(store, nftId) : undefined;
    const bound = local?.publicKey && (raw.publicKey === undefined || String(raw.publicKey).toLowerCase() === local.publicKey);
    if (!current()) throw new Error("Open Tickets as yourself.");
    if (op === "status") return { ...local, ready: !!bound && local?.ready, offline: !!bound && !!local?.ready && shellKept() };
    if (op === "remove" || op === "suspend") {
        waiting.delete(nftId);
        if (showing?.nftId === nftId) close();
        if (store) await remove(store, nftId, op === "suspend", Number.isSafeInteger(raw.block) ? Number(raw.block) : undefined);
        return { ready: false };
    }
    if (op === "key") {
        const session = await enter(account, current);
        const active = await savedFor(account);
        if (!active || !current()) throw new Error(cancelled);
        const publicKey = await keyFor(active, session, nftId);
        return { publicKey, ready: !!local?.ready };
    }
    if (!store || !local?.publicKey) {
        if (op === "show") throw new Error("Prepare this ticket on this device first.");
        return { ready: false };
    }
    if (op === "sync") {
        const details = validate(raw, nftId);
        const session = raw.unlock === true ? await enter(account, current) : access;
        const active = await savedFor(account);
        if (!active || !current()) throw new Error(cancelled);
        const ready = await sync(active, session, details);
        if (ready || !bound) waiting.delete(nftId);
        else waiting.set(nftId, details);
        if (showing?.nftId === nftId && (!ready || showing.context !== details.context)) close();
        return { ready, offline: ready && shellKept(), publicKey: local.publicKey };
    }
    if (op !== "show" || !bound) throw new Error("Prepare this ticket on this device first.");
    const session = await enter(account, current);
    const pending = waiting.get(nftId);
    if (pending) {
        const latest = await savedFor(account);
        if (!latest || !current() || !(await sync(latest, session, pending))) throw new Error("Check the latest ticket online.");
        waiting.delete(nftId);
    }
    await show(nftId, session, false, current);
    return { ready: true };
};

// Called only after main.ts verifies Home's exact live slot and its origin.
// Serialize the app's requests so concurrent scans and live changes cannot
// overwrite one another or prompt for two passcodes at once.
let turn = Promise.resolve();
export const passRequest = (account: string, raw: Record<string, unknown>, current: () => boolean, reply: (result: object) => void) => {
    turn = turn.then(async () => {
        try {
            reply({ ok: true, ...(await request(account, raw, current)) });
        } catch (reason) {
            reply({ ok: false, error: words(reason) });
        }
    });
};
