// SIGN-OUT AND AN ACCOUNT SWITCH WHERE THE BROWSER KEEPS A FRAMED PAGE'S STORAGE APART (Safari's rule;
// gofractally/psibase#2376, #2810), walked on a node as a person does it: ONE BROWSER, TWO ACCOUNTS, and an app AT
// ITS OWN ADDRESS (the wallet, whose page says who it runs as).
//
// WHY AT ITS OWN ADDRESS. There the supervisor's frame under the app's page is the only thing that says who the app
// runs as, and in such a browser that frame sees nothing the sign-in pages stored: it learns who was entered from
// the vault's frame beside it (supervisor.ts `seedFromVault`), and since gofractally/psibase#2810 it leaves that out
// where its own record, its note and the vault's frame name one account (host/entered-as.ts `nothingLeft`: "the
// short path"). A frame that left it out once too often would go on showing the account that was there before. So
// the walk changes the account three ways and looks each time at what the page says, FROM THE FIRST THING IT DREW.
//
// WHAT IT HOLDS, each on a line of its own with its id ("ok" / "FAIL"); A and B are two accounts of the same browser:
//   1.1  A signs up by passkey and is in Home.
//   1.2  A opens the wallet at its own address: its page says A and has said nobody else. THE BROWSER KEEPS THE
//        FRAME APART: the frame under the wallet's page sees the signed-in cookie and not the sign-in pages' record.
//        (Where it does not, the walk stops there: it would show nothing.)
//   1.3  Loaded again, the page says A and nobody else;
//   1.4  and that load asked `sites` NO TIME for plugin versions (the short path: with the legacy path taken, it is
//        asked once, and the frame loads that path's scripts).
//   2.1  A goes to Home and presses its "Sign out": Home is nobody's.
//   2.2  The wallet's own address, opened then: its page never says A, the tab rests where nobody is signed in, and
//        nothing there offers to go on as A without the passkey.
//   2.3  Opened again: the same, and nobody was taken up (the browser holds no session of the wallet's host as A).
//   2.4  WITH NOBODY SIGNED IN THE WALLET SENDS NOTHING: where its own address still shows a "Send", the form is
//        filled in (a small amount to the chain's producer) and its button pressed if it can be: the chain takes no
//        transaction, and the wallet does not go on as if it had sent. (Whoever the page of 2.2 names.)
//   2.5  HOME, OPENED IN A NEW TAB THEN, STAYS HOME: the supervisor's page it asks (is this browser signed in?) says
//        no, for the dock was left, and the tab is not sent to the sign-in page by itself.
//   3.1  B signs up in the same browser, from Home.
//   3.2  B opens the wallet at its own address: its page says B, and AT NO MOMENT A.
//   3.3  Loaded again: B and nobody else;  3.4  `sites` asked no time.
//   4.1  THE WALLET IS SWITCHED, where a person switches an app at its own address: its own account menu, "Switch
//        account" ("Another account", where the menu lists accounts itself), and the other account's row among the
//        sign-in page's accounts ("Continue as", or "Log in as" with the passkey). The page says that account, and
//        never the one before once the row is pressed.  4.2  Loaded again: the same;  4.3  `sites` asked no time.
//   4.4  AND BACK the same way;  4.5  loaded again: the same;  4.6  `sites` asked no time.
//        BOTH WAYS ARE WALKED WHATEVER 3 SHOWED: 4.1 goes to the account the wallet's page does not name then (to A
//        where 3 holds; to B where the wallet still says A), 4.4 back.
//   THE SECOND ROUND (gofractally/psibase#3190), by B, in the window its passkey was made in. Under Home the
//   supervisor's frame keeps a record of its own of who is entered, and after ONE sign-out that record says "left"
//   for good: nothing a sign-in page does reaches it. A frame that took its own record for the sign-in pages' would,
//   at the next "Sign out", find nobody to sign out: the vault is told of no account, and the next "Sign in" goes on
//   as the account with no passkey.
//   6.1  B goes to Home and presses its "Sign out": Home is nobody's.
//   6.2  THE KEY THE VAULT'S OWN PAGES KEPT FOR B is still on the device then (counted in a file of the vault's
//        address that runs no script: no page of the vault has opened since), and IS DELETED AS SOON AS A PAGE OF THE
//        VAULT OPENS, whichever page.
//   6.3  B comes back by the passkey: Home's "Sign in", "Log in as B", the vault's page. Home as B; the passkey was
//        asked for.
//   6.4  B presses Home's "Sign out" again: Home is nobody's.
//   6.5  HOME'S "SIGN IN", PRESSED THEN BY WHOEVER HOLDS THE DEVICE: the tab rests at the sign-in page, which offers B
//        only with its passkey ("Log in as"); Home was not entered, and the vault's own page asked nothing.
//   6.6  B goes in again: THE PASSKEY IS ASKED FOR before Home is B's. The line ends when Home ACTS as B, AND THE NOTE
//        THAT THE DOCK WAS LEFT (`__Host-ASKERLEFT`, written by 6.4's "Sign out") IS GONE THEN: the log-in is one B
//        pressed for (gofractally/psibase#3452). How long after the node named B Home acted is told, not held.
//        (The same note where the frame under Home's page is held back: 7.15.)
//   A WAY INTO HOME ENDS WHEN HOME ACTS AS THE ACCOUNT, NOT AT THE NODE'S WORD: 6.6, and the sign-ups from Home (3.1,
//   8.1). Home names the account as soon as the node has answered. The supervisor's frame under its page enters the
//   dock as that account a moment later, and that entry drops the note that the dock was left (Supervisor ui
//   src/left-list.ts, host/frame.ts `enter`; gofractally/psibase#3405). UNTIL gofractally/psibase#3452 NOTHING ELSE
//   DROPPED IT: a tab taken off Home in between left the note standing; after Safari's end the page Home asks (is
//   this browser signed in?) then said no, and Home showed its note, with its one press for the account, where it
//   would have come back by itself. SINCE #3452 THE NOTE THAT THE DOCK WAS LEFT IS DROPPED AT THE PERSON'S OWN DOING
//   TOO, before any frame enters (a log-in pressed for, a row pressed, an account made or brought in, the end of a
//   sign-up: host/entered-as.ts `askerEnteredByPerson`), and 7.15 makes that state on purpose. A way into Home with
//   no press on a sign-in page has the frame's drop alone, as before. A walk that moves on at the node's word makes
//   the state by being quicker than the frame, and the lines after it are not of that state. 9.1 ALONE KEEPS THE
//   NODE'S WORD, on purpose (see there), and 7.15, which holds the frame back. (6.3 and 7.5 end at the node's word
//   too and are left so: the line after each opens Home again before anything else.)
//   SAFARI ENDED AND WAS STARTED AGAIN (gofractally/psibase#3208). Such a browser drops what the frames under a page
//   had stored when it ends; the cookies stay, and so does what the supervisor's and the vault's own pages stored.
//   The node still names the account to Home, and this device has nothing left to act as it there. HOW IT IS PLAYED
//   is said at `safariEnded`: every tab left, each tab's own sessionStorage gone, and what the frames of the
//   supervisor's and of the vault's origin stored under other origins' pages deleted, by the names it is kept under.
//   7.1  B logs in to the wallet at its own address and presses the wallet's own "Log out": nobody is signed in to
//        the wallet.
//   7.2  Safari ends and is started again. HOME, OPENED BY ITS ADDRESS, ACTS AS B: the node names B, this device's
//        supervisor says B, the dock holds nothing back, and NOTHING WAS PRESSED, NOTHING ASKED OF THE PASSKEY, and
//        the vault's own page asked nothing. (B came through a sign-in page long ago: its record has B.)
//        THE LINE SAYS WHAT IT KNEW, WHETHER IT HOLDS OR NOT (told, not held; 7.8 and 8.2 do the same): what Home's
//        page was told when it asked whether this browser is signed in, whether the note that the dock was left
//        stood as Home was opened, and the names of the cookies Safari's end kept. Home sets out for the sign-in
//        page by itself only if it is told yes, and it is told no while that note stands.
//   (7.3 WAS STRUCK; the lines after it keep their numbers. It opened the wallet's own address after 7.1's "Log
//        out" and Safari's restart, and held that its page never says B. NO FAULT TURNED IT: with the sign-in page
//        taking an app that was left for one never chosen (sign-in/device.ts `accountFor`, below) and the walk let
//        go on, 7.1 failed and 7.3 held all the same, the wallet's page saying that nobody is signed in. What 7.1
//        does under that fault now is NOT RUN: see the fault below.)
//   7.4  Safari ends again, and THIS TIME THE ROUND INTO HOME IS ONE A PERSON PRESSED FOR (the sign-in page's
//        address as a page's own "Sign in" writes it, `asked=1`). The sign-in page goes on as B with no press of
//        its own, as before, and THE VAULT'S OWN PAGE ASKS before Home's pages are given B's keys: it gives again
//        unasked only in a round nobody pressed for, on the sign-in page's word for that round.
//   7.5  B presses Home's "Sign out"; Safari ends and is started again: Home stays nobody's (whatever it is told
//        when it asks whether this browser is signed in), the sign-in page offers B only with its passkey, and THE
//        PASSKEY IS ASKED FOR before Home is B's. What 6.4 to 6.6 hold, with Safari's end between.
//   7.6  WHAT EVERY ACCOUNT FROM BEFORE MEETS ONCE. The vault's own record that Home was given B is made as it was
//        written before it said at which epoch (the epoch is taken out of it, in the vault's own storage: Vault
//        enter/make-grant.ts); Safari ends. Home goes through the sign-in page by itself ONCE, the vault's own page
//        asks nothing and gives nothing, and Home rests at its note for B. HOME'S HOST STILL TAKES THE BROWSER FOR
//        B: the round found B's login there and did not make it, so it is not taken back, and nobody is shown as
//        signed out.
//   7.7  B presses at Home's note: ONE press, the vault's own page asks ONCE whether Home may use B, the passkey is
//        not asked for, and Home acts as B. (The record says the epoch from here on.)
//   7.8  Safari ends once more: Home acts as B, nothing pressed, nothing asked.
//   THE SIGN-IN PAGE'S NOTE IS ITS OWN ROUND'S, AND THE NODE IS ASKED FOR IT ONLY WHERE IT DECIDES (Vault
//   enter/again.ts: the note that the sign-in page's record has the app entered as the account carries a mark, the
//   one address the tab is sent to carries the same, and the vault's own page asks the node for the note last, only
//   where its own records say the grant and the address carries a mark). What the vault's pages ask the node for of
//   that note, and of the note of a press, is heard all through the walk, with how each question was answered.
//   7.6 also holds: in its round, where the vault's own record does not say the grant, the node is asked for NO note.
//   7.9  The record is made the one from before once more; Safari ends. Home rests at its note as in 7.6, the
//        node was asked for no note, the address the tab was sent to the vault's own page with carries a mark, and
//        THE NOTE THAT ROUND LEFT IS STILL WITH THE NODE (the vault's host's cookie for it: its name alone is read).
//   7.10 The record's epoch is put back: all the vault's own page knows by itself now says "the grant that was given
//        before", and 7.9's note still waits. AN ADDRESS WITHOUT A MARK (the address of 7.9's round, its mark taken
//        out): the vault's own page asks the node for NO note, GIVES NOTHING, and the note still waits. A note an
//        earlier round left is honoured at no address that does not carry its mark.
//        (THIS LINE WAS A PRESS AT HOME'S NOTE, and held that the vault's own page asks all the same and asks the node
//        for no note, "a round a person pressed for is sent none and its address carries no mark". That is no longer
//        so of the dock's own round: since gofractally/psibase#3359 the sign-in page leaves its note for it too, 7.11b.
//        What the line was for, a note honoured only at the address that carries its mark, is held here by an address
//        that carries none; the press is 7.11b's.)
//   7.11 AN ADDRESS SOMEBODY WROTE: the address of 7.9's round with another mark, while that note still waits and the
//        vault's own records say the grant. The vault's page asks the node, is answered with a note that is not this
//        address's, GIVES NOTHING, and the note is gone.
//   7.11b B PRESSES AT HOME'S NOTE (sign-in/quiet-entry.ts rule 5; gofractally/psibase#3359). The dock's own round,
//        pressed for, comes with the request of the vault's frame; the sign-in page leaves ITS OWN note for it and
//        puts the note's mark in the one address it sends the tab to. The vault's own copy needs no passkey and its
//        record says the grant at the epoch that stands, so: ONE press, no passkey, THE VAULT'S OWN PAGE ASKS NOTHING;
//        the tab came to it once, at an address whose mark is not 7.9's; the node was asked for the note once and
//        answered with it; and no note is left with the node afterwards. (What the vault's own page showed on the way
//        is said where the walk met it, and not held.)
//        (7.10 and 7.11 are walked BEFORE the press: the press leaves a note of its own in the node's one place for
//        it, and no note of an earlier round would be left to try an address against.)
//   7.12 THE SAME ADDRESS A SECOND TIME: Safari ends, Home comes back as B by itself (that round's note taken, the
//        grant given), and that round's address is loaded once more: the note was taken once, the vault's page finds
//        nothing ("nothing in transit": the one such answer this walk asks for on purpose) and GIVES NOTHING.
//        (In 7.10, 7.11 and 7.12 the tab is held where the vault's own page sent it: the sign-in page it is sent back
//        to is not loaded. What that page makes of a return that is not its own round's is not these lines'. 7.10 and
//        7.11 are loaded in the tab nobody uses, so that B's tab stays at Home's note for 7.11b.)
//   AN ADDRESS IS NOT THE PERSON'S WORD (gofractally/psibase#3237). When an app sends a visitor straight back, the
//   sign-in page tries once more with a login made now, and a login is only made anew once the kept one is given up:
//   the page ended the app's session first, for any tab that came to it twice within a few seconds. After Safari's
//   restart the vault's frame in the sign-in page keeps no key, so no login could be made there: an address loaded
//   twice left Home signed out at its host, the tab at the page's "did not accept the sign-in" screen, or asked for
//   the passkey. The page now asks whether a key is kept BEFORE it ends anything (sign-in/once-more.ts).
//   7.13 Safari ends; THE SIGN-IN PAGE'S ADDRESS FOR HOME AS A ROUND NOBODY PRESSED FOR (`quiet=1`) IS LOADED IN B'S
//        TAB TWICE, the second time as soon as the tab is back at Home. The second visit came inside the few seconds
//        after the first was posted into Home, and the page let it through as the one round nobody pressed for (its
//        own note of that, read afterwards: without it the line shows nothing; gofractally/psibase#3394), AND
//        THE NODE WAS ASKED TO END NO LOGIN; Home acts as B, its host takes the browser for B, and nothing was
//        pressed or asked.
//   7.14 The same with the address of a round a person pressed for (`asked=1`, which anybody can write): B ENDS
//        SIGNED IN AS BEFORE, nothing pressed, and THE PASSKEY IS NOT ASKED FOR. (The vault's own page asks as in 7.4,
//        and the walk's browser answers.) A KEY OF THE ACCOUNT IS KEPT at the second load: the first load's visit to
//        the vault's own page carried it to the vault's frame under the sign-in page (gofractally/psibase#3252). So
//        the page does what its rule 1 says where a key is kept (sign-in/once-more.ts): the app's login is ended and
//        MADE ANEW, with no press and no passkey. How often the node was asked to end a login and to make one is
//        SAID, NOT HELD.
//        (THIS LINE HELD "no login is ended". It was written before #3252, when no key was kept at the second load
//        and rule 2 applied: nothing ended. That state is no longer what an address a person pressed for leaves in
//        this browser.)
//        (Before each of the two: Safari ends, B is brought into Home as a person would come, and Safari ends again.
//        What ends a login is heard where it is asked of the node; the session at Home's host is not compared, for
//        Home's own frame makes a login of its own, with the keys it is given, whenever a round gives them.)
//   WHAT IS LEFT (issue 3237): "a key is kept" is not "a new login is in hand". Where a key IS kept and the login made
//   anew fails all the same (the account's key was replaced on another device, the node does not answer), the app's
//   session is ended and none is made, as before; a login made while the kept one stands is host:login's to offer.
//   Not walked here. The person's own press of "Try again" on that screen, which now does what the page did by
//   itself, is walked where frames share storage (home-signed-in.mjs).
//   LOGGED IN AGAIN BY A PRESS, AND THE TAB LEFT HOME BEFORE ITS FRAME HAD ENTERED (gofractally/psibase#3452).
//   7.15 B is brought into Home and presses its "Sign out" (the note that the dock was left stands: the line's own
//        preparation, held as that); B presses Home's "Sign in", and the sign-in page offers "Log in as B".
//        THE WALK THEN HOLDS BACK DOCUMENTS, TO MAKE A STATE (as 9.1 refuses one request): until the tab has left
//        Home, every document of the supervisor's host that a FRAME asks for under Home's own page is answered
//        neither way (the frame's /host.html; the older frame of the supervisor's root, which the page library
//        falls back to; the page Home asks whether this browser is signed in), each counted with its path. Under
//        Home's entering page (/common/enter) and under /common/ nothing is held; what a frame asked for there is
//        passed on and counted. So the frame under Home's page cannot enter, however long the tab stays.
//        B presses "Log in as B" and uses the passkey; the log-in ends AT THE NODE'S WORD (Home names B: Home cannot
//        act as B while its frame is held back). HELD: at least one document was held back (else the state was not
//        made: NOT REACHED, said as the walk's own preparation, and nothing is held); Home names B and this device's
//        supervisor has said nothing; AND THE NOTE THAT THE DOCK WAS LEFT IS GONE. Only the sign-in page can have
//        dropped it, for the log-in B pressed for. Then the tab leaves Home, the held documents are dropped, the
//        route is taken off, Safari ends, and HOME, OPENED BY ITS ADDRESS, ACTS AS B BY ITSELF: nothing pressed,
//        nothing asked of the passkey, no question of the vault's own page.
//        BEFORE #3452's MEND THE LINE FAILS AT THE NOTE, which stands, by reading (no take has shown it), and goes
//        no further. What would follow, by reading too: the page Home asks says no, and Home rests at its note with
//        its one press for B and no passkey.
//        THE LOG-IN IS NOT A QUIET ROUND'S (Supervisor ui src/sign-in/quiet.ts), by reading: a quiet round drops
//        nothing at this press. Home's "Sign in" writes `asked=1` (the page library's `signInPage`), and the load it
//        leads to takes this tab's note of a quiet round out. The sign-in page then shows its accounts, where it
//        stands or by a load of that step's own address, which says neither `asked` nor `quiet`; the vault's
//        passkey page is sent that address to come back to and adds only its own marks; so the load that comes
//        back, in which the note is dropped, finds neither word and no note of a quiet round.
//        NOT SHOWN BY IT: the same for a row's "Continue as", for an account made or brought
//        in on the sign-in page, and for a sign-up that ends in the dock (the arriving frame's drop).
//   WHAT A SIGN-UP LEAVES IN THIS BROWSER (gofractally/psibase#3413). Where the frames are kept apart, the frame that
//   takes the new account in at the app (Supervisor arrive.ts) sends the tab ROUND BY A SIGN-IN PAGE AT ONCE, in the
//   sign-up's own round: that page takes the arrival up (its note, `__Host-ARRIVED`, is gone from then on), and the
//   sign-in pages' record has the app entered as the account. ONLY WHERE THE NODE TOOK THE GUEST'S LOGIN from that
//   frame a moment before; where it did not, the sign-up ends as every sign-up ended before: the note held, and no
//   sign-in page seen. C IS WALKED AS A SIGN-UP GOES NOW (8), D AS ONE WHOSE GUEST LOGIN THE NODE DID NOT TAKE (9).
//   8.1  C signs up in the same browser.  8.2  THE NOTE OF C'S ARRIVAL IS GONE as soon as C has signed up (a sign-in
//        page took it up in the sign-up's own round); Safari ends AT ONCE: Home acts as C, nothing pressed, nothing
//        asked.
//        (THIS LINE HELD THAT THE NOTE IS STILL HELD when Safari ends, "no sign-in page has seen C yet". Since #3413
//        that is not what a sign-up leaves here. What the line was for stands: Safari ended at once after a sign-up,
//        and Home is C's again with nothing pressed.)
//   8.3  Safari ends ONCE MORE. The note of C's arrival was taken up at the sign-up, so the sign-in page's record has
//        Home entered as C; ITS PLUGINS HAVE NEVER MET C (C signed up on the vault's own page, and the frame under
//        Home that was told lost what it kept when Safari ended), AND THE VAULT'S FRAME UNDER THE SIGN-IN PAGE HOLDS
//        NO KEY. Nothing is removed for this: it is where a start of Safari leaves every account that signed
//        up and has not signed in at a sign-in page since. Home acts as C, nothing pressed, nothing asked: the
//        login cannot be made for want of a key and the round goes on without it (sign-in/quiet-entry.ts), and THE
//        SIGN-IN PAGE TOLD ITS PLUGINS OF C ONCE (sign-in/adopt-tries.ts: counted by the console's line for each
//        refused try; eight tries of it held the page for about eight seconds).
//        ON ITS OWN FEET: where 8.2 stopped after its own end of Safari and before it opened Home, Safari is still
//        ended and nothing is stored apart for this line to delete. `safariEnded` knows that by a mark of its own
//        (set when its deleting is done, taken back by the first address any tab goes to) and says it; the line then
//        goes on from that end, as THE FIRST OPENING after the sign-up and not one more end, and its words say which
//        it was. Without the mark, frames that stored nothing are the loader not loaded, as before.
//   9.1  D signs up, AND THE WALK REFUSES ONE REQUEST TO MAKE A STATE: the guest's login that the arriving frame
//        (the supervisor's arrive.html, under Home's entering page) asks the node to take is refused, once. The
//        sign-up then ends as every sign-up ended before #3413, and as one still ends whenever the node does not take
//        that login: THE NOTE OF D'S ARRIVAL HELD, AND NO SIGN-IN PAGE SEEN. The line holds that exactly one request
//        was refused, that the note is held and that no sign-in page was seen since; where one of these is not so it
//        is the walk's own preparation that failed, and the line says that, not that the product did.
//        THIS SIGN-UP ALONE IS TAKEN TO HAVE ENDED AT THE NODE'S WORD (Home names D), not when Home acts as D: its
//        end is the state the walk makes, and what Home does on this device after it is 9.2's and 9.3's to show.
//   9.2  THE NOTE OF D'S ARRIVAL IS GONE (five minutes on: the cookie is removed) and no sign-in
//        page was seen meanwhile; Safari ends. Home, opened by its address, GOES THROUGH THE SIGN-IN PAGE BY ITSELF
//        AT MOST ONCE AND RESTS AT ITS NOTE for D; loaded again, it does not go round again. The line says, told
//        and not held, whether the note that the dock was left stood when Safari's end first read the cookies.
//   9.3  From there D is in Home again with nothing pressed and nothing asked. OPEN (issue 3208): no record of the
//        sign-in pages has D, Home says so, and D comes back by the dock's press, the sign-in page's "Log in to
//        another account", its name and its passkey. The line says what it took. (Open for the state 9.1 makes: a
//        sign-up as it goes now leaves the account in the sign-in pages' record, 8.)
//   9.4  Safari ends once more, D having come back through the sign-in page: Home acts as D, nothing pressed,
//        nothing asked.
//   9.5  THE SIGN-IN PAGES' OWN SESSION IS GONE (it ran out: removed from the supervisor's own page's storage);
//        Safari ends. Home goes through the sign-in page by itself ONCE, IS SENT STRAIGHT BACK and rests at its
//        note for D: the tab does not rest on the sign-in page's first screen, which nobody pressed for.
//   9.6  THROUGH THE WHOLE WALK: every question for the sign-in page's note but 7.12's own was answered with the
//        note (none found nothing: a failed request in the browser's list), and the note of a press was never asked
//        for in a round nobody pressed for. (In a round a person pressed for where the sign-in page went on with no
//        press of its own, head's page asks for the note of a press and finds none; the line says how often, and
//        does not hold it.)
//   AND EACH TIME HOME CAME BACK BY ITSELF its tab keeps no note of the round it made (common-lib account.ts: the
//   note holds a second round back while this device says nobody, and is let go once the frame says the account).
//   WHERE HOME DOES NOT COME BACK BY ITSELF the walk goes on as a person would (the dock's note and its press, the
//   sign-in page, the passkey), so that the line says all it took, and the lines after it are walked.
//   AND WHERE HOME RESTS AT ITS NOTE (7.6, 7.9, 9.2, 9.5) the note is known by its own element and its press, never
//   by its words, and it draws no paragraph with no words in it: a line that is not said leaves no empty box.
//   5    every press was made where the thing is drawn, in the window, with nothing over it; no request left for a
//        name that is not the chain's.
// Each line says what it cost: the presses, what was asked of the passkey, the transactions pushed, and what the
// vault's own page showed or asked on the way. A line that fails says what stands under the wallet's page: who its
// host takes the browser for, the names of the cookies the browser holds for it and for the sign-in pages' host, and
// which of the frame's own stored records name an account (names of cookies and records, never what they hold).
// The last line: how many held, how many failed, how many are open on head (the list below, OPEN_ON_HEAD).
//
// ACCOUNTS ARE COMPARED BY NUMBER (Tokens ui/e2e/names.mjs): a name that is stored hashed is written two ways, its
// spelling and the text of its number, and a page may show either. A is readable. B is readable, or with
// HASHED_USER=1 one that is stored hashed (walk-lib's second person): run it both ways.
//
// WHAT THE PAGE SAYS is read two ways. At rest: the text of the wallet's page as a person reads it. And from its
// first drawn state: every document of the wallet at the top of a tab tells the walk, at each change of what it
// shows and before it is drawn, when the name of either account (in either spelling) first stands in it. A page that
// showed the wrong account for one frame and then put itself right is a FAIL.
//
// HOME'S "LOG IN TO ANOTHER ACCOUNT" IS NOT THE SWITCH WALKED IN 4. It changes who Home is; an app at its own
// address has a session of its own and keeps it (sign-out-every-app.mjs says so at its head), and under Home's
// dock the frame always takes the legacy path. What changes the wallet at its own address is the wallet's own menu,
// and the walk stays in the tab: a row of the menu's own list of accounts opens the supervisor's switching page in
// a window (host-only-menu.mjs and flows.mjs walk that), and THE PASSKEY OF CHROMIUM'S DEVICE answers only in the
// window it was made in.
//
// TWO WINDOWS, FOR THAT REASON ONLY. A's passkey is made in the window A signs up in and B's in the window B's
// sign-up opens, and a passkey copied to another window no longer gives its secret. So what A does is done in A's
// window and what B does in B's, as sign-out-every-app.mjs has it; the other window is left on Home meanwhile (a
// tab of the wallet left open follows a switch by loading again, which is not this walk's). A person's device has
// no such limit.
//
// THE BROWSER is Chromium made to keep a framed origin's storage apart under each top-level origin by
// packages/user/Vault/e2e/partitioned.mjs, loaded before this file, with the three switches the wallet's walk is run
// with in that mode. VAULT_APPROVE=1: where the vault's own page stops and asks whether an app may use an account,
// THE LOADER presses its one control; this walk does not press there, counts each such page and says its words.
// Playwright's WebKit does not keep these frames apart on a network whose hosts are one site, and real Safari is
// not driven here: neither is shown by this.
// SAFARI'S END (7 to 9) IS PLAYED THE SAME WAY, AND NO FURTHER: what is deleted is what the loader and the vault's
// test switch keep apart. The loader does not reach workers, so what the supervisor's host of client plugins stores
// itself (its plugins' tables and the person's lists, host/storage-keys.ts: no credential, token or key) is one for
// frames and pages in this browser, and stays; in Safari it goes with the frames. That Safari itself drops exactly
// this and keeps exactly the rest is not shown here.
//
// THREE PASSKEYS, AND NO FOURTH, ON CHROMIUM'S DEVICE: with three held it refuses to make another at once
// ("NotAllowedError", measured: the fourth account's sign-up ended "The passkey was not made" twice). The walk makes
// four accounts, so before the fourth is made the first account's passkey, which no later line uses, is taken off
// every window's device, and line 9.1 says so. A person's device has no such limit.
// AND A NAME TYPED AT THE SIGN-IN PAGE, for an account that page does not list, is answered by whichever passkey
// Chromium's device lists first, where a person picks theirs from the browser's list; a passkey copied to the
// window gives no secret (above), and the vault's page then asks for a password nobody has. So the fourth
// account's window is left with that account's passkey alone, and line 9.1 says that too.
//
// THE CHAIN is the keeper's (packages/system/MultiAuth/ui/e2e/chain.mjs: no test flag, every visitor signs in,
// sign-up open), with this tree's Supervisor package installed on it. Four accounts are made on it.
//
// FAULT IT IS HELD AGAINST (planted in host/entered-as.ts `nothingLeft`, built and installed in place of the tree's
// page): the short path taken whenever the frame's own record names an account, its note and the vault's frame not
// compared. 4.1 fails: after the other account's row is pressed the wallet's page still says the account before,
// while its host takes the browser for the new one; 4.2 fails the same way, loaded again. With the short path never
// taken (head before gofractally/psibase#2810), 1.4, 4.3 and 4.6 fail: `sites` is asked once in each load.
// AND (planted in host/sign-out.ts `signOutOf`): the account noted for the sign-in pages only where the frame finds
// no record under their record's name (head before gofractally/psibase#2831's first half). 3.2 fails: the wallet B
// opens says A.
// AND (planted in signed-mark.ts `signedButApart`): a frame taken to see the sign-in pages' record wherever a record
// of that name is in its storage (head before gofractally/psibase#3190). 6.5 fails: Home's "Sign in" leads straight
// into Home as B, the vault's page having asked once whether Home may use B; 6.6 fails: nobody was asked for the
// passkey. AND (planted in Vault ui/src/page.ts `start`): `ownPageStarts` not called. 6.2 fails, and nothing else:
// the key stays. AND (planted in Vault ui/src/frame.ts): the account's epoch not raised when the dock is left. 2.4
// fails: the wallet sends, the chain takes the transaction and the page goes on to the token's; 6.2 fails too (no
// key is behind its account then). AND (planted in sign-in/probe-answer.ts `answerFor`): the kept-apart rule asked
// before "the asker was left". 2.5 fails: Home is told that the browser is signed in, and the new tab goes to the
// sign-in page and rests there.
// AND THE LINES OF 7 TO 9 (gofractally/psibase#3208), each fault planted in the page named, built and installed in
// place of the tree's:
//   sign-in/main.ts `start`: a round nobody pressed for that finds no session of the sign-in pages' own is not sent
//     straight back. 9.5 fails: the tab rests on the sign-in page.
//   Vault enter/page.ts: the sign-in page's word that its record has the app entered as the account is taken as
//     given, sent or not. 7.4 fails: the vault's own page asks no time.
//   Home main.ts: the tab's note of the round it made is not let go when the frame says the account.
//     7.2, 7.8, 8.2, 8.3 and 9.4 fail: the note is still kept.
//   sign-in/main.ts `enterApp`: the round never goes on without a login. 8.3 fails, and nothing else: Home comes
//     back by its note, the sign-in page, the name typed and the passkey.
//   sign-in/adopt-tries.ts: the vault's refusal tried again as it was before (eight tries, most of a second apart).
//     8.3 fails, on the count alone.
//   sign-in/main.ts `resumeHandOver`: the app's login taken back whatever the round found there. 7.6 fails: Home's
//     host takes the browser for nobody (and 7.7, 7.8 and 8.1 after it, where the walk stops).
//   Vault enter/again.ts `givenAgain`: the epoch the record says not compared with the one that stands. 7.6 fails:
//     Home acts as B with no question, on a record that says no epoch (and 7.7 after it: nothing is left to ask).
//     THE EPOCH TERM'S OWN LINE IS 7.6. 7.5 holds under that fault: after "Sign out" the sign-in pages' record no
//     longer has Home entered as B and the vault's own key for B is gone, so the rule that gives again is not come
//     to.
//   left-list.ts `takeUpLeft` and sign-in/main.ts (the question's "Log out"): an app left by its own "Log out"
//     stays entered in the sign-in pages' record. 7.1 fails, where the "Log out" is pressed (the wallet is entered
//     again at once), and the walk stops there.
//   sign-in/device.ts `accountFor`: an app that was left (the record says "") taken for one never chosen, so that
//     the wallet and Home are entered as whoever the browser is signed in as. 6.5 FAILS FIRST: Home's "Sign in"
//     leads straight into Home as B with no row of the sign-in page (the passkey is still asked for). 7.1 fails (the
//     wallet after its "Log out": not in 90 s), AND A RUN STOPS THERE. LET GO ON (GO_ON=1), 7.5 FAILS AS 6.5 DID:
//     Home's "Sign in" leads straight into Home as B after "Sign out" and Safari's restart. (And 8.1: the sign-in
//     page shows no way to a new account; the lines of 8 and 9 that stand on its account fail after it.)
//     NO FAULT WAS FOUND THAT TURNS 7.5 AND NOT 6.5. What 7.5 holds is held three deep: the sign-in pages' record,
//     the key the vault's own pages forget, and the epoch.
//     OF THE WALLET THAT IS NOT WHAT A RUN RECORDS NOW: under this fault only Home, the dock, is entered as whoever
//     the browser is signed in as, and for the wallet the visitor is asked which account. What 7.1 does then: NOT RUN.
//   Vault keystore.ts `keptStands`: a key kept before its account signed out stands, the epochs not compared. 6.2
//     fails, and nothing else: 6.3, 6.5, 6.6 and 7.5 hold (the sign-in page's "Log in as" asks for the passkey
//     whatever the vault's own pages keep).
// AND THE SIGN-IN PAGE'S NOTE (7.6, 7.9 to 7.12, 9.6), each fault planted in the page named, built and installed in
// place of the tree's:
//   Vault enter/again.ts `noteDecides` and `takeEntered`: the note asked for and honoured whether or not the address
//     carries a mark, the marks not compared. 7.10 fails: in a round a person pressed for the vault's own page asks
//     no time, a note an earlier round left having been taken for this round's; 9.6 fails: the node was asked twice
//     for a note that was not there (and 7.11 after 7.10: the note it needs is gone).
//   Vault enter/again.ts `takeEntered`: the note's mark not compared with the address's. 7.11 fails, and nothing
//     else: the vault's own page gives Home's pages B's keys at an address whose mark is not the note's.
//   Vault enter/again.ts `givenAgain`: the note asked for before the page's own records are known to say the grant.
//     7.6 and 7.9 fail: the node was asked for the note in a round where the record did not say it (and 7.10 and
//     7.11 after them: the note is gone).
//   Vault enter/again.ts `noteDecides` and `takeEntered`: the note asked for with no mark in the address, the marks
//     compared all the same. 7.10 fails: the node was asked for the note in a round a person pressed for; 9.6 fails:
//     it was asked twice for a note that was not there (and 7.11 after 7.10).
//   sign-in/enter.ts `vaultPageAddress`: the note's mark not put in the address. 7.9 fails: the address carries no
//     mark; 9.6 fails: the node was never asked for the note; and Home comes back by itself nowhere (7.2, 7.8, 7.12,
//     8.2, 8.3 and 9.4 fail; 7.11 has no mark to change).
//   Vault enter/again.ts `takeEntered`: a note that was taken is left with the node again. 7.11 fails: the note is
//     still there after it was asked for; 7.12 fails: the same address is given Home's keys a second time.
//   Vault enter/chosen.ts `chosenFor`: the note of a press asked for in a round nobody pressed for too. 9.6 fails,
//     and nothing else: ten such questions, one of them answered with a note that a press had left.
// 9.2 HAS NO FAULT BUILT AGAINST IT: what holds it is Home's rule for a round made by itself (Home ui/src/desk.ts
// `comesBack`) and the tab's note of the round it made (common-lib account.ts), each with unit tests of its own.
// AND THE NOTE'S OWN PARAGRAPHS (planted in Home ui/src/desk.ts `noteLines`, built and installed in place of the
// tree's): a hint that is not there drawn all the same. 7.6, 7.9, 9.2 and 9.5 fail, wherever Home rests at its note:
// one of its two paragraphs has no words in it (and 7.11 after 7.9, which kept no address for it).
// AND THE ADDRESS TWICE (7.13, 7.14; gofractally/psibase#3237), each fault planted in the Supervisor's sign-in page,
// built and installed in place of the tree's:
//   sign-in/once-more.ts `onceMore`: the code as it was, a login made anew whether or not a key is kept. 7.13 fails:
//     the node was asked to end a login once, Home does not act as B again (the tab rests at the sign-in page's
//     screen) and Home's host takes the browser for nobody; 7.14 fails: the node was asked to end a login once, and
//     the passkey was asked for. Nothing else fails.
//   sign-in/main.ts `start`: the page's mark of its one try not set where the visit goes on with the session the
//     app has. 7.13 and 7.14 fail, and nothing else: the second visit was not taken for a visitor sent straight
//     back, which is the lines' own proof that they show anything.
// THE LINES REWRITTEN SINCE THOSE FAULTS WERE BUILT: 7.10, 7.11b (new), 7.14, 8.2 and 9.1, and 7.11's place in the
// walk (gofractally/psibase#3359, #3252, #3413). The lists above say what each fault did to the lines AS THEY WERE.
// NO FAULT HAS BEEN BUILT AGAINST THE LINES AS THEY ARE. What each is expected to turn, BY READING, until one is:
//   Vault enter/again.ts `noteDecides` and `takeEntered`: the note asked for and honoured whether or not the address
//     carries a mark, the marks not compared. 7.10: the vault's own page gives Home's pages B's keys at an address
//     that carries no mark (and 7.11 after it: the note it needs is gone).
//   Vault enter/again.ts `noteDecides` and `takeEntered`: the note asked for with no mark in the address, the marks
//     compared all the same. 7.10: the node was asked for the note, and the note is gone (and 7.11 after it).
//   Vault enter/again.ts `takeEntered`: the note's mark not compared with the address's. 7.11, as before.
//   Vault enter/again.ts `takeEntered`: a note that was taken is left with the node again. 7.11 and 7.11b: the note
//     is still there after it was asked for; 7.12, as before.
//   sign-in/quiet-entry.ts `leavesNote`: no note left for the dock's own round a person pressed for (as it was before
//     #3359). 7.11b: the vault's own page asks once.
//   Vault enter/again.ts `givenAgain`: the grant given again on the page's own records, the note not asked for.
//     7.11b: the node was asked for the note no time.
//   Vault enter/again.ts `noteEntered`: one mark made and put in every note. 7.11b: the round's address carries the
//     mark of 7.9's round.
//   sign-in/once-more.ts `onceMore`, the code as it was (a login made anew whether or not a key is kept): 7.13 as
//     before; 7.14 NO LONGER (a key is kept at its second load, and rule 1 does the same there).
//   sign-in/main.ts `loginAnew`: the app's login ended and none made. 7.14: Home does not act as B again.
//   Supervisor arrive.ts `finish`: the app's entering page answered "done" where the frame is kept apart and the node
//     took the guest's login (as it was before #3413). 8.2: the note of the arrival is still held after the sign-up.
//   sign-in/main.ts `enterApp`: the round never goes on without a login. 8.2 as well as 8.3: the first start of
//     Safari after a sign-up is where the login is first tried now.
//   9.1 holds nothing of the product: its checks are of the state the walk makes there.
// AND SINCE: 3.1, 6.6 and 8.1 end when Home ACTS as the account (at 6.6, above), and `safariEnded` knows where Safari
// is still as the walk ended it (at 8.3). No hold line of the product changed with either; what 7.2, 7.8 and 8.2
// say beside what they hold is told and held nowhere.
// AND gofractally/psibase#3452 (7.15, and the note at 6.6): no fault has been
// planted against these, and none is claimed. By reading, with the Supervisor's sign-in page as it was before that
// mend (sign-in/main.ts `signIn` telling the vault of the choice and dropping nothing) 7.15 fails at the note, which
// stands, every time, since the frame that would drop it is held back; and 6.6 holds all the same, for there the
// frame's own drop has come by the time Home acts.
// THE WRONG-EXPECTATION LINES (PLANTS=1), in the form of partition.mjs beside this file: TWO IN ALL (`WRONG_LINES`),
// 7.15's two lines made by `hold`, and no other line of this walk. Each is held as it is, and with PLANTS=1 a wrong
// expectation is held too, in the same comparison at the same line, which must then turn red; the walk says so of
// each and goes on. The two: whether the note that the dock was left stood once the pressed log-in had ended in Home
// (wrong: it stood), and what Home took to act as B again after Safari's end (wrong: one press and no passkey, which
// is what a person met before the mend). Such a walk ends well only if both were reached and both turned red
// (`wrongEnd`, which counts them against `WRONG_LINES`). WHAT THAT SHOWS, AND WHAT NOT: a line that held what is
// right is red for another expectation by construction, so such a run shows that the two lines were REACHED and
// what was read at each. It does not show that a fault of the pages would be seen at them.
//
// HOME'S HOST REFUSING TO END ITS SESSION (HOME_REFUSES=1). OPEN: WRITTEN BY READING AND NOT RUN YET; no line of it
// is shown until a run is made. With the switch the walk plants a refusal ahead of the "Sign out" of 2.1 and of 6.4,
// in the browser, as sign-out-every-app.mjs plants one for another app's host: the request that tells Home's host to
// drop its session cookie is answered 500 and never reaches the node. Home's own frame cannot do the sign-out then,
// and Home's page sends the tab to the sign-in page, which asks. HELD AT 2.1 AND AT 6.4 THEN: the refusal was met;
// the sign-in page asked, once, BEFORE Home was nobody's, and its question names the account (read from the
// question's own element); the refusal is lifted before the question is answered, and Home is nobody's after the
// press. THE SIGN-OUT IS THEN THE SIGN-IN PAGE'S PRESS (Supervisor ui src/sign-in/leave-press.ts: for the dock, open
// as an account, the person's sign-out), AND THE LINES AFTER IT HOLD OF THAT PRESS WHAT THEY HOLD OF HOME'S OWN
// "SIGN OUT": 2.2 to 2.5, and 6.5 and 6.6. 6.1 is left to Home's own frame, so that 6.2 and 6.3 stand on what they
// stood on.
// EXPECTED BY READING, until it is run:
//   - 2.2 and 2.3 HOLD in such a run, and are not on the open list for it (`OPEN_ON_HEAD`): a sign-in page has been
//     opened by then, the question's, and its press ends the session at the wallet's host itself (the wallet was
//     entered by a round of the sign-in page, so the sign-in pages' record lists it).
//   - 2.4, 2.5, 6.5 and 6.6 hold as they do without the switch.
//   - NOT KNOWN: what the lines of 7 to 9 show after such a 6.4, and whether 9.6 counts the planted answers among
//     the requests that failed.
// WHAT A RUN OF IT NEEDS: the chain named above, the keeper's, where a new person gets an account from the network's
// front page (walk-lib `signUp`: the sign-in page's way to a new account, the sign-up service's page, a passkey).
//
//   VAULT_PARTITIONED=1 FRAMES_PARTITIONED=1 VAULT_APPROVE=1 [HASHED_USER=1] [PLANTS=1] [HOME_REFUSES=1]
//       node --import <a folder that holds partitioned.mjs beside playwright-core>/partitioned.mjs sign-out-kept-apart.mjs
import { ROOT, handOff, originOf } from "../../../../system/MultiAuth/ui/e2e/chain-lib.mjs";
import { atRest } from "../../../../system/MultiAuth/ui/e2e/press.mjs";
import { ENGINE, HOME, T, accountMenu, check, closeBrowser, counts, freeName, homeState, hostOf, notes, outcomeOf, person, press, red, reds, signUp, step, tally, type, until, words } from "../../../../system/MultiAuth/ui/e2e/walk-lib.mjs"; // prettier-ignore
import { kindOf, numberText } from "../../../Tokens/ui/e2e/names.mjs";

