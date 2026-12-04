import html, os
E=html.escape
ORG={"app":("App's host","tokens.net"),"sup":("Supervisor","supervisor.net"),"vault":("Vault","vault.net"),"ext":("Sign-in provider","github.com"),"popup":("Supervisor, in a popup","supervisor.net"),"node":("Node's sign-up service","x-signup.net"),"pnode":("Sign-up service, in the window","x-signup.net"),"pext":("Provider, in the window","github.com"),"pvault":("Vault, in the window","vault.net")}
def screen(lines):
    out=[]
    for l in lines:
        if l.startswith("["): out.append(f'<div class="btn">{E(l.strip("[]"))}</div>')
        elif l.startswith("_"): out.append(f'<div class="field">{E(l[1:])}</div>')
        elif l.startswith("#"): out.append(f'<div class="h">{E(l[1:])}</div>')
        elif l.startswith("~"): out.append(f'<div class="spin">{E(l[1:])}</div>')
        else: out.append(f'<div class="t">{E(l)}</div>')
    return "".join(out)
def card(n,org,title,lines,does,state,load=True,note=None,act=None):
    o=ORG[org]
    chips="".join(f'<li class="{c}"><b>{E(w)}</b> {E(t)}</li>' for c,w,t in state)
    num=f'<span class="n">{n}</span>' if load else '<span class="n none">–</span>'
    kind = "dest" if act=="dest" else ("act" if act else "auto")
    if not load: kind="stay"
    tag={"act":"waits for you","auto":"passes by itself","dest":"where you were going","stay":"stays open"}[kind]
    return f'''<article class="card {org} {kind}"><header>{num}<span class="o">{E(o[0])}</span><span class="u">{E(o[1])}</span></header>
<div class="kind">{tag}</div><div class="title">{E(title)}</div><div class="screen">{screen(lines)}</div>
<div class="does">{does}</div><ul class="state">{chips}</ul>{f'<div class="note">{note}</div>' if note else ''}</article>'''
def flow(id,title,sub,loads,cards,after=None):
    return f'''<section class="flow" id="{id}"><div class="fh"><h2>{title}</h2><div class="loads">{loads}</div></div><p class="sub">{sub}</p>
<div class="row">{"<div class='arrow'>→</div>".join(cards)}</div>{f'<div class="after">{after}</div>' if after else ''}</section>'''
A="app";S="sup";V="vault";X="ext";P="popup";N="node";PN="pnode";PX="pext";PV="pvault"
# state chip classes: k=key material, s=session, r=record, t=in transit, x=nothing

