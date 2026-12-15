import type { UUID } from "crypto";

import type { AsPage } from "./live/home-page";
import type { OwnEventsIdentity } from "./own-events";

import {
    QualifiedFunctionCallArgs,
    QualifiedPluginId,
} from "@psibase/common-lib";

// This is the part of the supervisor interface exposed to front-end apps
export interface AppInterface {
    preloadPlugins: (
        callerOrigin: string,
        id: string,
        plugins: QualifiedPluginId[],
    ) => Promise<void>;

    entry: (
        callerOrigin: string,
        id: UUID,
        args: QualifiedFunctionCallArgs,
        /** The page's floor: what the call's plugins read is asked of that block or after. */
        atLeast?: number,
    ) => Promise<void>;

    getJson: (
        callerOrigin: string,
        id: string,
        plugin: QualifiedPluginId,
    ) => Promise<void>;

    // Fetching ahead for someone about to open other apps: see warm.ts.
    warm: (callerOrigin: string, id: string, apps: unknown) => Promise<void>;

    // The feed of installed apps: see live/home-page.ts.
    asPage: AsPage;

    // STOPGAP (#2311 phase 4): see own-events.ts.
    ownEventsIdentity: (callerOrigin: string) => Promise<OwnEventsIdentity>;
}
