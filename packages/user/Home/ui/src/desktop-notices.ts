import type { MentionSummary } from "./mention-groups";

type NativeNotices = {
    permission(): Promise<NotificationPermission>;
    requestPermission(): Promise<NotificationPermission>;
    show(id: string, title: string, body: string, quiet: boolean): Promise<void>;
    clear(id: string): Promise<void>;
};

export type DesktopSink = {
    request(): Promise<NotificationPermission>;
    show(id: string, title: string, body: string, quiet: boolean): Promise<void>;
    clear(id: string): Promise<void>;
};

export function desktopSink(clicked: (id: string) => void): DesktopSink | undefined {
    if (typeof window === "undefined" || window.top !== window) return;
    const native = (window as Window & { psibaseNotifications?: NativeNotices }).psibaseNotifications;
    if (native) {
        window.addEventListener("psibase-notification-click", e => {
            const id: unknown = (e as CustomEvent).detail;
            if (typeof id === "string") clicked(id);
        });
        return {
            request: () => native.requestPermission(),
            show: (id, title, body, quiet) => native.show(id, title, body, quiet),
            clear: id => native.clear(id),
        };
    }
    if (!window.isSecureContext || typeof Notification === "undefined" || /Android|iPhone|iPad|iPod|Mobile/i.test(navigator.userAgent)
        || (navigator.platform === "MacIntel" && navigator.maxTouchPoints > 1)) return;
    const visible = new Map<string, Notification>();
    return {
        request: () => Notification.requestPermission(),
        async show(id, title, body, quiet) {
            if (Notification.permission !== "granted") throw Error("Desktop notifications disabled");
            const options = { body, tag: id, silent: quiet, renotify: false };
            const notice = new Notification(title, options);
            visible.set(id, notice);
            notice.onclick = () => { if (visible.get(id) === notice) clicked(id); };
            notice.onclose = () => { if (visible.get(id) === notice) visible.delete(id); };
        },
        async clear(id) {
            visible.get(id)?.close();
            visible.delete(id);
        },
    };
}

// The operating system sees only a fresh random identifier, the app account,
// and the number of mentions. Neither account names of senders nor room keys
// nor message text leave Home. Each replacement uses the same OS identifier.
export function desktopNotices(
    open: (app: string, group: Uint8Array) => void,
    fallback: (item: MentionSummary) => void,
    makeSink = desktopSink,
) {
    type Slot = { app: string; id: string; current: MentionSummary };
    const slots = new Map<Uint8Array, Slot>();
    const sink = makeSink(id => {
        for (const [group, slot] of slots) {
            if (slot.id !== id || !slot.current.count) continue;
            open(slot.app, group);
            break;
        }
    });
    function clear(group: Uint8Array) {
        const slot = slots.get(group);
        if (!slot) return;
        slots.delete(group);
        void sink?.clear(slot.id).catch(() => {});
    }
    return {
        available: !!sink,
        request: () => sink?.request(),
        reset() { for (const group of slots.keys()) clear(group); },
        update(item: MentionSummary, enabled: boolean) {
            const { app, group, count } = item;
            if (!count || !enabled || !sink) {
                clear(group);
                fallback(item);
                return;
            }
            const slot = slots.get(group) ?? { app, id: crypto.randomUUID(), current: item };
            slots.set(group, slot);
            slot.current = item;
            const current = () => slots.get(group) === slot && slot.current === item;
            // The native bridge sequences by ID. Forward clears immediately
            // so it can cancel a permission check that is still in flight.
            void sink.show(slot.id, "@" + app, count === 1 ? "1 new mention in a room" : count + " new mentions in a room", item.quiet)
                .catch(() => { if (current()) fallback(item); });
        },
    };
}
