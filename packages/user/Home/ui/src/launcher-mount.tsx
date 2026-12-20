// The launcher put into a page that is not React's (main.ts): one root in the element given, drawn again whenever the
// page hands it what it now knows. `account`: whose apps these are. Another account's launcher is another launcher:
// nothing one person had open, typed or picked up is shown to the next.
import { createRoot } from "react-dom/client";

import { Launcher, type LauncherProps } from "./launcher";

export type { LauncherApp, LauncherProps } from "./launcher";

export const mountLauncher = (into: HTMLElement) => {
    const root = createRoot(into);
    return {
        draw: (account: string, props: LauncherProps) => root.render(<Launcher key={account} {...props} />),
        /** Nobody's launcher is shown. */
        clear: () => root.render(null),
    };
};
