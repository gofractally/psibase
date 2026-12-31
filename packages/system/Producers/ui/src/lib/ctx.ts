import type { ReactNode } from "react";

import type { ProducersPlugin } from "./plugin";
import type { Route } from "./routes";
import type { Me, Network } from "./types";

export type Note = { ok: boolean; title: ReactNode; lines: ReactNode[]; next: { label: string; to: Route }; decision?: number };

export type Ctx = {
    plugin: ProducersPlugin;
    user: string;
    me: Me;
    network: Network | undefined;
    busy: boolean;
    go: (to: Route) => void;
    send: (work: () => Promise<Note>, back: Route) => void;
};
