//! The view's own wiring (`src/lib.rs`), without a client or a node: it
//! is delivered a size and keys by hand, the frames it sends are read back
//! as text, and what it asks of its plugin is collected and answered here.
//! Its one live query is answered with ITEMS THE REAL PLUGIN GAVE: made on
//! a thread of its own (an instance of the plugin of its own), behind the
//! host the plugin's own tests play.
//!
//! What a key means and what a line says is `tests/screen.rs`'s. Here: the
//! view opens its one query, on its own app's plugin, with the prepared
//! bytes; draws each answer; sends each intent as one call of the plugin;
//! and says what became of it.

#[path = "../../client-plugin/tests/common/mod.rs"]
mod common;

use nft_cli_view::__dispatcher as view;
use nft_cli_view::model::KEYS;
use nft_cli_view::queries;
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, NEXT, OK};
use psibase_client_plugin::live::Live;
use psibase_client_plugin::rt::testing as client;
use psibase_client_plugin::term::{style, Color, Frame, Key};

const PLUGIN: &str = "nft";
/// Light magenta, as a frame says a colour: kept for the names of accounts
/// in every terminal view.
const NAME_COLOUR: Color = 14;

fn request() -> Vec<u8> {
    queries::mine::Variables {}.request().unwrap()
}

/// What the real plugin answers the view's query with, for alice, where
/// the node has what `setup` gives it.
fn answered(setup: fn(&mut common::Host)) -> Live {
    let played = std::thread::spawn(move || {
        let mut host = common::Host::start();
        setup(&mut host);
        let query = host.open(PLUGIN, common::VIEW, request());
        host.item(query)
    });
    played.join().expect("the plugin answered")
}

/// alice: her own 3 and 5 (5 on offer to bob), 9 that bob made and offers
/// to her; and she accepts carol's NFTs at once.
fn typical(host: &mut common::Host) {
    let node = &mut host.node;
    node.mint(3, "alice");
    node.mint(5, "alice");
    node.credit(5, "bob");
    node.mint(9, "bob");
    node.credit(9, "alice");
    node.set_auto("alice", "carol", true);
}

/// The view's client and its plugin, played.
#[derive(Default)]
struct World {
    /// What the view asked of its plugin, in order.
    asked: Vec<Envelope>,
    /// What it told its client, but for frames and the key bar: by method.
    told: Vec<String>,
    frame: Option<Frame>,
    /// The client's key bar, as the view last set it.
    hint: String,
}

impl World {
    /// Takes what the view sent since: frames and the key bar are kept,
    /// what it asks of its plugin is collected (and not answered).
    fn pump(&mut self) {
        for e in client::sent() {
            // A view sends to its own app's plugin and to its client, nothing else.
            assert!(e.to == HOST || e.to == PLUGIN, "{e:?}");
            if e.to == PLUGIN {
                self.asked.push(e);
                continue;
            }
            match e.method.as_str() {
                "frame" => self.frame = Some(psio::from_pssz::<(Frame,)>(&e.body).unwrap().0),
                "hint" => self.hint = psio::from_pssz::<(String,)>(&e.body).unwrap().0,
                other => self.told.push(other.to_string()),
            }
        }
    }

    /// The view is opened in a region of `cols` by `rows`.
    fn open(cols: u16, rows: u16) -> World {
        client::reset();
        client::login(view, "alice", PLUGIN, "c0ffee");
        assert!(
            client::sent().is_empty(),
            "a view does nothing until it has a screen"
        );
        let mut world = World::default();
        client::request(view, HOST, 0, "resize", psio::to_pssz(&(cols, rows)));
        world.pump();
        world
    }

    fn key(&mut self, code: &str) {
        let key = Key {
            code: code.to_string(),
            ctrl: false,
            alt: false,
        };
        client::request(view, HOST, 0, "key", psio::to_pssz(&(key,)));
        self.pump();
    }

    fn type_in(&mut self, text: &str) {
        for c in text.chars() {
            self.key(&c.to_string());
        }
    }

    /// The plugin's next answer of the view's live query.
    fn next(&mut self, item: &Live) {
        client::reply(view, self.asked[0].request, NEXT, psio::to_pssz(item));
        self.pump();
    }

