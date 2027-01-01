// Public room channels over the dock's local subscription transport.
import { bytes, hex, judge, rand, publicId } from './codec.mjs'
import { createHost } from './host.mjs'
import { carrier } from './webrtc.mjs'

// The only keys held here belong to this session and its assigned edges.
const fresh = () =>
  new DataView(rand(8).buffer).getBigUint64(0, true).toString()
const wait = (ms) => new Promise((r) => setTimeout(r, ms))
async function gather(pc, answer) {
  await pc.setLocalDescription(
    answer ? await pc.createAnswer() : await pc.createOffer(),
  )
  for (
    let n = 0;
    pc.iceGatheringState !== 'complete' &&
    n < 80 &&
    pc.signalingState !== 'closed';
    n++
  )
    await wait(40)
  const sdp = pc.localDescription?.sdp
  if (!sdp || sdp.length > 3800) throw Error('No usable WebRTC description')
  return sdp
}
// The dock checks the sending frame and multiplexes authenticated local
// services. No user name, app name or login token comes from this page.
export function serviceStream(service, receive, lost, homeOrigin) {
  const id = hex(rand(16))
  const target = new URL(location.origin)
  target.hostname =
    'home.' + target.hostname.slice(target.hostname.indexOf('.') + 1)
  let closed = false
  const post = (op, data) => {
    if (!closed)
      parent.postMessage(
        { dock: 1, type: 'service-stream', service, id, op, data },
        homeOrigin ?? target.origin,
      )
  }
  const message = (event) => {
    if (closed || event.source !== parent || event.origin !== (homeOrigin ?? target.origin))
      return
    const m = event.data
    if (m?.dock !== 1 || m.id !== id) return
    if (m.type === 'service-data' && m.data instanceof Uint8Array)
      receive(m.data)
    if (m.type === 'service-end')
      lost(Object.assign(Error('Service stream ended: ' + m.reason), {reason: m.reason}))
  }
  window.addEventListener('message', message)
  return {
    open: (data) => post('open', data),
    write: (data) => post('write', data),
    close() {
      window.removeEventListener('message', message)
      post('close')
      closed = true
    },
  }
}

