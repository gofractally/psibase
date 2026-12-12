// The ETH bridge's page: a view. It draws what the app's client plugin
// answers and tells it what the user did (`clientPlugin()` of common-lib).
// It holds no credential, makes no query and opens no connection to this
// chain or to any server.
//
// THE ONE EXCEPTION, named: the user's own Ethereum wallet, a browser
// extension (`window.ethereum`). Three things happen on Ethereum (the
// deposit, executing a signed batch, collecting an allocation); for each
// the plugin says exactly what the transaction is and THIS PAGE hands it
// to the extension, which holds the key and sends it. Nothing of the
// extension reaches the plugin.
import * as lib from '/common/common-lib.js';
const bridge=lib.clientPlugin();
const $=selector=>document.querySelector(selector);
let summary=null,user='',page='deposits',before=null,newer=[],older=null,busy=false;
const message=text=>$('#message').textContent=text;
const first=n=>({first:n,after:null,last:null,before:null});
const last=(n,cursor)=>({first:null,after:null,last:n,before:cursor});
function remember(){const forms={};for(const id of ['deposit-form','withdraw-form','claim-form'])forms[id]=Object.fromEntries(new FormData($("#"+id)));sessionStorage.setItem('ethbridge-draft',JSON.stringify(forms))}
function restore(){try{const forms=JSON.parse(sessionStorage.getItem('ethbridge-draft')||'{}');for(const [id,fields] of Object.entries(forms))for(const [name,value] of Object.entries(fields)){const input=$('#'+id)?.elements.namedItem(name);if(input)input.value=value}}catch{}}
// Signing in, switching account and signing out are the library's (`account`
// of common-lib): at this app's own address they are visits to the network's
// sign-in page, which comes back here; in the dock (a frame of
// `home.<network>`) the account is the dock's, the library asks the dock, and
// this page's own buttons are hidden (index.html, `data-dock-hide`). The page
// builds no address of the sign-in page itself. (`lib.signInUrls`, which this
// page called until gofractally/psibase#2514, is not in the library: every
// answer of the plugin then threw in `drawSummary`, "Cannot read properties
// of undefined (reading 'logOut')".)
const signIn=()=>lib.account.signIn();
const signOut=()=>lib.account.signOut();
function walletUrl(){const host=location.host.split('.').slice(1).join('.');return `${location.protocol}//tokens.${host}/`}
async function withBusy(fn){if(busy)return;busy=true;document.querySelectorAll('form button,#batch').forEach(b=>b.disabled=true);try{return await fn()}catch(error){message(error.message||String(error))}finally{busy=false;document.querySelectorAll('form button,#batch').forEach(b=>b.disabled=false)}}
// ---- the Ethereum wallet extension (see the head of this file)
async function ethereum(call){if(!window.ethereum)throw Error('Connect an Ethereum wallet (a browser extension) to send this. Nothing was sent.');if(BigInt(await window.ethereum.request({method:'eth_chainId'}))!==BigInt(call.chain_id))throw Error(`Select Ethereum network ${call.chain_id} in your wallet.`);const [from]=await window.ethereum.request({method:'eth_requestAccounts'});const tx={from,to:call.to,data:call.data};if(call.value_wei!=='0')tx.value='0x'+BigInt(call.value_wei).toString(16);return window.ethereum.request({method:'eth_sendTransaction',params:[tx]})}
async function ethereumBalance(){if(!window.ethereum||!summary?.initialized){$('#ethereum-balance').textContent=window.ethereum?'—':'No Ethereum wallet in this browser';return}try{const [account]=await window.ethereum.request({method:'eth_accounts'});if(!account){$('#ethereum-balance').textContent='Not connected';return}const wei=BigInt(await window.ethereum.request({method:'eth_getBalance',params:[account,'latest']}));const units=wei/10000000000n;$('#ethereum-balance').textContent=`${units/100000000n}.${(units%100000000n).toString().padStart(8,'0')} ETH`;$('#ethereum-account').textContent=account;for(const id of ['withdraw-form','claim-form']){const field=$('#'+id).elements.namedItem('address');if(!field.value)field.value=account}}catch(error){$('#ethereum-balance').textContent=error.message}}
// ---- what the plugin holds
function drawState(state){const live=state.status==='live';$('#state').textContent=live?'':state.status==='starting'?'Starting…':`What is shown may be behind: ${state.reason||state.status}`;$('#state').hidden=live}
function drawSummary(){const s=summary;if(!s)return;user=s.user;$('#identity').textContent=user?'@'+user:'';$('#connect').textContent=user?'Switch Psibase account':'Sign in';$('#sign-out').hidden=!user;if(!s.initialized){$('#notice').textContent='Bridge is not initialized.';return}
 $('#notice').textContent=(s.paused||s.relay_paused?'PAUSED. ':'')+`Ethereum chain ${s.chain_id} · finalized beacon slot ${s.finalized_slot} · `+(s.sync==='live'?`live, block ${s.block}`:`as of block ${s.block}`)+(s.sync==='stale'?` · STALE: ${s.reason}`:'');
 $('#config').replaceChildren();for(const [name,value] of Object.entries({Vault:s.vault,'Ethereum chain':s.chain_id,'Psibase token':s.token,'In the vault':s.reserve_text,'Locked for withdrawals':s.escrow_text,'Finalized beacon slot':s.finalized_slot,'Deposit fee':`${s.fee_bps/100}%`,'Withdrawal service fee':s.withdrawal_fee_text,'Batch threshold':s.batch_size,'Outstanding batch':s.active_batch||'none','Custody threshold':'2 of 3',...Object.fromEntries(s.signers.map(k=>[`Signer ${k.index+1} · @${k.provider}`,k.address]))})){const key=document.createElement('dt'),data=document.createElement('dd');key.textContent=name;data.textContent=String(value);$('#config').append(key,data)}}
