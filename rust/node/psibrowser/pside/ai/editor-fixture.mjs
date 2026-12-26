// These strings run in separate WebKit documents and data stores. No
// mock plugin is exposed to the local editor, even in the test harness.
export const clientModule = `
let user='alice', session=12;
const listeners=new Set(), monitors=new Set();
let opened=false;
export const dock={
  onVisibility(callback){monitors.add(callback);return ()=>monitors.delete(callback)},
  open(app, path) {
    if (app!=='ai'||path!=='/?share=pside') throw Error('incorrect setup destination');
    opened=true;
    for(const observer of monitors) observer(false);
    queueMicrotask(()=>{for(const observer of monitors) observer(true)});
  }
};
export function clientPlugin(){
  return {
    state:()=>({user, session, status:'live'}),
    onSession(observer){listeners.add(observer);return ()=>listeners.delete(observer)},
    async call(method,args) {
      if(method==='ai_status')return JSON.stringify({user,opened,subscribers:listeners.size+monitors.size});
      if(method==='ai_models')return '["fixture"]';
      if(method==='ai_submit')return 'ran:'+args.request;
      if(method==='ai_cancel')return 'cancelled:'+args.id;
      if(method==='ai_poll'&&args.id==='switch'){
        user='bob';session++;
        for(const listener of listeners)listener();
        return 'must not cross sessions';
      }
      throw Error('unexpected method');
    }
  };
}`;

export const editorPage = `<!doctype html>
<iframe src="/untrusted"></iframe>
<script type="module">
const send = message=>window.webkit.messageHandlers.psideAssistant.postMessage(message);
const report = text=>window.webkit.messageHandlers.observed.postMessage(text);
const state = ()=>send({method:'state',args:{}});
const require = (value,note)=>{if(!value)throw Error(note)};
const rejected = async p=>{try{await p;return false}catch{return true}};
try {
  let current;
  for(let i=0;i<40;i++){
    current=await state();
    if(current.ready)break;
    await new Promise(resolve=>setTimeout(resolve,100));
  }
  require(current.ready&&current.user==='alice'&&current.session===12,'ready handshake');
  const call=(method,args={})=>send({...current,method,args});
  const status=async()=>JSON.parse((await call('ai_status')).result);
  require((await status()).user==='alice','status');
  require(JSON.parse((await call('ai_models')).result)[0]==='fixture','model listing');
  const text=JSON.stringify({prompt:"quotes ' and double \\" with newline\\n"});
  require((await call('ai_submit',{request:text})).result==='ran:'+text,'literal request');
  require((await call('ai_cancel',{id:'42'})).result==='cancelled:42','cancel');
  require(await rejected(call('deploy')),'unexpected command');
  require(await rejected(call('ai_status',{user:'bob'})),'extra args');
  require(await rejected(call('ai_submit',{request:'x'.repeat(1048577)})),'oversized call');
  require(await rejected(send({...current,method:'ai_status',args:{},generation:current.generation-1})),'obsolete generation');
  report('editor calls');
  require((await call('setup')).ready,'setup return');
  const configured=await status();
  require(configured.opened&&configured.subscribers===0,'setup cleanup');
  report('editor setup');
  require(await rejected(call('ai_poll',{id:'switch'})),'changed session leaked result');
  require(await rejected(call('ai_status')),'prior session accepted');
  const next=await state();
  require(next.user==='bob'&&next.session===13,'session recovery');
  report('editor session');
} catch(e){report('editor failed: '+e.message)}
</script>`;

export const editorChild = `<script>
window.webkit.messageHandlers.psideAssistant.postMessage({method:'state', args:{}})
  .then(()=>window.webkit.messageHandlers.observed.postMessage('child was accepted'),
        ()=>window.webkit.messageHandlers.observed.postMessage('editor subframe blocked'));
</script>`;