export function publicRoom({
  module,
  subscribe = serviceStream,
  chain,
  ref,
  policy,
  codec,
  ice,
  update,
  priority,
  admit,
  receive,
  report,
  now,
}) {
  const application = admit !== undefined
  let alive = true,
    joined = false,
    me,
    host,
    stream,
    identity,
    timer,
    deadline,
    retry,
    failures = 0,
    subscription
  let members = new Map(),
    iceServers = [],
    draining = false
  const pendingLines = []
  let evicted = 0
  const links = new Map()
  const routes = carrier(refresh, true)
  const adjacent = () => [...members.keys()].filter((n) => n !== me)
  function refresh() {
    if (alive)
      update({
        joined,
        peers: routes.connected().length,
        assigned: adjacent().length,
      })
  }
  function drop(id) {
    const edge = links.get(id)
    if (edge) {
      links.delete(id)
      clearTimeout(edge.timeout)
      routes.detach(id)
      edge.pc.close()
      refresh()
    }
  }
  function send(s) {
    const source = subscription
    if (source) codec.signal(s).then(source.write).catch(report)
  }
  function failed(id) {
    drop(id)
    if (!alive || !joined || retry) return
    retry = setTimeout(() => {
      retry = undefined
      if (!alive || !joined) return
      for (const peer of adjacent())
        if (me < peer && !links.has(peer)) void link(peer)
    }, 1200)
  }
  async function link(id, offer) {
    if (!alive || !host || links.has(id) || links.size >= 8) return
    const pc = new RTCPeerConnection({ iceServers })
    const edge = {
      pc,
      attempt: offer?.attempt ?? fresh(),
      timeout: setTimeout(() => {
        if (current() && !routes.connected().includes(id)) failed(id)
      }, 16500),
    }
    links.set(id, edge)
    const current = () => alive && links.get(id) === edge
    pc.onconnectionstatechange = () => {
      if (current() && ['failed', 'closed'].includes(pc.connectionState))
        failed(id)
    }
    try {
      routes.attach(host, id, pc, !offer)
      if (offer)
        await pc.setRemoteDescription({ type: 'offer', sdp: offer.description })
      if (!current()) return
      const description = await gather(pc, !!offer)
      if (current())
        send({ peer: id, attempt: edge.attempt, answer: !!offer, description })
    } catch {
      if (current()) failed(id)
    }
  }
  async function signal(s, allowed) {
    const id = String(s.peer)
    if (!allowed.includes(id) || s.description.length > 3800 || !alive) return
    const edge = links.get(id)
    if (s.answer) {
      if (
        id < me ||
        !edge ||
        edge.attempt !== String(s.attempt) ||
        edge.pc.signalingState !== 'have-local-offer'
      )
        return
      try {
        await edge.pc.setRemoteDescription({
          type: 'answer',
          sdp: s.description,
        })
      } catch {
        if (links.get(id) === edge) failed(id)
      }
    } else if (id < me) {
      if (
        edge &&
        (edge.attempt === s.attempt || routes.connected().includes(id))
      )
        return
      drop(id)
      void link(id, s)
    }
  }
  // The host already deduplicates accepted lines. Queue only their IDs.
  // Resolving a line at delivery avoids cloning all retained bodies per change.
  async function drain(id) {
    if (!id || !stream) return
    if (
      pendingLines.length >=
      Math.min(policy.keep, policy.minRemainingMs ? 32 : policy.keep)
    ) {
      pendingLines.shift()
      evicted++
    }
    pendingLines.push(id)
    if (draining) return
    draining = true
    try {
      while (alive && stream && pendingLines.length) {
        const e = stream.read(pendingLines.shift())
        if (!e || (application ? e.local : e.author === me)) continue
        try {
          await receive(e.bytes, e.author, e.expires)
        } catch {
          /* A refused app payload must not stop subsequent delivery. */
        }
      }
    } catch (e) {
      if (alive) report(e)
    } finally {
      draining = false
    }
  }
  function reset() {
    joined = false
    for (const id of [...links.keys()]) drop(id)
    me = undefined
    members.clear()
    stream?.close()
    host?.close()
    stream = undefined
    host = undefined
    pendingLines.length = 0
    refresh()
  }
  function connect() {
    if (!alive) return
    const source = subscribe('x-rooms', enqueue, fail)
    subscription = source
    let wait = Promise.resolve()
    let pending = 0
    deadline = setTimeout(
      () => fail(Error('No assignment from XRooms')),
      12000,
    )
    function fail(error) {
      clearTimeout(deadline)
      if (!alive || source !== subscription) return
      source.close()
      subscription = undefined
      reset()
      report(error)
      if (error?.reason === 'account changed' || error?.reason === 'signed-out') return
      timer = setTimeout(
        connect,
        Math.min(15000, 750 * 2 ** Math.min(failures++, 4)),
      )
    }
    function enqueue(data) {
      if (++pending > 128) return fail(Error('Room stream backlog'))
      wait = wait
        .then(async () => {
          if (source !== subscription) return
          const event = await codec.read(data)
          if (source !== subscription) return
          await apply(event, source)
          pending--
          if (joined) {
            clearTimeout(deadline)
            failures = 0
          }
        })
        .catch(fail)
    }
    codec
      .open({ room: ref.room, key: bytes(identity.key) })
      .then(source.open)
      .catch(fail)
  }
  async function apply(result, source) {
    const id = String(result.id)
    if (id !== '0') {
      if (me || id !== (await publicId(bytes(identity.key))))
        throw Error('Invalid room session')
      if (!alive || subscription !== source) return
      me = id
      members.clear()
      members.set(me, { version: 1, key: identity.key })
    }
    if (!me) throw Error('Missing room session')
    if (
      result.peers.length > 8 ||
      result.removed.length > 8 ||
      result.signals.length > 1
    )
      throw Error('Oversize room update')
    for (const n of result.removed)
      if (String(n) !== me) members.delete(String(n))
    for (const m of result.peers) {
      const key = typeof m.key === 'string' ? bytes(m.key.toLowerCase()) : m.key
      if (String(m.id) !== (await publicId(key)) || String(m.id) === me)
        throw Error('Invalid room neighbor')
      if (!alive || subscription !== source) return
      members.set(String(m.id), { version: 1, key: hex(key) })
    }
    if (members.size > 9) throw Error('Too many room neighbors')
    if (!host) {
      const newHost = await createHost({
        identity,
        chain,
        actor: me,
        openGossip: true,
        priority,
        admit,
        now,
        member: (n, r) => (r === ref.room ? members.get(n) : null),
        policy: () => policy,
        grant: (app, requested) =>
          alive &&
          app === ref.protocolOwner &&
          requested.room === ref.room &&
          requested.protocolName === ref.protocolName &&
          requested.major === ref.major,
        send: routes.send,
      })
      if (!alive || source !== subscription) return newHost.close()
      const next = await newHost.forApp(ref.protocolOwner).open(ref, 'publish')
      if (!alive || source !== subscription) return newHost.close()
      host = newHost
      stream = next
      stream.subscribe((reason, id) => {
        if (reason === 'changed' && alive && stream === next) void drain(id)
      })
    }
    if (!alive) return
    joined = true
    host.sweep()
    const ids = adjacent()
    for (const peer of links.keys()) if (!ids.includes(peer)) drop(peer)
    for (const s of result.signals) void signal(s, ids)
    for (const peer of ids) if (me < peer && !links.has(peer)) void link(peer)
    refresh()
  }
  async function start() {
    try {
      if (application) {
        // XRooms still needs its 33-byte discovery identifier. No
        // signing key, signed-line verifier or proof is used for application data.
        const key = rand(33)
        key[0] = 2 + (key[0] & 1)
        identity = { key: hex(key), backend: 'application' }
      } else identity = await judge(await module)
      iceServers = await ice()
      if (alive) connect()
    } catch (e) {
      if (alive) report(e)
    }
  }
  void start()
  return {
    ready: () => alive && joined && !!stream,
    verifier: () => identity?.backend,
    workStatus: () => stream?.workStatus(),
    drops: () => ({ ...stream?.drops(), evicted }),
    connections: () => routes.connected(),
    async publish(bytes, life, current) {
      if (!alive || !joined || !stream) throw Error('Waiting for the room')
      await stream.publish(bytes, life, current)
      return routes.connected().length
    },
    close() {
      if (!alive) return
      alive = false
      clearTimeout(deadline)
      clearTimeout(timer)
      for (const id of [...links.keys()]) drop(id)
      routes.close()
      stream?.close()
      host?.close()
      clearTimeout(retry)
      subscription?.close()
      subscription = undefined
    },
  }
}
