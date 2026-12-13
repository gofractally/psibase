// How often an app sweeps at a host (packages/local/XFiles/XFILES.md, "The sweep of blocks no root names"): the one
// part of the sweep a page keeps, beside when it last did. The sweep itself is the plugin's (`sweep_host`).

/** An app sweeps at a host at most this often. */
export const SWEEP_EVERY_MS = 24 * 60 * 60 * 1000;
/** Whether a sweep is due: `lastMs` is when this device last swept here (0: never), by its own clock. */
export const sweepDue = (lastMs: number, nowMs: number): boolean => lastMs === 0 || nowMs < lastMs || nowMs - lastMs >= SWEEP_EVERY_MS;
