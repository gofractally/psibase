import type { Room, RoomOptions } from '../rooms'
import { publicRoom, serviceStream } from './public.ts'
import { roomCodec } from './wire.ts'

export function connectRoom(
  options: RoomOptions,
  origin: string,
  ice: () => Promise<RTCIceServer[]>,
): Room {
  return publicRoom({
    ...options,
    codec: roomCodec,
    subscribe: (service, receive, lost) =>
      serviceStream(service, receive, lost, origin),
    ice,
  })
}
