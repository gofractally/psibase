// WHAT IS READ FROM AND DONE TO A SESSION DESCRIPTION, for the data channels
// (./live.ts) and a call's media (./media.ts) alike: its DTLS fingerprint,
// its candidates gathered (non-trickle), made to fit what the plugin
// takes, the dock's servers as a connection takes them, and how a
// connection's bytes travel.
import type { Hex } from "@/plugin";

import type { CallRoute, IceServers } from "./types";

/** How long the candidates are gathered for before the description is sent as it is. */
export const GATHER_MS = 2000;

/**
 * THE DTLS FINGERPRINT OF A DESCRIPTION: the SHA-256 one, as hex of 32 bytes. null where there is none, where one
 * is not SHA-256's size, or where the description names two DIFFERENT ones (which of them the connection uses is
 * then not known here, and nothing is said rather than something wrong).
 */
/** The most bytes of a description the plugin takes (`chat_core::wire::MAX_SDP`). */
export const MAX_SDP = 12_000;

/**
 * A DESCRIPTION THAT FITS. One of up to `MAX_SDP` bytes goes as it is (the plugin sends an introduction larger
 * than the introducer passes at once in parts: nothing is cut for that). A machine with very many addresses can
 * gather more candidates than that: then candidates are left out, one at a time, each time the LAST one of the
 * kind (host, srflx, prflx, relay) there are most of, until it fits. So every kind that was gathered stays, the
 * first of each longest, and what is left out is one of many alike. Nothing else of the description is touched.
 */
export const fitted = (sdp: string): string => {
    const size = (text: string) => new TextEncoder().encode(text).length;
    let over = size(sdp) - MAX_SDP;
    if (over <= 0) return sdp;
    const lines = sdp.split("\r\n");
    const kindOf = (line: string) => (line.startsWith("a=candidate:") ? (/ typ (\S+)/.exec(line)?.[1] ?? "?") : null);
    const byKind = new Map<string, number[]>();
    lines.forEach((line, at) => {
        const kind = kindOf(line);
        if (kind !== null) byKind.set(kind, [...(byKind.get(kind) ?? []), at]);
    });
    const out = new Set<number>();
    while (over > 0) {
        const most = [...byKind.values()].reduce<number[]>((most, of) => (of.length > most.length ? of : most), []);
        const at = most.pop();
        if (at === undefined) break;
        out.add(at);
        over -= size(lines[at]) + 2;
    }
    return lines.filter((_, at) => !out.has(at)).join("\r\n");
};

export const fingerprintOf = (sdp: string | undefined | null): Hex | null => {
    let found: string | null = null;
    for (const line of (sdp ?? "").split(/\r?\n/)) {
        const said = /^a=fingerprint:\s*(\S+)\s+(\S+)\s*$/i.exec(line);
        if (!said || said[1].toLowerCase() !== "sha-256") continue;
        if (!/^[0-9a-f]{2}(:[0-9a-f]{2}){31}$/i.test(said[2])) return null;
        const hex = said[2].replace(/:/g, "").toLowerCase();
        if (found !== null && found !== hex) return null;
        found = hex;
    }
    return found;
};

/** A description with its candidates: when gathering is complete, or after `ms` with what there is. */
export const gathered = (pc: RTCPeerConnection, ms = GATHER_MS): Promise<void> =>
    new Promise((resolve) => {
        if (pc.iceGatheringState === "complete") return resolve();
        const done = () => {
            clearTimeout(timer);
            pc.removeEventListener("icegatheringstatechange", changed);
            pc.removeEventListener("icecandidate", candidate);
            resolve();
        };
        const changed = () => pc.iceGatheringState === "complete" && done();
        // (The candidate that is null is the last.)
        const candidate = (event: Event) => (event as RTCPeerConnectionIceEvent).candidate === null && done();
        const timer = setTimeout(done, ms);
        pc.addEventListener("icegatheringstatechange", changed);
        pc.addEventListener("icecandidate", candidate);
    });

/** The dock's servers as a connection takes them; "relay only" where the person chose never to show an address. */
export const configOf = (ice: IceServers): RTCConfiguration => ({
    iceServers: [...ice.stun.map((urls) => ({ urls })), ...ice.turn.map((turn) => (turn.username || turn.credential ? { urls: turn.urls, username: turn.username, credential: turn.credential } : { urls: turn.urls }))],
    ...(ice.relayOnly ? { iceTransportPolicy: "relay" as const } : {}),
});

/** A connection's statistics as a list. */
export const statsOf = async (pc: RTCPeerConnection): Promise<Record<string, unknown>[]> => {
    const all: Record<string, unknown>[] = [];
    (await pc.getStats()).forEach((one: Record<string, unknown>) => all.push(one));
    return all;
};

/** The candidate pair in use, with its two candidates. */
export const pairOf = (all: Record<string, unknown>[]): { local: Record<string, unknown>; remote: Record<string, unknown> } | null => {
    const transport = all.find((s) => s.type === "transport" && typeof s.selectedCandidatePairId === "string");
    const pair = all.find((s) => s.type === "candidate-pair" && (transport ? s.id === transport.selectedCandidatePairId : s.nominated === true && s.state === "succeeded"));
    const local = pair && all.find((s) => s.id === pair.localCandidateId);
    const remote = pair && all.find((s) => s.id === pair.remoteCandidateId);
    return local && remote && typeof local.candidateType === "string" && typeof remote.candidateType === "string" ? { local, remote } : null;
};

/** How the connection's bytes travel: by the candidate pair in use. */
export const routeOf = async (pc: RTCPeerConnection): Promise<CallRoute> => {
    try {
        const pair = pairOf(await statsOf(pc));
        if (!pair) return null;
        return pair.local.candidateType === "relay" || pair.remote.candidateType === "relay" ? "relayed" : "direct";
    } catch {
        return null;
    }
};
