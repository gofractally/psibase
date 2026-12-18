import html, os
E=html.escape
ORG={"app":("App's host","tokens.net"),"sup":("Supervisor","supervisor.net"),"vault":("Vault","vault.net"),"ext":("Sign-in provider","github.com"),"popup":("Supervisor, in a popup","supervisor.net"),"node":("Node's sign-up service","x-signup.net"),"pnode":("Sign-up service, in the window","x-signup.net"),"pext":("Provider, in the window","github.com"),"pvault":("Vault, in the window","vault.net"),"inv":("Invite app","invite.net"),"home":("Home","home.net")}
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
 start_app("Where the visitor starts, signed out. An app that is not public is not shown to them: the node answers its address with the app's entering page."),
 card(1,A,"The app's entering page",["~One moment…"],"A small page the node serves on the app's own host (<code>/common/enter</code>). It holds the vault's frame, which makes a <b>one-time key pair</b>, keeps the private half in its own corner, and leaves the public half in a slot on the vault's host.",[("k","Tokens' partition:","one-time private key"),("t","Vault host slot (cookie):","one-time public key, for Tokens"),("x","Sessions:","none")],act=False),
 card(2,S,"Supervisor: who are you?",["#Sign in","_your name","[Log in]","[Create an account]"],"The sign-in page. A browser that knows nobody is asked for a name, or offered a new account. It only sends the visitor on: the account is made on the next pages.",[("x","Sessions:","none")],act=True),
 card(3,N,"Sign-up service: how",["#Create an account","@signup invites you, with 100 psi as a welcome gift and 10 psi of fuel.","[Continue with GitHub]","Not now"],"The node's own page. <b>Every new account enters by an invite</b>: this node makes one, as an account its operator controls, for a visitor one of these ways vouches for, and the page says who invites and what the invite carries (the operator's setting, at the operator's cost). Pressing a way starts a <b>ticket</b> for this sign-up, which counts only in the browser it was issued to. A node that is not inviting says that accounts are by invitation.",[("s","Sign-up service (cookie, its host only):","the ticket's secret")],act=True),
 card(4,X,"Provider",["#Authorize Psinet?","[Authorize]"],"The provider says who the visitor is: one identity is given one account. A provider you have already authorised passes by itself. Its answer is taken only from the browser that began.",[("s","Sign-up service (cookie):","the ticket's secret")],act=True),
 card(5,N,"Sign-up service: your invitation",["#Your invitation","~Making your invitation…"],"The page makes the invite's <b>key</b> and the link's <b>secret</b> in the browser, and tells the service only the key's fingerprint and the key sealed under the secret. The service checks the operator's limits (so many a day, so many in all) and has the inviting account make a <b>gift invite</b> on chain. The page then goes to the invite's own address. The secret is never sent to the node: the node cannot use the invite it paid for.",[("s","Sign-up service:","its ticket, and which invite this identity was given"),("r","On chain:","a gift invite by the operator's account: fuel, gift, the sealed key"),("k","This tab (until it closes):","the invite's key and the link's secret")],act=False),
 card(6,"inv","The invite's own page",["#@signup has invited you to Psinet","Fuel to get started · 10 psi","Welcome gift · 100 psi","_alice","[Create passkey]"],"The page every invite has, whoever made it: <code>invite.net/i/&lt;id&gt;#&lt;secret&gt;</code>. It shows who invites and what the invite gives, and asks for the name. Pressing the button opens the vault's page in a window of its own. This page signs the one transaction that creates the account, with the invite's key; the invite pays for it.",[("k","This page:","the invite's signing key, opened with the secret in the address"),("x","Sent to any server:","nothing of the secret")],act=True),
 card(7,V,"Passkey (the vault's own page, in its own window)",["#Your passkey is ready","~Creating alice…","Your passkey is secured by your password manager or hardware key, so you never have to remember a password."],"The passkey is made here and only here. The vault makes the account's keys and <b>tells the window that opened it, the invite's page, the two public keys</b>; that page creates the account and says yes or no. Then the vault signs the account's first transaction, by which it accepts the token and takes its gift, and hands it to the invite's page to send. <b>The inviter is the new account's recovery partner</b>: the chain names the invite's maker, and nothing either page sends could name another.",[("k","Vault:","master secret, active key"),("r","On chain:","alice, with her public keys; her recovery partner is the inviter; fuel and the gift are hers"),("t","Vault host slots (cookies):","sealed keys and a signed sign-in, for Home; a guest login, for the supervisor")],act=True),
 card(8,"home","Home",["#Home","alice","Welcome"],"The vault's window goes on to Home as alice, where her inviter's welcome starts. The window with the invite's page says the account is made and can be closed. (The app the visitor set out from is not come back to by itself.)",[("s","Home's host:","session = alice")],act="dest"),
]
signup_popup=[
 card(0,A,"The app (stays open)",["#Tokens","Hold, send and receive tokens.","[Sign in]","[Create account]"],"The click opens <b>one</b> small window. The app's page is not touched again until the end.",[("k","Tokens' partition:","one-time private key"),("t","Vault host slot (cookie):","one-time public key, for Tokens")],load=False),
 card(1,PN,"Sign-up service: how",["#Create your account","[Continue with GitHub]","[Continue with Stripe]","Have an account? Log in"],"The same page as in the tab, in the window.",[("x","Sessions:","none")],act=True),
 card(2,PX,"Provider",["#Authorize Psinet?","[Authorize]"],"The provider is reached by <b>going to its page in this same window</b> and coming back, not by a window of its own. There is never a second window.",[("x","Sessions:","none")],act=True),
 card(3,PN,"Sign-up service: your invitation, and its page for the name",["#@signup has invited you","_alice","[Create passkey]"],"",[("s","Sign-up service:","its own ticket for this sign-up")],act=True),
 card(4,PV,"Passkey (the vault's own page)",["#Your passkey is ready","~Creating alice…","Your passkey is secured by your password manager or hardware key, so you never have to remember a password."],"Exactly as in the tab. When the account is confirmed, the window closes itself.",[("k","Vault:","master secret, active key"),("t","Vault host slot (cookie):","sealed keys and a signed sign-in, for Tokens")],act=True),
 card(0,A,"The app (never reloaded)",["#Tokens","alice · 100.0000 psi","[Send]","[Receive]"],"The page sees the window close and has its frames collect what is waiting, as they would when a page starts. Nothing had to travel back through the window, so it does not matter what a provider's page did to the link between the two.",[("s","Tokens' host:","session = alice"),("k","Tokens' partition:","active key, Tokens' own sub-master key")],load=False),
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

# =====================================================================
# SIGN-UP IN SAFARI: WHERE THE SUPERVISOR'S KEY IS MISSING
#
# Every box carries a mark of how it is known:
#   S  measured in the stand-in (Chromium with every framed origin's storage
#      kept apart per top-level origin; cookies shared), by the flow suite
#   R  measured in real Safari, with probe pages that hold no vault code
#   C  read from the code, not measured
#   I  inferred from the above
EVN={"S":"measured in the stand-in","R":"measured in real Safari (probe pages)","C":"from the code, not measured","I":"inferred"}
def ev(*marks): return "".join(f'<span class="ev ev{m}" title="{EVN[m]}">{m}</span>' for m in marks)
def fr(label,part,kind,inner=""):
    # kind: fp = first party (the top-level page's own storage); pt = partitioned under the top-level site
    return f'<div class="fr {kind}"><div class="fl">{label}</div><div class="fpn">{part}</div>{inner}</div>'
def col(n,org,host,path,params,frames,does,marks,cls=""):
    o=ORG[org]
    return f"""<article class="lc {org} {cls}"><header><span class="n">{n}</span><span class="o">{E(o[0])}</span>{ev(*marks)}</header>
<div class="addr"><b>{E(host)}</b>{E(path)}</div><div class="prm">{params}</div><div class="frames">{frames}</div><div class="does">{does}</div></article>"""
def strip(cols): return '<div class="strip">'+"".join(cols)+'</div>'

TOP=lambda site: f'top-level page · first party · site {site}'
PA="partition: vault.net under tokens.net"
PB="partition: vault.net under exchange.net"
PS="partition: vault.net under supervisor.net"
SA="partition: supervisor.net under tokens.net"
SB="partition: supervisor.net under exchange.net"

safari_cols=[
 col(1,A,"tokens.net","/common/enter","?path",
     fr("vault.net/enter.html",PA,"pt"),
     "The node answers a signed-out visit to Tokens with this page. The vault's frame makes a one-time key pair (<code>enter/begin</code>) and the page goes on to the sign-in page with the request (<code>enter</code>, <code>via=enter</code>).",["S","C"]),
 col(2,S,"supervisor.net","/sign-in.html","?app &path &enter &via",
     fr("vault.net/frame.html",PS+" · <b>the hub</b>","pt hub")+fr("supervisor.net/ (its own plugins)","same origin as the page: first party","fp"),
     "Nobody is known. The visitor presses <b>Create an account</b>; the page goes to the sign-up service. Nothing is made here, and nothing is written to the hub.",["S","C"]),
 col(3,N,"x-signup.net","/","?app &path","<div class='nofr'>no frames</div>",
     "<code>POST /begin</code> starts a ticket and sets the two cookies of this host. The page goes to the provider.",["S","C"]),
 col(4,X,"the provider","/authorize","…","<div class='nofr'>outside the network</div>",
     "Comes back by <code>x-signup.net/oauth/callback</code> (a redirect, not counted), which checks the round trip's cookie and clears it.",["S"]),
 col(5,N,"x-signup.net","/ready","?ticket","<div class='nofr'>no frames</div>",
     "The page makes the invite's key and the link's secret, asks <code>POST /invite</code> with the fingerprint and the sealed key, and goes to the invite's own address, <code>invite.net/i/&lt;id&gt;#&lt;secret&gt;</code>, where the name is chosen. <b>The steps from here on were worked out for the sign-up that ended on the vault's page with a ticket; with an invite the passkey is made in a window the invite's page opens, and the account lands in Home. What is kept where in that window has not been worked out again here.</b>",["S","C"]),
 col(6,V,"vault.net","/passkey.html","?do=invite &account &app &path &return","<div class='nofr'>no frames · the vault's own storage (first party)</div>",
     "The passkey is made. In this page's storage: the vault (V), the active key. Signed: alice's sign-in for the app she lands in, and a guest login. The window that opened this one (the invite's page) is told the public keys and creates the account. <b>Nothing is made for the hub.</b>",["S","C"]),
 col(7,A,"tokens.net","/common/enter","?path &arrived=1",
     fr("vault.net/enter.html",PA,"pt")+fr("supervisor.net/arrive.html",SA,"pt",fr("vault.net/frame.html",PA,"pt")),
     "<code>enter/collect</code>: the vault's frame takes the sealed keys and keeps the grant. <code>arrive/finish</code>: the supervisor's frame takes the two sign-ins, has the node set Tokens' session, exchanges the guest login, and notes the arrival in a cookie for the sign-in pages.",["S","C"]),
 col(8,A,"tokens.net","/","",
     fr("supervisor.net/ or /host.html",SA,"pt",fr("vault.net/frame.html",PA,"pt")),
     "Tokens, as alice. Signing is done by the vault's frame here with the grant it keeps.",["S","C"],"dest"),
]
safari_cols_b=[
 col(9,A,"exchange.net","/common/enter","?path",
     fr("vault.net/enter.html",PB,"pt"),
     "The first visit to another app, signed in on this browser. The vault's frame under Exchange makes its own one-time key pair.",["S","C"]),
 col(10,S,"supervisor.net","/sign-in.html","?app &path &enter &via",
     fr("vault.net/frame.html",PS+" · <b>the hub: EMPTY</b>","pt hub empty")+fr("supervisor.net/ (its own plugins)","first party","fp"),
     "The page takes the arrival cookie into its own records and, if the guest login in it is still good (two minutes from sign-up), exchanges it. It then signs alice in to Exchange: the signature is asked of the hub, which answers <b>no key</b>. The page loads itself once more to send the visitor to their passkey (<code>relogin</code>; counted in some runs as a load of its own).",["S","C"],"gap"),
 col(11,V,"vault.net","/passkey.html","?do=get &credential &account &to &return","<div class='nofr'>no frames · first party</div>",
     "<b>THE PASSKEY IS ASKED FOR.</b> What it unlocks (the root) is held here for ten minutes and sealed to the hub's one-time key; the sealed key waits in a slot, the sealed root goes back in the address fragment.",["S","C"],"gap"),
 col(12,S,"supervisor.net","/sign-in.html","?… &pk &pk_state #pkg",
     fr("vault.net/frame.html",PS+" · the hub: now holds alice's active key","pt hub")+fr("supervisor.net/","first party","fp"),
     "The hub opens the root, derives alice's active key and keeps it (<code>pk/adopt</code>). The sign-in for Exchange is signed; the node sets Exchange's session. The app's pages still need their keys: on to the vault's own page.",["S","C"]),
 col(13,V,"vault.net","/grant.html","?account &app &enter &pk &owner &active &return","<div class='nofr'>no frames · first party</div>",
     "The vault's own storage holds V and the active key from the sign-up, usable with <b>no passkey</b>. The page asks <i>Let Exchange use alice?</i> unless the visitor chose alice for Exchange on the sign-in page a moment ago, then seals Exchange's grant to Exchange's one-time key.",["S","C"]),
 col(14,S,"supervisor.net","/sign-in.html","?… &vg=1 #vg",
     fr("vault.net/frame.html",PS,"pt hub"),
     "Posts the last step to Exchange's entering page, with the sealed grant in the address fragment.",["S","C"]),
 col(15,A,"exchange.net","/common/enter","POST · #grant",
     fr("vault.net/enter.html",PB,"pt"),
     "<code>enter/finish</code>: the frame opens the grant with its one-time private key and the sealed key from the slot, and keeps it.",["S","C"]),
 col(16,A,"exchange.net","/","",
     fr("supervisor.net/ or /host.html",SB,"pt",fr("vault.net/frame.html",PB,"pt")),
     "Exchange, as alice.",["S","C"],"dest"),
]

# ---- the state after each load. Columns 1..16 as above. A cell: (kind, text); kind W writes, R reads, T takes (reads and clears), H holds, E empty where it matters.
NL=16
def row(place,what,marks,cells,cls=""):
    tds="".join((lambda c: f'<td class="c{c[0]}">{c[1]}</td>' if c else '<td></td>')(cells.get(i)) for i in range(1,NL+1))
    return f'<tr class="{cls}"><th><div class="pl">{place} {ev(*marks)}</div><div class="pw">{what}</div></th>{tds}</tr>'
def group(title): return f'<tr class="grp"><th colspan="{NL+1}">{title}</th></tr>'
W=lambda t:("W",t); Rd=lambda t:("R",t); Tk=lambda t:("T",t); H=lambda t:("H",t); Em=lambda t:("E",t)
matrix_rows=[
 group("Cookies an app's host carries"),
 row("tokens.net · <code>__Host-SESSION</code>","HttpOnly, SameSite=Strict, 30 days. Set by the node, on a request from the supervisor's origin only. No script reads it.",["C"],{7:W("alice's session for Tokens (set for the supervisor's arriving frame)"),8:H("alice")}),
 row("exchange.net · <code>__Host-SESSION</code>","the same, for Exchange",["C"],{12:W("alice's session for Exchange (set for the sign-in page's plugins)"),16:H("alice")}),
 row("net (every host) · <code>__Secure-VISITOR</code>","HttpOnly, SameSite=Lax, Domain = the network's root. The guest's token: whom usage is counted under. Never an account's.",["C"],{7:W("the guest's token"),15:W("the guest's token, again")}),
 group("Cookies on the vault's host (vault.net). All HttpOnly, SameSite=Strict, put and taken only by requests from the vault's own origin; the sum of all <code>__Host-TRANSIT-*</code> values is at most 4096 characters"),
 row("<code>__Host-TRANSIT-otk-tokens</code>","the one-time PUBLIC key of the vault's frame under Tokens. At most 256 characters, 30 minutes; may be read without taking.",["C"],{1:W("one-time public key"),6:Tk("read, then taken once the account exists")}),
 row("<code>__Host-TRANSIT-keys-tokens</code>","the sealed grant and its sealed one-time key. At most 1024, 10 minutes, one take.",["C"],{6:W("sealed keys for Tokens"),7:Tk("taken by the frame under Tokens")}),
 row("<code>__Host-TRANSIT-login-tokens</code>","alice's signed sign-in for Tokens (a signed transaction, good for minutes). At most 1024, 5 minutes, one take.",["C"],{6:W("signed sign-in"),7:Tk("taken; exchanged for the session")}),
 row("<code>__Host-TRANSIT-login-supervisor</code>","the guest login: the passkey's guest public key, an end time, one signature, the passkey's id. 5 minutes, one take. The login itself is good for 110 seconds.",["C"],{6:W("guest login"),7:Tk("taken; exchanged for the guest's session")}),
 row("<code>__Host-TRANSIT-otk-exchange</code>","as for Tokens",["C"],{9:W("one-time public key (this route carries the request in the address; the slot runs out by itself)")}),
 row("<code>__Host-TRANSIT-chosen</code>","a note: this account was chosen for this app. 2 minutes, one take. Not secret.",["C"],{6:W("alice, for Tokens (nobody takes it on this route)"),12:W("alice, for Exchange, if the visitor pressed"),13:Tk("taken before anything is granted")}),
 row("<code>__Host-TRANSIT-intent-…</code>","a note of the very address the passkey page is being sent, one per visit. 2 minutes, one take. Not secret.",["C"],{10:W("left by the hub"),11:Tk("taken by the passkey page")}),
 row("<code>__Host-TRANSIT-pk</code>","the sealed one-time key for what the passkey unlocked, on its way to the hub. 2 minutes, one take.",["C"],{11:W("sealed key"),12:Tk("taken by the hub")}),
 row("<code>__Host-TRANSIT-key</code>","the sealed one-time key of a grant made on <code>grant.html</code>. 2 minutes, one take.",["C"],{13:W("sealed key of Exchange's grant"),15:Tk("taken by the frame under Exchange")}),
 row("<code>__Host-VE-alice</code>","the account's epoch (a number). Script-readable, 400 days. Raised on sign-out, lock or key destruction; a kept key or grant with an older number is dropped. Not secret.",["C"],{6:W("1"),7:Rd("read"),13:Rd("read"),15:Rd("read")}),
 group("Cookies on the sign-up service's host (x-signup.net). HttpOnly, SameSite=Lax"),
 row("<code>__Host-SIGNUP-&lt;state&gt;</code>","a random secret for the provider's round trip; its hash is in the service's row. 10 minutes.",["C"],{3:W("set by /begin"),5:Tk("checked and cleared at the callback, before this page")}),
 row("<code>__Host-SIGNUP-T-&lt;ticket&gt;</code>","the ticket's secret: what binds the ticket to this browser. As long as the ticket (up to an hour, extended at each step).",["C"],{3:W("set by /begin"),5:Rd("checked, with the request for the invite")}),
 group("Cookies on the supervisor's host (supervisor.net). Written by the supervisor's own script, so script-readable; SameSite=Strict"),
 row("<code>__Host-ARRIVED</code>","accounts that arrived without passing the sign-in pages: account, app, passkey id, and the guest login unexchanged. Never a token. 5 minutes.",["C"],{7:W("alice, for Tokens (written only where the frame's storage is kept apart)"),10:Tk("taken into the sign-in pages' records, if it is still there")}),
 row("<code>__Host-SIGNED</code>","the value 1: this browser knows an account. 400 days. Lets a frame tell that its storage is kept apart.",["C"],{7:W("1"),8:Rd("read"),16:Rd("read")}),
 row("<code>__Host-ASKED</code>, <code>__Host-LEFT</code>","an app's own page asked for a switch (1 minute); apps the visitor logged out of (30 days). Not written in these two rounds.",["C"],{}),
 row("<code>__Host-HOSTDB-KEY</code> (WebKit only)","the 32-byte key the supervisor's sealed records are kept under, where IndexedDB cannot be relied on. Script-readable, 400 days. The stand-in does not use it.",["C"],{}),
 group("The vault's storage (IndexedDB of vault.net), one store per partition in Safari. In a browser that shares storage these four rows are ONE store"),
 row("vault.net as its own page (first party)","<b>V</b>, the vault's 32 random bytes: kept twice, wrapped under a key made from the passkey's root, and under a non-extractable key in the same record (so vault code here gets V with no passkey, with no end in time, until a lock). <b>alice's active key</b>: under its own non-extractable key; this store signs with it, and reads it out to make a grant, with no passkey. Each app's partition secret (32 plain bytes). What a passkey unlocked (the root), for ten minutes, under a non-extractable key.",["C"],{6:W("V (both forms); the active key; Tokens' partition secret"),11:W("the root, for ten minutes"),13:Rd("V and the active key, no passkey; writes Exchange's partition secret")},"full"),
 row("vault.net under tokens.net","the one-time private key (P-256, non-extractable), until its grant arrives. Then the <b>grant</b>: alice's active key, Tokens' own secret and settings key, a partition secret, sealed under a non-extractable key. Never V.",["C"],{1:W("one-time private key"),7:W("the grant for (alice, Tokens); the one-time key is deleted"),8:Rd("signs with the grant's key")}),
 row("vault.net under exchange.net","as under Tokens, for Exchange",["C"],{9:W("one-time private key"),15:W("the grant for (alice, Exchange)"),16:Rd("signs")}),
 row("vault.net under supervisor.net: THE HUB","the store of the vault's frame inside the supervisor's own pages. What the sign-in page's signatures are made with: alice's <b>active key</b>, under a non-extractable key. Never V, and no vault record.",["S","C"],{2:Em("empty"),6:Em("EMPTY: the sign-up wrote nothing here"),7:Em("empty"),8:Em("empty"),10:Em("EMPTY: asked to sign, answers “no key”; makes a one-time key for the hop"),12:W("the root (ten minutes) and alice's active key"),13:H("active key"),14:H("active key"),16:H("active key")},"hubrow"),
 group("The supervisor's storage (localStorage and IndexedDB of supervisor.net), one per partition in Safari"),
 row("supervisor.net as its own page (the sign-in pages)","the accounts this browser knows and which one each app uses; the guest's session (a token that names no account); which apps switch without asking; the sealed records of who each app is entered as and each app's token. In this tab only, for seconds: what the page was doing when it left for the vault, and the session it is about to hand over.",["C"],{2:Em("knows nobody"),10:W("alice, from the arrival cookie; the guest's session if the guest login was still good, else none (the page then asks for a name, and the passkey)"),12:W("Exchange is entered as alice; alice's token for Exchange"),14:Rd("the session to hand over")}),
 row("supervisor.net under tokens.net","the guest's session; who Tokens is entered as and alice's token for Tokens, sealed. Taken up from the vault's frame beside it (which names only accounts whose grant it holds).",["C"],{7:W("the guest's session; Tokens is entered as alice"),8:Rd("read")}),
 row("supervisor.net under exchange.net","as under Tokens",["C"],{16:W("Exchange is entered as alice")}),
 group("The passkey, and what is made from it. None of this is stored except where a row above says so"),
 row("the passkey (in the device's passkey manager, for vault.net only)","Each use gives 32 bytes. From them, on a page or frame of the vault, in memory: the <b>root</b>; from the root the <b>guest key</b>, each account's <b>owner key</b> and, from that, its <b>active key</b>, and the key that wraps <b>V</b>. The same passkey gives the same bytes in every partition.",["C"],{6:W("made; used once"),11:Rd("USED: the one prompt this section is about")}),
]
def matrix():
    head="".join(f'<th class="mh">{i}</th>' for i in range(1,NL+1))
    return f'<div class="mwrap"><table class="matrix"><tr><th class="mh0">where · what is kept, and in what form</th>{head}</tr>'+"".join(matrix_rows)+'</table></div>'

def mini(n,org,title,text,cls=""):
    o=ORG[org]
    return f'<div class="mini {org} {cls}"><div class="mn"><span class="n">{n}</span> <span class="o">{E(o[0])}</span></div><div class="mt">{title}</div><div class="mx">{text}</div></div>'
def way(letter,title,loads,marks,minis,notes):
    return f'<div class="way"><div class="wh"><span class="wl">{letter}</span><h3>{title}</h3><span class="loads">{loads}</span>{ev(*marks)}</div><div class="minis">{"<div class=arrow>→</div>".join(minis)}</div><div class="wn">{notes}</div></div>'
blank=lambda n: f'<div class="mini blank"><div class="mn"><span class="n none">{n}</span></div><div class="mt">&nbsp;</div><div class="mx">&nbsp;<br>&nbsp;<br>&nbsp;</div></div>'

ways="".join([
 way("a","One passkey prompt per browser, at the first use of the sign-in page (today)","8 loads · 1 passkey prompt",["S","C"],[
  mini(9,A,"Exchange's entering page","one-time key for Exchange"),
  mini(10,S,"Sign-in page","the hub has no key",cls="gapm"),
  mini(11,V,"Passkey page","<b>passkey prompt</b>; the root is carried to the hub",cls="gapm"),
  mini(12,S,"Sign-in page","the hub keeps the active key; signs alice in to Exchange"),
  mini(13,V,"Vault: grant page","asks, seals Exchange's grant; no passkey"),
  mini(14,S,"Sign-in page","last step"),
  mini(15,A,"Entering page","the grant is opened"),
  mini(16,A,"Exchange","")],
  "After it the hub holds alice's active key until sign-out, so the prompt comes once per browser and account. What sits at rest: nothing new."),
 way("b","A long-lived sealed slot, filled at sign-up","6 loads · no prompt",["I"],[
  mini(2,S,"Sign-in page, at “Create an account”","the hub makes a one-time key pair and leaves the PUBLIC half in a slot on the vault's host, for the supervisor's partition"),
  mini(6,V,"Passkey page, at sign-up","seals a second copy of alice's active key to that public half and parks the ciphertext in a cookie on the vault's host"),
  mini(10,S,"Sign-in page, whenever it next loads","the hub takes the ciphertext, opens it with the private half it kept, keeps the active key; signs alice in to Exchange"),
  mini(13,V,"Vault: grant page","as today"),
  mini(14,S,"Sign-in page","last step"),
  mini(15,A,"Entering page",""),
  mini(16,A,"Exchange","")],
  "<b>At rest:</b> a ciphertext of the active key, about 1 KB, in an HttpOnly cookie on the vault's host, sealed to a non-extractable private key that exists only in the hub's partition, until the sign-in page next loads (up to 30 days). The node is sent that ciphertext with every request to the vault's host and cannot open it. <b>The node must grow</b> a slot kind of its own for it: outside the 4096-character budget, one per host, about 1 KB, 30 days. <b>To be shown in real Safari:</b> that a cookie the node sets in answer to a FRAME's request (the hub's, under the supervisor's page) is kept and later sent; and that the hub's one-time private key is still in its partition when the sign-in page is next opened (Safari removes script-written storage of a site not visited as a first party for seven days; the supervisor is visited as one here). The two-minute guest login has the same gap and would need the same treatment or a longer life."),
 way("c","A hop through the vault's own page when the hub lacks the key","6 loads where the grant page is already on the way; +2 loads, once, where it is not · no prompt",["C","I"],[
  mini(9,A,"Exchange's entering page","one-time key for Exchange"),
  mini(10,S,"Sign-in page","the hub has no key: it makes a one-time key and sends the visitor to the vault's own page BEFORE signing"),
  mini(13,V,"Vault: its own page","holds V and the active key from the sign-up, usable with <b>no passkey</b> (as the grant page reads them today). Seals the active key to the hub's one-time key, or signs the sign-in for Exchange itself as the sign-up page does; seals Exchange's grant in the same visit"),
  mini(14,S,"Sign-in page","the hub opens and keeps the key; signs; last step"),
  mini(15,A,"Entering page",""),
  mini(16,A,"Exchange","")],
  "<b>Does not need a prompt.</b> Established from the code: after a sign-up the vault's first-party storage keeps V under a non-extractable key and the active key under another, with no end in time, and the grant page already reads both with no passkey to make a grant; it goes to the passkey only when that copy is gone, locked, from before a sign-out, or not the key the chain names. What is missing is only the carrying: no code today takes the active key (or a signed sign-in) from that page to the hub, except the passkey hop, which carries the root. The sign-in page signs before it visits the vault's page, so the order of its last step changes. <b>Cost:</b> none where the grant page is already visited (a first visit to an app, in Safari); two loads, once per browser, where it is not (coming back to an app whose pages already hold their keys). <b>At rest:</b> nothing new; the sealed key is in transit for seconds, in the existing two-minute slots."),
 f'<div class="way"><div class="wh"><span class="wl">d</span><h3>Proposed</h3><span class="loads">&nbsp;&nbsp;loads · &nbsp;&nbsp;prompts</span></div><div class="minis">{"<div class=arrow>→</div>".join(blank(i) for i in range(9,17))}</div><div class="wn">At rest: &nbsp; &nbsp; &nbsp; · In transit: &nbsp; &nbsp; &nbsp; · Sealed to: &nbsp; &nbsp; &nbsp; · For how long: &nbsp; &nbsp; &nbsp; · To be shown in real Safari: </div></div>',
])

SAFARI_CSS='''
.ev{display:inline-block;font:700 10px/14px ui-monospace,Menlo,monospace;border-radius:4px;padding:0 4px;margin-left:4px;border:1px solid;vertical-align:middle}
.evS{color:var(--s);border-color:var(--s)}.evR{color:var(--app);border-color:var(--app)}.evC{color:var(--k);border-color:var(--k);border-style:dashed}.evI{color:var(--t);border-color:var(--t);border-style:dotted}
.evleg{display:flex;flex-wrap:wrap;gap:6px 22px;font-size:13px;color:var(--mut);margin:8px 0 18px}.evleg span{display:inline-flex;align-items:center;gap:4px}
.strip{display:flex;gap:8px;overflow-x:auto;padding:4px 2px 12px;align-items:stretch}
.lc{flex:0 0 236px;background:var(--card);border:1px solid var(--line);border-top:5px solid var(--c);border-radius:10px;padding:8px 10px;display:flex;flex-direction:column;gap:6px;font-size:12px}
.lc.app{--c:var(--app)}.lc.sup{--c:var(--sup)}.lc.vault{--c:var(--vault)}.lc.node{--c:var(--node)}.lc.ext{--c:var(--ext)}
.lc header{display:flex;align-items:center;gap:6px;font-size:12px}.lc .addr{font-family:ui-monospace,Menlo,monospace;font-size:11.5px;word-break:break-all}.lc .prm{font-family:ui-monospace,Menlo,monospace;font-size:10.5px;color:var(--mut);min-height:14px}
.lc.gap,.mini.gapm{outline:3px solid var(--t);outline-offset:-1px}.lc.dest{outline:2px solid var(--s);outline-offset:-1px}
.frames{border:2px solid var(--c);border-radius:8px;padding:6px;display:flex;flex-direction:column;gap:6px;min-height:84px}
.fr{border-radius:6px;padding:5px 6px;border:2px solid var(--line)}.fr .fl{font-family:ui-monospace,Menlo,monospace;font-size:11px;font-weight:600}.fr .fpn{font-size:10.5px;color:var(--mut)}
.fr.pt{border-style:dashed;border-color:var(--mut)}.fr.fp{border-style:solid}.fr.hub{border-color:var(--vault);background:color-mix(in srgb,var(--vault) 8%,var(--card))}.fr.empty{border-color:var(--t);background:color-mix(in srgb,var(--t) 12%,var(--card))}.fr .fr{margin-top:5px}
.nofr{color:var(--mut);font-size:11px;margin:auto 0}
.mwrap{overflow-x:auto;margin:6px 0 30px;border:1px solid var(--line);border-radius:10px}
table.matrix{margin:0;border:0;border-radius:0;max-width:none;width:max-content;font-size:11.5px}
.matrix th:first-child{position:sticky;left:0;background:var(--card);z-index:1;width:380px;min-width:380px;max-width:380px;white-space:normal;text-transform:none;letter-spacing:0;font-size:11.5px;color:var(--fg);border-right:2px solid var(--line)}
.matrix th.mh{width:118px;min-width:118px;text-align:center;font-size:13px}.matrix td{width:118px;min-width:118px;max-width:118px;padding:5px 6px;border-left:1px solid var(--line)}
.matrix .pl{font-weight:700}.matrix .pw{font-weight:400;color:var(--mut);margin-top:2px}
.matrix tr.grp th{position:static;width:auto;max-width:none;background:color-mix(in srgb,var(--fg) 7%,var(--card));font-size:12px;color:var(--fg);text-transform:none;letter-spacing:0;border-right:0}
.matrix td.cW{background:color-mix(in srgb,var(--s) 16%,var(--card))}.matrix td.cW::before{content:"writes · ";font-weight:700;color:var(--s)}
.matrix td.cR{background:color-mix(in srgb,var(--app) 13%,var(--card))}.matrix td.cR::before{content:"reads · ";font-weight:700;color:var(--app)}
.matrix td.cT{background:color-mix(in srgb,var(--r) 14%,var(--card))}.matrix td.cT::before{content:"takes · ";font-weight:700;color:var(--r)}
.matrix td.cH{color:var(--mut)}.matrix td.cH::before{content:"holds · ";font-weight:700}
.matrix td.cE{background:color-mix(in srgb,var(--t) 16%,var(--card));font-weight:600}
.matrix tr.hubrow th:first-child{box-shadow:inset 4px 0 0 var(--t)}.matrix tr.full th:first-child{box-shadow:inset 4px 0 0 var(--s)}
.gapbox{background:var(--card);border:1px solid var(--line);border-left:5px solid var(--t);border-radius:8px;padding:12px 16px;max-width:1150px;margin:8px 0 18px}.gapbox p{margin:6px 0}
.cmp{display:grid;grid-template-columns:1fr 1fr;gap:16px;max-width:1150px;margin:0 0 14px}.cmp>div{background:var(--card);border:1px solid var(--line);border-radius:10px;padding:12px 14px}
.box4{display:grid;grid-template-columns:repeat(4,1fr);gap:6px;margin-top:8px;font-size:11.5px}.box4 div{border:2px solid var(--line);border-radius:6px;padding:6px}.box4 .has{border-color:var(--s);background:color-mix(in srgb,var(--s) 12%,var(--card))}.box4 .no{border-color:var(--t);background:color-mix(in srgb,var(--t) 14%,var(--card));font-weight:600}.box4 .one{grid-column:1/-1;border-color:var(--s);background:color-mix(in srgb,var(--s) 12%,var(--card))}
.way{background:var(--card);border:1px solid var(--line);border-radius:10px;padding:12px 14px;margin:0 0 14px}.wh{display:flex;align-items:center;gap:10px;flex-wrap:wrap}.wl{background:var(--fg);color:var(--bg);border-radius:6px;font-weight:700;padding:1px 9px}.way h3{margin:0}
.minis{display:flex;flex-wrap:wrap;gap:6px 4px;margin:10px 0;align-items:stretch}.mini{flex:0 0 150px;border:1px solid var(--line);border-top:4px solid var(--c);border-radius:8px;padding:6px 8px;font-size:11.5px}.mini.app{--c:var(--app)}.mini.sup{--c:var(--sup)}.mini.vault{--c:var(--vault)}.mini.blank{--c:var(--line);border-style:dashed}.mini .mt{font-weight:600}.mini .mx{color:var(--mut)}.mini .o{font-weight:700;color:var(--c)}.mini .n{min-width:18px;height:18px;font-size:11px}
.wn{font-size:13px}
.keep{columns:2;column-gap:28px;max-width:1150px;font-size:13.5px;padding-left:18px}.keep li{break-inside:avoid;margin:0 0 8px}
@media(max-width:900px){.cmp{grid-template-columns:1fr}.keep{columns:1}.box4{grid-template-columns:1fr 1fr}}
'''

safari_section=f"""<section class="flow" id="safari-signup"><div class="fh"><h2>Sign-up in Safari: where the supervisor's key is missing</h2><div class="loads">first visit to a second app: 8 loads and a passkey prompt, against 5 and none</div></div>
<p class="sub">This section is a working picture of one problem, drawn exactly as the code stands, for whoever designs the way round it. It follows one visitor through a sign-up at one app (Tokens) and then their first visit to another (Exchange), in a browser that keeps a framed page's storage apart under each site, and shows after every page load what each storage place holds. The pages above show the flows as a visitor meets them; this one shows the state underneath.</p>
<div class="evleg"><span>{ev("S")} measured in the stand-in: Chromium made to keep every framed origin's storage apart per top-level origin, as Safari does, with cookies shared; walked by the flow suite</span><span>{ev("R")} measured in real Safari (26.3.1 on a Mac, 27.0.1 on an iPhone), with probe pages that hold none of this code</span><span>{ev("C")} read from the code, not measured</span><span>{ev("I")} inferred from the others</span></div>
<p class="sub"><b>What the marks on this page add up to.</b> The order of the page loads, the load counts and the number of passkey prompts are measured in the stand-in. The rule that a framed origin's storage is separate per top-level site, and that a non-extractable key kept there survives a reload, is measured in real Safari with probe pages. Everything about what each cookie and record holds is read from the code. <b>The sign-up flow itself, as it is today, has not been recorded in real Safari:</b> that these loads and this prompt happen there is inferred from the stand-in and the probes.</p>

<h3>1. The page loads, in order</h3>
<p class="sub">One column per page load. The address names its parameters without their values. Inside each column, the frames the page holds: a solid box is first party (the top-level page's own storage), a dashed box is a framed origin, which in Safari gets storage of its own under the top-level site named. Signing up at Tokens:</p>
{strip(safari_cols)}
<p class="sub">Then the first visit to Exchange. The two columns outlined in red are the ones a browser that shares storage does not have:</p>
{strip(safari_cols_b)}

<h3>2. The state after each load</h3>
<p class="sub">One row per storage place, one column per load, numbered as above. A green cell is written by that load, a blue one read, a violet one read and cleared (“takes”). The row marked in red at its left edge is the store this section is about; the row marked in green is the one that has what it lacks.</p>
{matrix()}

<h3>3. The gap</h3>
<div class="gapbox">
<p><b>The store that is empty is the vault's storage in the partition under the supervisor's own pages</b>: the IndexedDB of <code>vault.net</code> as a frame inside the top-level <code>supervisor.net/sign-in.html</code> (“the hub”). What it lacks is <b>the account's active key</b>.</p>
<p><b>What the hub is for.</b> The sign-in page signs the account in to an app: a sign-in transaction for that app, signed with the account's active key, which the node exchanges for the app's session. The page holds no key; it asks the vault's frame inside it for the signature (<code>ks/sign</code>), and that frame signs with the key in its own store. The same store signs the short statement that tells an app's pages “this app is entered as this account now” when they already hold the account's keys. {ev("C")}</p>
<p><b>What the hub does not do: it never makes or seals a grant.</b> An app's keys are always sealed on a top-level page of the vault (<code>passkey.html</code> at sign-up, <code>grant.html</code> afterwards), from the vault's own first-party storage, to the one-time key of the vault's frame under that app. {ev("C")}</p>
<p><b>Why it is empty.</b> A sign-up ends on the vault's own page. That page writes V and the active key to the vault's first-party storage, seals a grant for the app that began, and leaves a signed sign-in and a guest login in slots; it carries nothing to the hub. In a browser that shares storage the hub's store IS the vault's first-party store, so the key is simply there. In Safari it is another store. {ev("C")} The stand-in shows the result: the hub answers “No key for this account is kept in this browser”. {ev("S")}</p>
<p><b>What today's code does about it.</b> At the first use of the sign-in page for an account whose key the hub lacks, the visitor is sent to the vault's passkey page; the passkey is used; what it unlocks (the root) is carried to the hub sealed to a one-time key the hub made; the hub derives the active key and keeps it. From then on the hub signs with no prompt, until sign-out. Two loads and one prompt, once per browser and account. {ev("S","C")}</p>
<p><b>A side effect seen in the stand-in.</b> Coming back from the passkey, the sign-in page tells the vault that the visitor chose this account for this app, so the vault's grant page then gives the app its keys without its question, although on that visit nobody pressed an account for the app (the flow <code>a2-open</code> expects the question and finds none). {ev("S")}</p>
<p><b>A second thing is missing beside it: the supervisor's own session.</b> The guest login that the sign-up leaves for the supervisor is exchanged by its frame under the app, into that app's partition. The sign-in pages get it only through the arrival cookie, which lasts five minutes, with a login that is good for 110 seconds. A sign-in page first opened later than that knows the account (if within five minutes) but has no session, or knows nobody: it shows its first screen, and logging in by name uses the passkey in any case. {ev("C")} This was not walked separately in the stand-in.</p>
<p><b>Before the sign-up moved to the vault's page</b>, the passkey was made on the vault's page on the sign-in page's errand and its handle went back to the sign-in page, whose vault frame then kept the active key: the hub was filled in the same round. That path (<code>do=create</code>) is still in the code for taking an account over. {ev("C")}</p>
</div>
<div class="cmp">
<div><h3>A browser that shares storage {ev("S")}</h3>Every vault frame, wherever it sits, and the vault's own pages read one store.<div class="box4"><div class="one">vault.net: V · alice's active key · written at sign-up, read by the frame inside the sign-in page</div></div>
<table style="margin:10px 0 0"><tr><th>First visit to another app</th><td class="num">5 loads</td><td>no prompt</td></tr><tr><th>The same, account chosen on the sign-in page</th><td class="num">5</td><td>no prompt</td></tr><tr><th>“Continue as” for an app already entered</th><td class="num">4</td><td>no prompt</td></tr></table></div>
<div><h3>Safari, after a sign-up at Tokens {ev("S")}{ev("C")}</h3>Four stores of the vault's, and the one the sign-in page uses is the empty one.<div class="box4"><div class="has">vault.net itself<br>V · active key</div><div class="has">under tokens.net<br>grant (active key, Tokens' secrets)</div><div class="no">under supervisor.net<br>THE HUB: EMPTY</div><div>under exchange.net<br>empty until entered</div></div>
<table style="margin:10px 0 0"><tr><th>First visit to another app</th><td class="num">8 loads</td><td>1 prompt (6 loads and none once the hub holds the key, by the code)</td></tr><tr><th>The same, account chosen on the sign-in page</th><td class="num">9</td><td>1 prompt</td></tr><tr><th>“Continue as” for an app already entered</th><td class="num">7</td><td>1 prompt</td></tr></table></div></div>
<p class="sub">The counts are the flow suite's, in the stand-in and in an ordinary browser, on the same build: a first visit with nothing pressed (<code>a2-open</code>: 8 against 5), with an account chosen (<code>y4-host-learns-only-the-chosen</code>: 9 against 5), “Continue as” from an app's menu (<code>d4-continue-same</code>: 7 against 4; <code>d4-switch-back</code>: 7 against 4), and an app's own “Sign in” button (<code>w3-btcwallet-sign-in</code>: 6 against 4). In each, the difference in a first visit is the passkey page and the return from it, plus, where an app's keys have to be fetched, the vault's grant page and its return, which Safari needs by design.</p>

<h3>4. Ways across</h3>
<p class="sub">Each strip is the first visit to Exchange again, with the same boxes. None but the first is built.</p>
{ways}

<h3>5. What any way across must keep</h3>
<ul class="keep">
<li><b>An app's origin is untrusted.</b> It never holds a token that is good beyond that app, never sets or chooses a session, and learns of an account only when the visitor chose it for that app. {ev("C")}</li>
<li><b>No key material at rest unsealed</b>, and nothing that a password alone unlocks. Today every key at rest is under a non-extractable key of its own store, or wrapped under a key made from the passkey. (Each app's partition secret on the vault's own page is 32 plain bytes; it is not a key of the account.) {ev("C")}</li>
<li><b>The slots on the vault's host are small and short.</b> All <code>__Host-TRANSIT-*</code> values together: 4096 characters. A request's headers in all: 8 KiB in the Rust node's parser (no limit of its own was found in the C++ node). Lifetimes: two minutes for the unnamed slots, 30 minutes for a one-time public key, ten for sealed keys, five for a signed sign-in. Every one of them rides on every request to the vault's host. {ev("C")}</li>
<li><b>What Safari gives a framed origin.</b> Its IndexedDB and localStorage, a non-extractable key kept there, shared workers, locks and broadcast channels are per top-level site: siblings do not share, and the frame does not share with the same origin opened as a page. Seen in Safari 26.3.1 on a Mac and 27.0.1 on an iPhone, with probe pages. The partition is by the top-level page, not by depth. {ev("R")}</li>
<li><b>Cookies, exactly as far as measured.</b> On a Mac (Safari 26.3.1): a <code>__Host-</code>, Strict, two-minute cookie written by the first-party page was read, and deleted, by the same origin's frame two deep under an app on another subdomain. On an iPhone (27.0.1): in the phone's first-ever visit, with no interaction, the frame two deep did NOT see a cookie the first-party page had just written; six minutes later frames at both depths saw every cookie (script-written and server-set), their requests carried them, and they saw each other's writes; in simulators (26.5) it worked 25 times of 25. The one failure is unexplained. {ev("R")} The code therefore sends nothing through script-read cookies on the vault's host: values are put and taken by requests, in HttpOnly cookies. That a cookie the node sets in answer to a frame's request sticks is what the stand-in assumes (it shares all cookies) and what the probe saw once on the phone; it has not been measured for this flow. {ev("I")}</li>
<li><b>Hosts under <code>.localhost</code> do not model this.</b> WebKit takes each such host for a site of its own, so a frame of one under another is cross-site and its cookies are not sent; a sign-up there loops on “The passkey has to be used again”. Safari is tested on a name with a real public suffix. {ev("R")}</li>
<li><b>What a top-level visit to the vault's host can do that a frame cannot:</b> read and write the vault's first-party storage (V, the active key, what a passkey unlocked); make a passkey; show a question that no app can frame or cover; set and read first-party cookies with no doubt about partitioning. A frame can do none of the first three. {ev("C")}</li>
<li><b>WebCrypto works in any frame, but a non-extractable key cannot travel:</b> it can only be kept in IndexedDB, which is the partition's. So a key can be made to stay in a partition, and anything meant for that partition can be sealed to its public half. {ev("R")}{ev("C")}</li>
<li><b>WebAuthn in a frame needs the parent's permission</b> (the sign-in page gives its vault frame <code>publickey-credentials-get</code>; an app's page gives nothing), and the same passkey gives the same 32 bytes in every partition: any vault frame allowed to use the passkey can rebuild the keys, at the cost of a prompt. {ev("C")}</li>
<li><b>Safari removes a site's script-written storage</b> after seven days in which the site was not used as a first party. A partition under an app can lose its grant (the next visit fetches it again); the vault's first-party store can lose V unless the vault's own pages are visited. Not measured. {ev("I")}</li>
</ul>
</section>
"""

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
.card.app,.card.inv,.card.home{--c:var(--app)}.card.sup,.card.popup{--c:var(--sup)}.card.vault{--c:var(--vault)}.card.node{--c:var(--node)}.card.ext{--c:var(--ext)}.card.pnode{--c:var(--node)}.card.pext{--c:var(--ext)}.card.pvault{--c:var(--vault)}.card.pnode,.card.pext,.card.pvault{border-style:dashed;box-shadow:0 0 0 3px color-mix(in srgb,var(--c) 28%,transparent)}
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

doc=f"""<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>How signing in works</title><style>{CSS}{SAFARI_CSS}</style><main>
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

{flow("signup","Signing up","A browser that knows nothing arrives at an app and makes an account. Every new account enters by an invite: the node's sign-up service only makes the invite.","8 page loads: 4 wait for you (the provider only the first time), then Home, in the window where the passkey was made",signup,"The supervisor's sign-in page is visited once, to ask who the visitor is; it makes nothing. The sign-up service makes no account and is told no key of one: after the provider has vouched for the visitor it makes a gift invite, as the operator's inviting account, and the visitor accepts it as any invite is accepted. What a new account starts with is what that invite carries, which the operator sets and pays for. The vault does not know what a sign-up service is: its page is opened by the invite's own page, tells that window the public keys, and waits for a yes or a no. When an invite is used, the invite service records it for the inviter alone to read. An invite nobody used gives back what it held when it expires.")}
{flow("signup-popup","Signing up in a small window <span class='status'>designed, not built</span>","The sign-up service's pages and the vault's page, shown in one window beside the app. Not built: today <code>account.signUp()</code> always runs the flow above in the tab.","0 loads of the app · 4 pages in one window",signup_popup,"The difference from the flow above is where the pages appear and how it ends. In the tab, the app is unloaded and loaded again. In the window, the app keeps everything it had: its data, its frames and its plugins.")}
{flow("first","Opening another app for the first time","Already signed in on this browser. This is the one moment the vault asks: an app is about to receive an account's keys on this device.","4 page loads: 1 waits for you, 2 pass by themselves, then the app",first,"Trust is given to a <b>publisher</b>, not to one app. Once you have let one of a publisher's apps use an account, its other apps open without the question.")}
{flow("back","Coming back to an app","The app already holds your keys on this device; only its session ran out.","2 page loads: none waits for you",back,"Why a signature and not just a message: what passes between the supervisor and the app's corner of the vault can be seen and replayed by the app's own page. A statement signed by the account's key, for this app and this moment, can be delivered or withheld by that page but never altered, reused or pointed at another account.")}
{flow("switch","Switching accounts","From the app's own menu, to another account you have used with this app.","0 loads of the app · 1 small window",switch,"Each app has its own “don't ask again”. The list of apps that switch without asking is shown where you manage your accounts, each with its own switch.")}
{flow("switch-fallback","Switching accounts when a window cannot open","Some browsers inside other apps refuse to open a window. The same page is then shown in the tab.","2 page loads",switch_fallback)}

{safari_section}
<h2>Page loads at a glance</h2>
<table><tr><th>What you do</th><th>Page loads</th><th>Pages that wait for you</th></tr>
<tr><td>Sign up</td><td class="num">8, the app included</td><td>4: the sign-in page, how, your name, your passkey. The provider asks only the first time you use it.</td></tr>
<tr><td>Sign up in a small window (designed, not built)</td><td class="num">0, and the window's pages</td><td>how, your name, your passkey</td></tr>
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