    /// The plugin's reply to what the view asked last.
    fn reply(&mut self, method: &str, words: &str) {
        let request = self.asked.last().expect("something asked").request;
        client::reply(view, request, method, psio::to_pssz(&words.to_string()));
        self.pump();
    }

    /// What the view asked of its plugin last: the method and its packed arguments.
    fn last(&self) -> (&str, &[u8]) {
        let e = self.asked.last().expect("something asked");
        (e.method.as_str(), &e.body)
    }

    /// The frame, as lines of text.
    fn screen(&self) -> Vec<String> {
        let frame = self.frame.as_ref().expect("a frame");
        let mut rows = vec![vec![' '; frame.cols as usize]; frame.rows as usize];
        for run in &frame.runs {
            for (i, ch) in run.text.chars().enumerate() {
                if let Some(cell) = rows[run.y as usize].get_mut(run.x as usize + i) {
                    *cell = ch;
                }
            }
        }
        rows.into_iter()
            .map(|r| r.into_iter().collect::<String>().trim_end().to_string())
            .collect()
    }

    /// The last line of the screen that says something.
    fn said(&self) -> String {
        let screen = self.screen();
        let last = screen.iter().rev().find(|line| !line.is_empty());
        last.cloned().unwrap_or_default()
    }
}

// THE FAULTS THIS CATCHES: a query opened on another plugin, or more than one, or with other bytes than the
// prepared ones; an answer that is not drawn; an intent sent as another call or with other arguments than the
// model asked; a refusal shown with its kind, or not shown; a key bar or a pointing region that is not sent.
#[test]
fn the_view_opens_its_one_query_draws_each_answer_and_sends_each_intent_as_one_call() {
    let first = answered(typical);
    let mut world = World::open(60, 16);
    // ONE request, of its own app's plugin: the live query, the bytes prepared when the view was built.
    assert_eq!(world.asked.len(), 1);
    let live = &world.asked[0];
    assert_eq!(
        (live.to.as_str(), live.method.as_str()),
        (PLUGIN, "live"),
        "{live:?}"
    );
    assert_eq!(live.body, psio::to_pssz(&(request(),)));
    // Until it is answered: nothing is listed.
    assert_eq!(world.screen()[..3], ["Nifty", "", "   …"]);
    assert_eq!(world.hint, KEYS);

    // The plugin's answer is what is drawn.
    world.next(&first);
    assert_eq!(
        world.screen()[..12],
        [
            "Nifty   @alice",
            "",
            "Yours  2",
            " ▸ #3   @alice",
            "   #5   @alice   → @bob  waiting",
            "",
            "Offered to you  1",
            "   #9   @bob   from @bob",
            "",
            "Accept at once  1",
            "   @carol",
            "",
        ]
    );
    assert_eq!(world.hint, format!("g give   b burn   {KEYS}"));
    // Each row is a region that says its place: a press there points at it.
    let frame = world.frame.clone().unwrap();
    assert_eq!(
        [3, 4, 7, 10].map(|y| frame.hit_at(1, y)),
        [Some("row:0"), Some("row:1"), Some("row:2"), Some("row:3")]
    );
    assert_eq!((frame.hit_at(1, 2), frame.cursor), (None, None));
    // The names of accounts, and nothing else, are in the colour kept for them: light magenta, bold.
    let names = frame.runs.iter().filter(|run| run.fg == NAME_COLOUR);
    assert_eq!(
        names
            .clone()
            .map(|run| run.text.as_str())
            .collect::<Vec<_>>(),
        ["@alice", "@alice", "@alice", "@bob", "@bob", "@bob", "@carol"]
    );
    assert!(names.clone().all(|run| run.style == style::BOLD));
    world.key("row:2");
    assert_eq!(world.screen()[7], " ▸ #9   @bob   from @bob");
    assert_eq!(world.hint, format!("a accept   {KEYS}"));

    // An intent is ONE call of the plugin, awaited: what became of it is said when the plugin answers.
    world.key("a");
    assert_eq!(world.asked.len(), 2);
    assert_eq!(
        world.last(),
        ("take", &psio::to_pssz(&(9u32, String::new()))[..])
    );
    assert_eq!(world.said(), "  Sending…");
    world.reply(OK, &"cd".repeat(32));
    assert_eq!(world.said(), "  Accepted.");
    // Nothing was read again for it: what is listed is what the query's last answer said.
    assert_eq!(world.asked.len(), 2);
    assert_eq!(world.screen()[7], " ▸ #9   @bob   from @bob");

    // A refusal: the plugin's words, without the kind they travel with.
    world.key("n");
    assert_eq!(world.last(), ("mint", &psio::to_pssz(&())[..]));
    world.reply(ERROR, "chain: the nft service said no");
    assert_eq!(world.said(), "  the nft service said no");

    // A field typed into: the text cursor is in it, and the key bar says the field's keys.
    world.key("Up");
    world.key("Up");
    world.key("g");
    world.type_in("carol");
    assert_eq!(
        world.screen()[11..16],
        [
            "",
            "  Give #3",
            "    To     carol",
            "    Memo      0/80",
            ""
        ]
    );
    assert_eq!(world.frame.as_ref().unwrap().cursor, Some((16, 13)));
    assert!(world.hint.starts_with("Tab "), "{}", world.hint);
    world.key("Tab");
    world.type_in("hi");
    assert_eq!(world.frame.as_ref().unwrap().cursor, Some((13, 14)));
    world.key("Enter");
    let args = (3u32, "carol".to_string(), "hi".to_string());
    assert_eq!(world.last(), ("give", &psio::to_pssz(&args)[..]));
    world.reply(ERROR, "carol is not an account");
    assert_eq!(world.said(), "  carol is not an account");

    // The query's next answer is drawn as it comes: here, with nothing the account's any more.
    let empty = answered(|_| {});
    world.next(&empty);
    assert_eq!(
        world.screen()[2..10],
        [
            "Yours",
            "   None",
            "",
            "Offered to you",
            "   None",
            "",
            "Accept at once",
            "   None"
        ]
    );
    assert_eq!(world.hint, KEYS);

    // q: the client is told to leave, and the plugin is asked nothing.
    assert!(world.told.is_empty(), "{:?}", world.told);
    world.key("q");
    assert_eq!(world.told, ["quit"]);
    assert_eq!(world.asked.len(), 4);
}