const SWITCHES = ["VAULT_PARTITIONED", "FRAMES_PARTITIONED", "VAULT_APPROVE"];
if (ENGINE !== "chromium" || SWITCHES.some((name) => process.env[name] !== "1")) {
    console.error(`usage: ${SWITCHES.map((name) => `${name}=1`).join(" ")} [HASHED_USER=1] [PLANTS=1] [HOME_REFUSES=1] node --import <a folder that holds partitioned.mjs beside playwright-core>/partitioned.mjs sign-out-kept-apart.mjs\n(Chromium only: the loader is packages/user/Vault/e2e/partitioned.mjs, and the chain is the keeper's)`);
    process.exit(2);
}

// OPEN ON HEAD. The lines named here, by their ids, each with the issue it is open under, FAIL on head. They are
// walked and held as every other line. One that fails is printed in full with "OPEN (issue N)" where "FAIL" would
// stand, and is counted apart. ONE THAT HOLDS IS A FAILURE ("no longer open"): the day the hole is mended it is taken
// off this list, or the walk is red. Nothing else is softened: the walk passes only if every other line held AND
// every line named here failed.
//   2.2, 2.3 (issue 2831): after Home's "Sign out" in a browser that keeps the frames apart, the wallet at its own
//        address goes on as the account that left UNTIL A SIGN-IN PAGE IS OPENED in that browser (nobody has opened
//        one yet). (3.2 to 3.4 were on this list: the next person got the wallet of the one who left. They hold
//        since the frame that does Home's sign-out notes the account for the sign-in pages whatever record it finds,
//        host/sign-out.ts: B passes a sign-in page to sign up, and that page ends A's session at the wallet's host.)
//   9.3 (issue 3208): an account that signed up and met no sign-in page while the note of its arrival lived is in no
//        record of the sign-in pages; after Safari ends, Home has nothing to come back by, and says so.
//        OPEN FOR THE STATE THE WALK MAKES IN 9.1 (a sign-up whose guest login the node did not take), NO LONGER FOR
//        A SIGN-UP AS IT GOES NOW: since gofractally/psibase#3413 the sign-up's own round passes a sign-in page, which
//        takes the arrival up, and such an account comes back by itself (8.2). The state still arises wherever that
//        login is not taken, and for an account made before #3413 that has met no sign-in page since.
const OPEN_ON_HEAD = { "2.2": "2831", "2.3": "2831", "9.3": "3208" }; // prettier-ignore
// WITH HOME_REFUSES=1 (the head of this file; not run yet) 2.2 and 2.3 are taken off the list: by reading, they hold in
// such a run, a sign-in page having been opened and its press having ended the session at the wallet's host.
const HOME_REFUSES = process.env.HOME_REFUSES === "1";
if (HOME_REFUSES) for (const id of ["2.2", "2.3"]) delete OPEN_ON_HEAD[id];

// THE WRONG-EXPECTATION LINES (PLANTS=1): the head of this file says what they are and what they do not show.
const PLANTS = process.env.PLANTS === "1";
/** Each wrong expectation that was held: its line, in words, and whether it turned red. */
const wrong = [];
const same = (found, expected) => JSON.stringify(found) === JSON.stringify(expected);
/** HELD: `found`, what was read, is what is `wanted`, or the line fails here, saying both. `fault`: the wrong expectation of this line. */
const hold = (what, found, wanted, fault) => {
    if (!same(found, wanted)) throw new Error(`${what}: found ${JSON.stringify(found)}, where ${JSON.stringify(wanted)} is held`);
    if (!PLANTS) return;
    const turned = !same(found, fault);
    wrong.push({ what, red: turned });
    console.log(`     WRONG EXPECTATION, ${what}: ${JSON.stringify(fault)} held in place of ${JSON.stringify(wanted)}: ${turned ? "RED at this line, as it must be" : "NOT RED: THIS LINE HOLDS NOTHING"}`);
};
/** The wrong expectations the walk has (7.15's two): a run with PLANTS=1 ends well only if every one of them was reached. */
const WRONG_LINES = 2;
/** For the walk's end with PLANTS=1: every wrong expectation that was held, RED or NOT RED, and whether the run ends well for them (each was reached, and each turned its line red). */
const wrongEnd = () => {
    if (!PLANTS) return { lines: "", well: true };
    const well = wrong.length === WRONG_LINES && wrong.every((one) => one.red);
    return {
        lines: `THE WRONG-EXPECTATION LINES (PLANTS=1): ${wrong.length} of ${WRONG_LINES} were held, each in place of what is right, at its own line:${wrong.map((one) => `\n   ${one.red ? "RED    " : "NOT RED"} ${one.what}`).join("")}\n${well ? "EVERY WRONG EXPECTATION TURNED ITS LINE RED." : "NOT EVERY WRONG EXPECTATION WAS REACHED AND RED: see above."}`,
        well,
    };
};

