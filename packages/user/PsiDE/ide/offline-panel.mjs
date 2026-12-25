// Loaded only by the published PsiDE site and its private offline copy.
const local = !!document.querySelector('meta[name="pside-offline"]');
const version = document.querySelector('meta[name="pside-offline-version"]')?.content;
const scope = "/__pside_offline__/";
const home = new URL(location.origin);
home.hostname = home.hostname.replace(/^pside\./,"home.");
const homeMessage = type => parent.postMessage({type},home.origin);
const make = (name,text,id)=>{
  const e = document.createElement(name);
  if (id) e.id = id;
  if (text) e.textContent=text;
  return e;
};
const mib = bytes => bytes < 1048576
  ? Math.ceil(bytes/1024)+" KiB"
  : (bytes/1048576).toFixed(1)+" MiB";
const titles={web:"Editor, Git and web tools",cpp:"C++ SDK",rust:"Rust SDK",both:"both SDKs"};
const descriptions={
  web:"Includes examples and local history",
  cpp:"Clang, wasm-ld and C++23 service headers for Psibase, PSIO, Boost and libc++.",
  rust:"Rust compiler, Cargo and Psibase libraries",
};
function panel() {
  const button=make("button",local?"Offline":"Preparing…","offline-tools");
  button.className="plain";
  button.title="Offline workspace and compiler downloads";
  button.setAttribute("aria-haspopup","dialog");
  document.querySelector("footer .spacer").before(button);
  const dialog=make("dialog",null,"offline-dialog");
  const close=make("button","Done");
  close.onclick=()=>dialog.close();
  const title=make("h2","Offline workspace","offline-title");
  dialog.setAttribute("aria-labelledby",title.id);
  const note=make("p",local?
    "You’re working on this device. Reopen PsiDE online in Home to install more tools.":
    "Online builds load tools as needed. Install either SDK or both before going offline. Sizes show additional storage on this device.");
  const current=make("p",null,"offline-project");
  function describeProject(){
    const selected=document.body.dataset.projectSdk;
    current.textContent=selected==="both"
      ? "C++ Tickets needs both SDKs. Its query, verifier and plugins use Rust."
      : selected==="rust"||selected==="cpp"
        ? "This project uses the "+titles[selected]+"."
        : selected==="web"?"This project uses the included web tools.":"";
    return selected;
  }
  const detail=make("p","This browser stores projects and Git history separately from tools. Anyone using this browser profile can open local work. Export a backup before clearing site data.");
  const state=make("p","Preparing this browser…","offline-status");
  state.setAttribute("role","status");
  const list=make("div");
  dialog.append(title,note,current,list,state,detail,close);
  document.body.append(dialog);
  const style=make("style",[
    "#offline-tools{font-size:11px;color:var(--accent);white-space:nowrap;padding:2px 3px}",
    "#offline-tools[data-failed]{color:#ffc296}",
    "#offline-dialog{font:14px/1.5 system-ui;width:min(500px,94vw)}",
    "#offline-dialog h2{font-size:20px;margin:0 0 8px}",
    "#offline-dialog p{color:var(--muted);font-size:13px}",
    "#offline-status{color:var(--accent)!important}",
    "#offline-project{color:inherit!important;font-weight:500}",
    "#offline-dialog section small{display:block;color:var(--muted);font-size:12px}",
    "#offline-save-both{width:100%;margin-top:6px}",
    "#offline-dialog section{display:flex;gap:10px;align-items:center;justify-content:space-between;padding:10px 0;border-top:1px solid var(--edge)}",
    "#offline-dialog section :is(button,strong){white-space:nowrap;flex-shrink:0;font-size:12px}",
    "#offline-dialog section strong{font-weight:500;color:var(--accent)}",
    "@media(max-width:720px){footer:has(#offline-tools){gap:6px;overflow:auto}footer:has(#offline-tools)>button{white-space:nowrap;flex-shrink:0}}",
  ].join("\n"));
  document.head.append(style);
  let worker,ready=false,busy=false;
  function announce(){
    if (ready&&!local) homeMessage("pside-offline-ready");
  }
  const failure=message=>{
    button.textContent=local?"Offline":"Offline setup";
    button.dataset.failed="1";
    state.textContent=message;
    busy=false;
    for(const b of list.querySelectorAll("button")) b.disabled=false;
  };
  function request(group){
    if(!worker || busy) return;
    busy=true;
    for(const b of list.querySelectorAll("button")) b.disabled=true;
    const {port1,port2}=new MessageChannel();
    let timer;
    const reset=()=>{
      clearTimeout(timer);
      timer=setTimeout(()=>{
        port1.close();
        failure("Setup timed out. Reopen PsiDE while connected and check available storage.");
      },120000);
    };
    reset();
    if(group) state.textContent="Installing "+titles[group]+"…";
    port1.onmessage=({data})=>{
      if(data.progress){
        reset();
        state.textContent="Saved "+mib(data.progress.saved)+" of "+mib(data.progress.total)+".";
        return;
      }
      clearTimeout(timer);
      port1.close();
      busy=false;
      if(data.error) return failure(data.error);
      delete button.dataset.failed;
      list.replaceChildren();
      const selected=describeProject();
      const install=(id,bytes)=>{
        const save=make("button",(id==="both"?"Install both":"Install")+" · "+mib(bytes),"offline-save-"+id);
        save.setAttribute("aria-label","Install "+titles[id]+" · "+mib(bytes));
        save.onclick=event=>{ if(event.isTrusted) request(id); };
        return save;
      };
      for(const [id,bytes] of Object.entries(data.needed)){
        if(id==="both") continue;
        const row=make("section");
        const item=make("span",titles[id]);
        item.append(make("small",descriptions[id]));
        if(bytes && !local) {
          row.append(item,install(id,bytes));
        } else row.append(item,make("strong",bytes?"Not installed":"Ready"));
        list.append(row);
      }
      if(!local && data.needed.cpp && data.needed.rust && data.needed.both)
        list.append(install("both",data.needed.both));
      const previous=ready;
      ready=data.needed.web===0;
      button.textContent=local?"Offline":ready?"Offline ready":"Offline setup";
      button.dataset.ready=String(ready);
      state.textContent=!ready?"Some files are missing. Reconnect and install the editor again."
        : selected && data.needed[selected]===undefined?"This site does not provide all the SDKs for this project."
        : selected && data.needed[selected]?"The editor is ready. This project still needs "+titles[selected]+" to build offline."
        : "Open Home offline and choose Open PsiDE.";
      if(!previous) announce();
    };
    worker.postMessage({op:group?"save":"status",group,version},[port2]);
  }
  button.onclick=()=>{describeProject();dialog.showModal();if(!busy) request();};
  if(!local){
    window.addEventListener("message",event=>{
      if(event.origin===home.origin && event.source===parent && event.data?.dock===1 && event.data.type==="hello") announce();
    });
  }
  async function start(){
    if(local){
      homeMessage("pside-offline-open");
      worker=navigator.serviceWorker.controller;
    } else {
      if(!navigator.serviceWorker || !window.isSecureContext)
        return failure("This browser cannot save the offline editor. Use a secure Home site with service workers enabled.");
      const registration=await navigator.serviceWorker.register("/offline.js",{scope,updateViaCache:"none"});
      worker=registration.installing??registration.waiting??registration.active;
      if(!worker) throw Error();
      if(worker.state!=="activated"){
        const next=worker;
        const wait=()=>{
          if(next.state==="activated") request();
          if(next.state==="redundant") failure("Setup stopped. Check your connection and storage, then reopen PsiDE.");
          if(next.state==="installed" && registration.active) state.textContent="Close other offline PsiDE windows to finish the update.";
        };
        next.addEventListener("statechange",wait);
        wait();
        return;
      }
    }
    request();
  }
  start().catch(()=>failure("Setup could not finish. Reopen PsiDE while connected and check site storage."));
}
if(parent!==window && location.hostname.startsWith("pside.")) panel();
