import { dock, dockOrigin } from "./dock";
import { connectRoom } from "./rooms/transport.mjs";

export type RoomRef = { room: string; protocolOwner: string; protocolName: string; major: number };
export type RoomStatus = { joined: boolean; peers: number; assigned: number };
export type RoomPolicy = {
    revision: number;
    /** Lifetime in seconds. All other durations and timestamps are milliseconds. */
    ttl: number;
    keep: number;
    maxBytes: number;
    every: number;
    perSecond: number;
    minRemainingMs?: number;
    work?: number;
    start?(block?: number): { block: number; id: Uint8Array; madeMs: number } | undefined;
    adaptive?: { max: number; target: number };
};
export type RoomAdmission = (data: Uint8Array, context: {
    ref: RoomRef;
    now: number;
    available(identity: string, issuedAt: number): boolean;
}) => Promise<{ identity: string; issuedAt: number; expires: number; every?: number } | undefined>;
export type RoomScore = ((now: number) => bigint) & { release?(): void };
export type RoomOptions = {
    chain: string;
    ref: RoomRef;
    policy: RoomPolicy;
    priority?(data: Uint8Array, author: string, expires: number): RoomScore | undefined;
    update(status: RoomStatus): void;
    receive(data: Uint8Array, author: string, expires: number): void | Promise<void>;
    report(error: unknown): void;
} & (
    | { admit: RoomAdmission; module?: never }
    | { module: WebAssembly.Module | Promise<WebAssembly.Module>; admit?: never }
);
export type Room = {
    /** A joined room can have zero connected neighbors. */
    ready(): boolean;
    connections(): string[];
    drops(): Record<string, number>;
    publish(data: Uint8Array, lifetimeMs?: number, current?: () => boolean): Promise<number>;
    close(): void;
};

/** Open this page's public channel on its signed-in Home connection. Close on a page or account change. */
export function openRoom(options: RoomOptions): Room {
    if (!/^[a-z0-9][a-z0-9-]{0,30}$/.test(options.ref.room) ||
        (typeof options.admit === "function") === (options.module !== undefined))
        throw Error("Invalid room options");
    const origin = dockOrigin();
    if (!origin) throw Error("Room discovery requires Home");
    return connectRoom(options, origin, async () => {
        const { turn, stun } = await dock.peer.iceServers();
        return [...turn, ...stun.map(urls => ({ urls }))];
    });
}
