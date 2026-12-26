// Adapter for the signed Mac editor only. The supervised @pside view does
// the real plugin calls. The editor never receives a key or a server URL.
type Binding = { ready?:boolean; user?:string; session?:number; generation?:number };
type Reply = Binding & {result?:unknown; error?:string};
type Args = Record<string,string>;
type Native = {
  ipc?: {postMessage(command:string):void};
  webkit?: {messageHandlers?: {psideAssistant?: {postMessage(body:unknown):Promise<Reply>}}};
};
export function macAssistant() {
  const mac = window as Window & Native;
  const bridge = mac.webkit?.messageHandlers?.psideAssistant;
  if (!bridge || !mac.ipc || window !== top || location.hostname !== "127.0.0.1" ||
      !document.querySelector('meta[name="pside-workspace"][content="desktop"]')) return;
  const visibility = new Set<(shown:boolean)=>void>();
  const switched = new Set<()=>void>();
  let account: Binding = {};
  let identity = 0;
  const refresh = async () => {
    const next = await bridge.postMessage({method:"state",args:{}});
    if (next.ready && (!next.user || typeof next.session !== "number" || typeof next.generation !== "number"))
      throw Error("Invalid Local Home state.");
    if (next.session !== account.session || next.generation !== account.generation || next.user !== account.user) {
      const notify = !!account.ready;
      account = next;
      identity++;
      if (notify) for (const cb of [...switched]) cb();
    }
    return !!account.ready;
  };
  const call = async (method:string,args:Args) => {
    const binding = identity;
    if (!account.ready) throw Error("Connect to Local Home first.");
    const result = await bridge.postMessage({ ...account, method, args });
    if (binding !== identity || account.generation !== result.generation)
      throw Error("Local Home changed. Reopen the assistant.");
    if (result.error) throw Error(result.error);
    if (!result.ready) throw Error("Sign in to Local Home to connect AI.");
    return result.result;
  };
  const plugin = {
    state: () => ({user:account.user, session:identity}),
    onSession(cb:()=>void) { switched.add(cb);return () => switched.delete(cb); },
    call,
  };
  const dock = {
    onVisibility(cb:(shown:boolean)=>void) { visibility.add(cb);return () => visibility.delete(cb); },
    open(app:string,route:string) {
      if (app !== "ai" || route !== "/?share=pside") throw Error("Unexpected model setup.");
      for (const cb of [...visibility]) cb(false);
      const current = identity;
      void call("setup",{}).then(async () => {
        await refresh();
        if (current === identity) for(const cb of [...visibility]) cb(true);
      }).catch(() => {
        if (current !== identity) return;
        account = {};
        identity++;
        for (const cb of [...switched]) cb();
      });
    },
  };
  return {
    async ensure(signal: AbortSignal) {
      signal.throwIfAborted();
      if (await refresh()) return;
      signal.throwIfAborted();
      mac.ipc!.postMessage("app:pside");
      const deadline = Date.now()+240000;
      while (Date.now()<deadline) {
        await new Promise(r=>setTimeout(r, 450));
        signal.throwIfAborted();
        if (await refresh()) return;
      }
      throw Error("Local Home is still starting. Check the local chain and try Connect AI again.");
    },
    async host() {
      await refresh();
      return {clientPlugin:()=>plugin, dock};
    },
  };
}