const WALLET = "tokens";
const AT = { wallet: `${WALLET}.${ROOT}`, home: `home.${ROOT}`, signIn: `supervisor.${ROOT}`, vault: `vault.${ROOT}` };
/** One of the two accounts: its name, and the ways it is written (its spelling; the text of its number, where that is another). */
const account = (name) => ({ name, spellings: [...new Set([name, numberText(name)])] });
const A = account(freeName("w1"));
const B = account(freeName("w2"));
// (The two who sign up for the lines of 8 and 9: they open no wallet, and are not looked for in what it says.)
const C = account(freeName("w3"));
const D = account(freeName("w4"));
const cast = [A, B];
/** Whether `text` names `who`, BY THE ACCOUNT'S NUMBER. */
const names = (text, who) => {
    try {
        return typeof text === "string" && text !== "" && numberText(text) === numberText(who.name);
    } catch {
        return false;
    }
};
const said = [];
/** The ids of the lines on the list at the top that failed, as the list says they do. */
const openFailed = [];
/** Runs in every document: the wallet's own page, at the top of its tab, tells the walk when a name first stands in what it shows. */
const tellsWhoItNames = ([app, spellings]) => {
    if (window.top !== window || !location.hostname.startsWith(`${app}.`)) return;
    const told = new Set();
    const look = () => {
        const text = document.querySelector("main")?.textContent ?? "";
        for (const spelling of spellings) {
            if (told.has(spelling) || !text.includes(spelling)) continue;
            told.add(spelling);
            window.__walkSaid?.(spelling);
        }
    };
    new MutationObserver(look).observe(document, { subtree: true, childList: true, characterData: true });
};
/**
 * Runs in every document: the vault's own page on the way into an app, at the top of its tab, tells the walk when it
 * SHOWS ITS CONTROL (it stopped, and asks), each question once: its title and the control's words.
 */
const tellsWhatItAsks = () => {
    if (window.top !== window || !location.hostname.startsWith("vault.") || location.pathname !== "/grant.html") return;
    let last = "";
    const look = () => {
        const act = document.getElementById("act");
        if (!act || act.hidden) return void (last = "");
        const title = document.getElementById("title")?.textContent ?? "";
        const label = act.textContent ?? "";
        if (`${title}\n${label}` === last) return;
        last = `${title}\n${label}`;
        window.__walkAsked?.(title, label);
    };
    new MutationObserver(look).observe(document, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ["hidden"] });
};
/**
 * Runs in a document at the top of a tab, on its origin's storage as it is: WHAT A FRAME OF THIS ORIGIN STORED UNDER
 * ANOTHER ORIGIN'S PAGE is deleted (`marked`: how such a name is told), the stored items and the databases. What the
 * origin's own pages stored is not touched. How many of each went, and how many are left that are so named.
 */
const framesStorageGone = async (marked) => {
    const is = (name) => typeof name === "string" && new RegExp(marked).test(name);
    const named = () => Array.from({ length: window.localStorage.length }, (_, i) => window.localStorage.key(i)).filter(is);
    const items = named();
    for (const key of items) window.localStorage.removeItem(key);
    const kept = async () => (await indexedDB.databases()).map((one) => one.name).filter(is);
    const databases = await kept();
    for (const name of databases)
        await new Promise((ok, no) => {
            // (Every tab was left before this: a database is let go once what held it open has ended. No longer than 30 s.)
            const late = setTimeout(() => no(new Error(`the database ${name} is still held open after 30 s`)), 30000);
            const asked = indexedDB.deleteDatabase(name);
            asked.onsuccess = () => (clearTimeout(late), ok());
            asked.onerror = () => (clearTimeout(late), no(asked.error));
        });
    return { items: items.length, databases: databases.length, left: named().length + (await kept()).length };
};
/**
 * Runs in a file of the vault's host that runs no script, on the vault's own storage: THE VAULT'S OWN RECORD THAT `app`
 * WAS GIVEN one of `spellings` IS MADE AS IT WAS WRITTEN BEFORE IT SAID AT WHICH EPOCH (Vault enter/make-grant.ts: its
 * `epoch` is taken out; the rest of it stays as it is). How many such records there are, how many said an epoch, and
 * how many still do; and what each said (`was`). WITH `epoch`, the other way: that epoch is written into it again.
 */
const recordFromBefore = async ({ spellings, app, epoch }) => {
    // (Not opened where it is not there: opening would make an empty one, which the vault's pages could not use.)
    if (!(await indexedDB.databases()).some((one) => one.name === "psibase-vault")) return { found: 0, said: 0, left: 0, was: [] };
    const db = await new Promise((ok, no) => {
        const asked = indexedDB.open("psibase-vault");
        asked.onsuccess = () => ok(asked.result);
        asked.onerror = () => no(asked.error);
    });
    try {
        const records = (mode, fn) =>
            new Promise((ok, no) => {
                const tx = db.transaction("vaults", mode);
                const asked = fn(tx.objectStore("vaults"));
                tx.oncomplete = () => ok(asked.result);
                tx.onabort = tx.onerror = () => no(tx.error);
            });
        // (`partition:<the chain>:<the account>:<the app>`.)
        const mine = async () =>
            (await records("readonly", (store) => store.getAll())).filter((one) => {
                const [kind, , account, of, ...more] = String(one?.id).split(":");
                return kind === "partition" && spellings.includes(account) && of === app && !more.length;
            });
        const before = await mine();
        for (const one of before) {
            const written = { ...one };
            if (epoch === undefined) delete written.epoch;
            else written.epoch = epoch;
            await records("readwrite", (store) => store.put(written));
        }
        return { found: before.length, said: before.filter((one) => one.epoch !== undefined).length, left: (await mine()).filter((one) => one.epoch !== undefined).length, was: before.map((one) => one.epoch) };
    } finally {
        db.close();
    }
};
/** Who the wallet's own host takes the browser for, asked by the wallet's page with the browser's cookies. */
const askedOfItsHost = async () => (await (await fetch("/common/whoami", { cache: "no-store" })).json()).account;
/** What the supervisor's frame sees from where it is: the signed-in cookie, the sign-in pages' record, its own note for the app. */
const seenByTheFrame = ({ app, written }) => {
    const kept = (key) => {
        try {
            return window.localStorage.getItem(key);
        } catch {
            return null;
        }
    };
    // (The legacy path's own scripts, as this document loaded them: the list is the document's, new with each load.)
    const legacy = performance.getEntriesByType("resource").filter((entry) => /\/assets\/(legacy-start|supervisor)-/.test(entry.name)).length;
    // (Which of this frame's own stored records name each of the two accounts: the records' names, never what they hold.)
    const naming = written.map((spellings) => {
        const keys = [];
        try {
            for (let i = 0; i < window.localStorage.length; i += 1) {
                const key = window.localStorage.key(i);
                const value = window.localStorage.getItem(key) ?? "";
                if (spellings.some((spelling) => value.includes(spelling))) keys.push(key);
            }
        } catch {
            // No storage here.
        }
        return keys.sort();
    });
    return { signed: document.cookie.split(/;\s*/).includes("__Host-SIGNED=1"), record: kept("psibase.accounts.v1") !== null, note: kept(`psibase.taken-up.v1.${app}`), legacy, naming };
};

