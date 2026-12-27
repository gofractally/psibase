// @ts-check
// WKUserScript, injected before page scripts. Only top-level Home receives
// this window's capability. Rust appends the call with the origin and token.
/** @typedef {{postMessage(bytes: number[]): Promise<string>}} NoticeHandler */
/** @typedef {{show: true, title: Uint8Array, body: Uint8Array, quiet: boolean} | {show: false}} Intent */
/** @typedef {{next?: Intent, done: Promise<void>}} Slot */

(/** @param {string} origin @param {number[]} token */
(origin, token) => {
    "use strict";
    if (window !== window.top || location.origin !== origin) return;
    /** @type {Window & {webkit?: {messageHandlers?: {psibaseLocalNotice?: NoticeHandler}}}} */
    const host = window;
    const handler = host.webkit?.messageHandlers?.psibaseLocalNotice;
    if (!handler) return;
    const post = handler.postMessage.bind(handler);
    const activation = navigator.userActivation;
    const encode = new TextEncoder();
    /** @type {Map<string, Slot>} */
    const pending = new Map();
    /** @type {Promise<NotificationPermission> | undefined} */
    let prompt;

    /** @param {string} id */
    const check = id => {
        if (typeof id !== "string" || !/^[A-Za-z0-9._-]{1,128}$/.test(id))
            throw new TypeError("Invalid notification ID");
    };
    /** @param {string} value @param {number} max */
    const text = (value, max) => {
        if (typeof value !== "string" || !value.trim() || value.length > max ||
            /[\u0000-\u001f\u007f-\u009f\u2028-\u202e\u2066-\u2069]/.test(value))
            throw new TypeError("Invalid notification text");
        const bytes = encode.encode(value);
        if (bytes.length > max) throw new TypeError("Notification text too long");
        return bytes;
    };

    /**
     * Fixed-layout pSSZ Command (notifications.rs). WebKit's script message
     * bridge accepts an array of byte values.
     * @param {0 | 1 | 2 | 3} op
     * @param {boolean} [quiet]
     * @param {string} [id]
     * @param {ArrayLike<number>} [title]
     * @param {ArrayLike<number>} [body]
     */
    function send(op, quiet = false, id = "", title = [], body = []) {
        const bytes = new Uint8Array(30 + id.length + title.length + body.length);
        const view = new DataView(bytes.buffer);
        bytes.set(token);
        bytes[16] = op;
        bytes[17] = Number(quiet);
        view.setUint32(18, 30, true);
        view.setUint32(22, 30 + id.length, true);
        view.setUint32(26, 30 + id.length + title.length, true);
        bytes.set(encode.encode(id), 30);
        bytes.set(title, 30 + id.length);
        bytes.set(body, 30 + id.length + title.length);
        return post(Array.from(bytes));
    }

    /** @param {0 | 1} op @returns {Promise<NotificationPermission>} */
    async function permission(op) {
        const result = await send(op);
        if (result === "granted" || result === "default" || result === "denied") return result;
        throw new Error("Unknown permission status");
    }

    /**
     * One native write and one latest intent per ID. A clear can cancel a
     * show while permission is being checked, and never asks for it.
     * @param {string} id @param {Intent} next
     */
    function update(id, next) {
        const current = pending.get(id);
        if (current) {
            current.next = next;
            return current.done;
        }
        /** @type {Slot} */
        const slot = {next, done: Promise.resolve()};
        pending.set(id, slot);
        slot.done = Promise.resolve().then(async () => {
            try {
                while (slot.next) {
                    let intent = slot.next;
                    slot.next = undefined;
                    try {
                        if (!intent.show) {
                            await send(3, false, id);
                            continue;
                        }
                        const status = await permission(0);
                        const latest = pending.get(id)?.next;
                        if (latest) {
                            if (!latest.show) continue;
                            intent = latest;
                            slot.next = undefined;
                        }
                        if (status !== "granted") throw new DOMException("Notifications disabled", "NotAllowedError");
                        await send(2, intent.quiet, id, intent.title, intent.body);
                    } catch (error) {
                        if (!slot.next) throw error;
                    }
                }
            } finally {
                pending.delete(id);
            }
        });
        return slot.done;
    }

    Object.defineProperty(window, "psibaseNotifications", {value: Object.freeze({
        permission: () => permission(0),
        async requestPermission() {
            if (!activation?.isActive) throw new DOMException("Click to allow notifications", "NotAllowedError");
            prompt ??= permission(1).finally(() => { prompt = undefined; });
            return prompt;
        },
        /** @param {string} id @param {string} title @param {string} body @param {boolean} [quiet] */
        async show(id, title, body, quiet = false) {
            check(id);
            if (typeof quiet !== "boolean") throw new TypeError("Invalid notification mode");
            return update(id, {show: true, title: text(title, 100), body: text(body, 300), quiet});
        },
        /** @param {string} id */
        async clear(id) {
            check(id);
            return update(id, {show: false});
        },
    })});
})
