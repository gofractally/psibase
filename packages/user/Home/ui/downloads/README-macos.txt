psibrowser {version} for macOS, Apple silicon (arm64)
Built {built} from {source} ({commit}).

WHAT IT IS
One program: a psibase network in a window of its own. It has two modes,
chosen when it is started:

  --mode light   No node. The network is followed by its producers'
                 signatures, and every file of an app is checked against
                 what the network published before it is shown. What an
                 app asks is still answered by a provider (--peer), on
                 its word.
  --mode full    A node of your own with a window: it runs every
                 transaction itself and asks nobody. It needs the
                 bandwidth and the disk to keep up with the network.

IT IS A COMMAND-LINE PROGRAM, not an app with an icon. Start it from
Terminal, as below.

THIS BUILD IS NOT NOTARIZED
It is not signed with an Apple Developer ID and Apple has not notarized
it ({signed}). macOS marks every file a browser downloads, and the mark
stays on the program when this archive is unpacked (by a double-click and
by `tar` in Terminal alike: seen on macOS 26.3). With the mark on it,
macOS will not open the program: its own check answers "rejected", and it
is expected to say that Apple could not verify the program. (We have not
tried the double-click itself.)

To run it, take the mark off yourself, in Terminal, in the folder the
download is in:

  1. Check that the file is the one the network published. The page you
     downloaded it from shows its SHA-256; this must print the same:

         shasum -a 256 {archive}

  2. Unpack it:

         tar xzf {archive}

  3. Take macOS's download mark off the program:

         xattr -d com.apple.quarantine {folder}/psibrowser

  4. Run it (below). Only do this for a file whose SHA-256 matched.

RUN IT
Light mode:

    {folder}/psibrowser --mode light --chain <the network's chain id> --peer http://<a node of the network>

  - The chain id (64 hex digits) is the one thing light mode takes on
    your word: get it from a source you trust. It is needed the first
    time and kept after.
  - If the node answers to a name other than psibase.localhost, add
    --host <that name>.
  - Only a network whose producers sign their blocks can be followed.
  - An app that is not published in the network's file store is not
    shown unless you add --show-unverified.

Full mode:

    {folder}/psibrowser --mode full --peer <a node of the network> --prefix <a psibase installation>

  - THIS BUILD DOES NOT CARRY the node's own local services, so full mode
    needs --prefix: a psibase installation or build tree that has
    share/psibase/packages. Without it the program stops and says so.

    {folder}/psibrowser --help     every option

Source: {source} in the network's repository. Build it yourself with
`cargo build --release` there.
