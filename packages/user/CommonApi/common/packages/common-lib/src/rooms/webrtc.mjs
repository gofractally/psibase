// For a trusted room host with an existing, authenticated RTCPeerConnection.
// The caller owns signaling and the connection. We only own our data channels.
import { BATCH, MAX_PACKET } from './pull.mjs'
import { hex } from './codec.mjs'
const prefix = 'room-stream-v1-'
export function carrier(changed = () => {}) {
  const links = new Map()
  function send(peer, frame, except) {
    const scope = hex(frame.subarray(1, 33))
    let sent = 0
    for (const [id, link] of links) {
      if ((peer !== null && peer !== id) || id === except) continue
      const channel = link.channels.get(scope)
      if (
        frame[0] === BATCH &&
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
        channel.send(frame)
        sent++
      } catch {
        /* peer may be closing */
      }
    }
    return sent
  }
  function detach(peer) {
    const link = links.get(peer)
    if (!link) return
    links.delete(peer)
    link.host.disconnect?.(peer)
    link.connection.removeEventListener('datachannel', link.incoming)
    for (const ch of link.channels.values()) ch.close()
    link.channels.clear()
  }
  function attach(host, peer, connection, offerer) {
    if (links.has(peer) || links.size >= 16)
      throw Error('Duplicate or excess room route')
    const channels = new Map()
    const allowed = (scope) => host.routes(peer).includes(scope)
    function bind(ch) {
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
          data.byteLength < 45
        )
          return
        if (links.get(peer)?.channels.get(scope) !== ch) return
        const frame = new Uint8Array(data)
        if (hex(frame.subarray(1, 33)) !== scope) return
        host.receive(peer, frame)
      }
      ch.onclose = () => {
        if (links.get(peer)?.channels.get(scope) === ch) {
          host.disconnect?.(peer, scope)
          channels.delete(scope)
          changed()
        }
      }
    }
    function incoming({ channel }) {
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
