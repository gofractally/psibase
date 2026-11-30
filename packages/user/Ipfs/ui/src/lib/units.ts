/** A size in bytes, in the decimal units storage is sold in. */
export const formatBytes = (bytes: number): string => {
    const units = ["bytes", "KB", "MB", "GB", "TB"];
    let value = bytes;
    let unit = 0;
    while (value >= 1000 && unit < units.length - 1) {
        value /= 1000;
        ++unit;
    }
    if (unit === 0) return `${bytes} ${bytes === 1 ? "byte" : "bytes"}`;
    return `${value >= 100 ? value.toFixed(0) : value >= 10 ? value.toFixed(1) : value.toFixed(2)} ${units[unit]}`;
};

const DAY = 86400;
/** The month storage is priced by: 30 days. */
const MONTH = 30 * DAY;

const short = (value: number) =>
    value >= 100 ? value.toFixed(0) : value >= 10 ? value.toFixed(1) : value.toFixed(2);

/**
 * Storage over time. The chain counts kilobyte-seconds exactly; people buy
 * and compare storage in GB-months, so that is what is shown once there is
 * enough of it, and MB-days or MB-hours below that.
 */
export const formatStorageTime = (kbSeconds: number): string => {
    const gbMonths = kbSeconds / 1e6 / MONTH;
    if (gbMonths >= 0.1) return `${short(gbMonths)} GB-months`;
    const mbDays = kbSeconds / 1e3 / DAY;
    if (mbDays >= 0.1) return `${short(mbDays)} MB-days`;
    return `${short(kbSeconds / 1e3 / 3600)} MB-hours`;
};

/** Run time as a provider reported it. */
export const formatRunTime = (ms: number): string =>
    ms < 1000 ? `${ms} ms` : ms < 60000 ? `${short(ms / 1000)} s` : `${short(ms / 60000)} min`;

export const formatDate = (seconds: number): string =>
    new Date(seconds * 1000).toLocaleDateString(undefined, {
        day: "numeric",
        month: "short",
        year: "numeric",
    });