async function drawHeld(){if(!user){$('#psibase-balance').textContent='Sign in';return}const held=await bridge.attempt('held');$('#psibase-balance').textContent=held.ok?held.value.text:held.error.message}
async function readSummary(){const got=await bridge.attempt('summary');if(got.ok){summary=got.value;drawSummary();await drawHeld()}else message(got.error.message)}
// ---- lists: newest first, a page at a time, each read at a block.
// Deposits and withdrawals are the signed-in user's own: there is no list of
// everybody's (the bridge answers an account its own rows and nobody else's).
// A batch is public and says its payments as Ethereum will see them, not whose they are.
const lists={deposits:{title:'Your deposits',own:true,call:p=>bridge.call('deposits',{page:p})},withdrawals:{title:'Your withdrawals',own:true,call:p=>bridge.call('withdrawals',{page:p})},batches:{title:'Batches & signatures',call:p=>bridge.call('batches',{page:p})}};
async function history(){if(lists[page].own&&!user){$('#rows').textContent=`Sign in to see ${lists[page].title.toLowerCase()}.`;$('#read-at').textContent='';$('#next').hidden=true;$('#prev').hidden=true;return}
 const result=await lists[page].call(last(25,before));older=result.pageInfo.hasPreviousPage?result.pageInfo.startCursor:null;$('#rows').replaceChildren();
 for(const {node:row} of [...result.edges].reverse()){const article=document.createElement('article'),label=document.createElement('strong'),body=document.createElement('p');
  label.textContent=page==='batches'?`Batch ${row.nonce}: ${row.stage}`:page==='withdrawals'?`Withdrawal ${row.id}: ${row.status_text}`:`Deposit ${row.id}`;
  body.textContent=page==='deposits'?`${row.credited_text} credited (held for you by the bridge); proof published by @${row.publisher}`:page==='withdrawals'?`${row.amount_text} to ${row.address}`+(row.batch?` · batch ${row.batch}`:''):`${row.total_text} in ${row.payments.length} payment(s)`;
  article.append(label,body);const add=(text,fn)=>{const b=document.createElement('button');b.textContent=text;b.onclick=()=>withBusy(fn);article.append(b)};
  if(page==='batches'&&!row.finalized){for(let signer=0;signer<3;signer++)if(row.published[signer]&&!row.gathered[signer])add(`Gather signer ${signer+1}`,async()=>{const r=await bridge.call('gather',{batch:row.nonce,signer});message(r.text)});
   if(row.ready)add('Broadcast signed batch',async()=>{const tx=await ethereum(await bridge.call('batch_call',{nonce:row.nonce}));message('Batch broadcast on Ethereum: '+tx+'. It is finalized here when its proof is published (Publish a proof, above: by the terminal client or a relayer; from this page not yet).')})}
  if(page==='withdrawals'&&row.can_cancel)add('Cancel queued withdrawal',async()=>{const r=await bridge.call('cancel',{request:row.id});message(r.text)});
  const details=document.createElement('details'),s=document.createElement('summary'),pre=document.createElement('pre');s.textContent='Inspect record';pre.textContent=JSON.stringify(row,null,2);details.append(s,pre);article.append(details);$('#rows').append(article)}
 if(!result.edges.length)$('#rows').textContent='No records yet.';$('#read-at').textContent=`Read at block ${result.block}`;$('#next').hidden=!older;$('#prev').hidden=!newer.length}
