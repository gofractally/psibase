import type { CandidatesData } from "@/generated/candidates.pql";
import type { DecisionsData } from "@/generated/decisions.pql";
import type { MeData } from "@/generated/me.pql";
import type { NetworkData } from "@/generated/network.pql";
import type { ReleasesData } from "@/generated/releases.pql";
import type { ResultsData } from "@/generated/results.pql";
import type { RunningData } from "@/generated/running.pql";
import type { SettingsData } from "@/generated/settings.pql";
import type { UpgradeData } from "@/generated/upgrade.pql";

export type Network = NonNullable<NetworkData["network"]>;
export type Seat = Network["producers"][number];
export type Card = NonNullable<Seat["card"]>;
export type Candidate = NonNullable<CandidatesData["candidates"]>["candidates"][number];
export type Decision = NonNullable<DecisionsData["decisions"]>[number];
export type Result = NonNullable<ResultsData["results"]>[number];
export type Release = NonNullable<ReleasesData["releases"]>[number];
export type AccountRelease = Release["accounts"][number];
export type Me = NonNullable<MeData["me"]>;
export type Settings = NonNullable<SettingsData["settings"]>;
export type Limit = Settings["maxProducers"];
export type UpgradeMade = NonNullable<UpgradeData["upgrade"]>;
export type Running = NonNullable<RunningData["running"]>;

export type Change = {
    account?: { value: bigint };
    bft?: boolean;
    producers?: { value: bigint }[];
    most?: number;
    seconds?: number;
    release?: Uint8Array;
    result?: number;
    bytes?: number;
    depth?: number;
    services?: number;
    events?: number;
};
