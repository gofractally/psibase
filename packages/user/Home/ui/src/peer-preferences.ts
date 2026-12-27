import { bool, boundedList, boundedUtf8, optional, record, u8 } from "../../../../../external/psio/js/src/types";
import { accountNamePattern, appNamePattern } from "../../../../shared-ui/lib/account-form";

import { audiences, decisions, defaults, maxApps, maxPeople, reasonValid, type Privacy } from "./peer-privacy";

const account = boundedUtf8(24);
const rule = optional(bool);
const App = record("AppAccess", { name: account, decision: u8, reason: boundedUtf8(640), notify: bool, retain: rule });
const Person = record("AccountPrivacy", { name: account, blocked: bool, receive: rule, presence: rule, receipts: rule, notify: rule });
const Preferences = record("HomePrivacy", {
    quiet: bool, away: bool,
    receive: u8, presence: u8, receipts: u8, notify: u8,
    apps: boundedList(App, maxApps), people: boundedList(Person, maxPeople), desktop: rule,
});
function check(ok: unknown): asserts ok {
    if (!ok) throw new Error("Invalid privacy settings.");
}

export function encode(p: Privacy) {
    return Preferences.encodeChecked({
        quiet: p.quiet, away: p.away, desktop: p.desktop || null,
        receive: audiences.indexOf(p.receive), presence: audiences.indexOf(p.presence), receipts: audiences.indexOf(p.receipts), notify: audiences.indexOf(p.notify),
        apps: Array.from(p.apps, ([name, { decision, reason, notify, retain }]) => {
            check(appNamePattern.test(name) && reasonValid(reason));
            return { name, decision: decisions.indexOf(decision), reason, notify, retain: retain ?? null };
        }),
        people: Array.from(p.people, ([name, person]) => {
            check(accountNamePattern.test(name));
            return { name, blocked: person.blocked, receive: person.receive ?? null, presence: person.presence ?? null, receipts: person.receipts ?? null, notify: person.notify ?? null };
        }),
    });
}

export function decode(bytes: Uint8Array): Privacy {
    check(bytes instanceof Uint8Array && bytes.byteLength <= 1_048_576 && Preferences.validate(bytes).ok);
    const view = Preferences.view(bytes);
    const p = defaults();
    p.away = view.get("away");
    p.quiet = view.get("quiet");
    p.desktop = view.get("desktop") === true;
    for (const k of ["receive", "presence", "receipts", "notify"] as const) {
        const audience = audiences[view.get(k)];
        check(audience !== undefined);
        p[k] = audience;
    }
    const apps = view.get("apps");
    for (let i = 0; i < apps.length; i++) {
        const item = apps.at(i);
        const name = item.get("name"), decision = decisions[item.get("decision")], reason = item.get("reason");
        check(appNamePattern.test(name) && !p.apps.has(name) && decision !== undefined && reasonValid(reason));
        const retain = item.get("retain");
        p.apps.set(name, { reason, decision, notify: item.get("notify"), ...(retain == null ? {} : { retain }) });
    }
    const people = view.get("people");
    for (let i = 0; i < people.length; i++) {
        const item = people.at(i);
        const name = item.get("name");
        check(accountNamePattern.test(name) && !p.people.has(name));
        p.people.set(name, {
            blocked: item.get("blocked"), receive: item.get("receive") ?? undefined, notify: item.get("notify") ?? undefined,
            presence: item.get("presence") ?? undefined, receipts: item.get("receipts") ?? undefined,
        });
    }
    return p;
}

const name = "home-peer-settings-v1";
const changes = () => typeof BroadcastChannel === "function" ? new BroadcastChannel(name) : undefined;
function database() {
    return new Promise<IDBDatabase>((resolve, reject) => {
        const req = indexedDB.open(name, 1);
        req.onupgradeneeded = () => req.result.createObjectStore("permissions");
        req.onsuccess = () => resolve(req.result);
        req.onerror = () => reject(req.error);
    });
}

export async function erasePrivacy() {
    const db = await database();
    try {
        await new Promise<void>((resolve, reject) => {
            const tx = db.transaction("permissions", "readwrite");
            tx.objectStore("permissions").clear();
            tx.onabort = () => reject(tx.error);
            tx.oncomplete = () => resolve();
        });
        const notice = changes();
        notice?.postMessage("erased");
        notice?.close();
    } finally {
        db.close();
    }
}

export function openPrivacy(chain: string, user: string, changed: (p: Privacy | undefined) => void) {
    const key = [chain, user];
    let closed = false;
    let serial = 0;
    const opened = database();
    const notice = changes();
    const run = async (edit?: (p: Privacy) => void) => {
        const db = await opened;
        if (closed) return;
        const request = ++serial;
        await new Promise<void>((resolve, reject) => {
            const tx = db.transaction("permissions", edit ? "readwrite" : "readonly");
            const store = tx.objectStore("permissions");
            const get = store.get(key);
            let next: Privacy;
            get.onsuccess = () => {
                try {
                    if (closed) return tx.abort();
                    next = get.result === undefined ? defaults() : decode(get.result);
                    if (edit) {
                        edit(next);
                        store.put(encode(next), key);
                    }
                } catch (error) {
                    tx.abort();
                    reject(error);
                }
            };
            tx.onabort = () => reject(tx.error);
            tx.oncomplete = () => {
                if (edit && !closed) notice?.postMessage(null);
                if (!closed && request === serial) changed(next);
                resolve();
            };
        });
    };
    const refresh = () => void run().catch(() => { if (!closed) changed(undefined); });
    if (notice) notice.onmessage = event => {
        if (event.data === "erased" && !closed) changed(undefined);
        refresh();
    };
    refresh();
    return {
        edit: (change: (p: Privacy) => void) => run(change),
        refresh,
        close: () => {
            closed = true;
            notice?.close();
            void opened.then(db => db.close(), () => undefined);
        },
    };
}
