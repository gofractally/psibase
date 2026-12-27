const detail = {
    connecting: "Looking for your other devices…",
    waiting: "Open Home on another device to sync shared data.",
    syncing: "Syncing shared data…",
    synced: "Shared data up to date",
    offline: "Device sync will resume when connected.",
    locked: "Unlock Vault to sync shared data.",
    error: "Device sync paused. Retrying automatically.",
};
export type DeviceReport = { user: string; phase: keyof typeof detail; peers: number };

export function isDeviceReport(value: unknown): value is DeviceReport {
    const m = value as Partial<DeviceReport> | null;
    return (
        !!m &&
        typeof m.user === "string" &&
        !!m.user &&
        typeof m.phase === "string" &&
        Object.hasOwn(detail, m.phase) &&
        Number.isSafeInteger(m.peers) &&
        m.peers! >= 0 &&
        m.peers! <= 8
    );
}
export function deviceLine(state: DeviceReport) {
    const row = document.createElement("div");
    row.className = "item device-sync";
    row.dataset.phase = state.phase;
    row.setAttribute("role", "status");
    const dot = document.createElement("span");
    dot.className = "sync-light";
    dot.setAttribute("aria-hidden", "true");
    const text = document.createElement("div");
    const headline = document.createElement("b");
    headline.textContent =
        state.peers === 1
            ? "1 other device connected"
            : state.peers > 1
              ? state.peers + " other devices connected"
              : "Device sync";
    const note = document.createElement("small");
    note.textContent = detail[state.phase];
    text.append(headline, note);
    row.append(dot, text);
    return row;
}
