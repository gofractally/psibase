import type { Room, RoomOptions } from "../rooms";
export function connectRoom(options: RoomOptions, origin: string, ice: () => Promise<RTCIceServer[]>): Room;