start_app=lambda what: card(0,A,"The app's page",["#Tokens","Hold, send and receive tokens.","[Sign in]","[Create account]"],what,[("k","Tokens' partition:","one-time private key"),("t","Vault host slot (cookie):","one-time public key, for Tokens"),("x","Sessions:","none")],load=False)
signup=[
 start_app("Where the visitor starts. The vault's frame on this page has made a <b>one-time key pair</b> and left the public half in a slot on the vault's own host. From here on, nothing about keys appears in any address."),
 card(1,N,"Sign-up service: how",["#Create your account","[Continue with GitHub]","[Continue with Stripe]","Have an account? Log in"],"The node's own page. Each node decides what satisfies it that a new account is not spam, in as many steps as it likes.",[("x","Sessions:","none")],act=True),
 card(2,X,"Provider",["#Authorize Psinet?","[Authorize]"],"Whatever the service chose: an identity, a payment, an invite. A provider you have already authorised passes by itself.",[("x","Sessions:","none")],act=True),
 card(3,N,"Sign-up service: the name",["#Choose your username","_alice","[Create alice]"],"The name is chosen in the service's own flow.",[("s","Sign-up service:","its own ticket for this sign-up")],act=True),
 card(4,V,"Passkey (the vault's own page)",["#Your passkey is ready","~Creating alice…","Your keys were made on this device and never leave it. Save your backup file from Account.","Add a recovery partner so a lost device is not a lost account."],"The passkey is made here and only here. The vault seals Tokens' keys to the one-time key from its slot and signs alice's sign-in for Tokens. Then it <b>tells the node's sign-up service the public keys</b>, with the service's own ticket, and waits for the answer: created, or not. While the node confirms the account, the page says what keeps it safe.",[("k","Vault:","master secret, active key"),("r","On chain:","alice, with her public keys (signed by the node)"),("t","Vault host slot (cookie):","sealed keys and a signed sign-in, for Tokens")],act=True),
 card(5,A,"The app",["#Tokens","~Finishing sign-in…","alice · 100.0000 PSI"],"As the page starts, the vault's frame collects what waits for it, <b>once</b>: it opens the sealed keys with the private half it kept, and hands the signed sign-in to the supervisor's frame, which exchanges it for a session and has the node set Tokens' session cookie. The page is told alice is signed in.",[("s","Tokens' host:","session = alice (HttpOnly cookie)"),("k","Tokens' partition:","active key, Tokens' own sub-master key"),("r","Supervisor (cookie):","this browser knows alice")],act="dest"),
]
signup_popup=[
 card(0,A,"The app (stays open)",["#Tokens","Hold, send and receive tokens.","[Sign in]","[Create account]"],"The click opens <b>one</b> small window. The app's page is not touched again until the end.",[("k","Tokens' partition:","one-time private key"),("t","Vault host slot (cookie):","one-time public key, for Tokens")],load=False),
 card(1,PN,"Sign-up service: how",["#Create your account","[Continue with GitHub]","[Continue with Stripe]","Have an account? Log in"],"The same page as in the tab, in the window.",[("x","Sessions:","none")],act=True),
 card(2,PX,"Provider",["#Authorize Psinet?","[Authorize]"],"The provider is reached by <b>going to its page in this same window</b> and coming back, not by a window of its own. There is never a second window.",[("x","Sessions:","none")],act=True),
 card(3,PN,"Sign-up service: the name",["#Choose your username","_alice","[Create alice]"],"",[("s","Sign-up service:","its own ticket for this sign-up")],act=True),
 card(4,PV,"Passkey (the vault's own page)",["#Your passkey is ready","~Creating alice…","Your keys were made on this device and never leave it."],"Exactly as in the tab. When the account is confirmed, the window closes itself.",[("k","Vault:","master secret, active key"),("t","Vault host slot (cookie):","sealed keys and a signed sign-in, for Tokens")],act=True),
 card(0,A,"The app (never reloaded)",["#Tokens","alice · 100.0000 PSI","[Send]","[Receive]"],"The page sees the window close and has its frames collect what is waiting, as they would when a page starts. Nothing had to travel back through the window, so it does not matter what a provider's page did to the link between the two.",[("s","Tokens' host:","session = alice"),("k","Tokens' partition:","active key, Tokens' own sub-master key")],load=False),
]
first=[
 card(0,A,"The app's page",["#Exchange","Swap any token.","[Sign in]"],"The vault's frame here has left a one-time public key in the vault host's slot, as every app's page does.",[("k","Exchange's partition:","one-time private key"),("t","Vault host slot (cookie):","one-time public key, for Exchange")],load=False),
 card(1,S,"Supervisor",["~Welcome back, alice"],"The supervisor knows alice. Whether Exchange may use her keys is the vault's to say.",[("s","Supervisor:","alice's session")],act=False),
 card(2,V,"The vault's approval page",["#Let Exchange use alice?","Pages of Exchange will be able to sign as alice on this device.","[Not now]","[Let Exchange use alice]"],"Asked <b>once per publisher</b>, on a page no app can frame, script or cover. Exchange's keys are then sealed to its one-time key and left in the slot.",[("k","Vault:","master secret (never leaves)"),("t","Vault host slot (cookie):","sealed keys, for Exchange")],act=True),
 card(3,S,"Supervisor: hand-over",["~Opening Exchange…"],"Sets Exchange's session and replaces itself with the app.",[("s","Exchange's host:","session = alice")],act=False),
 card(4,A,"The app",["#Exchange","alice","[Swap]"],"The vault's frame takes the sealed keys once and keeps them.",[("s","Exchange's host:","session = alice"),("k","Exchange's partition:","active key, Exchange's sub-master key")],act="dest"),
]
back=[
 card(0,A,"The app's page",["#Tokens","[Sign in]"],"The session ran out; the keys kept under Tokens' pages still stand. Nothing has to be fetched, so the vault is not visited.",[("k","Tokens' partition:","alice's keys, from before")],load=False),
 card(1,S,"Supervisor: hand-over",["~Welcome back, alice"],"alice's own key <b>signs a statement</b>: this app, this account, this moment. The session is set and the page replaces itself with the app.",[("s","Tokens' host:","session = alice"),("t","Vault host slot (cookie):","signed statement")],act=False),
 card(2,A,"The app",["#Tokens","alice"],"The vault's frame checks the statement against the key it already holds, and marks alice as the account in use.",[("s","Tokens' host:","session = alice")],act="dest"),
]
switch=[
 card(0,A,"The app (stays open)",["#Tokens","alice ▾","Switch to bob"],"The click opens a small window <b>in the same instant</b>. Everything the round needs was fetched before the click.",[("s","Tokens' host:","session = alice")],load=False),
 card(1,P,"Switch page, in its own window",["#Switch account on Tokens?","You are signed in as alice","Switch to bob","☐ Don't ask again for Tokens","[Stay as alice]","[Switch to bob]"],"The window learns <b>which page opened it</b> from the browser and acts for that app only. The press is in a window the app cannot script or cover. With the box ticked for this app, it says “Switching to bob…” and goes on by itself.",[("s","Tokens' host:","session = alice → bob")],act=True),
 card(0,A,"The app (never reloaded)",["#Tokens","bob ▾"],"The page is told the account changed and redraws. Its data, its frames and its plugins were never unloaded.",[("s","Tokens' host:","session = bob"),("k","Tokens' partition:","bob in use")],load=False),
]
switch_fallback=[
 card(1,S,"Switch page",["#Switch account on Tokens?","You are signed in as alice","Switch to bob","[Stay as alice]","[Switch to bob]"],"The same page, in the same tab, when a browser will not open a window.",[("s","Tokens' host:","session = alice → bob")],act=True),
 card(2,A,"The app, loaded again",["#Tokens","bob"],"Everything the page had is fetched again.",[("s","Tokens' host:","session = bob")],act="dest"),
]
CSS='''
:root{--bg:#f6f7f9;--fg:#14171c;--mut:#5b6472;--card:#fff;--line:#d9dee6;--app:#2563eb;--sup:#7c3aed;--vault:#b45309;--ext:#475569;--node:#0f766e;--k:#b45309;--s:#15803d;--r:#7c3aed;--t:#be123c;--x:#64748b}
@media(prefers-color-scheme:dark){:root{--bg:#0f1216;--fg:#e8ebf0;--mut:#9aa4b2;--card:#171b21;--line:#2a313b;--app:#60a5fa;--sup:#a78bfa;--vault:#f59e0b;--ext:#94a3b8;--node:#2dd4bf;--k:#f59e0b;--s:#4ade80;--r:#a78bfa;--t:#fb7185;--x:#94a3b8}}
*{box-sizing:border-box}body{margin:0;background:var(--bg);color:var(--fg);font:15px/1.45 -apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,sans-serif}
main{max-width:1500px;margin:0 auto;padding:32px 28px 80px}h1{font-size:28px;margin:0 0 6px}h2{font-size:20px;margin:0}h3{font-size:16px;margin:0 0 8px}
.lede{color:var(--mut);max-width:900px;margin:0 0 28px}
.legend{display:flex;flex-wrap:wrap;gap:8px 18px;margin:0 0 30px;color:var(--mut);font-size:13px}.legend span{display:inline-flex;align-items:center;gap:6px}.sw{width:12px;height:12px;border-radius:3px;display:inline-block}
.model{display:grid;grid-template-columns:repeat(3,1fr);gap:16px;margin:0 0 14px}.model>div{background:var(--card);border:1px solid var(--line);border-top:4px solid;border-radius:10px;padding:14px 16px}.model ul{margin:8px 0 0;padding-left:18px}.model li{margin:3px 0}
.two{display:grid;grid-template-columns:1fr 1fr;gap:16px;margin:0 0 36px}.two>div{background:var(--card);border:1px solid var(--line);border-radius:10px;padding:14px 16px}
.nest{border:2px solid var(--app);border-radius:8px;padding:8px;margin-top:10px;font-size:13px}.nest .f{border:2px solid var(--sup);border-radius:6px;padding:8px;margin-top:8px}.nest .f .f{border-color:var(--vault)}.nest b{font-weight:600}
.kind{font-size:11px;font-weight:700;text-transform:uppercase;letter-spacing:.05em;color:var(--mut)}.card.act .kind{color:var(--fg)}.card.act{outline:2px solid var(--fg);outline-offset:-1px}.card.auto{opacity:.82}.card.auto .screen{min-height:70px}.card.dest .kind{color:var(--s)}
.flow{margin:0 0 44px}.fh{display:flex;align-items:baseline;gap:14px;flex-wrap:wrap}.loads{font-weight:700;font-size:14px;background:var(--fg);color:var(--bg);border-radius:999px;padding:3px 12px}
.sub{color:var(--mut);margin:6px 0 14px;max-width:1000px}
.row{display:flex;flex-wrap:wrap;gap:10px 6px;padding-bottom:10px;align-items:stretch}.arrow{align-self:center;color:var(--mut);font-size:20px;flex:0 0 auto}
.card{flex:0 0 232px;background:var(--card);border:1px solid var(--line);border-top:5px solid var(--c);border-radius:10px;padding:10px 12px;display:flex;flex-direction:column;gap:8px}
.card.app{--c:var(--app)}.card.sup,.card.popup{--c:var(--sup)}.card.vault{--c:var(--vault)}.card.node{--c:var(--node)}.card.ext{--c:var(--ext)}.card.pnode{--c:var(--node)}.card.pext{--c:var(--ext)}.card.pvault{--c:var(--vault)}.card.pnode,.card.pext,.card.pvault{border-style:dashed;box-shadow:0 0 0 3px color-mix(in srgb,var(--c) 28%,transparent)}
.card.popup{box-shadow:0 0 0 3px color-mix(in srgb,var(--sup) 30%,transparent);border-style:dashed}
.card header{display:flex;align-items:center;gap:8px;font-size:12px}.n{background:var(--c);color:#fff;border-radius:999px;min-width:22px;height:22px;display:inline-flex;align-items:center;justify-content:center;font-weight:700}.n.none{background:transparent;color:var(--mut);border:1px dashed var(--line)}
.o{font-weight:700;color:var(--c)}.u{color:var(--mut);margin-left:auto;font-family:ui-monospace,Menlo,monospace;font-size:11px}
.title{font-weight:600}.screen{border:1px solid var(--line);border-radius:8px;padding:10px;min-height:128px;background:color-mix(in srgb,var(--c) 5%,var(--card));display:flex;flex-direction:column;gap:6px;font-size:12.5px}
.screen .h{font-weight:700;font-size:13.5px}.screen .btn{border:1px solid var(--c);color:var(--c);border-radius:6px;padding:3px 8px;text-align:center;font-weight:600}.screen .field{border:1px solid var(--line);border-radius:6px;padding:3px 8px;color:var(--mut);background:var(--card)}.screen .spin{color:var(--mut);font-style:italic;margin:auto 0}
.does{font-size:12.5px;color:var(--fg)}.state{list-style:none;margin:auto 0 0;padding:8px 0 0;border-top:1px dashed var(--line);font-size:11.5px;display:flex;flex-direction:column;gap:3px}.state li{padding-left:10px;border-left:3px solid var(--cc);color:var(--mut)}.state b{color:var(--cc);font-weight:600}
.k{--cc:var(--k)}.s{--cc:var(--s)}.r{--cc:var(--r)}.t{--cc:var(--t)}.x{--cc:var(--x)}
.after{background:var(--card);border:1px solid var(--line);border-left:4px solid var(--fg);border-radius:8px;padding:10px 14px;margin-top:6px;max-width:1100px;font-size:14px}
table{border-collapse:collapse;width:100%;max-width:1100px;background:var(--card);border:1px solid var(--line);border-radius:10px;overflow:hidden;margin:10px 0 36px}th,td{text-align:left;padding:8px 12px;border-bottom:1px solid var(--line);vertical-align:top}th{font-size:12px;text-transform:uppercase;letter-spacing:.04em;color:var(--mut)}tr:last-child td{border-bottom:0}td.num{font-weight:700;white-space:nowrap}
.status{font-size:12px;border:1px solid var(--line);border-radius:999px;padding:1px 8px;color:var(--mut);margin-left:8px;font-weight:500}
'''

