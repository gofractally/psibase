export interface RoomHost {
  routes(peer: string): string[]
  flow(peer: string, scope: string, ready: boolean): void
  sync(peer: string, scope: string): void
  disconnect(peer: string, scope?: string): void
  receive(
    peer: string,
    frame: Uint8Array<ArrayBuffer>,
    scope: string,
  ): boolean | Promise<boolean>
}
type Link = {
  host: RoomHost
  connection: RTCPeerConnection
  channels: Map<string, RTCDataChannel>
  allowed(scope: string): boolean
  incoming(event: RTCDataChannelEvent): void
}
// For a trusted room host with an existing, authenticated RTCPeerConnection.
// The caller owns signaling and the connection. We only own our data channels.
import { MAX_PACKET } from './inventory.ts'
const prefix = 'room-stream-v1-'
export function carrier(changed = () => {}, pull = false) {
  const links = new Map<string, Link>()
  function send(
    peer: string | null,
    frame: Uint8Array,
    except: string | null | undefined,
    scope: string,
  ) {
    let sent = 0
    for (const [id, link] of links) {
      if ((peer !== null && peer !== id) || id === except) continue
      const channel = link.channels.get(scope)
      if (
        pull &&
        channel?.readyState === 'open' &&
        channel.bufferedAmount + frame.length > 24576
      ) {
        link.host.flow?.(id, scope, false)
        continue
      }
      if (
        channel?.readyState !== 'open' ||
        channel.bufferedAmount > 65536 ||
        !link.allowed(scope)
      )
        continue
      try {
        channel.send(frame as Uint8Array<ArrayBuffer>)
        sent++
      } catch {
        /* peer may be closing */
      }
    }
    return sent
  }
  function detach(peer: string) {
    const link = links.get(peer)
    if (!link) return
    links.delete(peer)
    link.host.disconnect?.(peer)
    link.connection.removeEventListener('datachannel', link.incoming)
    for (const ch of link.channels.values()) ch.close()
    link.channels.clear()
  }
  function attach(
    host: RoomHost,
    peer: string,
    connection: RTCPeerConnection,
    offerer: boolean,
  ) {
    if (links.has(peer) || links.size >= 16)
      throw Error('Duplicate or excess room route')
    const channels = new Map<string, RTCDataChannel>()
    const allowed = (scope: string) => host.routes(peer).includes(scope)
    function bind(ch: RTCDataChannel) {
      const scope = ch.label.slice(prefix.length)
      if (
        !allowed(scope) ||
        channels.has(scope) ||
        !ch.ordered ||
        ch.maxRetransmits != null ||
        ch.maxPacketLifeTime != null
      ) {
        ch.close()
        return
      }
      channels.set(scope, ch)
      ch.binaryType = 'arraybuffer'
      ch.bufferedAmountLowThreshold = 8192
      ch.onbufferedamountlow = () => {
        if (links.get(peer)?.channels.get(scope) === ch)
          host.flow?.(peer, scope, true)
      }
      ch.onopen = () => {
        if (allowed(scope)) {
          host.sync(peer, scope)
          changed()
        } else ch.close()
      }
      ch.onmessage = ({ data }) => {
        if (
          !(data instanceof ArrayBuffer) ||
          data.byteLength > MAX_PACKET ||
          !data.byteLength
        )
          return
        if (links.get(peer)?.channels.get(scope) !== ch) return
        const frame = new Uint8Array(data)
        host.receive(peer, frame, scope)
      }
      ch.onclose = () => {
        if (links.get(peer)?.channels.get(scope) === ch) {
          host.disconnect?.(peer, scope)
          channels.delete(scope)
          changed()
        }
      }
    }
    function incoming({ channel }: RTCDataChannelEvent) {
      if (!channel.label.startsWith(prefix)) return
      if (offerer) channel.close()
      else bind(channel)
    }
    connection.addEventListener('datachannel', incoming)
    links.set(peer, { host, connection, channels, allowed, incoming })
    if (offerer)
      for (const scope of host.routes(peer))
        bind(connection.createDataChannel(prefix + scope, { ordered: true }))
  }
  return {
    send,
    connected() {
      return [...links]
        .filter(([, link]) =>
          [...link.channels.values()].some((c) => c.readyState === 'open'),
        )
        .map(([id]) => id)
    },
    attach,
    detach,
    close() {
      for (const id of links.keys()) detach(id)
    },
  }
}