// THE FAULT THIS CATCHES: in a region too short for the lists, the row pointed at or the line that says what was
// done drawn outside it.
#[test]
fn in_a_short_region_the_row_pointed_at_and_the_foot_are_drawn() {
    let many = answered(|host| {
        for id in 1..=40 {
            host.node.mint(id, "alice");
        }
    });
    let mut world = World::open(40, 9);
    world.next(&many);
    assert_eq!(
        world.screen(),
        [
            "Nifty   @alice",
            "",
            "Yours  40",
            " ▸ #1    @alice",
            "   #2    @alice",
            "   #3    @alice",
            "   #4    @alice",
            "",
            "",
        ]
    );
    for _ in 0..20 {
        world.key("Down");
    }
    world.key("n");
    assert_eq!(
        world.screen(),
        [
            "Nifty   @alice",
            "   #16   @alice",
            "   #17   @alice",
            "   #18   @alice",
            "   #19   @alice",
            "   #20   @alice",
            " ▸ #21   @alice",
            "",
            "  Sending…",
        ]
    );
    // The regions are of the lines as they are drawn now.
    let frame = world.frame.clone().unwrap();
    assert_eq!(
        (frame.hit_at(0, 6), frame.hit_at(0, 1), frame.hit_at(0, 0)),
        (Some("row:20"), Some("row:15"), None)
    );
    // A smaller region still: the client says the new size, and the row is in it.
    client::request(view, HOST, 0, "resize", psio::to_pssz(&(40u16, 5u16)));
    world.pump();
    assert_eq!(
        world.screen(),
        [
            "Nifty   @alice",
            "   #20   @alice",
            " ▸ #21   @alice",
            "",
            "  Sending…",
        ]
    );
    // A new size is no new query: the one opened with the first size is the view's, and `n` was one call.
    let asked: Vec<&str> = world.asked.iter().map(|e| e.method.as_str()).collect();
    assert_eq!(asked, ["live", "mint"]);
}