const started = Date.now();
let p;
try {
    console.log(`the walk: chromium 1280x800, framed storage kept apart by the loader (${SWITCHES.map((name) => `${name}=1`).join(" ")}); A: ${kindOf(A.name)}; B: ${kindOf(B.name)}; the wallet's own address is ${originOf(WALLET)}`);
    p = await person("both", { width: 1280, height: 800 });
    await p.context.exposeBinding("__walkSaid", (source, spelling) => {
        const who = cast.find((one) => one.spellings.includes(spelling));
        if (who && source.frame === source.page.mainFrame()) said.push({ who, spelling });
    });
    await p.context.addInitScript(tellsWhoItNames, [WALLET, cast.flatMap((one) => one.spellings)]);
    /** What the vault's own page on the way into an app asked (`tellsWhatItAsks`), in the order it asked. */
    const questions = [];
    await p.context.exposeBinding("__walkAsked", (source, title, label) => void (source.frame === source.page.mainFrame() && questions.push(`"${words(title)}" ("${words(label)}")`)));
    await p.context.addInitScript(tellsWhatItAsks);
    /** The vault's own page on the way into an app, each time a tab came to it (the loader presses there). */
    let approvals = 0;
    const counted = (page) =>
        page.on("framenavigated", (frame) => {
            if (frame !== page.mainFrame()) return;
            try {
                const to = new URL(frame.url());
                if (to.host === AT.vault && to.pathname === "/grant.html") approvals += 1;
            } catch {
                // Not an address.
            }
        });
    p.context.pages().forEach(counted);
    p.context.on("page", counted);
    /**
     * What the vault's own pages asked the node for of the two notes a sign-in page leaves them (Vault transit.ts:
     * `entered`, the page's record has the app entered as the account; `chosen`, a press), in order, and how each
     * was answered: 200 with the note, 404 where none was there (a failed request in the browser's list). `quiet`:
     * the asking page's address said the round was one nobody pressed for.
     */
    const notesAsked = [];
    p.context.on("response", (response) => {
        try {
            const to = new URL(response.url());
            const slot = to.host === AT.vault ? /^\/common\/transit\/(entered|chosen)\/take$/.exec(to.pathname)?.[1] : undefined;
            if (!slot) return;
            let quiet = false;
            try {
                quiet = new URL(response.frame().url()).searchParams.get("quiet") === "1";
            } catch {
                // The page that asked is gone.
            }
            notesAsked.push({ slot, status: response.status(), quiet });
        } catch {
            // Not an address.
        }
    });
    /** Those for the sign-in page's note that its record has the app entered as the account, from the `from`th on; and how they were answered, in words. */
    const enteredAsked = (from) => notesAsked.slice(from).filter((one) => one.slot === "entered");
    const answered = (asks) => (asks.length ? `answered ${asks.map((one) => one.status).join(", ")}` : "never");
    /** Whether a note of the sign-in page's that its record has an app entered as an account is with the node now (the vault's host's cookie for it: its name, never what it holds). */
    const noteWaits = async () => (await p.context.cookies(originOf("vault"))).some((one) => one.name === "__Host-TRANSIT-entered" && one.value !== "");
    /** The addresses of the vault's own page on the way into an app that a tab came to, in order. */
    const vaultAddresses = [];
    const addressed = (page) =>
        page.on("framenavigated", (frame) => {
            if (frame !== page.mainFrame()) return;
            try {
                const to = new URL(frame.url());
                if (to.host === AT.vault && to.pathname === "/grant.html") vaultAddresses.push(to.href);
            } catch {
                // Not an address.
            }
        });
    p.context.pages().forEach(addressed);
    p.context.on("page", addressed);

    /**
     * A line of the walk, by its id, with what it cost said after it. A LINE THE LIST AT THE TOP NAMES is walked and
     * held as any other: failing, it is printed in full with "OPEN (issue N)" where "FAIL" would stand, and counted
     * apart; holding, it is a failure of the walk, which says to take it off the list.
     */
    const walked = async (id, label, fn, options) => {
        const from = { presses: p.presses, asked: p.asked.length, pushes: p.pushes.length, approvals, questions: questions.length };
        const cost = () =>
            `${p.presses - from.presses} presses; the passkey asked ${p.asked.slice(from.asked).map((a) => `${a.op}@${a.at}`).join(", ") || "nothing"}; ${p.pushes.length - from.pushes} transactions; the vault's own page on the way into an app ${approvals - from.approvals} time(s), where it asked ${questions.length - from.questions} time(s)`;
        const line = async () => {
            try {
                return `${await fn()} [${cost()}]`;
            } catch (e) {
                if (e instanceof Error) e.message = `${e.message} [${cost()}]`;
                throw e;
            }
        };
        const issue = OPEN_ON_HEAD[id];
        if (!issue) return step(p, `${id} ${label}`, line, options);
        let failed = false;
        const print = console.log;
        console.log = (first, ...rest) => print(failed && typeof first === "string" && first.startsWith("FAIL ") ? `OPEN (issue ${issue}) ${first.slice(5)}` : first, ...rest);
        try {
            return await step(
                p,
                `${id} ${label}`,
                async () => {
                    let said;
                    try {
                        said = await line();
                    } catch (e) {
                        failed = true;
                        throw e;
                    }
                    throw new Error(`NO LONGER OPEN: this line holds. Take ${id} off OPEN_ON_HEAD (issue ${issue}) at the top of this walk. What it said: ${said}`);
                },
                { fatal: false },
            );
        } finally {
            console.log = print;
            if (failed) openFailed.push(id);
        }
    };

    // ------------------------------------------------------------------ the wallet's own page
    /** Those of the two accounts the wallet's page names now, in what a person reads there. */
    const namedOn = async (page) => {
        const text = words(await page.locator("main").innerText({ timeout: 2000 }).catch(() => ""));
        return cast.filter((who) => who.spellings.some((spelling) => text.includes(spelling)));
    };
    /** The wallet's page says nobody is signed in to it. */
    const nobodyOn = (page) => page.locator('main [data-testid="sign-in-how"]').isVisible().catch(() => false);
    const theFrameUnder = async (page) => {
        const frame = page.frames().find((one) => one.url().startsWith(`https://${AT.signIn}/host.html`));
        return frame ? frame.evaluate(seenByTheFrame, { app: WALLET, written: cast.map((who) => who.spellings) }).catch(() => undefined) : undefined;
    };
    const wordsOfTheFrame = (seen) => {
        if (!seen) return "the supervisor's frame under it could not be asked";
        let noted;
        try {
            noted = JSON.parse(seen.note ?? "null")?.account;
        } catch {
            noted = undefined;
        }
        const whose = cast.find((who) => names(noted, who));
        const stored = cast.map((who, i) => `${who.name} in ${seen.naming[i].length ? seen.naming[i].slice(0, 8).join(", ") : "none"}`).join("; ");
        return `the frame under it sees the signed-in cookie: ${seen.signed ? "yes" : "no"}, the sign-in pages' record: ${seen.record ? "yes" : "no"}; its note of what it took up last names ${whose ? whose.name : seen.note === null ? "nobody (none)" : "another account"}; its own stored records that name an account: ${stored}`;
    };
    /** Nothing but `who` was said by the wallet's pages since `from`. */
    const saidOnly = (from, who, what) => {
        const others = [...new Set(said.slice(from).filter((one) => one.who !== who).map((one) => one.who.name))];
        check(others.length === 0, `${what}: THE WALLET'S PAGE SHOWED ${others.join(" and ")} (${said.slice(from).map((one) => one.who.name).join(", then ")})`);
    };
    /** What stands under the wallet's page now, in words: who its host takes the browser for, and what the frame under it sees. */
    const cookiesFor = async (app) => (await p.context.cookies(`${originOf(app)}/`)).map((cookie) => cookie.name).sort().join(", ") || "none";
    const under = async (page) =>
        `its host takes the browser for ${(await page.evaluate(askedOfItsHost).catch(() => undefined)) ?? "nobody"}; the browser's cookies (their names) for the wallet's host: ${await cookiesFor(WALLET)}; for the sign-in pages' host: ${await cookiesFor("supervisor")}; ${wordsOfTheFrame(await theFrameUnder(page))}`;
    /** The wallet's page says `who` now, and has said nobody else since `from`. What stands there, in words. */
    const standsAs = async (page, who, from, what) => {
        const now = await namedOn(page);
        const stands = hostOf(page) === AT.wallet ? await under(page) : `the tab is at ${hostOf(page)}`;
        check(now.length === 1 && now[0] === who, `${what}: the wallet's page says ${now.map((one) => one.name).join(" and ") || ((await nobodyOn(page)) ? "that nobody is signed in" : "no account")}, not ${who.name}; ${stands}`);
        try {
            saidOnly(from, who, what);
        } catch (e) {
            if (e instanceof Error) e.message = `${e.message}; ${stands}`;
            throw e;
        }
        return `the wallet's page says ${who.name} and has said nobody else; ${stands}`;
    };
    /** The row of `who` among the sign-in page's accounts, by one of `ways` ("Continue as", "Log in as"): the account read BY NUMBER. */
    const rowOf = async (page, who, ways) => {
        const rows = page.locator("#acct-list button >> visible=true");
        const texts = (await rows.allInnerTexts().catch(() => [])).map(words);
        const at = texts.findIndex((text) => ways.some((way) => text.startsWith(`${way} `) && names(text.slice(way.length + 1), who)));
        return at < 0 ? undefined : { row: rows.nth(at), text: texts[at] };
    };
    /**
     * ON THE WAY INTO THE WALLET as `who`, from the press or the address that began it until the wallet's own page
     * names an account or says nobody is signed in. What a screen on the way asks is answered as a person would, each
     * screen once: the sign-in page's "Continue as" for this account (`rowPressed`: the way began with a press on the
     * account's row, and no row is pressed again), and the one control of the vault's passkey page. The vault's page
     * that asks whether the app may use the account is the loader's to press. What was met, in words.
     */
    /**
     * A PAGE OF THE VAULT MET ON THE WAY (`at`: where the tab is): its one control pressed, each screen once; the page
     * that asks whether an app may use the account is the loader's to press, and only said. `seen`: what was met so
     * far (`met`, in words) and the screen last pressed (`acted`).
     */
    const theVaultsPage = async (page, at, seen) => {
        const title = words(await page.locator("#title").innerText({ timeout: 1000 }).catch(() => ""));
        if (at.pathname === "/grant.html") {
            if (title && !seen.met.includes(`the vault's page: "${title}"`)) seen.met.push(`the vault's page: "${title}"`);
        } else if (title && (await page.locator("#act:not([hidden])").isVisible().catch(() => false))) {
            const label = words(await page.locator("#act").innerText({ timeout: 1000 }).catch(() => ""));
            if (`${at.pathname}/${title}/${label}` !== seen.acted) {
                seen.acted = `${at.pathname}/${title}/${label}`;
                seen.met.push(`the vault's page "${title}": "${label}" pressed`);
                await press(p, page, page, "#act", `the vault's page, "${title}"`);
            }
        }
    };
    const toTheWallet = async (page, who, what, rowPressed = false) => {
        const seen = { met: [], acted: "" };
        const { met } = seen;
        let answered = rowPressed;
        await until(
            what,
            async () => {
                const at = new URL(page.url());
                if (at.host === AT.wallet) return (await namedOn(page)).length > 0 || (await nobodyOn(page));
                if (at.host === AT.vault) await theVaultsPage(page, at, seen);
                else if (at.host === AT.signIn && !answered) {
                    const asked = await rowOf(page, who, ["Continue as"]);
                    if (asked) {
                        answered = true;
                        met.push(`the sign-in page asked: "${asked.text}" pressed`);
                        await press(p, page, page, asked.row, `the sign-in page's question on the way into the wallet`);
                    }
                }
                return false;
            },
            120000,
        );
        return met.join("; ") || "nothing was asked on the way";
    };
    /** The wallet's own address, opened in `page` as a bookmark opens it, on to its page. Where the look at what it says begins, and what was met. */
    const byItsAddress = async (page, who, what) => {
        const from = said.length;
        await page.goto(`${originOf(WALLET)}/`).catch(() => {});
        return { from, met: await toTheWallet(page, who, what) };
    };
    /** The wallet's page loaded again in `page`: what its page and frames asked meanwhile, and where the look at what it says begins. */
    const loadedAgain = async (page) => {
        const seen = { from: said.length, versions: 0, files: 0, requests: 0, legacy: undefined };
        const heard = (request) => {
            const url = request.url();
            seen.requests += 1;
            if (request.method() === "POST" && url.includes("//sites.") && url.includes("/plugin-hashes")) seen.versions += 1;
            if (request.method() === "GET" && /\/plugin\.wasm(\?|$)/.test(url)) seen.files += 1;
        };
        page.on("request", heard);
        try {
            await page.reload();
            // (To where the frame under the page has answered it: the page is "Live" as an account only once the frame
            // has read who is entered, which it does after it took up what was left, or left that out. Not the
            // browser's "network idle": the frame keeps a worker that is never reported as finished.)
            await until(
                "the wallet's page, loaded again, says who it is and is live, or says that nobody is signed in",
                async () => hostOf(page) === AT.wallet && ((await nobodyOn(page)) || ((await namedOn(page)).length > 0 && (await page.locator('[role="status"]', { hasText: /^Live$/ }).first().isVisible()))),
            );
            seen.legacy = (await theFrameUnder(page))?.legacy;
        } finally {
            page.off("request", heard);
        }
        return seen;
    };
    /** The two lines of a load again: who the page says, and what that load asked of `sites`. */
    const again = async ([says, asked], page, who) => {
        let seen;
        await walked(
            says,
            `loaded again, the wallet's page says ${who.name} and nobody else, from the first thing it drew`,
            async () => {
                seen = await loadedAgain(page);
                return standsAs(page, who, seen.from, "loaded again");
            },
            { fatal: false },
        );
        await walked(
            asked,
            `that load asked sites no time for plugin versions: nothing was left to take up, and the legacy path was left out`,
            async () => {
                check(seen, "the wallet's page was not loaded again");
                const counted = `${seen.requests} requests in that load, ${seen.files} of them for a legacy plugin file; the frame loaded ${seen.legacy ?? "an unknown number of"} script(s) of the legacy path`;
                check(seen.versions === 0, `sites was asked ${seen.versions} time(s) for plugin versions (${counted})`);
                return `0 questions to sites; ${counted}`;
            },
            { fatal: false },
        );
    };
    /** `page` left on Home: the window a person is not using. */
    const leftOnHome = async (page) => {
        await page.goto(`${HOME}/`).catch(() => {});
        await until("Home in the window that is left", async () => hostOf(page) === AT.home && (await page.evaluate(() => !!window.__home).catch(() => false)));
    };
    const MENU = 'button[aria-label="Account menu"]';
    const row = (page, label) => page.locator('[role="menuitem"]', { hasText: new RegExp(`^\\s*${label}\\s*$`) }).first();
    /**
     * THE WALLET SWITCHED from `was` to `to` in `page`, at its own address: its account menu, "Switch account" (and
     * "Another account", where the menu lists accounts itself), `to`'s row among the sign-in page's accounts, and on
     * to the wallet's page. What stands there, in words.
     */
    const switched = async (page, was, to) => {
        const before = await byItsAddress(page, was, `the wallet's own page in this window, before the switch`);
        const first = await namedOn(page);
        check(first.length === 1 && first[0] === was, `before the switch the wallet's page says ${first.map((one) => one.name).join(" and ") || "no account"}, not ${was.name}: there is no switch from ${was.name} to walk; ${hostOf(page) === AT.wallet ? await under(page) : `the tab is at ${hostOf(page)}`}`);
        saidOnly(before.from, was, "before the switch");
        await press(p, page, page, MENU, "the wallet's bar: the account's button");
        await press(p, page, page, row(page, "Switch account"), 'the wallet\'s menu: "Switch account"');
        const where = await until("the accounts on the sign-in page, or the menu's own list of them", async () => (hostOf(page) === AT.signIn ? "the sign-in page" : (await row(page, "Another account").isVisible().catch(() => false)) ? "the menu's own list" : undefined));
        if (where === "the menu's own list") await press(p, page, page, row(page, "Another account"), 'the wallet\'s menu: "Another account"');
        const offered = await until(`the row of ${to.name} among the sign-in page's accounts`, async () => (hostOf(page) === AT.signIn ? rowOf(page, to, ["Continue as", "Log in as"]) : undefined));
        const from = said.length;
        await press(p, page, page, offered.row, `the sign-in page's accounts: "${offered.text}"`);
        const met = await toTheWallet(page, to, `the wallet's own page after "${offered.text}"`, true);
        return `"Switch account" led to ${where}; pressed "${offered.text}"; on the way: ${met}; ${await standsAs(page, to, from, `after "${offered.text}"`)}`;
    };

    // ====================================================================== 1
    await walked("1.1", `${A.name} signs up by passkey from the network's front page: in Home`, () => signUp(p, A.name));
    const windowOfA = p.page;
    /** A's passkey, by its id: the only one the device holds now. (Taken off the device before the fourth account is made: `offTheDevice`.) */
    const passkeysOfA = (await p.passkeys()).map((one) => one.credentialId);
    await walked("1.2", `${A.name} opens the wallet at its own address: its page says ${A.name} and nobody else; the browser keeps the frame under it apart from the sign-in pages`, async () => {
        const { from, met } = await byItsAddress(windowOfA, A, `the wallet's own page, opened by ${A.name}`);
        const stands = await standsAs(windowOfA, A, from, "opened at its own address");
        const seen = await theFrameUnder(windowOfA);
        check(seen, "no frame of the supervisor's host page is under the wallet's page");
        check(seen.signed && !seen.record, `THIS BROWSER DOES NOT KEEP THE FRAME UNDER THE WALLET'S PAGE APART (the signed-in cookie seen: ${seen.signed}; the sign-in pages' record seen: ${seen.record}): the walk would show nothing. Is the loader loaded before it?`);
        return `on the way: ${met}; ${stands}`;
    });
    await again(["1.3", "1.4"], windowOfA, A);

    // ====================================================================== 2
    /**
     * HOME_REFUSES=1 (the head of this file: OPEN, not run yet). From here until `stop`, the request that tells Home's
     * host to drop its session cookie is answered 500 in the browser and never reaches the node, as
     * sign-out-every-app.mjs plants it for another app's host. `refused`: when each was.
     */
    const homeRefuses = async () => {
        const refused = [];
        const theDrop = (to) => to.host === AT.home && to.pathname === "/common/set-host-cookie";
        const refusing = (route) => {
            if (route.request().method() !== "POST") return route.fallback();
            refused.push(Date.now());
            return route.fulfill({ status: 500, contentType: "text/plain", headers: { "access-control-allow-origin": originOf("supervisor"), "access-control-allow-credentials": "true" }, body: "refused (planted by the walk)" });
        };
        let stopped = false;
        await p.context.route(theDrop, refusing);
        return {
            refused,
            stop: async () => {
                if (stopped) return;
                stopped = true;
                await p.context.unroute(theDrop, refusing);
            },
        };
    };
    /**
     * `who` goes to Home in `tab` and presses its "Sign out": Home is nobody's. What the browser holds then, by name.
     * `refusing` (HOME_REFUSES=1, at 2.1 and 6.4): Home's host refuses to end its session until the sign-in page has
     * asked, so that the sign-out is that page's press. Held then: the refusal was met, and the sign-in page asked,
     * once, before Home was nobody's, naming `who`.
     */
    const signedOutAtHome = async (tab, who, refusing = false) => {
        p.page = tab;
        await tab.goto(`${HOME}/`).catch(() => {});
        await until(`Home as ${who.name}`, async () => hostOf(tab) === AT.home && names((await homeState(tab)).account, who));
        const planted = refusing ? await homeRefuses() : undefined;
        // (Where Home's own frame could not do it the tab goes to the sign-in page, which asks: answered, once, and said.)
        let asks = 0;
        let question = "";
        try {
            await press(p, tab, tab, (await accountMenu(p)).locator('[data-do="sign-out"]'), 'Home\'s account menu: "Sign out"');
            await until(`Home as nobody after "Sign out"`, async () => {
                if (hostOf(tab) === AT.home) return tab.evaluate(() => !!window.__home && window.__home.account === null).catch(() => false);
                if (!asks && hostOf(tab) === AT.signIn && (await tab.locator("#leave-go").isVisible().catch(() => false))) {
                    asks += 1;
                    if (planted) {
                        // (The refusal is over before the question is answered: the press is to be done whole.)
                        await planted.stop();
                        question = words(await tab.locator("#leave-title").innerText().catch(() => ""));
                    }
                    await press(p, tab, tab, "#leave-go", 'the sign-in page\'s question: "Log out"');
                }
                return false;
            });
        } finally {
            await planted?.stop();
        }
        let met = "";
        if (planted) {
            check(planted.refused.length > 0, `the refusal planted here was never met: nothing told Home's host to drop its session`);
            check(asks === 1, `Home took the sign-out as done and is nobody's, with nothing asked, while its host had refused ${planted.refused.length} time(s) to end its session`);
            check(who.spellings.some((spelling) => question.includes(spelling)), `the sign-in page's question does not name ${who.name}: it reads "${question}"`);
            met = `; Home's host refused ${planted.refused.length} time(s) to end its session, the sign-in page asked "${question}", and the refusal was lifted before its press`;
        }
        return `Home is nobody's; the sign-in page asked ${asks} time(s) on the way${met}; the browser's cookies (their names) then, for Home's host: ${await cookiesFor("home")}; for the wallet's host: ${await cookiesFor(WALLET)}; for the sign-in pages' host: ${await cookiesFor("supervisor")}`;
    };
    await walked("2.1", `${A.name} goes to Home and presses its "Sign out": Home is nobody's`, () => signedOutAtHome(windowOfA, A, HOME_REFUSES));
    /** The wallet's own address opened with nobody signed in, to where the tab rests: what stands there. */
    const openedByNobody = async (what) => {
        const from = said.length;
        await windowOfA.goto(`${originOf(WALLET)}/`).catch(() => {});
        const rest = await until(
            `${what}: the tab at rest`,
            async () => {
                if (hostOf(windowOfA) === AT.wallet) {
                    const now = await namedOn(windowOfA);
                    if (now.length) return { somebody: true, words: `the wallet's page, which says ${now.map((one) => one.name).join(" and ")}` };
                    return (await nobodyOn(windowOfA)) ? { words: "the wallet's page, which says nobody is signed in" } : undefined;
                }
                if (hostOf(windowOfA) !== AT.signIn) return undefined;
                const offers = (await windowOfA.locator("#signin .si-btn >> visible=true").allInnerTexts().catch(() => [])).map(words).filter(Boolean);
                return offers.length ? { words: `the sign-in page, which offers ${offers.map((one) => `"${one}"`).join(", ")}` } : undefined;
            },
            90000,
        );
        const stands = hostOf(windowOfA) === AT.wallet ? `; ${await under(windowOfA)}` : "";
        check(!rest.somebody, `${what}: the tab rests at ${rest.words}${stands}`);
        try {
            saidOnly(from, undefined, what);
        } catch (e) {
            if (e instanceof Error) e.message = `${e.message}; the tab rests at ${rest.words}${stands}`;
            throw e;
        }
        const goesOn = await rowOf(windowOfA, A, ["Continue as"]);
        check(!goesOn, `${what}: the sign-in page offers "${goesOn?.text}", with no passkey`);
        const session = (await p.context.cookies(`${originOf(WALLET)}/`)).find((cookie) => /(^|-)SESSION$/.test(cookie.name) && cookie.value);
        let whose;
        try {
            whose = session ? JSON.parse(Buffer.from(session.value.split(".")[1], "base64url").toString("utf8")).sub : undefined;
        } catch {
            whose = "(not a token that says whose it is)";
        }
        return { rest: rest.words, whose };
    };
    await walked(
        "2.2",
        `the wallet's own address, opened then: its page never says ${A.name}, the tab rests where nobody is signed in, and nothing there offers to go on as ${A.name} without the passkey`,
        async () => {
            const { rest, whose } = await openedByNobody("opened after the sign-out");
            return `the tab rests at ${rest}; the browser holds ${whose === undefined ? "no session of the wallet's host" : `a session of the wallet's host that names ${whose}`}`;
        },
        { fatal: false },
    );
    await walked(
        "2.3",
        `opened again: the same, and nobody was taken up: the browser holds no session of the wallet's host as ${A.name}`,
        async () => {
            const { rest, whose } = await openedByNobody("opened again after the sign-out");
            check(!names(whose, A), `the browser holds a session of the wallet's host that names ${whose}, after ${A.name} signed out and the wallet's address was opened twice`);
            return `the tab rests at ${rest}; the browser holds ${whose === undefined ? "no session of the wallet's host" : `a session of the wallet's host that names ${whose}`}`;
        },
        { fatal: false },
    );
    await walked(
        "2.4",
        `with nobody signed in the wallet at its own address sends nothing: no "Send" can be pressed there, or the chain takes no transaction and the wallet does not go on as if it had sent`,
        async () => {
            const tab = windowOfA;
            const to = handOff().chain.producer;
            const from = p.pushes.length;
            /** The transactions the browser pushed since the line began, and those of them the chain took. */
            const pushed = async () => {
                const made = p.pushes.slice(from);
                await Promise.all(made.map((one) => one.read));
                return { made: made.length, taken: made.filter((one) => outcomeOf(one) === "ok").length };
            };
            await tab.goto(`${originOf(WALLET)}/`).catch(() => {});
            const rest = await until(
                "the wallet's own address with nobody signed in: the tab at rest",
                async () => {
                    if (hostOf(tab) === AT.signIn) return (await tab.locator("#signin .si-btn >> visible=true").count()) ? "the sign-in page" : undefined;
                    if (hostOf(tab) !== AT.wallet) return undefined;
                    if (await nobodyOn(tab)) return "the wallet's page, which says nobody is signed in";
                    const now = await namedOn(tab);
                    return now.length ? `the wallet's page, which says ${now.map((one) => one.name).join(" and ")}` : undefined;
                },
                90000,
            );
            const send = tab.locator("main a, main button", { hasText: /^\s*Send\s*$/ }).first();
            if (hostOf(tab) !== AT.wallet || !(await atRest(tab, send))) return `the tab rests at ${rest}: there is no "Send" to press`;
            await press(p, tab, tab, send, 'the wallet\'s page: "Send"');
            const led = await until('what the wallet\'s "Send" leads to', async () => {
                if (hostOf(tab) !== AT.wallet) return `the tab went to ${hostOf(tab)}`;
                if ((await tab.locator("#send-to").isVisible().catch(() => false)) && (await tab.locator("#send-amount").isVisible().catch(() => false))) return "form";
                return (await nobodyOn(tab)) ? "the wallet's page says nobody is signed in" : undefined;
            });
            let outcome = `${led}: no form to fill in`;
            if (led === "form") {
                await type(p, tab, tab, "#send-to", to, "the Send form: To");
                await type(p, tab, tab, "#send-amount", "0.0001", "the Send form: the amount");
                const button = tab.locator('form button[type="submit"]').first();
                // (The form's button is live once the form has looked the account up: waited for, and no longer than 20 s.)
                const live = await until("the Send form's button, live", () => button.isEnabled(), 20000).catch(() => false);
                if (!live) outcome = `the form's button cannot be pressed; the form says "${words(await tab.locator("form").innerText().catch(() => "")).slice(0, 240)}"`;
                else {
                    await press(p, tab, tab, button, "the Send form: its button");
                    const seen = await until(
                        "what the press leads to",
                        async () => {
                            if (hostOf(tab) !== AT.wallet) return { words: `the tab went to ${hostOf(tab)}` };
                            if (/^\/token\//.test(new URL(tab.url()).pathname)) return { sent: new URL(tab.url()).pathname };
                            // ("Sending" is the page on its way: what it says next is the answer.)
                            const told = await tab.evaluate(() => [...document.querySelectorAll('[data-sonner-toast], [role="alert"], [role="alertdialog"], [role="dialog"]')].filter((one) => one.getClientRects().length > 0).map((one) => one.innerText.replace(/\s+/g, " ").trim()).filter(Boolean).join(" / ")); // prettier-ignore
                            return told && !/^Sending\b.{0,3}$/.test(told) ? { words: `the page said "${told.slice(0, 240)}"` } : undefined;
                        },
                        60000,
                    ).catch(() => ({ words: "60 s after the press the page had gone nowhere and said nothing new" }));
                    check(!seen.sent, `THE WALLET SENT WITH NOBODY SIGNED IN: it went on to ${seen.sent}; ${JSON.stringify(await pushed())}`);
                    outcome = seen.words;
                }
            }
            const cost = await pushed();
            check(cost.taken === 0, `THE CHAIN TOOK ${cost.taken} TRANSACTION(S) OF THE WALLET WITH NOBODY SIGNED IN (${outcome})`);
            return `the tab rests at ${rest}; "Send" pressed${led === "form" ? `, ${to} and 0.0001 typed` : ""}: ${outcome}; ${cost.made} transaction(s) pushed, none taken by the chain`;
        },
        { fatal: false },
    );
    await walked(
        "2.5",
        `Home, opened in a new tab then: the supervisor's page tells it that this browser is not signed in to it, and the tab stays at Home, nobody's, with its "Sign in"`,
        async () => {
            // (A new tab: the tab the sign-out was pressed in is not entered by itself again whatever it is told, common-lib account.ts `signOutHere`.)
            const tab = await p.context.newPage();
            try {
                // What Home's page is told when it asks whether this browser is signed in (the supervisor's /signed-in.html, framed by Home's page).
                const told = [];
                await tab.exposeBinding("__walkTold", (source, signedIn) => void (source.frame === tab.mainFrame() && told.push(signedIn)));
                await tab.addInitScript(() => {
                    if (window.top === window) window.addEventListener("message", (event) => event.data?.type === "PSIBASE_SIGNED_IN" && window.__walkTold?.(event.data.signedIn === true));
                });
                await tab.goto(`${HOME}/`).catch(() => {});
                await until("Home, opened in a new tab with nobody signed in, is told whether this browser is signed in", async () => told.length > 0 || hostOf(tab) !== AT.home, 30000);
                if (told[0] !== false || hostOf(tab) !== AT.home) {
                    // (A yes sends the tab through the sign-in page by itself: where it comes to rest is waited for, and said. To
                    // rest, and not closed before: a sign-in page takes up what was noted as it starts, and one closed at once
                    // would leave the sessions it was to end.)
                    const went = await until(
                        "the tab at rest where it was sent",
                        async () => {
                            if (hostOf(tab) === AT.home) return undefined;
                            if (hostOf(tab) !== AT.signIn) return `${hostOf(tab)}${new URL(tab.url()).pathname}`;
                            const offers = (await tab.locator("#signin .si-btn >> visible=true").allInnerTexts().catch(() => [])).map(words).filter(Boolean);
                            return offers.length ? `the sign-in page, which offers ${offers.slice(0, 4).map((one) => `"${one}"`).join(", ")}` : undefined;
                        },
                        20000,
                    ).catch(() => `${hostOf(tab)} (not at rest in 20 s)`);
                    throw new Error(`HOME WAS TOLD THAT THIS BROWSER IS SIGNED IN, after ${A.name} signed out of it; the tab was sent away and rests at ${went}`);
                }
                check(await atRest(tab, tab.locator('#welcome [data-do="sign-in"] >> visible=true').first()), `Home, told that the browser is not signed in, does not show its "Sign in"`);
                const entered = (await homeState(tab)).account;
                check(hostOf(tab) === AT.home && !entered, `the tab is at ${hostOf(tab)}, Home's account: ${entered}`);
                return `told "not signed in"; the tab rests at Home, nobody's, with its "Sign in"`;
            } finally {
                await tab.close().catch(() => {});
            }
        },
        { fatal: false },
    );

    // ====================================================================== 3
    /** What Home says of itself in `tab`: who the node names, who this device's supervisor says ("": nobody; null: not said), and whether the dock holds its apps back (null: it does not). */
    const homeSays = (tab) =>
        tab.evaluate(() => (window.__home ? { account: window.__home.account ?? null, device: window.__home.device ?? null, apart: window.__home.apart ?? null } : undefined)).catch(() => undefined);
    /**
     * HOME ACTS AS `who` in `tab`: the node names `who` to Home, this device's supervisor says `who` to it, and the
     * dock holds nothing back (its note is not shown). What `backInHome` waits for.
     * A WAY INTO HOME ENDS HERE, NOT AT THE NODE'S WORD (the head of this file, at 6.6). Home names the account as soon
     * as the node has answered, before the supervisor's frame under its page has entered the dock as that account.
     * That entry drops the note that the dock was left (`dockLeftNoted`), and for a way into Home with no press on a
     * sign-in page it alone does: a tab taken off Home in between leaves the note standing.
     */
    const actsAs = async (tab, who) => {
        if (hostOf(tab) !== AT.home) return false;
        const home = await homeSays(tab);
        return !!home && names(home.account, who) && names(home.device, who) && home.apart === null && !(await tab.locator("#note").isVisible().catch(() => false));
    };
    /** Where Home rests in each tab that is at it, in words: for a line that waited for Home to act as somebody and did not see it. */
    const homesRest = async () => {
        const rests = [];
        for (const open of p.context.pages()) {
            if (open.isClosed() || hostOf(open) !== AT.home) continue;
            const home = await homeSays(open);
            rests.push(home ? `Home says the node names ${home.account ?? "nobody"}, this device's supervisor ${home.device === null ? "has not said who" : `says ${home.device || "nobody"}`}, and the dock ${home.apart === null ? "holds nothing back" : "holds its apps back"}` : "Home has not said who is there");
        }
        return rests.join(" | ") || "no tab is at Home";
    };
    /**
     * Whether the supervisor's host holds THE NOTE THAT THE DOCK WAS LEFT (`__Host-ASKERLEFT`; Supervisor ui
     * src/left-list.ts, gofractally/psibase#3405): written by Home's "Sign out", it stands until the supervisor's frame
     * under Home's own page finds the dock entered as an account again (host/frame.ts `enter`), or until the person
     * comes back to the dock by their own doing on a sign-in page or by a sign-up (gofractally/psibase#3452), and
     * while it stands the page Home asks whether this browser is signed in says no. Its name only, never what it holds.
     */
    const dockLeftNoted = async () => (await p.context.cookies(`${originOf("supervisor")}/`)).some((cookie) => cookie.name === "__Host-ASKERLEFT" && cookie.value !== "");
    /**
     * `who` SIGNS UP IN THIS BROWSER, FROM HOME in `tab`, where nobody is signed in: Home's "Sign in", the sign-in
     * page's way to a new account, the sign-up service, the invite's page where the name is chosen, and the vault's
     * window, to its end: HOME ACTS AS `who` (`actsAs`). Answers the window Home is `who`'s in: the one its passkey was
     * made in.
     * `atTheNodesWord`: the sign-up is taken to have ended as soon as Home NAMES `who`, whatever this device's
     * supervisor says by then. For the one sign-up whose end the walk bends on purpose (9.1), and for no other.
     */
    const signsUpFromHome = async (tab, who, { atTheNodesWord = false } = {}) => {
        await tab.goto(`${HOME}/`).catch(() => {});
        await press(p, tab, tab, tab.locator('#welcome [data-do="sign-in"] >> visible=true').first(), "Home, signed out: Sign in");
        await tab.waitForURL((u) => u.host === AT.signIn && u.pathname === "/sign-in.html", { timeout: T });
        const first = tab.locator("#view-welcome:not([hidden]) #start-providers button").first();
        const listed = tab.locator('#acct-list button[data-signup="provider"]').first();
        await until("the sign-in page's way to a new account", async () => (await first.isVisible()) || (await listed.isVisible()));
        if (await listed.isVisible()) await press(p, tab, tab, listed, "the sign-in page's list of accounts: a new account");
        else await press(p, tab, tab, first, "the sign-in page: a new account");
        await tab.waitForURL((u) => u.host === `x-signup.${ROOT}`, { timeout: T });
        await press(p, tab, tab, "#providers button >> nth=0", "the sign-up service's page");
        await tab.waitForURL((u) => u.host === `invite.${ROOT}` && u.pathname.startsWith("/i/"), { timeout: T });
        await tab.locator("form #handle:not([disabled])").waitFor({ state: "visible", timeout: T });
        await type(p, tab, tab, "form #handle", who.name, "the invite's page: the name");
        await tab.waitForFunction((want) => document.getElementById("handle-says")?.textContent?.includes(`${want} is free`), who.name, { timeout: T });
        p.lastOpened = undefined;
        await press(p, tab, tab, 'form button[type="submit"]', "the invite's page: its button");
        // (The vault's window, to its end: as walk-lib.mjs `signUp` goes through it, one press a screen. The window before stays: its passkey answers only there.)
        let acted = "";
        return until(
            atTheNodesWord ? `the sign-up ending in Home as ${who.name}, by the node's word` : `the sign-up ending in Home, which acts as ${who.name} (the node names ${who.name}, this device's supervisor says ${who.name}, the dock holds nothing back)`,
            async () => {
                for (const open of p.context.pages()) if (!open.isClosed() && hostOf(open) === AT.home && (atTheNodesWord ? names((await homeState(open)).account, who) : await actsAs(open, who))) return open;
                const v = p.lastOpened && !p.lastOpened.isClosed() ? p.lastOpened : undefined;
                if (!v || hostOf(v) !== AT.vault || new URL(v.url()).pathname === "/grant.html") return undefined;
                const title = words(await v.locator("#title").innerText({ timeout: 1000 }).catch(() => ""));
                if (title !== "The account was not created" && (await v.locator("#act:not([hidden])").isVisible().catch(() => false))) {
                    const label = words(await v.locator("#act").innerText({ timeout: 1000 }).catch(() => ""));
                    if (`${title}/${label}` !== acted) {
                        acted = `${title}/${label}`;
                        await press(p, v, v, "#act", `the vault's window, "${title}"`);
                    }
                } else if (await v.locator("#fb-keep:not([hidden]) #fb-kept").isVisible().catch(() => false)) await press(p, v, v, "#fb-kept", "the vault's window: the passkey is kept");
                return undefined;
            },
            150000,
        ).catch(async (e) => {
            // (Where Home rests, for the line: a sign-up that ended at the node's word and not in a Home that acts is said as that.)
            if (e instanceof Error) e.message = `${e.message}; ${await homesRest()}`;
            throw e;
        });
    };
    let windowOfB;
    await walked("3.1", `${B.name} signs up in the same browser, from Home: one more passkey, Home as ${B.name}`, async () => {
        windowOfB = await signsUpFromHome(windowOfA, B);
        p.page = windowOfB;
        return `Home as ${B.name}, in ${windowOfB === windowOfA ? `THE WINDOW ${A.name}'S PASSKEY WAS MADE IN` : "the window its passkey was made in"}; the device holds ${(await p.passkeys()).length} passkeys`;
    });
    await walked("3.2", `${B.name} opens the wallet at its own address: its page says ${B.name}, and at no moment ${A.name}`, async () => {
        const { from, met } = await byItsAddress(windowOfB, B, `the wallet's own page, opened by ${B.name}`);
        return `on the way: ${met}; ${await standsAs(windowOfB, B, from, `opened by ${B.name} after ${A.name} signed out`)}`;
    }, { fatal: false }); // prettier-ignore
    await again(["3.3", "3.4"], windowOfB, B);

    // ====================================================================== 4
    // (BOTH WAYS, WHATEVER THE LINES OF 3 SHOWED: first to the account the wallet's page does not name now, then back.
    // Where 3 holds that is to A and back to B; where the wallet still says A, to B and back to A.)
    const shown = await namedOn(windowOfB);
    const first = shown.length === 1 && shown[0] === A ? B : A;
    const second = first === A ? B : A;
    const windowOf = (who) => (who === A ? windowOfA : windowOfB);
    const switchedTo = (id, to, from, how) =>
        walked(
            id,
            `${how} ${to.name}, by its own menu and ${to.name}'s row on the sign-in page (in the window ${to.name}'s passkey was made in): its page says ${to.name}, and never ${from.name} once that row is pressed`,
            async () => {
                await leftOnHome(windowOf(from));
                p.page = windowOf(to);
                return switched(windowOf(to), from, to);
            },
            { fatal: false },
        );
    await switchedTo("4.1", first, second, "the wallet is switched to");
    await again(["4.2", "4.3"], windowOf(first), first);
    await switchedTo("4.4", second, first, "and back to");
    await again(["4.5", "4.6"], windowOf(second), second);

    // ====================================================================== 6
    // THE SECOND ROUND (gofractally/psibase#3190), by B in the window B's passkey was made in. Home is B's since 3.1:
    // the wallet's switches of 4 changed the wallet's session and not who Home is.
    const tabOfB = windowOfB;
    /**
     * How many keys of `who` THE VAULT'S OWN PAGES keep on this device: counted, never read. Asked in whatever document
     * of the vault's address `tab` shows. (A database that is not there is not made by the look.)
     */
    const keysKeptFor = (tab, who) =>
        tab.evaluate(async (spellings) => {
            const asked = (request) => new Promise((ok, no) => ((request.onsuccess = () => ok(request.result)), (request.onerror = () => no(request.error))));
            if (!(await indexedDB.databases()).some((one) => one.name === "psibase-vault")) return 0;
            const db = await asked(indexedDB.open("psibase-vault"));
            try {
                if (!db.objectStoreNames.contains("vaults")) return 0;
                const all = await asked(db.transaction("vaults", "readonly").objectStore("vaults").getAll());
                return all.filter((one) => String(one?.id).startsWith("key:") && spellings.includes(one?.account)).length;
            } finally {
                db.close();
            }
        }, who.spellings);
    /** Home's "Sign in", pressed in `tab` with nobody signed in: to the row of `who` among the sign-in page's accounts (`row`), or to Home as somebody (`home`). */
    const signInPressed = async (tab, who) => {
        await tab.goto(`${HOME}/`).catch(() => {});
        await press(p, tab, tab, tab.locator('#welcome [data-do="sign-in"] >> visible=true').first(), "Home, signed out: Sign in");
        return until(
            `where Home's "Sign in" leads`,
            async () => {
                if (hostOf(tab) === AT.home) {
                    const entered = (await homeState(tab)).account;
                    return entered ? { home: entered } : undefined;
                }
                const row = hostOf(tab) === AT.signIn ? await rowOf(tab, who, ["Continue as", "Log in as"]) : undefined;
                return row ? { row } : undefined;
            },
            90000,
        );
    };
    /** From the sign-in page's row of `who`, pressed, to Home as `who`: the vault's pages on the way answered as a person would. What was met. */
    const intoHome = async (tab, who, offered) => {
        const seen = { met: [], acted: "" };
        await press(p, tab, tab, offered.row, `the sign-in page's accounts: "${offered.text}"`);
        await until(
            `Home as ${who.name} after "${offered.text}"`,
            async () => {
                const at = new URL(tab.url());
                if (at.host === AT.home) return names((await homeState(tab)).account, who);
                if (at.host === AT.vault) await theVaultsPage(tab, at, seen);
                return false;
            },
            120000,
        );
        return seen.met.join("; ") || "nothing was asked on the way";
    };
    const askedSince = (from) => p.asked.slice(from).map((one) => `${one.op}@${one.at}`);

    await walked("6.1", `${B.name} goes to Home and presses its "Sign out": Home is nobody's`, () => signedOutAtHome(tabOfB, B));
    await walked(
        "6.2",
        `the key the vault's own pages kept for ${B.name} is still on the device then, and is deleted as soon as a page of the vault opens`,
        async () => {
            // (A file of the vault's address that runs no script: no page of the vault starts by this look.)
            await tabOfB.goto(`${originOf("vault")}/common/whoami`).catch(() => {});
            check(hostOf(tabOfB) === AT.vault, `the tab is at ${hostOf(tabOfB)}, not at the vault's address`);
            const before = await keysKeptFor(tabOfB, B);
            check(before > 0, `the vault's own pages keep no key for ${B.name} after its "Sign out": there is nothing for a page of the vault to delete, and this line would show nothing`);
            await tabOfB.goto(`${originOf("vault")}/`).catch(() => {});
            await until(`no key kept for ${B.name} by the vault's own pages, its page being open (${before} kept before it opened)`, async () => hostOf(tabOfB) === AT.vault && (await keysKeptFor(tabOfB, B)) === 0, 20000);
            return `${before} kept before a page of the vault opened (sealed: its account had left since it was kept); none once the vault's own page had opened`;
        },
        { fatal: false },
    );
    await walked("6.3", `${B.name} comes back by the passkey: Home's "Sign in", "Log in as ${B.name}", the vault's page: Home as ${B.name}`, async () => {
        const from = p.asked.length;
        const led = await signInPressed(tabOfB, B);
        check(led.row, `Home's "Sign in" led straight into Home as ${led.home} after ${B.name}'s first "Sign out"; the passkey was asked ${askedSince(from).join(", ") || "nothing"}`);
        const met = await intoHome(tabOfB, B, led.row);
        const asked = askedSince(from);
        check(asked.some((one) => one === "get@vault"), `Home is ${B.name}'s again and the passkey was asked ${asked.join(", ") || "nothing"}`);
        return `the sign-in page offered "${led.row.text}"; on the way: ${met}; Home as ${B.name}`;
    });
    await walked("6.4", `${B.name} presses Home's "Sign out" again: Home is nobody's`, () => signedOutAtHome(tabOfB, B, HOME_REFUSES));
    const secondOut = { asked: p.asked.length, approvals };
    let offered;
    await walked(
        "6.5",
        `Home's "Sign in", pressed then by whoever holds the device: the tab rests at the sign-in page, which offers ${B.name} only with its passkey; Home is not entered and the vault's own page asks nothing`,
        async () => {
            const led = await signInPressed(tabOfB, B);
            const cost = `the passkey was asked ${askedSince(secondOut.asked).join(", ") || "nothing"}; the vault's own page asked ${approvals - secondOut.approvals} time(s) whether an app may use an account`;
            check(led.row, `HOME'S "SIGN IN" LED STRAIGHT INTO HOME AS ${led.home}, after ${B.name} had signed out: ${cost}`);
            check(led.row.text.startsWith("Log in as "), `the sign-in page offers "${led.row.text}": ${B.name} with no passkey; ${cost}`);
            check((await atRest(tabOfB, led.row.row)) && hostOf(tabOfB) === AT.signIn, `the sign-in page did not stay: the tab is at ${hostOf(tabOfB)}; ${cost}`);
            check(approvals === secondOut.approvals, `the tab rests at the sign-in page, but on the way ${cost}`);
            offered = led.row;
            return `the tab rests at the sign-in page, which offers "${led.row.text}"; ${cost}`;
        },
        { fatal: false },
    );
    await walked(
        "6.6",
        `${B.name} goes in again: the passkey is asked for before Home is ${B.name}'s`,
        async () => {
            const met = offered ? await intoHome(tabOfB, B, offered) : "no row of the sign-in page was pressed";
            await until(`Home as ${B.name}`, async () => hostOf(tabOfB) === AT.home && names((await homeState(tabOfB)).account, B));
            const asked = askedSince(secondOut.asked);
            check(asked.some((one) => one === "get@vault"), `HOME IS ${B.name}'S AGAIN after its second "Sign out", and the passkey was asked ${asked.join(", ") || "nothing"} since then (on the way: ${met})`);
            // THE LINE ENDS WHEN HOME ACTS AS B, NOT AT THE NODE'S WORD (`actsAs` says why): 7.1 takes this tab to the
            // wallet's own address next, and an app's own page drops nothing of the dock's.
            const named = Date.now();
            await until(`Home acting as ${B.name} (this device's supervisor says ${B.name}, and the dock holds nothing back), the node having named ${B.name}`, () => actsAs(tabOfB, B), 90000).catch(async (e) => {
                if (e instanceof Error) e.message = `${e.message}; ${await homesRest()}`;
                throw e;
            });
            const after = Date.now() - named;
            // HELD (gofractally/psibase#3452): the note that the dock
            // was left, written by the "Sign out" of 6.4, is gone once Home acts as B. The log-in is one B pressed for
            // ("Log in as", 6.5's row): the sign-in page drops the note at that press, and the frame's own drop has
            // come by now besides. (How long after the node's word Home acted stays told, not held.)
            check(
                !(await dockLeftNoted()),
                `THE NOTE THAT THE DOCK WAS LEFT (__Host-ASKERLEFT) IS STILL HELD though Home acts as ${B.name} again, by a log-in ${B.name} pressed for: neither the sign-in page at the press nor the frame under Home's page dropped it, and the page Home asks whether this browser is signed in says no while it stands (Home ACTED as ${B.name} ${after} ms after the node named ${B.name}; on the way: ${met})`,
            );
            return `on the way: ${met}; Home as ${B.name}; asked of the passkey since the second "Sign out": ${asked.join(", ")}; the note that the dock was left (__Host-ASKERLEFT) was not held once Home acted as ${B.name}; TOLD, NOT HELD: Home ACTED as ${B.name} ${after} ms after the node named ${B.name}`;
        },
        { fatal: false },
    );

    // ====================================================================== 7, 8, 9
    // SAFARI ENDED AND WAS STARTED AGAIN (gofractally/psibase#3208): see the head of this file.
    /** Whose frames' storage ends with Safari, and how a name a frame stored under another origin's page is told from the origin's own (the loader's mark before the name; the vault's own test switch's after it). */
    const THE_FRAMES = [
        { app: "supervisor", marked: "^\\{https://" },
        { app: "vault", marked: "@https://" },
    ];
    /** The hosts whose pages this walk opens at the top of a tab. */
    const AT_THE_TOP = ["home", WALLET, "supervisor", "vault"];
    /** The cookies the browser holds for those hosts: their names, each with its host's first label. Never what they hold. */
    const cookiesHeld = async () => (await p.context.cookies(AT_THE_TOP.map((app) => `${originOf(app)}/`))).map((cookie) => `${cookie.name} (${cookie.domain.replace(/^\./, "").split(".")[0]})`).sort().join(", "); // prettier-ignore
    /** Whether the supervisor's host holds the note of an arrival (arrived-list.ts: five minutes, until a sign-in page takes it up). */
    const arrivalNoted = async () => (await p.context.cookies(`${originOf("supervisor")}/`)).some((cookie) => cookie.name === "__Host-ARRIVED" && cookie.value !== "");
    /** The tab nobody uses any more (A left in 2.1): the deleting is done there, in a file of each host that runs no script. */
    const broom = windowOfA;
    /**
     * SAFARI IS STILL AS THE WALK ENDED IT LAST: set by `safariEnded` once its deleting is done, and TAKEN BACK BY THE
     * FIRST ADDRESS ANY TAB GOES TO after that (an http or https address at the top of a tab, the walk's own visits
     * among them; a tab that is new and stands at one already). While it stands no page of the network has run since
     * that end, so nothing can have been stored apart: `safariEnded` reads it to tell "nothing to delete, Safari is
     * still ended" from "nothing to delete, the loader is not loaded".
     */
    let stillEnded = false;
    const goesSomewhere = (page) => {
        const at = (address) => /^https?:/.test(address) && (stillEnded = false);
        at(page.url());
        page.on("framenavigated", (frame) => void (frame === page.mainFrame() && at(frame.url())));
    };
    p.context.pages().forEach(goesSomewhere);
    p.context.on("page", goesSomewhere);
    /** What `safariEnded` read of the cookies FIRST, the last time it ran (`cookiesHeld`: names, each with its host's first label). For a line that tells of it: 9.2. */
    let readFirst = "";
    /**
     * SAFARI ENDED AND WAS STARTED AGAIN, as this Chromium can play it. Every tab is left (no page, frame or worker of
     * the network lives: nothing is kept in a page's memory, and nothing writes again what is deleted), and what each
     * tab kept for itself is gone (its sessionStorage, for the hosts whose pages this walk opens at the top). Then
     * WHAT THE FRAMES OF THE SUPERVISOR'S AND OF THE VAULT'S ORIGIN STORED UNDER OTHER ORIGINS' PAGES IS DELETED, by
     * the names the loader and the vault's test switch keep it under. THE COOKIES STAY, and so does everything the
     * supervisor's and the vault's OWN pages stored. What went and what stayed, in words (names, never what they hold).
     *
     * WHERE SAFARI IS STILL AS THE WALK ENDED IT LAST (`stillEnded`: its deleting was done, and no tab has been to any
     * address since), there is nothing to delete, and that is said, not asked about: the line before stopped after its
     * own end of Safari and before it opened anything, and this line goes on from that end. Everywhere else, frames
     * that stored nothing apart are the walk's own fault (the loader is not loaded), and the line stops there.
     *
     * THE COOKIES ARE READ ONCE EVERY TAB HAS BEEN LED AWAY, AND AGAIN AT THE END, and the two readings are held to
     * be the same names. Not read while a page still lives: a living page's own code may write or drop a cookie a
     * moment later (the supervisor's frame under Home drops the note that the dock was left once it finds the dock
     * entered as an account, host/frame.ts `enter`), and a reading taken before that is not of the browser that
     * ended. Nothing is waited for: a tab led away has no document of the network left to run such code.
     */
    const safariEnded = async () => {
        // (Read first: this end's own visits to each host's file take the mark back.)
        const wasEnded = stillEnded;
        const tabs = p.context.pages().filter((page) => !page.isClosed());
        // EVERY TAB IS LED AWAY BEFORE THE COOKIES ARE READ, each seen there by its own address.
        for (const tab of tabs) {
            await tab.goto("about:blank").catch(() => {});
            check(tab.url() === "about:blank", `a tab could not be led away before the cookies were read: it is at ${hostOf(tab) || "an address with no host"}`);
        }
        const before = (readFirst = await cookiesHeld());
        for (const tab of tabs) {
            for (const app of AT_THE_TOP) {
                // (A file of the host that runs no script: no page of it starts by this.)
                await tab.goto(`${originOf(app)}/common/whoami`).catch(() => {});
                check(hostOf(tab) === `${app}.${ROOT}`, `a tab could not be taken to ${app}'s host to end what it kept: it is at ${hostOf(tab)}`);
                await tab.evaluate(() => window.sessionStorage.clear());
            }
            await tab.goto("about:blank").catch(() => {});
        }
        const gone = [];
        /** The hosts of whose frames nothing was stored apart, Safari being still as the walk ended it last. */
        const still = [];
        for (const { app, marked } of THE_FRAMES) {
            await broom.goto(`${originOf(app)}/common/whoami`).catch(() => {});
            check(hostOf(broom) === `${app}.${ROOT}`, `the tab could not be taken to ${app}'s host: it is at ${hostOf(broom)}`);
            const went = await broom.evaluate(framesStorageGone, marked);
            if (wasEnded && went.items + went.databases === 0) {
                still.push(app);
                continue;
            }
            check(went.items + went.databases > 0, `NOTHING OF ${app}'S FRAMES WAS STORED APART in this browser: there is nothing for Safari's end to delete, and the lines after it would show nothing. Is the loader loaded before the walk?`);
            check(went.left === 0, `${went.left} thing(s) ${app}'s frames stored are still there after they were deleted`);
            gone.push(`${went.items} stored item(s) and ${went.databases} database(s) of ${app}'s frames`);
        }
        await broom.goto("about:blank").catch(() => {});
        // THE DELETING IS DONE: Safari is as the walk ended it, from here until a tab goes to an address (`stillEnded`).
        // Set BEFORE the cookies are compared: a line that stops at that comparison has ended Safari all the same.
        stillEnded = true;
        const after = await cookiesHeld();
        check(after === before, `the browser's cookies are not what they were before Safari ended: ${before} -> ${after}`);
        const kept = `kept the supervisor's and the vault's own pages' storage and the cookies (${after || "none"})`;
        if (still.length === THE_FRAMES.length) return `SAFARI WAS STILL AS THE WALK ENDED IT LAST, and no tab had been to any address since (the line before stopped after its own end): nothing of the frames was stored apart and nothing was deleted, so what follows is THE FIRST OPENING AFTER THAT END, not one more end; ${kept}`;
        return `Safari ended and was started again: deleted ${gone.join(", ")}${still.length ? `; nothing of ${still.join(" and ")}'s frames, of which none was stored apart since the walk ended Safari last` : ""}; ${kept}`;
    };
    /** The account Home's tab notes a round made by itself for (common-lib account.ts `returnedQuietlyAs`: the tab's own sessionStorage); null: none. The tab is at Home. */
    const markOf = (tab) => tab.evaluate(() => window.sessionStorage.getItem("psibase.account.returned-quietly.v1")).catch(() => null);
    /**
     * HOME, LOADED in `tab` WITH NOTHING PRESSED, AT REST AT ITS NOTE FOR `who`: the node names `who`, this device's
     * supervisor says nobody, and the dock says so with its one press for the account, at rest; and the note draws
     * no paragraph that has no words in it (Home desk.ts `noteLines`). `rounds`: how often
     * the tab set out FROM HOME for the sign-in page by itself on the way (the address a round nobody pressed for
     * begins with; a round that passes the vault's own page comes to the sign-in page a second time on its way back,
     * which is not a second round). `way`: the hosts the tab went by, in order.
     */
    const restsAtItsNote = async (tab, who, what, load = () => tab.goto(`${HOME}/`)) => {
        let rounds = 0;
        let last = "";
        const way = [];
        const counting = (frame) => {
            if (frame !== tab.mainFrame()) return;
            let to;
            try {
                to = new URL(frame.url());
            } catch {
                return; // Not an address.
            }
            if (!/^https?:$/.test(to.protocol)) return;
            const quiet = to.host === AT.signIn && to.pathname === "/sign-in.html" && to.searchParams.get("quiet") === "1";
            if (quiet && last === AT.home) rounds += 1;
            const at = `${to.host.split(".")[0]}${quiet ? " (quiet)" : ""}`;
            if (way[way.length - 1] !== at) way.push(at);
            last = to.host;
        };
        tab.on("framenavigated", counting);
        try {
            p.page = tab;
            await load().catch(() => {});
            const says = await until(
                what,
                async () => {
                    if (hostOf(tab) !== AT.home) return undefined;
                    const home = await homeSays(tab);
                    if (!home || !names(home.account, who) || home.apart !== "") return undefined;
                    return (await atRest(tab, tab.locator("#note:not([hidden]) button[data-continue]").first())) ? words(await tab.locator("#note").innerText().catch(() => "")) : undefined;
                },
                90000,
            );
            // (THE NOTE'S PARAGRAPHS AS THEY ARE DRAWN: one with no words in it is an empty box where a line was.)
            const lines = await tab.locator("#note p").evaluateAll((all) => all.map((one) => (one.innerText ?? "").trim()));
            check(lines.length > 0 && lines.every(Boolean), `HOME'S NOTE DRAWS A PARAGRAPH WITH NO WORDS IN IT (${lines.filter((one) => !one).length} of ${lines.length}): an empty box stands where a line was. The note reads "${says}"`);
            return { says, rounds, way: way.join(" > "), mark: await markOf(tab) };
        } finally {
            tab.off("framenavigated", counting);
        }
    };
    /**
     * HOME, OPENED in `tab` BY ITS ADDRESS, UNTIL IT ACTS AS `who`: the node names `who` to Home, this device's
     * supervisor says `who` to it, and the dock holds nothing back (its note is not shown). WHAT STANDS IN THE WAY IS
     * MET AS A PERSON MEETS IT, each thing once, and said: the dock's note, with its press for the account; the
     * sign-in page's row for the account, or, for one it does not list, "Log in to another account", the name typed
     * and the form's button; the one control of the vault's passkey page. (The vault's page that asks whether an app
     * may use an account is the loader's to press; where it asks is counted, `questions`.) What it took.
     * (`load`: how the tab sets out, where it is not by Home's address.)
     */
    const backInHome = async (tab, who, what, load = () => tab.goto(`${HOME}/`)) => {
        const from = { presses: p.presses, asked: p.asked.length, questions: questions.length };
        const seen = { met: [], acted: "" };
        const did = new Set();
        const homeNow = () => homeSays(tab);
        p.page = tab;
        await load().catch(() => {});
        try {
            await until(
                what,
                async () => {
                    const at = new URL(tab.url());
                    if (at.host === AT.vault) return void (await theVaultsPage(tab, at, seen));
                    if (at.host === AT.signIn) {
                        const row = await rowOf(tab, who, ["Continue as", "Log in as"]);
                        if (row) {
                            if (did.has("row")) return false;
                            did.add("row");
                            seen.met.push(`the sign-in page: "${row.text}" pressed`);
                            await press(p, tab, tab, row.row, `the sign-in page's accounts: "${row.text}"`);
                            return false;
                        }
                        // (An account the sign-in page does not list: its own way to one, the name typed, the form's button.)
                        const another = tab.locator('#acct-list button[data-login="another"] >> visible=true').first();
                        if (!did.has("another") && (await atRest(tab, another))) {
                            did.add("another");
                            seen.met.push(`the sign-in page lists no ${who.name}: "${await press(p, tab, tab, another, "the sign-in page's accounts: the way to another account")}" pressed`);
                            return false;
                        }
                        if (did.has("another") && !did.has("typed") && (await tab.locator("#view-welcome:not([hidden]) #start-name").isVisible().catch(() => false))) {
                            did.add("typed");
                            await type(p, tab, tab, "#start-name", who.name, "the sign-in page's form: the account's name");
                            await until("the sign-in page's form: its button, live", () => tab.locator("#btn-create:not([disabled])").isVisible(), 20000);
                            seen.met.push(`"${who.name}" typed and "${await press(p, tab, tab, "#btn-create", "the sign-in page's form: its button")}" pressed`);
                        }
                        return false;
                    }
                    if (at.host !== AT.home) return false;
                    const home = await homeNow();
                    if (!home) return false;
                    const noted = await tab.locator("#note").isVisible().catch(() => false);
                    if (names(home.account, who) && names(home.device, who) && home.apart === null && !noted) return true;
                    // (The dock's note, at rest: what it says, and its press for this account.)
                    const go = tab.locator("#note:not([hidden]) button[data-continue]").first();
                    if (!did.has("note") && (await atRest(tab, go))) {
                        did.add("note");
                        const says = words(await tab.locator("#note").innerText().catch(() => ""));
                        seen.met.push(`Home's note "${says}": "${await press(p, tab, tab, go, "Home's note: its press for the account")}" pressed`);
                    }
                    return false;
                },
                120000,
            );
        } catch (e) {
            // (Where it rests, for the line: the tab, and what Home says of itself if it is there.)
            const home = hostOf(tab) === AT.home ? await homeNow() : undefined;
            if (e instanceof Error)
                e.message = `${e.message}; the tab is at ${hostOf(tab)}${new URL(tab.url()).pathname}${home ? `: Home says the node names ${home.account ?? "nobody"}, this device's supervisor ${home.device === null ? "has not said who" : `says ${home.device || "nobody"}`}, and the dock ${home.apart === null ? "holds nothing back" : "holds its apps back"}` : ""}; on the way: ${seen.met.join("; ") || "nothing was met"}`;
            throw e;
        }
        return { met: seen.met, presses: p.presses - from.presses, asked: p.asked.slice(from.asked).map((one) => `${one.op}@${one.at}`), questions: questions.slice(from.questions), mark: await markOf(tab) };
    };
    /**
     * What `backInHome` took was NOTHING: no press, nothing asked of the passkey, no question of the vault's own page.
     * `knew`: what the line knew beside that, in words; where it is given, a line that fails here says it too.
     */
    const unasked = (who, back, knew = "") => {
        const cost = `${back.presses} press(es); the passkey was asked ${back.asked.join(", ") || "nothing"}; the vault's own page asked ${back.questions.join(", ") || "nothing"}`;
        const beside = knew ? ` WHAT THE LINE KNEW BESIDE IT (told, not held): ${knew}` : "";
        check(back.presses === 0 && back.asked.length === 0 && back.questions.length === 0, `HOME DID NOT COME BACK AS ${who.name} BY ITSELF. What it took: ${back.met.join("; ") || "nothing was met"}. ${cost}.${beside}`);
        check(back.mark === null, `HOME'S TAB STILL KEEPS ITS NOTE OF THE ROUND IT MADE BY ITSELF (for ${back.mark}), though it acts as ${who.name} again: the next time this device says nobody in this tab, it would not come back by itself.${beside}`);
        return `Home acts as ${who.name} again (the node names ${who.name}, this device's supervisor says ${who.name}, the dock holds nothing back): nothing was pressed, nothing asked of the passkey, and the vault's own page asked nothing; its tab keeps no note of a round made by itself`;
    };
    // WHAT HOME'S PAGE IS TOLD WHEN IT ASKS WHETHER THIS BROWSER IS SIGNED IN (the supervisor's /signed-in.html, framed
    // unseen by Home's page: common-lib account.ts `askSignedIn`), heard in a tab from its next load on. A Home that
    // finds nobody on this device asks it before it sets out for the sign-in page by itself, and a no leaves it at its
    // note; the page says no while the note that the dock was left stands (`dockLeftNoted`).
    const toldIn = new Map();
    /** What Home's page in `tab` was told, in order (true: signed in), from the tab's next load on. Asked again for the same tab: the same list. */
    const probeHeardIn = async (tab) => {
        let told = toldIn.get(tab);
        if (told) return told;
        told = [];
        await tab.exposeBinding("__walkTold", (source, signedIn) => void (source.frame === tab.mainFrame() && told.push(signedIn)));
        await tab.addInitScript(() => {
            if (window.top === window) window.addEventListener("message", (event) => event.data?.type === "PSIBASE_SIGNED_IN" && window.__walkTold?.(event.data.signedIn === true));
        });
        // (Kept only once the tab does hear: a list that nothing fills is never handed out as one that is listened to.)
        toldIn.set(tab, told);
        return told;
    };
    /**
     * SAFARI ENDS AND IS STARTED AGAIN, AND HOME, OPENED in `tab` BY ITS ADDRESS, ACTS AS `who` WITH NOTHING PRESSED AND
     * NOTHING ASKED (`safariEnded`, `backInHome`, `unasked`: what is held is theirs, and nothing is held here). WITH
     * WHAT THE LINE KNEW SAID IN ITS WORDS, WHETHER IT HOLDS OR NOT (told, not held): what Home's page was told when it
     * asked whether this browser is signed in; whether the note that the dock was left stood as Home was opened; and
     * what Safari's end deleted and kept (the cookies' names). A line that is red for a Home that did not come back
     * by itself then says, in its own words, the two things that decide whether Home sets out by itself at all.
     * `took`: handed what Home took (the presses, what was asked of the passkey, the vault's own page's questions) once
     * `unasked` has held it, for a line that holds it once more in its own form (7.15's wrong expectation).
     */
    const homeAgainUnasked = async (tab, who, what, took = () => {}) => {
        const ended = await safariEnded();
        const noted = await dockLeftNoted();
        const told = await probeHeardIn(tab);
        const from = told.length;
        const knew = () => {
            const heard = told.slice(from).map((yes) => (yes ? '"signed in"' : '"not signed in"'));
            return `Home's page, asking whether this browser is signed in, was told ${heard.join(", then ") || "nothing (it did not ask, or was not answered)"}; as Home was opened the note that the dock was left (__Host-ASKERLEFT) was ${noted ? "HELD" : "not held"}`;
        };
        const back = await backInHome(tab, who, what).catch((e) => {
            if (e instanceof Error) e.message = `${e.message}; ${knew()}; ${ended}`;
            throw e;
        });
        const held = `${ended}; ${knew()}; ${unasked(who, back, `${knew()}; ${ended}`)}`;
        took({ presses: back.presses, asked: back.asked, questions: back.questions });
        return held;
    };
    /** Whoever is signed in to Home in `tab` presses its "Sign out"; where nobody is, nothing is pressed. */
    const nobodyAtHome = async (tab, who) => {
        await tab.goto(`${HOME}/`).catch(() => {});
        const now = await until("Home says who is signed in", () => tab.evaluate(() => (window.__home && window.__home.account !== undefined ? { account: window.__home.account } : undefined)));
        return now.account ? signedOutAtHome(tab, who) : "Home was nobody's already";
    };

    await walked("7.1", `${B.name} logs in to the wallet at its own address, and presses the wallet's own "Log out": nobody is signed in to the wallet`, async () => {
        p.page = tabOfB;
        const opened = await byItsAddress(tabOfB, B, `the wallet's own address, opened by ${B.name}`);
        const met = [opened.met];
        if (!(await namedOn(tabOfB)).length) {
            // (Home's "Sign out" left every app: the wallet says that nobody is signed in, and has its "Log in".)
            await press(p, tabOfB, tabOfB, tabOfB.locator("main button", { hasText: /^\s*Log in\s*$/ }).first(), 'the wallet\'s page: "Log in"');
            await tabOfB.waitForURL((u) => u.host !== AT.wallet, { timeout: T });
            met.push(await toTheWallet(tabOfB, B, `the wallet's own page after its "Log in"`));
        }
        const stands = await standsAs(tabOfB, B, opened.from, "logged in at its own address");
        await press(p, tabOfB, tabOfB, MENU, "the wallet's bar: the account's button");
        await press(p, tabOfB, tabOfB, row(tabOfB, "Log out"), 'the wallet\'s menu: "Log out"');
        // (Where the wallet's own frame could not do it the tab goes to the sign-in page, which asks: answered, once, and said.)
        let asks = 0;
        const rest = await until(
            `the wallet after its "Log out"`,
            async () => {
                if (hostOf(tabOfB) === AT.wallet) return (await nobodyOn(tabOfB)) ? "the wallet's page, which says nobody is signed in" : undefined;
                if (hostOf(tabOfB) !== AT.signIn) return undefined;
                if (await tabOfB.locator("#leave-go").isVisible().catch(() => false)) {
                    if (asks) return undefined;
                    asks += 1;
                    await press(p, tabOfB, tabOfB, "#leave-go", 'the sign-in page\'s question: "Log out"');
                    return undefined;
                }
                return (await tabOfB.locator("#acct-list button >> visible=true").count()) ? "the sign-in page's accounts" : undefined;
            },
            90000,
        );
        await tabOfB.goto(`${originOf(WALLET)}/common/whoami`).catch(() => {});
        const whose = await tabOfB.evaluate(askedOfItsHost);
        check(!whose, `after its "Log out" the wallet's host still takes the browser for ${whose}`);
        return `on the way in: ${met.join("; ")}; ${stands}; "Log out" pressed (the sign-in page asked ${asks} time(s)): the tab rested at ${rest}, and the wallet's host takes the browser for nobody`;
    });
    await walked(
        "7.2",
        `Safari ends and is started again; Home, opened by its address, acts as ${B.name}: nothing is pressed and nothing is asked of the passkey`,
        async () => {
            check(!(await arrivalNoted()), `a note of an arrival is still held (__Host-ARRIVED): this line is of an account the sign-in pages took up long ago`);
            return homeAgainUnasked(tabOfB, B, `Home as ${B.name} after Safari was started again`);
        },
        { fatal: false },
    );
    await walked(
        "7.4",
        `Safari ends and is started again; this time the round into Home is one a person pressed for (the sign-in page's address as a page's own "Sign in" writes it): the sign-in page goes on as ${B.name} with no press of its own, and the vault's own page ASKS before Home's pages are given ${B.name}'s keys`,
        async () => {
            const ended = await safariEnded();
            // (The address common-lib's `account.signIn` leaves for: `asked=1` says a person pressed, and such a round is never the quiet one.)
            const pressed = `${originOf("supervisor")}/sign-in.html?${new URLSearchParams({ app: "home", path: "/", asked: "1" })}`;
            const back = await backInHome(tabOfB, B, `Home as ${B.name}, by a round a person pressed for`, () => tabOfB.goto(pressed));
            const cost = `on the way: ${back.met.join("; ") || "nothing was met"}; ${back.presses} press(es); the passkey was asked ${back.asked.join(", ") || "nothing"}; the vault's own page asked ${back.questions.join(", ") || "nothing"}`;
            check(back.questions.length === 1, `THE VAULT'S OWN PAGE ASKED ${back.questions.length} TIME(S) whether Home may use ${B.name}, in a round a person pressed for: it gives again unasked only on the sign-in page's word, which is given for a round nobody pressed for. ${cost}`);
            check(back.presses === 0 && back.asked.length === 0, `more was needed than the vault's own question: ${cost}`);
            return `${ended}; Home acts as ${B.name} again; the vault's own page asked once (${back.questions[0]}), which the walk's browser answers; nothing was pressed on the sign-in page and nothing asked of the passkey`;
        },
        { fatal: false },
    );
    // (What Home's page in this tab is told when it asks whether this browser is signed in: heard since 7.2, `probeHeardIn`.)
    const told = await probeHeardIn(tabOfB);
    await walked(
        "7.5",
        `${B.name} presses Home's "Sign out"; Safari ends and is started again: Home, opened by its address, stays nobody's, the sign-in page offers ${B.name} only with its passkey, and the passkey is asked for before Home is ${B.name}'s`,
        async () => {
            await backInHome(tabOfB, B, `Home as ${B.name}, before its "Sign out"`);
            await signedOutAtHome(tabOfB, B);
            const ended = await safariEnded();
            const from = { asked: p.asked.length, approvals, told: told.length };
            // (How often the tab came to the sign-in page by itself: a Home that is told "signed in" goes through it once, quietly.)
            let rounds = 0;
            const counting = (frame) => void (frame === tabOfB.mainFrame() && hostOf(tabOfB) === AT.signIn && (rounds += 1));
            tabOfB.on("framenavigated", counting);
            let rest;
            try {
                await tabOfB.goto(`${HOME}/`).catch(() => {});
                rest = await until(
                    `Home at rest after "Sign out" and Safari's restart`,
                    async () => {
                        if (hostOf(tabOfB) !== AT.home) return undefined;
                        const entered = (await homeState(tabOfB)).account;
                        if (entered) return { entered };
                        // (Home has asked whether this browser is signed in; told yes, it has been through the sign-in page and is back.)
                        const heard = told.slice(from.told);
                        if (!heard.length || (heard[0] && !rounds)) return undefined;
                        return (await atRest(tabOfB, tabOfB.locator('#welcome [data-do="sign-in"] >> visible=true').first())) ? { heard: heard[0], rounds } : undefined;
                    },
                    90000,
                );
            } finally {
                tabOfB.off("framenavigated", counting);
            }
            check(!rest.entered, `HOME IS ${rest.entered}'S AGAIN after "Sign out" and Safari's restart, with nothing pressed; the passkey was asked ${askedSince(from.asked).join(", ") || "nothing"}`);
            const led = await signInPressed(tabOfB, B);
            const cost = () => `the passkey was asked ${askedSince(from.asked).join(", ") || "nothing"}; the vault's own page asked ${approvals - from.approvals} time(s) whether an app may use an account`;
            check(led.row, `HOME'S "SIGN IN" LED STRAIGHT INTO HOME AS ${led.home}, after ${B.name} had signed out and Safari was started again: ${cost()}`);
            check(led.row.text.startsWith("Log in as "), `the sign-in page offers "${led.row.text}": ${B.name} with no passkey; ${cost()}`);
            const met = await intoHome(tabOfB, B, led.row);
            const asked = askedSince(from.asked);
            check(asked.some((one) => one === "get@vault"), `HOME IS ${B.name}'S AGAIN after "Sign out" and Safari's restart, and the passkey was asked ${asked.join(", ") || "nothing"} (on the way: ${met})`);
            return `${ended}; Home, opened then, was told "${rest.heard ? "signed in" : "not signed in"}", went through the sign-in page ${rest.rounds} time(s) by itself and rests nobody's, with its "Sign in"; pressed: the sign-in page offered "${led.row.text}"; on the way: ${met}; asked of the passkey: ${asked.join(", ")}`;
        },
        { fatal: false },
    );
    await walked(
        "7.6",
        `what every account from before meets once: the vault's own record that Home was given ${B.name} is as it was written before it said at which epoch (the epoch taken out of it, in the vault's own storage); Safari ends and is started again; Home, opened by its address, goes through the sign-in page by itself once, the vault's own page asks nothing and gives nothing, Home rests at its note for ${B.name}, and Home's host still takes the browser for ${B.name}`,
        async () => {
            await backInHome(tabOfB, B, `Home as ${B.name}, before the vault's record is made the one from before`);
            await tabOfB.goto("about:blank").catch(() => {});
            // (In a file of the vault's host that runs no script: no page of the vault starts by this.)
            await broom.goto(`${originOf("vault")}/common/whoami`).catch(() => {});
            check(hostOf(broom) === `vault.${ROOT}`, `the tab could not be taken to the vault's host: it is at ${hostOf(broom)}`);
            const record = await broom.evaluate(recordFromBefore, { spellings: B.spellings, app: "home" });
            await broom.goto("about:blank").catch(() => {});
            check(record.found === 1 && record.said === 1 && record.left === 0, `the vault's own storage holds ${record.found} record(s) that Home was given ${B.name}, of which ${record.said} said an epoch and ${record.left} still do(es): this line is of ONE record, which said one and no longer does`);
            const ended = await safariEnded();
            const from = { presses: p.presses, asked: p.asked.length, questions: questions.length, notes: notesAsked.length };
            const whoseAtHome = async () => (hostOf(tabOfB) === AT.home ? await tabOfB.evaluate(askedOfItsHost).catch(() => undefined) : undefined);
            const rest = await restsAtItsNote(tabOfB, B, `Home at rest at its note for ${B.name}, the vault's record being the one from before`).catch(async (e) => {
                // (Where it rests, who Home's host takes the browser for there, and who this device's supervisor says: a Home that acts as the account was given its keys.)
                const at = `${hostOf(tabOfB)}${new URL(tabOfB.url()).pathname}`;
                const whose = await whoseAtHome();
                const home = hostOf(tabOfB) === AT.home ? await homeSays(tabOfB) : undefined;
                const acts = home?.device ? `${home.device}: HOME ACTS AS ${home.device}, ITS PAGES WERE GIVEN THE KEYS WITH NO QUESTION` : "NOBODY";
                if (e instanceof Error) e.message = `${e.message}; THE TAB RESTS AT ${at}${hostOf(tabOfB) === AT.home ? `, HOME'S HOST TAKES THE BROWSER FOR ${whose || "NOBODY"}, AND THIS DEVICE'S SUPERVISOR SAYS ${acts}` : ""}`;
                throw e;
            });
            const whose = await whoseAtHome();
            const cost = `${p.presses - from.presses} press(es); the passkey was asked ${askedSince(from.asked).join(", ") || "nothing"}; the vault's own page asked ${questions.slice(from.questions).join(", ") || "nothing"}`;
            check(names(whose, B), `HOME'S HOST TAKES THE BROWSER FOR ${whose || "NOBODY"} after the round Home made by itself: the login the round found there was taken back, and ${B.name} is shown as signed out`);
            check(rest.rounds === 1, `Home set out for the sign-in page ${rest.rounds} time(s) by itself, not once (the tab went ${rest.way}). ${cost}`);
            check(p.presses === from.presses && p.asked.length === from.asked && questions.length === from.questions, `something was pressed, asked of the passkey or asked by the vault's own page while Home came to rest: ${cost}`);
            const noted = enteredAsked(from.notes);
            check(noted.length === 0, `THE VAULT'S OWN PAGE ASKED THE NODE FOR THE SIGN-IN PAGE'S NOTE ${noted.length} TIME(S) (${answered(noted)}) in a round where its own record did not say that Home was given ${B.name} at the epoch that stands: the note could change nothing there, and it is asked for last, only where it decides`);
            return `the epoch taken out of the vault's own record that Home was given ${B.name} (${record.found} record, in the vault's own storage); ${ended}; Home set out for the sign-in page ${rest.rounds} time(s) by itself (the tab went ${rest.way}) and rests at its note "${rest.says}"; Home's host takes the browser for ${whose}; the vault's own page asked the node for no note; ${cost}`;
        },
        { fatal: false },
    );
    await walked(
        "7.7",
        `${B.name} presses at Home's note: one press, the vault's own page asks once whether Home may use ${B.name}, the passkey is not asked for, and Home acts as ${B.name}`,
        async () => {
            // (From where 7.6 left the tab: at Home, at its note. Where it is not at Home, Home is opened by its address.)
            const back = await backInHome(tabOfB, B, `Home as ${B.name}, from its note`, async () => void (hostOf(tabOfB) === AT.home || (await tabOfB.goto(`${HOME}/`))));
            const cost = `on the way: ${back.met.join("; ") || "nothing was met"}; ${back.presses} press(es); the passkey was asked ${back.asked.join(", ") || "nothing"}; the vault's own page asked ${back.questions.join(", ") || "nothing"}`;
            check(back.questions.length === 1, `THE VAULT'S OWN PAGE ASKED ${back.questions.length} TIME(S) whether Home may use ${B.name}, not once: its record does not say that Home was given ${B.name} at the epoch that stands, and a person pressed for this round. ${cost}`);
            check(back.presses === 1 && back.asked.length === 0, `more was needed than the one press at Home's note and the vault's own question: ${cost}`);
            return `Home acts as ${B.name} again; ${cost}`;
        },
        { fatal: false },
    );
    await walked(
        "7.8",
        `Safari ends and is started again once more (the vault's record says the epoch again, since 7.7); Home, opened by its address, acts as ${B.name}: nothing is pressed and nothing is asked`,
        () => homeAgainUnasked(tabOfB, B, `Home as ${B.name} after Safari was started again`),
        { fatal: false },
    );

    // ---- THE SIGN-IN PAGE'S NOTE IS ITS OWN ROUND'S (Vault enter/again.ts): 7.9 to 7.12.
    /**
     * THE VAULT'S OWN PAGE ON THE WAY INTO AN APP, LOADED in `tab` BY AN ADDRESS SOMEBODY WROTE, until it has sent the
     * tab on: whether it gave (a sealed grant in the address it left for; never what it holds) or said it gave nothing
     * (`vg_error`), and what it asked the node for of the sign-in page's note meanwhile.
     *
     * THE TAB IS HELD WHERE THE VAULT'S OWN PAGE SENT IT: the sign-in page it is sent back to is answered by an empty
     * page of the walk's for this visit, so that nothing of it runs. What the sign-in page makes of a return that is
     * not its own round's (it takes the marks out of the address and goes on as for any visit, with a request of the
     * app's entering page that was used up long ago) is not what these lines are of, and left to itself it took the
     * tab through three more rounds.
     */
    const vaultPageByAddress = async (tab, address) => {
        const from = notesAsked.length;
        const theSignInPage = (to) => to.host === AT.signIn && to.pathname === "/sign-in.html";
        let left;
        const leaving = (frame) => {
            if (frame !== tab.mainFrame() || left) return;
            try {
                const to = new URL(frame.url());
                if (/^https?:$/.test(to.protocol) && !(to.host === AT.vault && to.pathname === "/grant.html")) left = to;
            } catch {
                // Not an address.
            }
        };
        tab.on("framenavigated", leaving);
        await tab.route(theSignInPage, (route) => route.fulfill({ status: 200, contentType: "text/html", body: "<!doctype html><title>held by the walk</title>" }));
        try {
            p.page = tab;
            await tab.goto(address).catch(() => {});
            await until(`the vault's own page, opened by an address somebody wrote, to send the tab on`, async () => left, 60000);
        } finally {
            tab.off("framenavigated", leaving);
            await tab.goto("about:blank").catch(() => {});
            await tab.unroute(theSignInPage);
        }
        return { to: `${left.host.split(".")[0]}${left.pathname}`, nothing: left.searchParams.get("vg_error"), gave: new URLSearchParams(left.hash.slice(1)).has("vg"), asks: enteredAsked(from) };
    };
    /** `address` with another mark where the sign-in page's note's goes (`en`): one somebody made up. */
    const withAnotherMark = (address) => {
        const to = new URL(address);
        const mark = to.searchParams.get("en") ?? "";
        to.searchParams.set("en", `${mark.startsWith("A") ? "B" : "A"}${"A".repeat(21)}`);
        return { address: to.href, had: /^[A-Za-z0-9_-]{22}$/.test(mark) };
    };
    /** `address` with the mark of the sign-in page's note (`en`) taken out: an address that says no note was left for it. */
    const withoutMark = (address) => {
        const to = new URL(address);
        to.searchParams.delete("en");
        return to.href;
    };
    /** The mark of the sign-in page's note that `address` carries (`en`); "": it carries none. */
    const markIn = (address) => {
        const mark = new URL(address).searchParams.get("en") ?? "";
        return /^[A-Za-z0-9_-]{22}$/.test(mark) ? mark : "";
    };
    let epochOfB;
    let addressOfNine;
    await walked(
        "7.9",
        `the vault's record is made the one from before once more and Safari ends and is started again: Home rests at its note for ${B.name} as in 7.6; the vault's own page asked the node for NO note (its own record did not say the grant), and THE NOTE THAT ROUND'S SIGN-IN PAGE LEFT IS STILL WITH THE NODE, not taken`,
        async () => {
            await backInHome(tabOfB, B, `Home as ${B.name}, before the vault's record is made the one from before once more`);
            await tabOfB.goto("about:blank").catch(() => {});
            await broom.goto(`${originOf("vault")}/common/whoami`).catch(() => {});
            check(hostOf(broom) === `vault.${ROOT}`, `the tab could not be taken to the vault's host: it is at ${hostOf(broom)}`);
            const record = await broom.evaluate(recordFromBefore, { spellings: B.spellings, app: "home" });
            await broom.goto("about:blank").catch(() => {});
            check(record.found === 1 && record.said === 1 && record.left === 0 && typeof record.was[0] === "number", `the vault's own storage holds ${record.found} record(s) that Home was given ${B.name}, of which ${record.said} said an epoch and ${record.left} still do(es): this line is of ONE record, which said one and no longer does`);
            epochOfB = record.was[0];
            const ended = await safariEnded();
            const from = { presses: p.presses, asked: p.asked.length, questions: questions.length, notes: notesAsked.length, addresses: vaultAddresses.length };
            const rest = await restsAtItsNote(tabOfB, B, `Home at rest at its note for ${B.name}, the vault's record being the one from before once more`);
            const noted = enteredAsked(from.notes);
            check(rest.rounds === 1 && p.presses === from.presses && p.asked.length === from.asked && questions.length === from.questions, `Home set out for the sign-in page ${rest.rounds} time(s) by itself (the tab went ${rest.way}); ${p.presses - from.presses} press(es); the passkey was asked ${askedSince(from.asked).join(", ") || "nothing"}; the vault's own page asked ${questions.slice(from.questions).join(", ") || "nothing"}: not one round with nothing pressed and nothing asked`);
            check(vaultAddresses.length === from.addresses + 1, `the tab came to the vault's own page ${vaultAddresses.length - from.addresses} time(s) in that round, not once`);
            addressOfNine = vaultAddresses[vaultAddresses.length - 1];
            check(withAnotherMark(addressOfNine).had, `THE ADDRESS THE SIGN-IN PAGE SENT THE TAB TO CARRIES NO MARK of a note (\`en\`): the vault's page asks the node for a note only where the address says one was left`);
            check(noted.length === 0, `THE VAULT'S OWN PAGE ASKED THE NODE FOR THE SIGN-IN PAGE'S NOTE ${noted.length} TIME(S) (${answered(noted)}) in a round where its own record did not say that Home was given ${B.name} at the epoch that stands: it is asked for last, only where it decides`);
            check(await noteWaits(), `NO NOTE OF THE SIGN-IN PAGE'S IS WITH THE NODE after that round (the vault's host has no __Host-TRANSIT-entered): the round left none, or it was taken; 7.10 and 7.11 would show nothing of a note that was not taken`);
            return `the epoch taken out once more; ${ended}; Home set out for the sign-in page once by itself and rests at its note; the address the tab was sent to the vault's own page with carries a mark; the vault's own page asked the node for no note, and the note is still with the node`;
        },
        { fatal: false },
    );
    // (7.10 AND 7.11 ARE LOADED IN THE TAB NOBODY USES: the vault's own page is the same in any tab, it needs no
    // passkey there, and B's tab stays where 7.9 left it, at Home's note, for the press of 7.11b.)
    await walked(
        "7.10",
        `the vault's record is made whole again (its epoch put back): everything the vault's own page knows by itself now says "the grant that was given before", and the note of 7.9's round is still with the node. AN ADDRESS WITHOUT A MARK (the address 7.9's round sent the tab to the vault's own page with, its mark taken out): the vault's own page asks the node for NO note and gives nothing, and the note is still with the node (a note is honoured only at the address that carries its mark)`,
        async () => {
            check(epochOfB !== undefined, `7.9 took no epoch out of the vault's record: there is none to put back`);
            await broom.goto(`${originOf("vault")}/common/whoami`).catch(() => {});
            check(hostOf(broom) === `vault.${ROOT}`, `the tab could not be taken to the vault's host: it is at ${hostOf(broom)}`);
            const record = await broom.evaluate(recordFromBefore, { spellings: B.spellings, app: "home", epoch: epochOfB });
            await broom.goto("about:blank").catch(() => {});
            check(record.found === 1 && record.left === 1, `the vault's own storage holds ${record.found} record(s) that Home was given ${B.name}, of which ${record.left} say(s) an epoch after it was put back: this line is of ONE record that says the epoch that stands`);
            check(addressOfNine && markIn(addressOfNine), `7.9 kept no address of the vault's own page that carries a mark: there is none to take out`);
            check(await noteWaits(), `THE NOTE OF 7.9's ROUND IS NO LONGER WITH THE NODE (its two minutes are over, or something took it): this line would show nothing of a note that was left untaken`);
            const went = await vaultPageByAddress(broom, withoutMark(addressOfNine));
            const waits = await noteWaits();
            const cost = `it left for ${went.to} saying "${went.nothing ?? "nothing"}"; it asked the node for the sign-in page's note ${went.asks.length} time(s) (${answered(went.asks)}); the note is ${waits ? "still with the node" : "gone"}`;
            check(!went.gave, `THE VAULT'S OWN PAGE GAVE HOME'S PAGES ${B.name}'S KEYS AT AN ADDRESS THAT CARRIES NO MARK, while the note an earlier round left was with the node: A NOTE THAT AN EARLIER ROUND LEFT WAS HONOURED AT AN ADDRESS WITHOUT ITS MARK. ${cost}`);
            check(went.asks.length === 0, `THE VAULT'S OWN PAGE ASKED THE NODE FOR THE SIGN-IN PAGE'S NOTE ${went.asks.length} TIME(S) (${answered(went.asks)}) AT AN ADDRESS THAT CARRIES NO MARK: the node is asked only where the address says a note was left for it. ${cost}`);
            check(went.nothing === "quiet", `the vault's own page gave nothing at an address that carries no mark, and did not say that it asks nothing in a round nobody pressed for. ${cost}`);
            check(waits, `THE NOTE OF 7.9's ROUND IS GONE after an address that carries no mark was loaded: nothing is taken where nothing is asked. ${cost}`);
            return `the epoch put back; 7.9's address with its mark taken out: the vault's own page asked the node for no note and gave nothing; ${cost}`;
        },
        { fatal: false },
    );
    await walked(
        "7.11",
        `AN ADDRESS SOMEBODY WROTE: the address 7.9's round sent the tab to the vault's own page with, with another mark where the note's own goes, while that note is still with the node and the vault's own records say the grant. The vault's own page asks the node, finds a note that is NOT THIS ADDRESS'S, gives nothing, and the note is gone`,
        async () => {
            check(addressOfNine, `7.9 kept no address of the vault's own page`);
            check(await noteWaits(), `THE NOTE OF 7.9's ROUND IS NO LONGER WITH THE NODE (its two minutes are over, or 7.10's address took it): this line would show nothing of a note with another mark than the address's`);
            const made = withAnotherMark(addressOfNine);
            check(made.had, `the address of 7.9's round carries no mark to change`);
            const went = await vaultPageByAddress(broom, made.address);
            const waits = await noteWaits();
            check(!went.gave && went.nothing === "quiet", `THE VAULT'S OWN PAGE ${went.gave ? `GAVE HOME'S PAGES ${B.name}'S KEYS` : `left for ${went.to} saying "${went.nothing ?? "nothing"}"`} at an address whose mark is not the note's (it asked the node for the note ${went.asks.length} time(s), ${answered(went.asks)}): a note is honoured only at the address that carries its own mark`);
            check(went.asks.length === 1 && went.asks[0].status === 200, `the vault's own page asked the node for the note ${went.asks.length} time(s) (${answered(went.asks)}), not once with the note there: this line met no note with another mark than the address's`);
            check(!waits, `the note is still with the node after the vault's own page asked for it: it is taken once, whatever it says`);
            // (B is not in Home yet: the tab rests at Home's note, as 7.9 left it, and the press is 7.11b's.)
            return `the vault's own page asked the node once, was answered with the note of 7.9's round, and left for ${went.to} having given nothing ("${went.nothing}"); the note is gone`;
        },
        { fatal: false },
    );
    await walked(
        "7.11b",
        `${B.name} PRESSES AT HOME'S NOTE (the vault's record whole, its own copy needing no passkey): the dock's own round, pressed for, comes with the request of the vault's frame, so the sign-in page leaves ITS OWN note for it and puts the note's mark in the one address it sends the tab to. One press, no passkey, and THE VAULT'S OWN PAGE ASKS NOTHING: the node is asked for the note once and answers with this round's own, at an address whose mark is not 7.9's, and no note is left with the node`,
        async () => {
            // (SAID, NOT HELD: whether a note of an earlier round still waited as the press was made. 7.11 took 7.9's where it held.)
            const waited = await noteWaits();
            const from = { notes: notesAsked.length, addresses: vaultAddresses.length };
            const back = await backInHome(tabOfB, B, `Home as ${B.name}, from its note`, async () => void (hostOf(tabOfB) === AT.home || (await tabOfB.goto(`${HOME}/`))));
            const noted = enteredAsked(from.notes);
            const visits = vaultAddresses.slice(from.addresses);
            const left = await noteWaits();
            // (WHAT THE VAULT'S OWN PAGE SHOWED ON THE WAY is among what was met, where the walk's look met it: said, not held.)
            const cost = `on the way: ${back.met.join("; ") || "nothing was met"}; ${back.presses} press(es); the passkey was asked ${back.asked.join(", ") || "nothing"}; the vault's own page asked ${back.questions.join(", ") || "nothing"}; the tab came to the vault's own page ${visits.length} time(s); the node was asked for the sign-in page's note ${noted.length} time(s) (${answered(noted)}); a note of an earlier round ${waited ? "waited" : "did not wait"} with the node as the press was made, and ${left ? "one is" : "none is"} there now`;
            check(back.presses === 1 && back.asked.length === 0, `more was needed than the one press at Home's note: ${cost}`);
            check(back.questions.length === 0, `THE VAULT'S OWN PAGE ASKED ${back.questions.length} TIME(S) whether Home may use ${B.name}, in the dock's own round, pressed for, that came with the request of the vault's frame: its own copy needs no passkey and its record says the grant at the epoch that stands, the sign-in page leaves its note for such a round too, and nobody is asked again what they were asked before. ${cost}`);
            check(visits.length === 1, `the tab came to the vault's own page ${visits.length} time(s) in that round, not once. ${cost}`);
            const mark = markIn(visits[0]);
            check(mark, `THE ADDRESS THE SIGN-IN PAGE SENT THE TAB TO CARRIES NO MARK of a note (\`en\`) in the dock's own round, pressed for, that came with the request of the vault's frame. ${cost}`);
            check(!addressOfNine || mark !== markIn(addressOfNine), `THIS ROUND'S ADDRESS CARRIES THE MARK OF 7.9's ROUND: a note and its mark are one round's, made anew for each. ${cost}`);
            check(noted.length === 1 && noted[0].status === 200, `the vault's own page asked the node for the sign-in page's note ${noted.length} time(s) (${answered(noted)}) in that round, not once with this round's note there. ${cost}`);
            check(!left, `A NOTE OF THE SIGN-IN PAGE'S IS STILL WITH THE NODE after the round that was answered with it: a note is taken once. ${cost}`);
            return `Home acts as ${B.name} again; ${cost}`;
        },
        { fatal: false },
    );
    /** The questions for the sign-in page's note that 7.12 makes on purpose and that are answered "nothing in transit": not counted by 9.6. */
    const askedOnPurpose = [];
    await walked(
        "7.12",
        `THE SAME ADDRESS A SECOND TIME: Safari ends and is started again, Home comes back as ${B.name} by itself (the vault's own page took that round's note and gave), and the address that round sent the tab to the vault's own page with is loaded once more: the note was taken once and is gone, the vault's own page finds nothing and gives nothing`,
        async () => {
            const ended = await safariEnded();
            const from = { notes: notesAsked.length, addresses: vaultAddresses.length };
            const said = unasked(B, await backInHome(tabOfB, B, `Home as ${B.name} after Safari was started again`));
            const first = enteredAsked(from.notes);
            check(vaultAddresses.length === from.addresses + 1 && first.length === 1 && first[0].status === 200, `in the round Home made by itself the tab came to the vault's own page ${vaultAddresses.length - from.addresses} time(s) and the node was asked for the sign-in page's note ${first.length} time(s) (${answered(first)}): not one visit that took one note`);
            const address = vaultAddresses[vaultAddresses.length - 1];
            const mark = notesAsked.length;
            const went = await vaultPageByAddress(tabOfB, address);
            for (let i = mark; i < notesAsked.length; i += 1) if (notesAsked[i].slot === "entered" && notesAsked[i].status === 404 && went.asks.includes(notesAsked[i])) askedOnPurpose.push(notesAsked[i]);
            check(!went.gave && went.nothing === "quiet", `THE VAULT'S OWN PAGE ${went.gave ? `GAVE HOME'S PAGES ${B.name}'S KEYS A SECOND TIME` : `left for ${went.to} saying "${went.nothing ?? "nothing"}"`} at an address whose note was taken already (it asked the node ${went.asks.length} time(s), ${answered(went.asks)}): a note is taken once`);
            check(went.asks.length === 1 && went.asks[0].status === 404, `the vault's own page asked the node for the note ${went.asks.length} time(s) (${answered(went.asks)}) at the address loaded a second time, not once with nothing there`);
            const after = unasked(B, await backInHome(tabOfB, B, `Home as ${B.name}, after the same address a second time`));
            return `${ended}; ${said}; that round's address loaded once more: the vault's own page asked the node once, was answered "nothing in transit" (404, asked for on purpose here), and left for ${went.to} having given nothing ("${went.nothing}"); Home, opened by its address afterwards: ${after}`;
        },
        { fatal: false },
    );

    // ---- AN ADDRESS THAT BRINGS THE TAB TO THE SIGN-IN PAGE TWICE IS NOT THE PERSON'S WORD (gofractally/psibase#3237): 7.13, 7.14.
    /**
     * WHAT THE NODE IS ASKED FOR THAT ENDS A LOGIN OR MAKES ONE, from now on until `stop()`: each such request (a
     * login given up, `/logout` at the node's `transact`; a login made, `/login` there), with the page at the top of
     * the tab it was made under. Nothing of what it carries is read.
     */
    const loginsHeard = () => {
        const asked = [];
        const hearing = (request) => {
            try {
                const to = new URL(request.url());
                const what = request.method() === "POST" && to.host === `transact.${ROOT}` ? /^\/(logout|login)$/.exec(to.pathname)?.[1] : undefined;
                if (!what) return;
                let under = "a worker";
                try {
                    under = new URL(request.frame().page().url()).host.split(".")[0];
                } catch {
                    // A worker's request has no frame.
                }
                asked.push({ what, under });
            } catch {
                // Not an address.
            }
        };
        p.context.on("request", hearing);
        return { asked, stop: () => p.context.off("request", hearing) };
    };
    /** Who Home's host takes this browser for: asked in a file of its host that runs no script, in the tab nobody uses (no page of Home starts by this). */
    const whoseAtHomesHost = async () => {
        await broom.goto(`${HOME}/common/whoami`).catch(() => {});
        check(hostOf(broom) === AT.home, `the tab could not be taken to Home's host: it is at ${hostOf(broom)}`);
        const whose = await broom.evaluate(askedOfItsHost);
        await broom.goto("about:blank").catch(() => {});
        return whose;
    };
    /**
     * WHEN THE SIGN-IN PAGE IN `tab` LAST FOUND ITS VISITOR BACK INSIDE THE FEW SECONDS AFTER IT POSTED A SESSION INTO
     * HOME, and did by itself what it does then: the note it keeps of that for the tab (sign-in/arrival-does.ts: a
     * time; 0: it has not). For an address that says no cause, the one try it makes (the visitor is taken for one Home
     * sent straight back); for a round nobody pressed for (`quiet`), the one such round it lets through
     * (gofractally/psibase#3394). Read in a file of its host that runs no script.
     */
    const takenForSentBack = async (tab, quiet) => {
        await tab.goto(`${originOf("supervisor")}/common/whoami`).catch(() => {});
        check(hostOf(tab) === AT.signIn, `the tab could not be taken to the sign-in pages' host: it is at ${hostOf(tab)}`);
        return tab.evaluate((name) => Number(window.sessionStorage.getItem(name) ?? 0), quiet ? "psibase.sign-in.let-through.home" : "psibase.sign-in.retried.home");
    };
    /** What `loginsHeard` heard, in words: how often the node was asked to end a login and to make one, and under whose page. */
    const askedOfTheNode = (asked) => {
        const said = (what) => {
            const these = asked.filter((one) => one.what === what);
            return these.length ? `${these.length} time(s) (under a page of ${[...new Set(these.map((one) => one.under))].join(", ")})` : "no time";
        };
        return `the node was asked to end a login ${said("logout")} and to make one ${said("login")}`;
    };
    /** The hosts `tab` goes by from now on, in order (a host's entering page and its last step said apart from its own pages), until `stop()`. */
    const wayOf = (tab) => {
        const way = [];
        const going = (frame) => {
            if (frame !== tab.mainFrame()) return;
            let to;
            try {
                to = new URL(frame.url());
            } catch {
                return; // Not an address.
            }
            if (!/^https?:$/.test(to.protocol)) return;
            const at = `${to.host.split(".")[0]}${to.pathname.startsWith("/common/") ? " (on the way in)" : ""}`;
            if (way[way.length - 1] !== at) way.push(at);
        };
        tab.on("framenavigated", going);
        return { way, stop: () => tab.off("framenavigated", going) };
    };
    /**
     * THE SIGN-IN PAGE'S ADDRESS FOR HOME, LOADED IN B'S TAB TWICE, by nobody's press: an address somebody wrote, as
     * any page of any site can send a tab to it. SAFARI WAS STARTED AGAIN BEFORE: the vault's frame in the sign-in
     * page keeps no key of B, so no login can be made anew there without the passkey. THE SECOND TIME AS SOON AS THE
     * TAB IS BACK AT HOME FROM THE FIRST, which is inside the few seconds after the page posted the session into Home:
     * in them it takes a visitor whose address says no cause for one the app sent straight back, and lets a round
     * nobody pressed for (`quiet`) through, once; THE LINE HOLDS THAT THE VISIT CAME INSIDE THEM (the page's own note
     * of what it did then, read afterwards), or it showed nothing. Then: Home acts as B; its host
     * takes the browser for B; and nothing was pressed or asked of the passkey (each of these said where it does not
     * hold: one does not hide another). `quiet` (a round nobody pressed for): THE NODE WAS ASKED TO END NO LOGIN in
     * the second visit, and the vault's own page asked nothing either. NOT `quiet` (an address that says a person
     * pressed): the page tries once more by its own rule, and where a key of the account is kept, as it is here since
     * the first visit passed the vault's own page (gofractally/psibase#3252), it ends the app's login and makes it
     * anew (sign-in/once-more.ts rule 1); how often the node was asked for either is SAID, NOT HELD.
     * (THE SESSION AT HOME'S HOST IS NOT COMPARED: Home's own frame makes a login of its own, signed with the keys
     * it is given, whenever a round gives them, and that is no session ended. What ends one is asked of the node,
     * and that is what is heard.)
     * (WHATEVER THE LINE BEFORE LEFT: Safari ends first, B is brought into Home as a person would come, by Home's
     * "Sign in" and the passkey where Home is nobody's, and Safari ends again.)
     */
    const theAddressTwice = async (kind, address, quiet) => {
        await safariEnded();
        await backInHome(tabOfB, B, `Home as ${B.name}, before the address is loaded`, async () => {
            await tabOfB.goto(`${HOME}/`).catch(() => {});
            const now = await until("Home says who is signed in", () => tabOfB.evaluate(() => (window.__home && window.__home.account !== undefined ? { account: window.__home.account } : undefined)), 60000);
            if (!now.account) await press(p, tabOfB, tabOfB, tabOfB.locator('#welcome [data-do="sign-in"] >> visible=true').first(), "Home, signed out: Sign in");
        });
        const ended = await safariEnded();
        const from = { presses: p.presses, asked: p.asked.length, questions: questions.length };
        const cost = (since) => `${p.presses - since.presses} press(es); the passkey was asked ${askedSince(since.asked).join(", ") || "nothing"}; the vault's own page asked ${questions.slice(since.questions).join(", ") || "nothing"}`;
        const went = wayOf(tabOfB);
        let first, began, second, heard;
        try {
            p.page = tabOfB;
            await tabOfB.goto(address).catch(() => {});
            await until(`Home, by the sign-in page's address (${kind}), loaded the first time`, async () => went.way.includes("supervisor") && went.way[went.way.length - 1] === "home", 90000);
            first = `the tab went ${went.way.splice(0).join(" > ")}; ${cost(from)}`;
            began = Date.now();
            heard = loginsHeard();
            const since = { presses: p.presses, asked: p.asked.length, questions: questions.length };
            // (Where Home does not act as B again, that is said below WITH what else the line holds: nothing is thrown here.)
            second = await backInHome(tabOfB, B, `Home as ${B.name}, the address loaded a second time`, () => tabOfB.goto(address)).catch((e) => ({ lost: e instanceof Error ? e.message : String(e), met: [], presses: p.presses - since.presses, asked: askedSince(since.asked), questions: questions.slice(since.questions), mark: null }));
        } finally {
            went.stop();
            heard?.stop();
        }
        const way = went.way.join(" > ");
        const whose = await whoseAtHomesHost();
        const taken = await takenForSentBack(tabOfB, quiet);
        // (What the page did by itself with the second visit, in words: an address with no cause is taken for a visitor Home sent straight back; a round nobody pressed for is let through as that, once.)
        const did = quiet ? "let the visit through as the one round nobody pressed for" : "took the visitor for one Home sent straight back";
        const ended2 = heard.asked.filter((one) => one.what === "logout");
        const facts = `the first time: ${first}; the second time the tab went ${way}, on the way: ${second.met.join("; ") || "nothing was met"}; ${askedOfTheNode(heard.asked)}; ${second.presses} press(es); the passkey was asked ${second.asked.join(", ") || "nothing"}; the vault's own page asked ${second.questions.join(", ") || "nothing"}`;
        check(taken >= began, `THE SECOND VISIT DID NOT COME INSIDE THE FEW SECONDS AFTER THE FIRST WAS POSTED INTO HOME (the sign-in page keeps ${taken ? "an older note of what it does then" : "no note of what it does then"} for the tab): it came too late, and this line showed nothing of what the page ends then. ${facts}`);
        // WHAT THE LINE HOLDS, each thing said where it does not hold: one does not hide another.
        const wrong = [];
        // (A ROUND NOBODY PRESSED FOR ENDS NOTHING. An address that says a person pressed is tried once more by the page's own rule, which ends the app's login where a key is kept to make it anew with: said below, not held.)
        if (quiet && ended2.length !== 0) wrong.push(`THE NODE WAS ASKED TO END A LOGIN ${ended2.length} TIME(S) (under a page of ${[...new Set(ended2.map((one) => one.under))].join(", ")}): an address nobody pressed at ended ${B.name}'s session`);
        if (second.lost) wrong.push(`HOME DOES NOT ACT AS ${B.name} AGAIN (${second.lost})`);
        if (!names(whose, B)) wrong.push(`HOME'S HOST TAKES THE BROWSER FOR ${whose || "NOBODY"}`);
        if (second.presses !== 0 || second.asked.length !== 0) wrong.push(`IT TOOK ${second.presses} PRESS(ES) AND ASKED THE PASSKEY ${second.asked.join(", ") || "nothing"}`);
        check(wrong.length === 0, `THE ADDRESS, LOADED A SECOND TIME, COST ${B.name} THE SIGN-IN. ${wrong.join(". ")}. ${facts}`);
        if (quiet) unasked(B, second);
        const ends = quiet ? `AND ENDED NOTHING: ${askedOfTheNode(heard.asked)}` : `AND ${B.name} IS SIGNED IN AS BEFORE (said, not held: ${askedOfTheNode(heard.asked)})`;
        return `${ended}; ${first}; LOADED AGAIN AT ONCE, the sign-in page ${did} (its note for the tab, ${taken - began} ms after the load began) ${ends}; Home acts as ${B.name} and its host takes the browser for ${whose}; the tab went ${way}; ${second.presses} press(es); the passkey was asked ${second.asked.join(", ") || "nothing"}; the vault's own page asked ${second.questions.join(", ") || "nothing"}`;
    };
    await walked(
        "7.13",
        `AN ADDRESS, TWICE (issue 3237): Safari ends and is started again, and the sign-in page's address for Home as a round nobody pressed for (\`quiet=1\`) is loaded in ${B.name}'s tab twice, the second time as soon as the tab is back at Home. Nothing is ended: the node is asked to end no login, Home acts as ${B.name}, its host takes the browser for ${B.name}, and nothing was pressed or asked`,
        () => theAddressTwice("a round nobody pressed for", `${originOf("supervisor")}/sign-in.html?${new URLSearchParams({ app: "home", path: "/", quiet: "1" })}`, true),
        { fatal: false },
    );
    await walked(
        "7.14",
        `THE SAME WITH THE ADDRESS OF A ROUND A PERSON PRESSED FOR (\`asked=1\`, which anybody can write): loaded twice, ${B.name} is signed in as before, nothing was pressed and THE PASSKEY IS NOT ASKED FOR; Home acts as ${B.name} and its host takes the browser for ${B.name}. A key of the account is kept at the second load, and the page then ends the app's login and makes it anew: how often the node was asked for either is said, not held (the vault's own page asks as it does in such a round, 7.4, and the walk's browser answers)`,
        () => theAddressTwice("a round a person pressed for", `${originOf("supervisor")}/sign-in.html?${new URLSearchParams({ app: "home", path: "/", asked: "1" })}`, false),
        { fatal: false },
    );

    // ---- LOGGED IN AGAIN BY A PRESS, AND THE TAB LEFT HOME BEFORE ITS FRAME HAD ENTERED (gofractally/psibase#3452): 7.15.
    /**
     * THE WALK HOLDS DOCUMENTS BACK, TO MAKE A STATE (7.15), as `guestLoginRefused` refuses one request for 9.1. Home's
     * page names the account from the node's word, and the supervisor's frame under it enters the dock a moment
     * later; a person's tab may leave Home, or the browser end, in that moment. Here the moment is made as long as
     * the line needs: EVERY DOCUMENT OF THE SUPERVISOR'S HOST THAT A FRAME ASKS FOR UNDER HOME'S OWN PAGE IS ANSWERED
     * NEITHER WAY. That is the frame's own document (/host.html), the older frame of the supervisor's root that the
     * page library falls back to, and the page Home asks whether this browser is signed in. NOT HELD, and passed on
     * as it is: what is under /common/ (files that run no script); what a frame asks for under Home's ENTERING page
     * (/common/enter: the round's own frames, counted in `passed`); a document at the top of a tab; and every request
     * that is not for a document. Nothing of what a request carries is read: its path alone is kept.
     * From now on until `stop()`, which takes the walk's route off and drops what it held (a request whose frame is
     * gone with its page has nothing left to drop). `held`: the path of each document held back, and when.
     */
    const homesFramesHeld = async () => {
        const held = [];
        const passed = [];
        const waiting = [];
        const theSupervisors = (to) => to.host === AT.signIn && !to.pathname.startsWith("/common/");
        const holdingBack = (route) => {
            const request = route.request();
            // (The page at the top of the tab the asking frame is in; none: the document is the top's own, or no frame is known for it.)
            let under;
            try {
                const frame = request.frame();
                if (request.isNavigationRequest() && frame.parentFrame() !== null) {
                    let top = frame;
                    while (top.parentFrame() !== null) top = top.parentFrame();
                    under = new URL(top.url());
                }
            } catch {
                // A request with no frame is no frame's document.
            }
            if (!under || under.host !== AT.home) return route.fallback();
            const path = new URL(request.url()).pathname;
            if (under.pathname.startsWith("/common/")) {
                passed.push(`${path} under Home's ${under.pathname}`);
                return route.fallback();
            }
            // HELD BACK: answered neither way, until `stop()`.
            held.push({ path, at: Date.now() });
            waiting.push(route);
            return undefined;
        };
        await p.context.route(theSupervisors, holdingBack);
        return {
            held,
            passed,
            stop: async () => {
                await p.context.unroute(theSupervisors, holdingBack);
                for (const route of waiting.splice(0)) await route.abort("aborted").catch(() => {});
            },
        };
    };
    await walked(
        "7.15",
        `(gofractally/psibase#3452) ${B.name} presses Home's "Sign out", then Home's "Sign in" and "Log in as ${B.name}" with the passkey, WHILE THE WALK HOLDS BACK EVERY DOCUMENT OF THE SUPERVISOR'S THAT A FRAME ASKS FOR UNDER HOME'S PAGE, TO MAKE A STATE: the log-in ends at the node's word and the frame under Home's page cannot enter. The note that the dock was left is gone all the same, dropped at ${B.name}'s press; the tab leaves Home, Safari ends and is started again, and Home, opened by its address, acts as ${B.name} by itself: nothing is pressed and nothing is asked of the passkey`,
        async () => {
            // (WHATEVER THE LINE BEFORE LEFT: B is brought into Home as a person would come.)
            await backInHome(tabOfB, B, `Home as ${B.name}, before its "Sign out"`);
            await signedOutAtHome(tabOfB, B);
            const prepared = (holds, what, made = "") =>
                check(holds, `IN THE WALK'S OWN PREPARATION, NOT THE PRODUCT (the walk holds back the documents a frame asks the supervisor's host for under Home's page, to make the state of a tab that left Home before its frame had entered): ${what}.${made ? ` ${made}.` : ""} This line then shows nothing of the note that the dock was left`);
            prepared(await dockLeftNoted(), `NOT REACHED: no note that the dock was left (__Host-ASKERLEFT) is held after ${B.name}'s "Sign out", so there is none for a log-in to drop`);
            const from = { asked: p.asked.length };
            const led = await signInPressed(tabOfB, B);
            check(led.row, `HOME'S "SIGN IN" LED STRAIGHT INTO HOME AS ${led.home}, after ${B.name} had signed out: the passkey was asked ${askedSince(from.asked).join(", ") || "nothing"}`);
            check(led.row.text.startsWith("Log in as "), `the sign-in page offers "${led.row.text}": ${B.name} with no passkey, and no log-in to press for`);
            // (FROM HERE, and not before: Home, nobody's, has asked the supervisor's page whether this browser is signed
            // in and was answered, and the tab rests at the sign-in page. The route is taken off again whatever comes.)
            const back = await homesFramesHeld();
            let state;
            try {
                // (THIS LOG-IN ENDS AT THE NODE'S WORD, ON PURPOSE, as 9.1's sign-up does: Home cannot act as B while its frame is held back.)
                const met = await intoHome(tabOfB, B, led.row).catch((e) => {
                    if (e instanceof Error) e.message = `${e.message}; WHILE THE WALK HELD BACK ${back.held.length} DOCUMENT(S) OF THE SUPERVISOR'S UNDER HOME'S PAGE (${[...new Set(back.held.map((one) => one.path))].join(", ") || "none"}): where Home does not name ${B.name} with its frame held back, it is the walk's own preparation that does not work (NOT REACHED), and this line does not show a fault of the product`;
                    throw e;
                });
                const asked = askedSince(from.asked);
                check(asked.some((one) => one === "get@vault"), `HOME IS ${B.name}'S AGAIN after its "Sign out", and the passkey was asked ${asked.join(", ") || "nothing"} (on the way: ${met})`);
                // (Home's page asks for its frame's document as it starts: waited for, no longer than 20 s, and said where it never came.)
                await until("a document of the supervisor's, asked for by a frame under Home's page and held back", () => back.held.length > 0, 20000).catch(() => undefined);
                const home = await homeSays(tabOfB);
                const made = `the walk held back ${back.held.length} document(s) of the supervisor's under Home's page (${[...new Set(back.held.map((one) => one.path))].join(", ") || "none"}) and passed ${back.passed.length} on under Home's entering page (${[...new Set(back.passed)].join(", ") || "none"}); Home says the node names ${home?.account ?? "nobody"} and this device's supervisor ${home?.device === null ? "has not said who" : `says ${home?.device || "nobody"}`}`;
                prepared(back.held.length > 0, `NOT REACHED: no document was held back, so the frame under Home's page was free to enter and to drop the note itself`, made);
                prepared(hostOf(tabOfB) === AT.home && !!home && names(home.account, B), `the tab is not at a Home that names ${B.name} (it is at ${hostOf(tabOfB)})`, made);
                prepared(home.device === null, `this device's supervisor HAS said who is there, though its frame's documents were held back: some frame under Home's page entered`, made);
                // HELD, and with PLANTS=1 the wrong expectation too (the note expected to stand). RED BEFORE #3452's MEND, by
                // reading: the frame that would drop the note is held back, so only the sign-in page can have dropped it.
                hold(`7.15, the note that the dock was left (__Host-ASKERLEFT) still held once the log-in ${B.name} pressed for had ended in Home, whose frame had not entered`, await dockLeftNoted(), false, true);
                state = `on the way: ${met}; asked of the passkey: ${asked.join(", ")}; THE STATE MADE: ${made}; THE NOTE THAT THE DOCK WAS LEFT (__Host-ASKERLEFT) WAS NOT HELD THEN`;
            } finally {
                // THE TAB LEAVES HOME, its frame never having entered; then what was held back is dropped and the route taken off.
                await tabOfB.goto("about:blank").catch(() => {});
                await back.stop();
            }
            // SAFARI ENDS, AND HOME COMES BACK AS B BY ITSELF (`homeAgainUnasked` holds it, and says what it knew where it
            // does not). WHAT HOME TOOK IS HELD ONCE MORE HERE, as it was read, and with PLANTS=1 the wrong expectation
            // too: one press and no passkey, which is what a person met before #3452's mend (by reading: the note
            // stood, the page Home asks said no, and Home rested at its note with its one press for the account).
            let took;
            const again = await homeAgainUnasked(tabOfB, B, `Home as ${B.name} after Safari was started again, the tab having left Home before its frame had entered`, (cost) => (took = cost));
            hold(`7.15, what Home, opened by its address after Safari's end, took to act as ${B.name} again`, took, { presses: 0, asked: [], questions: [] }, { presses: 1, asked: [], questions: [] });
            return `${state}; the tab left Home, the held documents were dropped and the route taken off; ${again}`;
        },
        { fatal: false },
    );

    // ====================================================================== 8
    let windowOfC;
    await walked("8.1", `${C.name} signs up in the same browser, from Home (whoever is signed in there presses "Sign out" first): Home as ${C.name}`, async () => {
        p.page = tabOfB;
        const out = await nobodyAtHome(tabOfB, B);
        windowOfC = await signsUpFromHome(tabOfB, C);
        p.page = windowOfC;
        return `before it: ${out}; Home as ${C.name}, in the window its passkey was made in; the device holds ${(await p.passkeys()).length} passkeys`;
    });
    await walked(
        "8.2",
        `the note of ${C.name}'s arrival (__Host-ARRIVED) is gone as soon as ${C.name} has signed up: in a browser that keeps the frames apart the sign-up's own round passed a sign-in page, which took the arrival up. Safari ends at once and is started again; Home, opened by its address, acts as ${C.name}: nothing is pressed and nothing is asked of the passkey`,
        async () => {
            check(
                !(await arrivalNoted()),
                `A NOTE OF AN ARRIVAL IS STILL HELD (__Host-ARRIVED) right after ${C.name} signed up: no sign-in page took it up in the sign-up's own round. Where the frames are kept apart the frame that takes the new account in answers the app's entering page "nothing" once all is done, and the tab goes round by a sign-in page at once; with the note left, the sign-in pages have no session of their own two minutes on, and whoever opens Home later is asked to sign in again`,
            );
            return `no note of an arrival was held once ${C.name} had signed up; ${await homeAgainUnasked(windowOfC, C, `Home as ${C.name} after Safari was started again`)}`;
        },
        { fatal: false },
    );
    await walked(
        "8.3",
        `Safari ends and is started again once more, the note of ${C.name}'s arrival taken up at the sign-up: the sign-in page's plugins have never met ${C.name} and the vault's frame under it holds no key; Home, opened by its address, acts as ${C.name}: nothing is pressed, nothing is asked, and the sign-in page told its plugins of ${C.name} once`,
        async () => {
            check(!(await arrivalNoted()), `a note of an arrival is still held (__Host-ARRIVED): no sign-in page took it up, and this line is of an account whose arrival was taken up`);
            const ended = await safariEnded();
            // (What the tab's console is told by the sign-in page's calls to its plugins: common-lib writes a line for each call that is refused, and the plugin's reason after it.)
            const heard = { notMet: 0, told: 0 };
            const hearing = (message) => {
                const text = message.text();
                if (/Account is not known to this device/.test(text)) heard.notMet += 1;
                if (/Call to host:login\/admin->adoptVaultAccountFor failed/.test(text)) heard.told += 1;
            };
            windowOfC.on("console", hearing);
            let back;
            try {
                back = await backInHome(windowOfC, C, `Home as ${C.name} after Safari was started again once more`);
            } finally {
                windowOfC.off("console", hearing);
            }
            const said = unasked(C, back);
            check(heard.notMet === 1, `THIS LINE DID NOT MEET WHAT IT IS OF: the sign-in page's plugins said ${heard.notMet} time(s) that ${C.name} is not known to this device, not once; where they know ${C.name} the login is made as ever and nothing here is shown`);
            check(heard.told === 1, `THE SIGN-IN PAGE TOLD ITS PLUGINS OF ${C.name} ${heard.told} TIME(S) AND WAS REFUSED EACH TIME, not once: the vault's frame under it holds no key and no wait brings one, and each further try holds the page for most of a second`);
            return `${ended}; the sign-in page's plugins said once that ${C.name} is not known to this device, were told of ${C.name} ${heard.told} time(s) and refused for want of a key; ${said}`;
        },
        { fatal: false },
    );

    // ====================================================================== 9
    /**
     * THE WALK'S OWN DEVICE, NOT A PERSON'S ACT: Chromium's passkey device holds three passkeys and makes no fourth
     * (the head of this file). The passkeys named leave every window's device; how many windows held one.
     */
    const offTheDevice = async (ids) => {
        let from = 0;
        for (const device of p.devices) {
            if (device.page.isClosed()) continue;
            const { credentials } = await device.cdp.send("WebAuthn.getCredentials", { authenticatorId: device.authenticatorId });
            const held = credentials.filter((one) => ids.includes(one.credentialId));
            for (const one of held) await device.cdp.send("WebAuthn.removeCredential", { authenticatorId: device.authenticatorId, credentialId: one.credentialId });
            from += held.length ? 1 : 0;
        }
        return from;
    };
    /**
     * THE WALK REFUSES ONE REQUEST, TO MAKE A STATE (9.1). At the end of a sign-up the supervisor's arriving frame
     * (arrive.html, held by the app's entering page) asks the node to take the passkey's guest login. Where the node
     * takes it and the frame's storage is kept apart, the frame has the tab go round by a sign-in page at once, and
     * that page takes the arrival up (Supervisor arrive.ts; gofractally/psibase#3413). WHERE THE NODE DOES NOT TAKE
     * IT the sign-up ends as every sign-up ended before: the note of the arrival held, and no sign-in page seen.
     * That state is made here by refusing THAT request of THAT frame and no other: a POST to the node's
     * `/guest-login` made by a frame at the supervisor's arrive.html that is not the top of its tab. Every other
     * request is passed on as it is. Nothing of what a request carries is read.
     * From now on until `stop()`, which takes the walk's route off again. `refused`: when each such request was
     * refused. `seen`: when a sign-in page was loaded at the top of a tab AFTER the first refusal.
     */
    const guestLoginRefused = async () => {
        const refused = [];
        const seen = [];
        const theGuestLogin = (to) => to.host === `transact.${ROOT}` && to.pathname === "/guest-login";
        const refusing = (route) => {
            const request = route.request();
            let arriving = false;
            try {
                const frame = request.frame();
                const under = new URL(frame.url());
                arriving = frame.parentFrame() !== null && under.host === AT.signIn && under.pathname === "/arrive.html";
            } catch {
                // A request with no frame is not the arriving frame's.
            }
            if (request.method() !== "POST" || !arriving) return route.fallback();
            refused.push(Date.now());
            return route.abort("connectionrefused");
        };
        const seeing = (request) => {
            if (!refused.length || !request.isNavigationRequest()) return;
            let to;
            try {
                to = new URL(request.url());
            } catch {
                return; // Not an address.
            }
            if (to.host !== AT.signIn || to.pathname !== "/sign-in.html") return;
            let framed = false;
            try {
                framed = request.frame().parentFrame() !== null;
            } catch {
                // A tab that begins there has no frame yet: it is the top of its tab.
            }
            if (!framed) seen.push(Date.now());
        };
        await p.context.route(theGuestLogin, refusing);
        p.context.on("request", seeing);
        return {
            refused,
            seen,
            stop: async () => {
                p.context.off("request", seeing);
                await p.context.unroute(theGuestLogin, refusing);
            },
        };
    };
    let windowOfD;
    await walked("9.1", `THE WALK REFUSES ONE REQUEST HERE, TO MAKE A STATE: the guest's login that the arriving frame asks the node to take at the end of ${D.name}'s sign-up is refused, once, so that the sign-up ends as one whose guest login the node did not take (as every sign-up ended before gofractally/psibase#3413): the note of the arrival held, and no sign-in page seen. ${D.name} signs up in the same browser, from Home (whoever is signed in there presses "Sign out" first): Home as ${D.name} BY THE NODE'S WORD (this sign-up alone is taken to have ended when Home names ${D.name}, not when Home acts as ${D.name}: on purpose, its end is the state the walk makes)`, async () => {
        check(passkeysOfA.length === 1, `the device held ${passkeysOfA.length} passkeys once ${A.name} had signed up, not one: which is ${A.name}'s is not known`);
        const windows = await offTheDevice(passkeysOfA);
        const held = (await p.passkeys()).length;
        check(windows > 0 && held === 2, `${A.name}'s passkey was taken off ${windows} window(s) of the walk's device, which holds ${held} passkeys then, not 2: the fourth would not be made`);
        p.page = windowOfC;
        const out = await nobodyAtHome(windowOfC, C);
        const before = (await p.passkeys()).map((one) => one.credentialId);
        // (The walk's route is set for this one sign-up and taken off again before anything else is done, whatever comes of the sign-up.)
        const refusal = await guestLoginRefused();
        try {
            // (THIS SIGN-UP ALONE ENDS AT THE NODE'S WORD, ON PURPOSE: its end is the state the walk makes, and what
            // Home does on this device after it is what 9.2 and 9.3 are of. Whether Home ever acts as D here is not
            // waited for, and not known.)
            windowOfD = await signsUpFromHome(windowOfC, D, { atTheNodesWord: true });
        } catch (e) {
            if (e instanceof Error) e.message = `${e.message}; WHILE THE WALK REFUSED THE ARRIVING FRAME'S GUEST LOGIN (${refusal.refused.length} request(s) refused by then): where the sign-up does not end in Home with that one request refused, it is the walk's own preparation that does not work, and this line does not show a fault of the product`;
            throw e;
        } finally {
            await refusal.stop();
        }
        p.page = windowOfD;
        // THE STATE THE WALK MEANT TO MAKE, held as its own preparation: exactly one request refused, the note of the
        // arrival held, and no sign-in page seen since. Where one of these is not so, the line is red FOR THE WALK.
        const noted = await arrivalNoted();
        const made = `the walk refused ${refusal.refused.length} request(s) of the arriving frame for the guest's login; the note of the arrival (__Host-ARRIVED) is ${noted ? "held" : "not held"}; a sign-in page was loaded at the top of a tab ${refusal.seen.length} time(s) after the refusal`;
        const prepared = (holds, what) => check(holds, `IN THE WALK'S OWN PREPARATION, NOT THE PRODUCT (the walk refuses the arriving frame's guest login, to make the state of a sign-up whose guest login the node did not take): ${what}. ${made}. The lines 9.2 and 9.3 stand on that state`);
        prepared(refusal.refused.length > 0, `no request was refused: the arriving frame asked the node to take no guest login that the walk's route saw`);
        prepared(refusal.refused.length === 1, `more than one request was refused: the walk's route is for one`);
        prepared(noted, `the state was not made: no note of an arrival is held after the sign-up`);
        prepared(refusal.seen.length === 0, `the state was not made: a sign-in page was seen after the refusal`);
        const all = (await p.passkeys()).map((one) => one.credentialId);
        // (D's window is left with D's passkey alone: the head of this file, "A NAME TYPED AT THE SIGN-IN PAGE".)
        const own = all.filter((id) => !before.includes(id));
        check(own.length === 1, `${own.length} passkeys were made by ${D.name}'s sign-up, not one: which is ${D.name}'s is not known`);
        const there = p.devices.find((device) => device.page === windowOfD);
        check(there, `the window ${D.name}'s passkey was made in has no passkey device of the walk's`);
        const { credentials } = await there.cdp.send("WebAuthn.getCredentials", { authenticatorId: there.authenticatorId });
        check(credentials.some((one) => one.credentialId === own[0]), `${D.name}'s passkey is not on the device of the window Home is ${D.name}'s in`);
        for (const one of credentials) if (one.credentialId !== own[0]) await there.cdp.send("WebAuthn.removeCredential", { authenticatorId: there.authenticatorId, credentialId: one.credentialId });
        return `(the walk's device first: ${A.name}'s passkey, which no later line uses, taken off ${windows} window(s), since Chromium's device makes no fourth) before it: ${out}; THE STATE MADE: ${made}; Home names ${D.name} (the node's word: whether Home acts as ${D.name} was not waited for), in the window its passkey was made in; the device holds ${all.length} passkeys (and that window's is left with ${D.name}'s alone, ${credentials.length - 1} copied one(s) taken off it: a name typed at the sign-in page is answered by whichever the device lists first)`;
    });
    await walked(
        "9.2",
        `the note of ${D.name}'s arrival is gone (five minutes on: __Host-ARRIVED removed) and no sign-in page was seen meanwhile; Safari ends and is started again; Home, opened by its address, goes through the sign-in page by itself at most once and rests at its note for ${D.name}; loaded again, it does not go round again`,
        async () => {
            check(await arrivalNoted(), `no note of an arrival is held (__Host-ARRIVED) right after ${D.name} signed up: a sign-in page took it up, and this line would not be of an account the sign-in pages never saw`);
            await p.context.clearCookies({ name: "__Host-ARRIVED" });
            check(!(await arrivalNoted()), "the note of the arrival could not be removed");
            const ended = await safariEnded();
            // (TOLD, NOT HELD: whether the note that the dock was left, written by the "Sign out" before D's sign-up,
            // stood by its name when Safari's end first read the cookies. 9.1 ends at the node's word, so whether the
            // frame under Home had dropped it by then is not this walk's to decide: either is said, neither is held.)
            const noted = readFirst.split(", ").includes("__Host-ASKERLEFT (supervisor)");
            const from = { presses: p.presses, asked: p.asked.length, approvals };
            const first = await restsAtItsNote(windowOfD, D, `Home at rest at its note for ${D.name} after Safari was started again`);
            const again = await restsAtItsNote(windowOfD, D, `Home at rest at its note for ${D.name}, loaded again`, () => windowOfD.reload());
            const cost = `${p.presses - from.presses} press(es); the passkey was asked ${askedSince(from.asked).join(", ") || "nothing"}; the vault's own page was come to ${approvals - from.approvals} time(s)`;
            check(first.rounds <= 1 && again.rounds === 0, `HOME WENT ROUND BY ITSELF ${first.rounds} time(s) when it was opened and ${again.rounds} more time(s) when it was loaded again, for an account this device cannot act as without a question: once is all it may try. ${cost}`);
            check(p.presses === from.presses && p.asked.length === from.asked, `something was pressed or asked of the passkey while Home came to rest: ${cost}`);
            return `${ended}; TOLD, NOT HELD: the note that the dock was left (__Host-ASKERLEFT) was ${noted ? "STILL HELD" : "not held"} when the cookies were first read, every tab led away by then; Home set out for the sign-in page ${first.rounds} time(s) by itself and rests at its note "${first.says}"${first.mark ? ` (its tab notes the round it made, for ${first.mark})` : ""}; loaded again: ${again.rounds} more time(s), and the same note; ${cost}`;
        },
        { fatal: false },
    );
    await walked(
        "9.3",
        `from there ${D.name} is in Home again: nothing is pressed and nothing is asked of the passkey`,
        async () => unasked(D, await backInHome(windowOfD, D, `Home as ${D.name}, from its note`)),
        { fatal: false },
    );
    await walked(
        "9.4",
        `Safari ends and is started again once more, ${D.name} having come back through the sign-in page: Home, opened by its address, acts as ${D.name}: nothing is pressed and nothing is asked of the passkey`,
        async () => {
            const ended = await safariEnded();
            return `${ended}; ${unasked(D, await backInHome(windowOfD, D, `Home as ${D.name} after Safari was started again`))}`;
        },
        { fatal: false },
    );
    await walked(
        "9.5",
        `the sign-in pages' own session is gone (it ran out); Safari ends and is started again; Home, opened by its address, goes through the sign-in page by itself once, is sent straight back and rests at its note for ${D.name}: the tab does not rest on the sign-in page, and nothing is pressed or asked`,
        async () => {
            // (The sign-in pages' session for this browser, in the supervisor's own page's storage: removed, as when its time is over.)
            await broom.goto(`${originOf("supervisor")}/common/whoami`).catch(() => {});
            check(hostOf(broom) === `supervisor.${ROOT}`, `the tab could not be taken to the supervisor's host: it is at ${hostOf(broom)}`);
            const had = await broom.evaluate(() => {
                const there = window.localStorage.getItem("psibase.guest-session.v1") !== null;
                window.localStorage.removeItem("psibase.guest-session.v1");
                return there;
            });
            check(had, `the sign-in pages held no session of their own before this line: it would show nothing of a session that ran out`);
            const ended = await safariEnded();
            const from = { presses: p.presses, asked: p.asked.length, approvals };
            const rest = await restsAtItsNote(windowOfD, D, `Home at rest at its note for ${D.name}, the sign-in pages' own session gone`).catch((e) => {
                if (e instanceof Error) e.message = `${e.message}; THE TAB RESTS AT ${hostOf(windowOfD)}${new URL(windowOfD.url()).pathname}, where nobody pressed to be`;
                throw e;
            });
            const cost = `${p.presses - from.presses} press(es); the passkey was asked ${askedSince(from.asked).join(", ") || "nothing"}; the vault's own page was come to ${approvals - from.approvals} time(s)`;
            check(rest.rounds === 1, `Home set out for the sign-in page ${rest.rounds} time(s) by itself, not once. ${cost}`);
            check(p.presses === from.presses && p.asked.length === from.asked && approvals === from.approvals, `something was pressed, asked of the passkey or asked of the vault's own page while Home came to rest: ${cost}`);
            return `${ended}; the sign-in pages' own session removed; Home set out for the sign-in page ${rest.rounds} time(s) by itself, was sent straight back and rests at its note "${rest.says}"; ${cost}`;
        },
        { fatal: false },
    );
    await walked(
        "9.6",
        `THROUGH THE WHOLE WALK the vault's own page asked the node for a note of the sign-in page's only where one could be: for the note that its record has an app entered as an account, every question but the one 7.12 makes on purpose was answered with the note; and for the note of a press, never in a round nobody pressed for`,
        async () => {
            const entered = enteredAsked(0);
            const missed = entered.filter((one) => one.status !== 200 && !askedOnPurpose.includes(one));
            const press = notesAsked.filter((one) => one.slot === "chosen");
            const quietPress = press.filter((one) => one.quiet);
            check(entered.length - askedOnPurpose.length > 0, `the vault's own page never asked the node for the sign-in page's note in this walk: no round gave again, and this line shows nothing`);
            check(missed.length === 0, `THE VAULT'S OWN PAGE ASKED THE NODE ${missed.length} TIME(S) FOR A NOTE OF THE SIGN-IN PAGE'S THAT WAS NOT THERE (${answered(missed)}; ${entered.length} question(s) in all, ${askedOnPurpose.length} of them 7.12's own): it is asked for only where the address says one was left and the page's own records say the grant`);
            check(quietPress.length === 0, `THE VAULT'S OWN PAGE ASKED THE NODE ${quietPress.length} TIME(S) FOR THE NOTE OF A PRESS IN A ROUND NOBODY PRESSED FOR (${answered(quietPress)}): no press is behind such a round, and the question finds nothing`);
            return `the note that the sign-in page's record has an app entered as an account was asked for ${entered.length} time(s): ${entered.length - askedOnPurpose.length} answered with the note, ${askedOnPurpose.length} answered "nothing in transit" where 7.12 asked on purpose; the note of a press was asked for ${press.length} time(s), none in a round nobody pressed for (${press.filter((one) => one.status === 404).length} of them found nothing: a round a person pressed for in which the sign-in page went on with no press of its own, as on head)`;
        },
        { fatal: false },
    );
} catch (e) {
    if (!e?.stopped) {
        counts.fail += 1;
        console.log(`FAIL the walk itself: ${e?.stack ?? e}`);
    }
} finally {
    if (p?.outside.length) red(p.tag, `REQUESTS TO A NAME THAT IS NOT THE CHAIN'S: ${[...new Set(p.outside)].slice(0, 5).join(", ")}`);
    const cost = p ? await tally(p).catch((e) => `not counted: ${e?.message ?? e}`) : "";
    await closeBrowser();
    console.log(`${reds.length ? "FAIL" : "ok  "} [chromium] 5 every press was made where the thing is drawn, in the window, with nothing over it; no request left for another name${reds.length ? ` — ${reds.length} red` : ""}`);
    for (const one of notes) console.log(`note ${one}`);
    for (const one of reds) console.log(`red  ${one}`);
    console.log(`cost [chromium] ${cost}`);
    // (A line on the list that was not reached, or that no line of the walk has: the list is not what the walk showed.)
    const unseen = Object.keys(OPEN_ON_HEAD).filter((id) => !openFailed.includes(id));
    const failed = counts.fail - openFailed.length + (reds.length ? 1 : 0);
    if (!failed && unseen.length) console.log(`FAIL [chromium] the list OPEN_ON_HEAD names ${unseen.join(", ")}, which the walk did not see fail`);
    // (The open lines, under their issues: "issue 2831: 2.2, 2.3; issue 3208: 9.3".)
    const open = [...new Set(openFailed.map((id) => OPEN_ON_HEAD[id]))].map((issue) => `issue ${issue}: ${openFailed.filter((id) => OPEN_ON_HEAD[id] === issue).join(", ")}`).join("; ");
    // (With PLANTS=1: the wrong-expectation lines, before the walk's last line; a run in which one of them was not reached or not red fails.)
    const wrongLines = wrongEnd();
    if (wrongLines.lines) console.log(wrongLines.lines);
    console.log(`sign-out-kept-apart walk chromium: ${counts.ok + (reds.length ? 0 : 1)} held, ${failed + (!failed && unseen.length ? 1 : 0)} failed, ${openFailed.length} open${open ? ` (${open})` : ""}, ${((Date.now() - started) / 1000).toFixed(0)} s`);
    process.exitCode = failed || unseen.length || !wrongLines.well ? 1 : 0;
}