const show=()=>history().catch(e=>message(e.message));
$('#next').onclick=()=>{if(older){newer.push(before);before=older;show()}};$('#prev').onclick=()=>{if(newer.length){before=newer.pop();show()}};
for(const button of document.querySelectorAll('[data-page]'))button.onclick=()=>{page=button.dataset.page;before=null;newer=[];$('#title').textContent=lists[page].title;show()};
// ---- what the user does
$('#connect').onclick=()=>{remember();void(user?lib.account.switchTo():signIn())};$('#sign-out').onclick=()=>{void signOut()};
$('#refresh').onclick=()=>withBusy(async()=>{summary=await bridge.call('refresh');drawSummary();await drawHeld();await ethereumBalance()});
$('#deposit-form').onsubmit=event=>{event.preventDefault();withBusy(async()=>{const call=await bridge.call('deposit_request',{amount:String(new FormData(event.target).get('amount')).trim()});const tx=await ethereum(call);message(`Ethereum deposit sent: ${tx}. It is credited here (held for you by the bridge) once Ethereum finalized it and its proof is published.`)})};
$('#withdraw-form').onsubmit=event=>{event.preventDefault();withBusy(async()=>{if(!user)throw Error('Sign in first.');const form=new FormData(event.target),address=String(form.get('address')).trim(),amount=String(form.get('amount')).trim();
 // The amount and the fee are taken from what the bridge holds for the user. Putting MORE in is the wallet's transfer, and one transaction of two apps cannot be approved in a browser yet: so it is two steps here.
 const got=await bridge.attempt('withdraw',{address,amount});if(got.ok){message(got.value.text+'. Follow its signatures and Ethereum settlement below.');page='withdrawals';before=null;newer=[];$('#title').textContent=lists[page].title;return}
 const held=await bridge.attempt('held');$('#wallet-step').hidden=false;$('#wallet-step').textContent='';const text=document.createElement('span'),link=document.createElement('a');text.textContent=`Not asked for: ${got.error.message} The bridge holds ${held.ok?held.value.text:'nothing'} for you. A withdrawal needs the amount and the fee of ${summary?.withdrawal_fee_text}: `;link.href=walletUrl();link.target='_blank';link.rel='noopener';link.textContent='deposit the rest with ethbridge in your wallet';$('#wallet-step').append(text,link,document.createTextNode(', then ask again.'))})};
// A proof is a file the user chose (a proof source's answer): its text goes to the plugin, which publishes each step with its evidence. Nothing is fetched. A host that cannot carry evidence refuses, and what it says is shown.
$('#proof-form').onsubmit=event=>{event.preventDefault();withBusy(async()=>{if(!user)throw Error('Sign in first.');const file=event.target.elements.namedItem('file').files[0];if(!file)throw Error('Choose a proof file.');if(file.size>524288)throw Error('A proof file is at most 512 KiB.');$('#proof-progress').textContent='Publishing…';const got=await bridge.attempt('prove',{steps:await file.text()});$('#proof-progress').textContent=got.ok?got.value.map(r=>r.block?`${r.text} · in block ${r.block}`:r.text).join('\n'):`Not published: ${got.error.message}`})};
$('#claim-form').onsubmit=event=>{event.preventDefault();withBusy(async()=>{const tx=await ethereum(await bridge.call('claim_call',{recipient:String(new FormData(event.target).get('address')).trim()}));message('ETH collection sent: '+tx)})};
$('#batch').onclick=()=>withBusy(async()=>{const r=await bridge.call('make_batch');message(r.text);page='batches';before=null;newer=[];$('#title').textContent=lists[page].title});
// ---- the plugin says when something changed: nothing here asks on a timer
bridge.on('state_changed',()=>{void readSummary()});bridge.on('synced',({block})=>{if(summary){summary.block=block;drawSummary()}});
bridge.on('stale',()=>{void readSummary()});bridge.on('activity_changed',()=>{show();void drawHeld()});bridge.on('notice',({text})=>message(text));
bridge.onState(drawState);bridge.onSession(()=>{summary=null;before=null;newer=[];void readSummary().then(show)});
restore();const wallet=document.createElement('a');wallet.href=walletUrl();wallet.textContent='Open your token wallet';$('#wallet').append(wallet);
readSummary().then(()=>{show();return ethereumBalance()}).catch(e=>message(e.message));
