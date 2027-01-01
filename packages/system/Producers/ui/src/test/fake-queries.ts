import type { PqlAnswer, PqlTypedQuery } from "psio/pql-runtime";

import type { CandidateData, CandidateVariables } from "../generated/candidate.pql";
import type { CandidatesData, CandidatesVariables } from "../generated/candidates.pql";
import type { CandidatesAfterData, CandidatesAfterVariables } from "../generated/candidatesAfter.pql";
import type { DecisionData, DecisionVariables } from "../generated/decision.pql";
import type { DecisionsData, DecisionsVariables } from "../generated/decisions.pql";
import type { FrozenData, FrozenVariables } from "../generated/frozen.pql";
import type { MeData, MeVariables } from "../generated/me.pql";
import type { NetworkData, NetworkVariables } from "../generated/network.pql";
import type { ReleasesData, ReleasesVariables } from "../generated/releases.pql";
import type { ResultsData, ResultsVariables } from "../generated/results.pql";
import type { RunningData, RunningVariables } from "../generated/running.pql";
import type { SettingsData, SettingsVariables } from "../generated/settings.pql";
import type { UpgradeData, UpgradeVariables } from "../generated/upgrade.pql";

export type FakeRequest = { name: string; variables: Record<string, unknown> };
export type Said = { kind?: "refused" | "otherDefinitions"; reason?: string; data?: unknown; errors?: { message: string }[] };

const REQUESTS: FakeRequest[] = [];
const ANSWERS: Said[] = [];
const numbered = (at: number) => Uint8Array.of(at >>> 24, (at >>> 16) & 255, (at >>> 8) & 255, at & 255);
const numberOf = (bytes: Uint8Array) => ((bytes[0] << 24) | (bytes[1] << 16) | (bytes[2] << 8) | bytes[3]) >>> 0;

export const bytesOf = (said: Said): Uint8Array => numbered(ANSWERS.push(said) - 1);
export const requestOf = (bytes: Uint8Array): FakeRequest => REQUESTS[numberOf(bytes)];

const fake = <V extends object, D>(name: string): PqlTypedQuery<V, D> =>
    ({
        request: (variables: V) => numbered(REQUESTS.push({ name, variables: variables as Record<string, unknown> }) - 1),
        read: (bytes: Uint8Array): PqlAnswer<D> => {
            const said = ANSWERS[numberOf(bytes)];
            if (said.kind === "otherDefinitions") return { kind: "otherDefinitions" } as PqlAnswer<D>;
            if (said.kind === "refused") return { kind: "refused", reason: said.reason ?? "" } as PqlAnswer<D>;
            return { kind: "data", data: (said.data ?? null) as D | null, errors: said.errors ?? [] } as unknown as PqlAnswer<D>;
        },
    }) as unknown as PqlTypedQuery<V, D>;

export const candidateQuery = fake<CandidateVariables, CandidateData>("candidate");
export const candidatesQuery = fake<CandidatesVariables, CandidatesData>("candidates");
export const candidatesAfterQuery = fake<CandidatesAfterVariables, CandidatesAfterData>("candidatesAfter");
export const decisionQuery = fake<DecisionVariables, DecisionData>("decision");
export const decisionsQuery = fake<DecisionsVariables, DecisionsData>("decisions");
export const frozenQuery = fake<FrozenVariables, FrozenData>("frozen");
export const meQuery = fake<MeVariables, MeData>("me");
export const networkQuery = fake<NetworkVariables, NetworkData>("network");
export const releasesQuery = fake<ReleasesVariables, ReleasesData>("releases");
export const resultsQuery = fake<ResultsVariables, ResultsData>("results");
export const runningQuery = fake<RunningVariables, RunningData>("running");
export const settingsQuery = fake<SettingsVariables, SettingsData>("settings");
export const upgradeQuery = fake<UpgradeVariables, UpgradeData>("upgrade");

export type Answers = {
    candidate: CandidateData;
    candidates: CandidatesData;
    candidatesAfter: CandidatesAfterData;
    decision: DecisionData;
    decisions: DecisionsData;
    frozen: FrozenData;
    me: MeData;
    network: NetworkData;
    releases: ReleasesData;
    results: ResultsData;
    running: RunningData;
    settings: SettingsData;
    upgrade: UpgradeData;
};