doc=f"""<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>How signing in works</title><style>{CSS}</style><main>
<h1>How signing in works</h1>
<p class="lede">What a visitor sees when they sign up, sign in, or switch accounts, which part of the network shows each page, and what each window holds afterwards. Read it left to right: one numbered card is one page load. If you are building an app, the last section is the part you need; the rest explains why it is shaped this way.</p>
<div class="legend"><span><i class="sw" style="background:var(--app)"></i>an app's own host</span><span><i class="sw" style="background:var(--node)"></i>the node's sign-up service</span><span><i class="sw" style="background:var(--sup)"></i>the supervisor</span><span><i class="sw" style="background:var(--vault)"></i>the vault</span><span><i class="sw" style="background:var(--ext)"></i>an outside provider</span>
<span><i class="sw" style="background:var(--k)"></i>key material</span><span><i class="sw" style="background:var(--s)"></i>session</span><span><i class="sw" style="background:var(--r)"></i>record</span><span><i class="sw" style="background:var(--t)"></i>waiting to be collected</span></div>

<h2>Who holds what</h2><p class="sub">Each app is served at its own host name (<code>tokens.net</code>, <code>exchange.net</code>). An app's script is treated as untrusted: it never sees a private key, a session token or a passkey. Three other places each hold one thing, and no two of them hold the same thing.</p>
<div class="model">
<div style="border-top-color:var(--app)"><h3 style="color:var(--app)">An app's host</h3>Untrusted code.<ul><li>Draws the interface and asks for things to be done.</li><li>Its session is a cookie the node sets, which script cannot read.</li><li>May never set a session, hold a token or see a key.</li></ul></div>
<div style="border-top-color:var(--sup)"><h3 style="color:var(--sup)">The supervisor</h3>Knows who you are.<ul><li>Which accounts this browser knows, and which one each app is using.</li><li>Runs every app's plugin and decides what may be signed, for the account the page was showing.</li><li>Holds no keys.</li></ul></div>
<div style="border-top-color:var(--vault)"><h3 style="color:var(--vault)">The vault</h3>Holds the keys.<ul><li>Your passkey works on this host only.</li><li>Your master secret never leaves it.</li><li>Each app gets a key of its own, derived one way from the master. Tokens' key reveals nothing about Exchange's.</li></ul></div></div>
<p class="sub">A fourth place takes part only when an account is made: <b>the node's sign-up service</b>. It decides how a newcomer shows they are not spam (an identity from a provider, a payment, an invite) and has the node create the account. It never sees a key.</p>

<h2>Why the browser visits several pages</h2><p class="sub">An app's page holds the supervisor in a frame, and the supervisor holds the vault in a frame. Browsers differ in what a framed page may remember, and the design works for the strictest of them.</p>
<div class="two">
<div><h3>Some browsers: a framed page sees its own storage</h3>The vault's frame inside any app's page reads the vault's one store.<div class="nest">tokens.net page<div class="f">supervisor frame<div class="f">vault frame · <b>sees the vault's own storage</b></div></div></div></div>
<div><h3>Safari: a framed page gets separate storage under each site</h3>The vault's frame under Tokens has an empty store of its own. It cannot see what the vault's own page wrote, nor what its frame under Exchange has. Only cookies are shared. <b>So an app's keys are delivered to that app's corner of the vault</b>: sealed on the vault's own page to a one-time key that only that corner holds, and left in a cookie slot on the vault's host for it to collect.<div class="nest">tokens.net page<div class="f">supervisor frame · <b>its own partition</b><div class="f">vault frame · <b>its own partition: starts empty</b></div></div></div></div></div>
<p class="sub">The same steps are taken in every browser, so there is one flow to understand. A page marked <b>waits for you</b> is doing something only you can do. A page marked <b>passes by itself</b> moves something between two places that may not talk to each other directly.</p>

{flow("signup","Signing up","A browser that knows nothing arrives at an app and makes an account.","4 pages between the app and the app: 3 wait for you, and the provider asks only the first time",signup,"No page of the supervisor is visited: its frame inside the app finishes the sign-in. The vault does not know what a sign-up is: its rule is only that the page which sent the visitor may name one address on its own host to be told the public keys, and that the vault waits for a yes or a no before going on. Only public keys and the service's own ticket cross; the answer is treated as data. Because the vault hears the answer, a sign-up that fails leaves nothing waiting to be collected. The one-time key and the sealed keys never appear in an address and never pass through the sign-up service: they wait in slots on the vault's host, which no page can write.")}
{flow("signup-popup","Signing up in a small window","The same four pages, shown in one window beside the app. Used when the app asks for it and the browser allows a window; otherwise the flow above runs in the tab.","0 loads of the app · 4 pages in one window",signup_popup,"The difference from the flow above is where the pages appear and how it ends. In the tab, the app is unloaded and loaded again. In the window, the app keeps everything it had: its data, its frames and its plugins.")}
{flow("first","Opening another app for the first time","Already signed in on this browser. This is the one moment the vault asks: an app is about to receive an account's keys on this device.","4 page loads: 1 waits for you, 2 pass by themselves, then the app",first,"Trust is given to a <b>publisher</b>, not to one app. Once you have let one of a publisher's apps use an account, its other apps open without the question.")}
{flow("back","Coming back to an app","The app already holds your keys on this device; only its session ran out.","2 page loads: none waits for you",back,"Why a signature and not just a message: what passes between the supervisor and the app's corner of the vault can be seen and replayed by the app's own page. A statement signed by the account's key, for this app and this moment, can be delivered or withheld by that page but never altered, reused or pointed at another account.")}
{flow("switch","Switching accounts","From the app's own menu, to another account you have used with this app.","0 loads of the app · 1 small window",switch,"Each app has its own “don't ask again”. The list of apps that switch without asking is shown where you manage your accounts, each with its own switch.")}
{flow("switch-fallback","Switching accounts when a window cannot open","Some browsers inside other apps refuse to open a window. The same page is then shown in the tab.","2 page loads",switch_fallback)}

<h2>Page loads at a glance</h2>
<table><tr><th>What you do</th><th>Page loads</th><th>Pages that wait for you</th></tr>
<tr><td>Sign up</td><td class="num">4, then the app</td><td>3: how, your name, your passkey. The provider asks only the first time you use it.</td></tr>
<tr><td>Sign up in a small window</td><td class="num">0, and 4 in the window</td><td>the same 3</td></tr>
<tr><td>Open another app for the first time</td><td class="num">4</td><td>1: the vault's question, once per publisher</td></tr>
<tr><td>Come back to an app</td><td class="num">2</td><td>none</td></tr>
<tr><td>Switch accounts</td><td class="num">0, and a small window</td><td>1, or none for an app you told not to ask</td></tr>
<tr><td>Open an app you are signed in to</td><td class="num">1</td><td>none</td></tr></table>

<h2>What each guarantee rests on</h2>
<table><tr><th>Guarantee</th><th>Where it is enforced</th></tr>
<tr><td>An app's script never sees a private key.</td><td>Keys exist only in the vault's storage. A page receives signatures and public keys, through two frames it cannot read.</td></tr>
<tr><td>An app's script never sees or sets a session.</td><td>The session cookie is unreadable by script and is set by the node, which accepts it only from the supervisor. The browser itself states where a request came from; a page cannot forge that.</td></tr>
<tr><td>Keys on their way to an app cannot be opened by the app's page, the node, or the sign-up service.</td><td>They are sealed to a one-time key whose private half never leaves that app's corner of the vault, and they wait in a slot only the vault's host reads, collected once.</td></tr>
<tr><td>A session exists only for an account whose key was used.</td><td>The sign-in that becomes a session is signed by the account&#39;s own key on the vault&#39;s page, for one app, and expires within minutes if it is not collected.</td></tr>
<tr><td>A page cannot hand the vault a key of its own to seal to.</td><td>The vault takes the one-time public key only from the slot its own frame filled.</td></tr>
<tr><td>The vault tells another host nothing secret.</td><td>The one address it ever contacts besides its own is named by the page that sent the visitor, on that page&#39;s own host within this network, and is sent public keys only.</td></tr>
<tr><td>An app can use only its own keys.</td><td>Each app's corner of the vault is given that app's derived key, never the master secret.</td></tr>
<tr><td>Nothing is signed for an account the page was not showing.</td><td>Every request names the account the view was drawn for; the supervisor refuses it if the app is no longer using that account.</td></tr>
<tr><td>Your passkey is asked for in one place only.</td><td>It is bound to the vault's host. No app and no other host can ask for it.</td></tr>
<tr><td>Approval cannot be faked by a framed or covered page.</td><td>The vault's approval page and the supervisor's switch page refuse to be framed; a press counts only on those pages.</td></tr></table>

<h2>If you are building an app</h2>
<p class="sub">You write none of this. Your page loads one small library that the node serves on every app's host, and calls it:</p>
<table><tr><th>You call</th><th>What happens</th></tr>
<tr><td><code>account.current</code>, <code>account.on("change", …)</code></td><td>Who is signed in to your app, and being told when that changes.</td></tr>
<tr><td><code>account.signIn()</code>, <code>account.signUp()</code></td><td>The rounds above. The visitor comes back to the page they left.</td></tr>
<tr><td><code>account.switchTo(name)</code></td><td>The small window. Your page stays as it is.</td></tr>
<tr><td><code>account.signOut()</code></td><td>Your app's session ends. Other apps are not affected.</td></tr>
<tr><td><code>account.call(service, method, args)</code></td><td>An action, sent as the account your page was showing, with the visitor's consent handled for you.</td></tr></table>
<p class="sub">You cannot take a shortcut around these pages, and you would not want to. Your app is never trusted with a key or a session, which is exactly why a visitor can try it without risk, and why you never have to store or protect one.</p>
</main>"""
out=os.path.join(os.path.dirname(os.path.abspath(__file__)),"sign-in-flows.html")
open(out,"w").write(doc); print(out, len(doc))
