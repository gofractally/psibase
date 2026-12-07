# Homepage: deprecated

What this is: the old home app: the old wallet, swap and name-market pages, the Chainmail and Contacts pages, account recovery, invites, settings, the dashboard and the profile editor.

What replaced it: `www` (`packages/user/Www`) as the network's home: the bare network name redirects to it (the http service's default front page), its package's postinstall sets the Branding network name, and the host named after the network is a proxy of it. The wallet is `packages/user/Tokens`. The profile link of the account menu leads to the Profiles app's own page. Chainmail's and Contacts' pages, account recovery, invites and settings have NO new page yet.

Moved out of the build by gofractally/psibase#2428. Nothing here is built,
installed, tested or listed in a workspace, a package set or the package
index. It is kept as reference for the rework: nothing new is modelled on it
or linked against it.
