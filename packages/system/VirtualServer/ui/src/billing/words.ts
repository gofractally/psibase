// The words and figures the billing screen says.
const GB = 2 ** 30;
const MB = 2 ** 20;

export const size = (bytes: number): string => (bytes >= GB ? `${(bytes / GB).toFixed(1)} GB` : bytes >= MB ? `${Math.round(bytes / MB)} MB` : bytes > 0 ? `${Math.max(1, Math.round(bytes / 1024))} KB` : "0");

export const monthName = (month: string): string => {
    const [year, number] = month.split("-").map(Number);
    return `${["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"][number - 1]} ${year}`;
};

export const ago = (at: number): string => {
    const minutes = Math.round((Date.now() - at) / 60000);
    if (minutes < 2) return "a moment ago";
    if (minutes < 60) return `${minutes} minutes ago`;
    return `${Math.round(minutes / 60)} hours ago`;
};

export const why = (error: unknown): string => (error instanceof Error ? error.message : String(error));

export const sum = (...amounts: string[]): string => amounts.reduce((total, amount) => total + Number(amount), 0).toFixed(2);
