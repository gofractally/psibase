import { useSyncExternalStore } from "react";

// Wide enough for two columns: the balance beside what is open. Below it the
// wallet is one column, as a phone shows it.
const WIDE = "(min-width: 1024px)";

const subscribe = (notify: () => void) => {
    const media = window.matchMedia(WIDE);
    media.addEventListener("change", notify);
    return () => media.removeEventListener("change", notify);
};

/** Whether the window is wide enough for the two-column layout. */
export const useIsDesktop = () =>
    useSyncExternalStore(subscribe, () => window.matchMedia(WIDE).matches);
