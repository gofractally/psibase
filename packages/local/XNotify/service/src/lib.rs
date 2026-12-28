//! `x-notify`: WAKES A PERSON'S DEVICES FOR THE EVENTS AN APP MARKED
//! (`../../README.md` is the contract with the dock; `xnotify_wire` is a
//! notice's id, the signed wake-up, and every decision about when a
//! device is woken).
//!
//! THE CONTRACT IT LIVES WITH: A MARKED EVENT IS HANDED OVER AT MOST ONCE
//! AND POSSIBLY NEVER; A PUSH IS BEST EFFORT; THE APP'S OWN STATE IS THE
//! TRUTH. Nothing here promises that a notice arrives. What a notice
//! would have said is in the app, and the count on the app's icon shows
//! it when the person next opens Home.
//!
//! Node-local: nothing here is chain state. It holds the devices a person
//! registered (a push address, the hash of the device's secret, a name),
//! which apps are on for each, the notices that wait for a device, and the
//! counts the limits need. The node hands it the marked events of a block
//! that is final (`marked`, called by the node and by nobody else); it
//! keeps a notice for each reader's device that has the app on, and wakes
//! the device by the time the mark asks for: A REQUEST WITH NO CONTENT to
//! the device's push address, signed with the node's key (the vault's
//! `x-notify.vapid`; no key is in a row or in this code). The device then
//! asks what is waiting, proving itself with its secret.
#![allow(non_snake_case)]

use psibase::AccountNumber;

#[psibase::service_tables]
pub mod tables {
    use psibase::AccountNumber;
    use psibase::Checksum256;
    use xnotify_wire::{Bucket, Limits, Window};

    /// What the node's operator set (`POST /config`). A node that was
    /// never told anything has the design's limits and is on.
    #[table(name = "ConfigTable", index = 0, db = "Subjective")]
    #[derive(
        Debug,
        Clone,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Config {
        /// Off: no key is given out, no device is registered, nothing is
        /// kept of what the node hands over, and the node hands nothing.
        pub off: bool,
        /// Whom a push service may write to about this node (a `mailto:`
        /// or an `https:` address). Empty: the network's own address.
        pub contact: String,
        /// The push services this node sends to. Empty: `wire::SERVICES`.
        pub services: Vec<String>,
        pub limits: Limits,
    }
    impl Config {
        #[primary_key]
        fn pk(&self) {}
    }

    /// The last notice a device was given: what it shows again when it is
    /// woken and nothing waits.
    #[derive(
        Debug,
        Clone,
        Default,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Shown {
        pub id: String,
        pub app: AccountNumber,
        pub title: String,
        pub text: String,
        pub path: String,
        pub at: u64,
        pub count: u32,
    }

    /// An app a wake-up was charged to, and whether it was the quiet
    /// app's one wake-up of the day.
    #[derive(
        Debug,
        Clone,
        Default,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Charged {
        pub app: AccountNumber,
        pub quiet: bool,
    }

    /// A DEVICE: one browser a person turned notifications on in.
    #[table(name = "DeviceTable", index = 1, db = "Subjective")]
    #[derive(
        Debug,
        Clone,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Device {
        #[primary_key]
        pub id: u64,
        pub account: AccountNumber,
        /// Its push address.
        pub endpoint: String,
        /// sha256 of the address: one address, one account.
        pub endpoint_id: Checksum256,
        /// sha256 of the device's secret: the secret itself is not kept.
        pub secret: Checksum256,
        pub name: String,
        pub added: u64,
        /// When the device last asked anything.
        pub seen: u64,
        pub bucket: Bucket,
        /// When to look at this device again; `u64::MAX`: nothing to do.
        pub look: u64,
        /// Wake-ups in a row that a push service answered and did not
        /// take, for what they are: so many (`tries`) give the device up.
        /// A wake-up no push service answered is not one of them.
        pub failed: u32,
        pub last: Option<Shown>,
        /// When a wake-up for it was decided and counted, while what its
        /// push service says to it is not in. 0: none is on its way.
        pub sending: u64,
        /// It is not sent to before then: after a wake-up that did not
        /// leave or was not taken.
        pub hold: u64,
        /// Wake-ups in a row that no push service answered: they never
        /// left the node, or nothing came back. THE NODE'S FAILURE AND
        /// NOT THE DEVICE'S: it counts toward nothing but how long the
        /// device is left alone before the next, and the first answer
        /// ends it.
        pub unanswered: u32,
        /// What the wake-up that is on its way was charged to, so that
        /// it is given back if the wake-up never left.
        pub charged: Vec<Charged>,
        /// 1: no push service has ever TAKEN a wake-up for it (2xx).
        /// 0: one has. A push service that only ever refused it, for a
        /// time or for good, has taken none: a device that is refused,
        /// or not answered, is not ahead of one that is new. (A number:
        /// it is the first part of the order the devices are looked at
        /// in.)
        pub never: u8,
        /// The key of the node's (its epoch in the vault) under which a
        /// push service last TOOK a wake-up for it (2xx). None: none
        /// ever took one, under any key, and nothing shows that the
        /// address is one this node can wake: such a device waits with
        /// the account's others like it ([`Unproven`]).
        pub taken_under: Option<u32>,
        /// How often a wake-up was decided for it while no push service
        /// had taken one (one that never left this service is not
        /// counted; 0 again once one is taken). OF THE DEVICES THAT ARE
        /// DUE AT THE SAME TIME, THE ONE TRIED LEAST GOES FIRST: an
        /// account's addresses that never took a wake-up wait for the
        /// same time, the account's ([`Unproven`]), and one goes at a
        /// time, so without this the same one could go each time (the
        /// lower number), and a dead address keep a new browser from
        /// its first wake-up for as long as events come.
        pub tried: u32,
    }
    impl Device {
        #[secondary_key(1)]
        pub fn by_account(&self) -> (AccountNumber, u64) {
            (self.account, self.id)
        }
        #[secondary_key(2)]
        pub fn by_endpoint(&self) -> Checksum256 {
            self.endpoint_id.clone()
        }
        /// The devices a push service has taken a wake-up for (0), and
        /// those none ever has (1), each by when they are to be looked
        /// at; of those of the same time, the one tried least first.
        #[secondary_key(3)]
        pub fn by_look(&self) -> (u8, u64, u32, u64) {
            (self.never, self.look, self.tried, self.id)
        }
    }

    /// An app on a device: on or muted there, and how many of its notices
    /// the device shows since the person last opened the app.
    #[table(name = "SlotTable", index = 2, db = "Subjective")]
    #[derive(
        Debug,
        Clone,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Slot {
        pub device: u64,
        pub app: AccountNumber,
        pub on: bool,
        /// Notices given one by one.
        pub shown: u32,
        /// The number on the app's counting notice.
        pub count: u32,
        /// When that number last changed.
        pub count_at: u64,
    }
    impl Slot {
        #[primary_key]
        pub fn pk(&self) -> (u64, AccountNumber) {
            (self.device, self.app)
        }
    }

    /// WHAT AN APP HAS USED FOR ONE ACCOUNT, and how the person took it.
    /// This is the log of usage, in its own place: nothing is billed.
    #[table(name = "StandingTable", index = 3, db = "Subjective")]
    #[derive(
        Debug,
        Clone,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Standing {
        pub account: AccountNumber,
        pub app: AccountNumber,
        /// Wake-ups this hour, and this day.
        pub hour: Window,
        pub day: Window,
        /// "Now" claimed this hour, and this day.
        pub now_hour: Window,
        pub now_day: Window,
        /// The hour or the day was used up: nothing more until the person
        /// opens the app.
        pub held: bool,
        /// Notices given since the person last opened one.
        pub unopened: u32,
        /// The quiet app's one wake-up of the day.
        pub quiet_day: Window,
        /// Totals: wake-ups charged, notices given, notices opened.
        pub sent: u64,
        pub given: u64,
        pub opened: u64,
    }
    impl Standing {
        #[primary_key]
        pub fn pk(&self) -> (AccountNumber, AccountNumber) {
            (self.account, self.app)
        }
    }

    /// How a notice reads, as its app said.
    #[derive(
        Debug,
        Clone,
        Default,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Words {
        pub title: String,
        pub text: String,
        pub path: String,
    }

    /// A NOTICE THAT WAITS FOR A DEVICE. Gone when the device was given
    /// it, said it has it, or was removed.
    #[table(name = "NoticeTable", index = 4, db = "Subjective")]
    #[derive(
        Debug,
        Clone,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Notice {
        pub device: u64,
        /// The order they came in.
        pub seq: u64,
        /// `wire::id_text`.
        pub id: String,
        pub app: AccountNumber,
        pub kind: u64,
        pub data: Vec<u8>,
        pub block: u32,
        /// The block's time, milliseconds.
        pub at: u64,
        /// When it must have gone by; `u64::MAX`: never by itself.
        pub due: u64,
        pub now: bool,
        /// A wake-up went for it.
        pub woken: bool,
        /// How it reads, as its app said. None: the app did not say.
        pub words: Option<Words>,
        /// Its app is still to be asked how it reads, and the notice
        /// waits for that until then. 0: nobody is to be asked.
        pub ask_by: u64,
    }
    impl Notice {
        #[primary_key]
        pub fn pk(&self) -> (u64, u64) {
            (self.device, self.seq)
        }
        #[secondary_key(1)]
        pub fn by_id(&self) -> (u64, String) {
            (self.device, self.id.clone())
        }
        #[secondary_key(2)]
        pub fn by_ask(&self) -> (u64, u64, u64) {
            (self.ask_by, self.device, self.seq)
        }
    }

    /// "I HAVE IT", said before the node handed the event over: the dock
    /// sees an event when its block is applied, x-notify when it is final.
    #[table(name = "HaveTable", index = 5, db = "Subjective")]
    #[derive(
        Debug,
        Clone,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Have {
        pub device: u64,
        pub id: String,
        pub at: u64,
    }
    impl Have {
        #[primary_key]
        pub fn pk(&self) -> (u64, String) {
            (self.device, self.id.clone())
        }
        #[secondary_key(1)]
        pub fn by_age(&self) -> (u64, u64, String) {
            (self.device, self.at, self.id.clone())
        }
    }

    /// A notice a device was given, so that "opened" can say whose it was.
    #[table(name = "GivenTable", index = 6, db = "Subjective")]
    #[derive(
        Debug,
        Clone,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Given {
        pub device: u64,
        pub id: String,
        pub app: AccountNumber,
        pub at: u64,
    }
    impl Given {
        #[primary_key]
        pub fn pk(&self) -> (u64, String) {
            (self.device, self.id.clone())
        }
        #[secondary_key(1)]
        pub fn by_age(&self) -> (u64, u64, String) {
            (self.device, self.at, self.id.clone())
        }
    }

    /// An app the operator blocked: nothing of it is kept.
    #[table(name = "AppRuleTable", index = 7, db = "Subjective")]
    #[derive(
        Debug,
        Clone,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct AppRule {
        #[primary_key]
        pub app: AccountNumber,
        pub blocked: bool,
    }

    /// What an app used of a push service's minute.
    #[derive(
        Debug,
        Clone,
        Default,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct AppUse {
        pub app: AccountNumber,
        pub n: u32,
    }

    /// A PUSH SERVICE, by its name in the node's list (`wire::service_of`):
    /// one row whatever host of it a device's address names.
    #[table(name = "ServiceTable", index = 8, db = "Subjective")]
    #[derive(
        Debug,
        Clone,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Service {
        #[primary_key]
        pub name: String,
        /// Requests this minute, and each app's part of them.
        pub minute: Window,
        pub apps: Vec<AppUse>,
        /// The service asked to be left alone until then.
        pub refused_until: u64,
        /// Refusals for a time (429, 5xx) in a row, each of a wake-up
        /// that was decided after the wait of the one before was over:
        /// the service is left alone a minute longer after each. The
        /// first answer that is no such refusal ends the count.
        pub refusals: u32,
        /// When the ONE wake-up was decided that tries a service that
        /// refused, while what became of it is not in: no other goes to
        /// the service meanwhile (a minute at most). 0: none is on its
        /// way.
        pub trying: u64,
        /// The key of the node's (its epoch in the vault) under which
        /// the service last took a wake-up (2xx), for any device. None:
        /// it never took one of this node's.
        pub taken_under: Option<u32>,
    }

    /// A DAY'S FIGURES, for the operator.
    #[table(name = "FiguresTable", index = 9, db = "Subjective")]
    #[derive(
        Debug,
        Clone,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Figures {
        #[primary_key]
        pub day: u64,
        /// Blocks and events the node handed over.
        pub blocks: u64,
        pub events: u64,
        /// Events of a block that was too old, and of a blocked app.
        pub stale: u64,
        pub blocked: u64,
        /// Notices kept for a device; not kept because the device had it
        /// already, or had no room.
        pub kept: u64,
        pub had: u64,
        pub full: u64,
        /// Wake-ups sent; taken by the push service; refused by it for a
        /// time; failed; for a device the push service no longer knows.
        pub wakes: u64,
        pub delivered: u64,
        pub refused: u64,
        pub failed: u64,
        pub gone: u64,
        /// Notices given to a device one by one, and folded into a count.
        pub given: u64,
        pub counted: u64,
        pub opened: u64,
        /// Times the vault was locked when a wake-up was due.
        pub locked: u64,
        /// Wake-ups a push service did not take from this node (401,
        /// 403) that are not counted against a device: the device took
        /// wake-ups before (the node's key was replaced, or the service
        /// does not accept the node), or the service never took one of
        /// this node's under its key. (One for an address that never
        /// took a wake-up, at a service that takes this node's for
        /// others, is in `failed`.)
        pub denied: u64,
        /// Calls of the timer that asked an app's server how its events
        /// read, and those of them that no answer came back to (the
        /// server's code died, or was ended at its time).
        pub asked: u64,
        pub ask_died: u64,
        /// Events not kept for a device because a notice of the same
        /// block, app, type and data waited for it already: two events
        /// that are the same in all of that are one notice.
        pub same: u64,
        /// Times a server's published schema was read, to see whether it
        /// words notices.
        pub schema_reads: u64,
        /// Wake-ups no push service answered: they never left the node,
        /// or nothing came back, or their device was removed while they
        /// were on their way. (Of `wakes`; counted against no device
        /// and no app.)
        pub not_left: u64,
    }

    /// The next notice's place in line, how many devices there are, and
    /// what the network is called.
    #[table(name = "StateTable", index = 10, db = "Subjective")]
    #[derive(
        Debug,
        Clone,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct State {
        pub seq: u64,
        pub devices: u64,
        /// The network's address, as the last browser to register called
        /// this node: whom a push service may write to when the operator
        /// named nobody.
        pub root: String,
    }
    impl State {
        #[primary_key]
        fn pk(&self) {}
    }

    /// ONLY ON A TEST NODE (x-admin's word: a node started in its test
    /// mode, or a chain in the tester): a wake-up is not sent; it is
    /// written to `SentTable` and answered as a push service that says
    /// `status`; and the service's clock runs `skew_ms` ahead. A wake-up
    /// for an address at the host `closed` is sent as on any node all the
    /// same: a host no socket opens to. (A setting and not a build: the
    /// chain tests run the one service that is shipped.) On any other
    /// node the row is not read.
    #[table(name = "TestTable", index = 11, db = "Subjective")]
    #[derive(
        Debug,
        Clone,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Test {
        /// 0: wake-ups are sent as on any node.
        pub status: u16,
        pub retry_after: u32,
        pub skew_ms: u64,
        /// A host (with its port, if the address names one) that is sent
        /// to as on any node. Empty: none.
        pub closed: String,
        /// The `Retry-After` the push service says, as it writes it
        /// ("0", a date). Empty: `retry_after` seconds, or none.
        pub retry_text: String,
    }
    impl Test {
        #[primary_key]
        fn pk(&self) {}
    }

    /// A wake-up a test node did not send (`Test`).
    #[table(name = "SentTable", index = 12, db = "Subjective")]
    #[derive(
        Debug,
        Clone,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Sent {
        #[primary_key]
        pub n: u64,
        pub device: u64,
        pub host: String,
        pub target: String,
        pub secure: bool,
        pub authorization: String,
        pub ttl: String,
        pub urgency: String,
    }

    /// AN APP WHOSE EVENTS ARE TOLD HERE, AND ITS SERVER. Whether the
    /// server words notices at all (its published schema declares
    /// `noticeFor`), as it was last looked up, for which server and
    /// when: a server without the action is never asked. IT IS LOOKED UP
    /// WHEN THE APP IS ASKED, in the timer's call that asks it and under
    /// the app's own time, at most once an hour for an app; the node's
    /// hand-over of a block reads this row and no schema.
    ///
    /// And what asking it took. The time a question may take is counted
    /// before it is put, with `died` set, as of a server that never
    /// comes back; and righted when the answer is back, or by the next
    /// call that finds the question still open (`Asking`). So an app
    /// whose server's code does die, or does not come back in the time
    /// it has, is asked once, and not again for an hour. (Whatever its
    /// server or that server's code is by then: another server or new
    /// code is no way to be asked sooner.) And what the answers took of
    /// the node's time in this hour: an app that has used the hour's
    /// share is not asked until the hour is over. THE ROW OF NO APP (the
    /// account 0) counts the same of all apps together.
    #[table(name = "ReaderTable", index = 15, db = "Subjective")]
    #[derive(
        Debug,
        Clone,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Reader {
        #[primary_key]
        pub app: AccountNumber,
        /// When a question was put to its server that no answer came back
        /// to. 0: it answered.
        pub died: u64,
        /// The hour this count is of (when it began), and what the
        /// answers took in it, microseconds.
        pub hour: u64,
        pub used_us: u64,
        /// The server whose schema was looked up, whether it declares
        /// `noticeFor`, and when that was looked up (0: never).
        pub server: AccountNumber,
        pub words: bool,
        pub checked: u64,
        /// When a call of the timer was last spent on it: of the apps
        /// that wait, the one asked longest ago is asked next.
        pub asked: u64,
    }

    /// THE QUESTION THAT IS OPEN: the app whose server is being asked,
    /// since when by the node's steady clock (microseconds), and the
    /// time that was counted for it beforehand. Written before the
    /// server runs and removed when its answers are back. A row that is
    /// still there when x-notify next runs is of a call that ended in
    /// the server's code: what was counted is righted to the time that
    /// passed.
    #[table(name = "AskingTable", index = 16, db = "Subjective")]
    #[derive(
        Debug,
        Clone,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Asking {
        pub app: AccountNumber,
        pub since_us: u64,
        pub share_us: u64,
    }
    impl Asking {
        #[primary_key]
        fn pk(&self) {}
    }

    impl Reader {
        pub fn used(&self) -> xnotify_wire::Used {
            xnotify_wire::Used {
                hour: self.hour,
                used_us: self.used_us,
            }
        }
    }

    /// AN ACCOUNT'S ADDRESSES THAT NEVER TOOK A WAKE-UP SHARE ONE
    /// BACK-OFF, KEPT FOR THE ACCOUNT. A device that is removed and
    /// registered again is a new device: what is kept in its own row
    /// (how often it failed, how long it is left alone) would begin
    /// again each time, and any account can register an address that no
    /// socket opens to, or that a push service takes nothing for, as
    /// often as it likes. So a wake-up for an address that never took
    /// one, that was not taken (nobody answered it, the push service
    /// answered anything but a 2xx or "later", or the device was
    /// removed while it was on its way), is counted here, and NONE OF
    /// THE ACCOUNT'S ADDRESSES THAT NEVER TOOK ONE IS SENT TO for a
    /// minute after it, a minute longer after each (a quarter of an
    /// hour at most). THEY GO ONE AT A TIME: while a wake-up for one is
    /// on its way the others wait (a minute at most), and when it is
    /// taken they are looked at at once. The count begins again an hour
    /// after the last of them, and by nothing else: not by a device of
    /// the account that takes one (an account that keeps one live
    /// browser would have a free try at a dead address each time). At
    /// most 11 such tries in
    /// an hour for an account (after 0, 1, 3, 6, 10, 15, 21, 28, 36, 45
    /// and 55 minutes), 4 an hour kept up, whatever it registers and
    /// removes. A device a push service has taken a wake-up for is not
    /// held by this. OF THOSE THAT WAIT TOGETHER, THE ONE TRIED LEAST
    /// GOES FIRST (`Device::tried`): they come due at the same time,
    /// and a new browser is not kept behind an address that keeps
    /// failing.
    #[table(name = "UnprovenTable", index = 18, db = "Subjective")]
    #[derive(
        Debug,
        Clone,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Unproven {
        #[primary_key]
        pub account: AccountNumber,
        /// Such wake-ups that were not taken, since an hour passed
        /// without one.
        pub failed: u32,
        /// When the last of them was.
        pub at: u64,
        /// None of the account's addresses that never took a wake-up is
        /// sent to before then.
        pub hold: u64,
        /// When a wake-up for one of them was decided, while what
        /// became of it is not in: the others wait a minute from then.
        /// 0: none is on its way.
        pub trying: u64,
    }

    /// A wake-up on its way: the socket its answer comes on.
    #[table(name = "SendingTable", index = 13, db = "Session")]
    #[derive(
        Debug,
        Clone,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Sending {
        #[primary_key]
        pub socket: i32,
        pub device: u64,
        /// The key that signed it: its epoch in the vault.
        pub epoch: u32,
    }
    impl Sending {
        #[secondary_key(1)]
        pub fn by_device(&self) -> (u64, i32) {
            (self.device, self.socket)
        }
    }

    /// A LOOK THAT IS ARRANGED: a timer of the node's that is set, and
    /// when it is for, by the wall.
    #[table(name = "LookTable", index = 14, db = "Session")]
    #[derive(
        Debug,
        Clone,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Look {
        #[primary_key]
        pub at: u64,
        pub id: u64,
    }

    /// HOW MANY LOOKS ARE ARRANGED (the rows of `LookTable`, counted as
    /// they come and go, in the transaction that puts or takes the row:
    /// the cap is checked against this), and how often arranging one
    /// was gone through in this run of the node. Of this run, as the
    /// looks are. IT IS RIGHTED FROM THE ROWS wherever it would refuse
    /// a look or make one give way (once a call), and whenever no look
    /// is left: a count that is wrong does not last.
    #[table(name = "LooksTable", index = 17, db = "Session")]
    #[derive(
        Debug,
        Clone,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Looks {
        pub n: u64,
        pub calls: u64,
    }
    impl Looks {
        #[primary_key]
        fn pk(&self) {}
    }
}

/// Who a request is from, as the chain's transaction service answers it
/// (`RTransact::getSession`), field for field: a copy of `SessionInfo`
/// in packages/system/Transact/include/services/system/RTransact.hpp,
/// held to the bytes that service packs (`host_tests.rs`).
///
/// `app` is the app the session's token was made for, `transact` for
/// the account's own token. This service decides nothing by it.
#[derive(
    Debug,
    Clone,
    Default,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct SessionInfo {
    pub user: Option<AccountNumber>,
    pub guest: String,
    pub visitor: String,
    pub anon: String,
    pub bearer: bool,
    pub app: Option<AccountNumber>,
}

// The chain tests run on a simulated node and are built as the service
// is; the host tests need no node and are built for the machine.
#[cfg(all(test, target_family = "wasm"))]
mod tests;

#[cfg(all(test, not(target_family = "wasm")))]
mod host_tests;

thread_local! {
    /// How often arranging a look was gone through in the call that
    /// runs: written down once, at the call's end (`arranging_done`).
    static ARRANGING: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// Whether the call that runs has counted the rows of looks against
    /// the count that is kept of them (`room_for`): once a call.
    static LOOKS_COUNTED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// HOW AN EVENT READS, as its app says it: what an app's server answers
/// `noticeFor(account, kind, data)` with (`../../README.md`).
#[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct NoticeText {
    pub title: String,
    pub text: String,
    pub path: String,
}

#[psibase::service(name = "x-notify", tables = "tables")]
pub mod service {
    use crate::tables::*;
    use crate::SessionInfo;
    use psibase::services::http_server::Wrapper as HttpServer;
    use psibase::services::x_admin::Wrapper as XAdmin;
    use psibase::services::x_http::Wrapper as XHttp;
    use psibase::*;
    use serde_json::json;
    use wire::{Limits, Plan};
    use xnotify_wire as wire;

    const X_HTTP: AccountNumber = account!("x-http");
    const X_TIMER: AccountNumber = account!("x-timer");
    /// Devices looked at in one go; the rest at once after, by the timer.
    const LOOK_AT_ONCE: usize = 32;
    /// The two halves of the devices' order by when they are looked at
    /// (`Device::by_look`): those a push service has taken a wake-up
    /// for, and those none ever has.
    const TOOK_ONE: u8 = 0;
    const NEVER_TOOK: u8 = 1;
    /// "I have it" kept for a device, and for how long.
    const HAVE_KEPT: usize = 256;
    const HAVE_MS: u64 = wire::HOUR_MS;
    /// Notices a device was given that "opened" can still name.
    const GIVEN_KEPT: usize = 64;
    /// How long a device waits after a wake-up that got no answer (that
    /// long more after each in a row, `UNANSWERED_MOST_MS` at most). AND
    /// THE LEAST A PUSH SERVICE THAT REFUSED FOR A TIME IS LEFT ALONE,
    /// whatever time it says (that long more after each refusal in a
    /// row, `UNANSWERED_MOST_MS` at most; longer where it says longer).
    const RETRY_MS: u64 = 60_000;
    const UNANSWERED_MOST_MS: u64 = 15 * wire::MINUTE_MS;
    /// How soon a device is looked at again that waits for the one
    /// wake-up that tries its push service to be answered.
    const PROBE_WAIT_MS: u64 = 2_000;
    /// How long after the last wake-up that was not taken, for an
    /// address that never took one, an account's count of them begins
    /// again (`Unproven`).
    const UNPROVEN_FORGET_MS: u64 = wire::HOUR_MS;
    /// How long a device is left alone after a push service did not take
    /// a wake-up from this node (401, 403).
    const DENIED_MS: u64 = 10 * RETRY_MS;
    /// Notices that one call of the timer takes up to ask how they read.
    const ASK_AT_ONCE: usize = 64;
    /// ONE CALL OF THE TIMER ASKS ONE APP'S SERVER, and a block's events
    /// arrange a call for each app they are of (and one more for each
    /// `ASK_AT_ONCE` notices), at most so many, and one after them that
    /// closes: it finds nobody to ask, and rights the count of a call
    /// that ended in a server's code. The calls are so far apart,
    /// microseconds.
    const ASK_CALLS_MOST: usize = 16;
    const ASK_STEP_US: u64 = 5_000;
    /// How long what a server's schema said is taken for what it says.
    const RECHECK_MS: u64 = wire::HOUR_MS;
    /// The chain's service that keeps the schema each service published.
    const PACKAGES: AccountNumber = account!("packages");
    /// This service's own work in a call the node bounds by nothing (a
    /// timer's, the hand-over of a block) has a minute: set first thing
    /// in each, and what replaces an app's limit when its answers are
    /// back.
    const OWN_WORK_US: u64 = 60_000_000;
    /// The row of [`Reader`] that counts all apps together.
    const ALL_APPS: AccountNumber = AccountNumber::new(0);
    /// How long an app whose server's code died when asked is left alone.
    const REASK_MS: u64 = wire::HOUR_MS;
    /// A look for now is not arranged where one is arranged within this
    /// long of now. So many times are arranged for by the hand-over of
    /// a block, and so many by a request or a push service's answer:
    /// the soonest.
    const LOOK_SLACK_MS: u64 = 1_000;
    const LOOKS_AT_ONCE: usize = 64;
    const LOOKS_A_REQUEST: usize = 8;
    /// Looks that are arranged at any one time, at most: each is a timer
    /// of the node's. Past it the last look gives way to one that is
    /// sooner (`room_for`).
    const LOOKS_KEPT: u64 = 256;
    /// Looks arranged one after the other for the devices that are due
    /// now, at most: each takes `LOOK_AT_ONCE` of them.
    const DUE_LOOKS: usize = 8;
    /// The operator's doors.
    const OPERATOR: [&str; 5] = ["/config", "/apps", "/figures", "/usage", "/test"];

    /// A subjective transaction that has a result. `body` is run again if
    /// the transaction could not be committed: it reads all it uses.
    #[allow(unused_assignments)]
    fn tx<T>(mut body: impl FnMut() -> T) -> T {
        let mut out = None;
        subjective_tx! {
            out = Some(body());
        }
        out.expect("the transaction ran")
    }

    // ---- other services ----------------------------------------------------

    /// The chain's service that knows whose a session's token is (C++ `RTransact`).
    const R_TRANSACT: AccountNumber = account!("transact+1");

    /// A call to another service that this one cannot go on without: its
    /// answer, as the action declares it.
    fn ask<R: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>>(
        service: AccountNumber,
        method: MethodNumber,
        args: Vec<u8>,
    ) -> R {
        let answer =
            psibase::native::call_or_abort(crate::Wrapper::SERVICE, service, method, &args, 0);
        psio::from_pssz(&answer)
            .unwrap_or_else(|_| abort_message("another service answered what is not its answer"))
    }

    // ---- the clock, and what is random ------------------------------------

    /// The node's clock of what this call has used of its time: what the
    /// node's limit on a call counts (the time a service's code takes to
    /// load is in neither).
    const CLOCK_USED: u32 = 2;

    fn clock(id: u32) -> u64 {
        let mut nanos = 0u64;
        unsafe { native_raw::clockTimeGet(id, &mut nanos) };
        nanos
    }

    /// x-admin's row of this run of the node, as x-admin keeps it (its
    /// session tables, the fourth).
    #[derive(psio::PsszPack, psio::PsszUnpack)]
    struct AdminRun {
        listens: bool,
        development: bool,
    }

    /// WHETHER THIS IS A TEST NODE, by x-admin's own rule
    /// (`XAdmin::isTestNode`, which answers only the node's HTTP service):
    /// a node nobody can reach (a chain in the tester), or one started in
    /// its test mode. A node whose row cannot be read is not one.
    fn test_node() -> bool {
        let db = KvHandle::open_direct(
            DbId::Session,
            &psio::to_key(&(account!("x-admin"), 3u16, 0u8)),
            KvMode::Read,
        );
        kv_get::<AdminRun, _>(&db, &())
            .ok()
            .flatten()
            .is_some_and(|run| !run.listens || run.development)
    }

    /// The test row, on a test node; None on any other, whatever is in it.
    fn test_row() -> Option<Test> {
        let row = TestTable::read().get_index_pk().get(&())?;
        test_node().then_some(row)
    }

    fn now_ms() -> u64 {
        clock(0) / 1_000_000 + test_row().map_or(0, |test| test.skew_ms)
    }

    fn random_u64() -> u64 {
        let mut out = [0u8; 8];
        unsafe { native_raw::getRandom(out.as_mut_ptr(), 8) };
        u64::from_le_bytes(out)
    }

    fn hash(bytes: &[u8]) -> Checksum256 {
        wire::sha256(bytes).into()
    }

    // ---- replies -----------------------------------------------------------

    /// No answer is kept by anybody. THE TWO PAGES THE DOORS ARE FOR MAY
    /// READ ONE (the host page and Home, `wire::caller`); a page of an app
    /// or of another site may not, and is refused before anything is
    /// answered ([`not_this_page`]). (Nothing is answered on the strength
    /// of what a browser adds by itself: a person's door wants the
    /// session's token in the request, a device's its secret.)
    fn headers(request: &HttpRequest) -> Vec<HttpHeader> {
        let mut headers = vec![HttpHeader::new("Cache-Control", "no-store")];
        if let Some(origin) = request.get_header("origin") {
            let page = wire::caller(Some(origin), &root_of(request));
            if matches!(page, wire::Caller::Supervisor | wire::Caller::Home) {
                headers.push(HttpHeader::new("Access-Control-Allow-Origin", origin));
                headers.push(HttpHeader::new(
                    "Access-Control-Allow-Methods",
                    "GET, POST, DELETE, OPTIONS",
                ));
                headers.push(HttpHeader::new(
                    "Access-Control-Allow-Headers",
                    "Authorization, Content-Type, X-Device",
                ));
                headers.push(HttpHeader::new("Access-Control-Max-Age", "600"));
                headers.push(HttpHeader::new("Vary", "Origin"));
            }
        }
        headers
    }

    /// THE REFUSAL OF A PAGE A DOOR IS NOT FOR: nothing in it that the
    /// page may read.
    fn not_this_page() -> Option<HttpReply> {
        Some(HttpReply {
            status: 403,
            contentType: "application/json".into(),
            body: json!({ "state": "page", "message": "this door is not for this page" })
                .to_string()
                .into_bytes()
                .into(),
            headers: vec![HttpHeader::new("Cache-Control", "no-store")],
        })
    }

    /// THE PAGES A PATH'S DOORS ARE FOR: (the host page, Home). A
    /// person's doors are the host page's, where the person's session
    /// is; the key and a device's doors are Home's, whose page and worker
    /// hold the device's secret ("I have it" among them: it is the
    /// device that says it, with its secret, and no person is asked for).
    /// One path has a door of each: a device is removed by the person or
    /// by itself; there the page must be the one of the proof that is
    /// used.
    fn pages_of(path: &str) -> (bool, bool) {
        match path {
            "/key" | "/pending" | "/opened" | "/have" => (false, true),
            "/devices" => (true, false),
            _ => match path.strip_prefix("/devices/") {
                Some(rest) if !rest.contains('/') => (true, true),
                Some(_) => (true, false),
                None => (false, false),
            },
        }
    }

    /// Whether a door on `path` answers the page a request is from. A
    /// request that names no page is not a page's (a browser names the
    /// page on every request these doors can be asked with from another
    /// origin: each needs a header of the page's own).
    fn page_may(page: wire::Caller, path: &str) -> bool {
        let (host_page, home) = pages_of(path);
        match page {
            wire::Caller::None => true,
            wire::Caller::Supervisor => host_page,
            wire::Caller::Home => home,
            wire::Caller::Other => false,
        }
    }

    fn reply(request: &HttpRequest, status: u16, value: serde_json::Value) -> Option<HttpReply> {
        Some(HttpReply {
            status,
            contentType: "application/json".into(),
            body: value.to_string().into_bytes().into(),
            headers: headers(request),
        })
    }

    /// A refusal: a word a client can act on, and words for a person.
    fn refused(
        request: &HttpRequest,
        status: u16,
        state: &str,
        message: &str,
    ) -> Option<HttpReply> {
        reply(
            request,
            status,
            json!({ "state": state, "message": message }),
        )
    }

    fn bad(request: &HttpRequest, message: &str) -> Option<HttpReply> {
        refused(request, 400, "bad", message)
    }

    fn done(request: &HttpRequest) -> Option<HttpReply> {
        reply(request, 200, json!({}))
    }

    // ---- what the operator set ---------------------------------------------

    fn config() -> Config {
        ConfigTable::read()
            .get_index_pk()
            .get(&())
            .unwrap_or_default()
    }

    fn services_of(config: &Config) -> Vec<String> {
        if config.services.is_empty() {
            wire::SERVICES.iter().map(|s| s.to_string()).collect()
        } else {
            config.services.clone()
        }
    }

    /// THE PUSH SERVICE OF THE NODE'S LIST THAT AN ADDRESS IS AT, if the
    /// node sends there: an address is https, AT THE PORT HTTPS HAS (443,
    /// named or not) and at a service the node knows. (On a test node a
    /// stand-in its operator named need not be https and may be at any
    /// port.) Asked when a device registers AND EACH TIME BEFORE IT IS
    /// SENT TO: a service the operator took off the list is sent nothing.
    ///
    /// NO OTHER PORT: a push service answers at 443. A name of a known
    /// service with another port (`:81`) is an address that passes for
    /// the service's and that nothing answers at: each such device would
    /// cost a socket that does not open and a turn among the devices
    /// that never took a wake-up.
    fn service_for(endpoint: &wire::Endpoint, config: &Config) -> Result<String, &'static str> {
        let stand_in = || test_node() && wire::known(&endpoint.host, &config.services);
        if !endpoint.secure && !stand_in() {
            return Err("endpoint is not https");
        }
        if endpoint.port.is_some_and(|port| port != 443) && !stand_in() {
            return Err("endpoint names another port than 443");
        }
        wire::service_of(&endpoint.host, &services_of(config))
            .ok_or("endpoint is not at a push service this node knows")
    }

    fn blocked(app: AccountNumber) -> bool {
        AppRuleTable::read()
            .get_index_pk()
            .get(&app)
            .is_some_and(|rule| rule.blocked)
    }

    // ---- the node's vault --------------------------------------------------

    /// THE CALL: a packed request to the node, its packed reply back. The
    /// one key this service uses is asked of the vault by its label, each
    /// time: none is in a row, and none is in this code.
    struct Node;
    impl wire::vault::Vault for Node {
        fn ask(&mut self, request: &wire::vault::Request) -> wire::vault::Reply {
            #[link(wasm_import_module = "env")]
            extern "C" {
                fn vault(request: *const u8, request_len: u32) -> i32;
            }
            let packed = psio::to_pssz(request);
            let size = unsafe { vault(packed.as_ptr(), packed.len() as u32) };
            let mut reply = vec![0u8; size.max(0) as usize];
            psibase::native::get_result_into(&mut reply, 0);
            psio::from_pssz(&reply).unwrap_or_else(|_| wire::vault::Reply {
                error: Some("the node's vault answered what is not a reply".to_string()),
                ..Default::default()
            })
        }
    }

    // ---- the node's hand-off -----------------------------------------------

    /// The row that makes the node hand marked events over: on while there
    /// is a device and the operator has notifications on, gone otherwise.
    /// (Only this service's code may write it: the node's own rule.)
    /// Inside a subjective transaction.
    fn set_outlet() {
        let wanted = !config().off
            && StateTable::read()
                .get_index_pk()
                .get(&())
                .is_some_and(|state| state.devices > 0);
        let db = KvHandle::open_direct(DbId::NativeSubjective, &[], KvMode::ReadWrite);
        let key = marked_outlet_key();
        let is: Option<MarkedOutletRow> = kv_get(&db, &key).ok().flatten();
        if wanted && !is.as_ref().is_some_and(|row| row.on) {
            kv_put(&db, &key, &MarkedOutletRow { on: true });
        } else if !wanted && is.is_some() {
            kv_remove(&db, &key);
        }
    }

    // ---- the chain, read at the head ---------------------------------------

    fn chain_booted() -> bool {
        let db = KvHandle::new(DbId::Native, &[], KvMode::Read);
        let status: Option<StatusRow> = kv_get(&db, &status_key()).ok().flatten();
        status.is_some_and(|status| status.head.is_some())
    }

    /// Who answers for `app`: the server it registered with the chain's
    /// HTTP service, as that service says. None: nobody does.
    fn reader_of(app: AccountNumber) -> Option<AccountNumber> {
        HttpServer::call().getServer(app)
    }

    /// What is counted of an app's asking (of all apps': [`ALL_APPS`]).
    fn asking_of(app: AccountNumber) -> Reader {
        ReaderTable::read()
            .get_index_pk()
            .get(&app)
            .unwrap_or_default()
    }

    /// WHETHER A SERVER WORDS NOTICES: whether the schema it published
    /// with the chain's package service declares an action `noticeFor`.
    /// (Every app has a server; hardly any has this action. To find out
    /// by calling it would end the call that asks, once an hour for each
    /// such app.) A server that published no schema is one that does
    /// not. A chain that has no package service has no schemas, and
    /// nobody is asked: its row is read, and the service is not called
    /// where it is not there.
    ///
    /// THIS CALLS THE CHAIN'S PACKAGE SERVICE AND UNPACKS A WHOLE SCHEMA,
    /// which the server's account wrote: it may take long, and it may
    /// die. So it is called from `onAsk` only, for the one app of that
    /// call, after the question was written down as open and under the
    /// app's own limit: a read that dies or is ended at that limit ends
    /// that call, is counted as that app's dead call, and harms no other
    /// app and no hand-over.
    fn server_words(server: AccountNumber) -> bool {
        let db = KvHandle::new(DbId::Native, &[], KvMode::Read);
        let code: Option<CodeRow> = kv_get(&db, &code_key(PACKAGES)).ok().flatten();
        if !code.is_some_and(|row| row.codeHash != Checksum256::default()) {
            return false;
        }
        let answer = psibase::native::call_or_abort(
            crate::Wrapper::SERVICE,
            PACKAGES,
            method!("getSchema"),
            &psio::to_pssz(&(server,)),
            0,
        );
        psio::from_pssz::<Option<ServiceSchema>>(&answer)
            .ok()
            .flatten()
            .is_some_and(|schema| schema.actions.contains_key("noticeFor"))
    }

    /// What an app's row says of the server the app names now.
    enum Lookup {
        /// Looked up within the hour, for this server: whether it words
        /// notices.
        Says(bool),
        /// Never looked up, or longer ago than an hour (or by a clock
        /// that has gone back since): it is looked up when the app is
        /// next asked. (So a server that gains the action is asked
        /// within the hour.)
        Due,
        /// Looked up within the hour FOR ANOTHER SERVER than the app
        /// names now.
        Other,
    }

    fn looked_up(mine: &Reader, server: AccountNumber, now: u64) -> Lookup {
        let fresh = mine.checked != 0
            && now >= mine.checked
            && now < mine.checked.saturating_add(RECHECK_MS);
        match (fresh, mine.server == server) {
            (false, _) => Lookup::Due,
            (true, true) => Lookup::Says(mine.words),
            (true, false) => Lookup::Other,
        }
    }

    /// THE SERVER THAT IS ASKED HOW `app`'S EVENTS READ: the server the
    /// app registered, unless the app's row says that its schema
    /// declares no `noticeFor`; unless the app's server died when it was
    /// asked within the last hour, or the app's answers, or all apps',
    /// have used the hour's share of the node's time.
    ///
    /// DECIDED FROM THE APP'S ROW ALONE: NO SCHEMA IS READ HERE (this is
    /// called in the node's hand-over of a block). A server that was
    /// never looked up, or longer ago than an hour, is taken as one that
    /// is asked: the call that asks it looks it up first. AN APP THAT
    /// NAMES ANOTHER SERVER THAN THE ONE THAT WAS LOOKED UP WITHIN THE
    /// HOUR IS NOT ASKED, and nothing is read for it: its notices name
    /// the app until the hour is over. (So naming another server buys no
    /// read: there is at most one an hour for an app, whatever it does.)
    /// Not inside a subjective transaction.
    fn asked_of(app: AccountNumber) -> Option<AccountNumber> {
        if !chain_booted() {
            return None;
        }
        let server = reader_of(app)?;
        let now = now_ms();
        let limits = config().limits;
        let mine = asking_of(app);
        let died = mine.died != 0 && now < mine.died.saturating_add(REASK_MS);
        let may = mine.used().at(now).may_ask(limits.ask_hour_ms)
            && asking_of(ALL_APPS)
                .used()
                .at(now)
                .may_ask(limits.ask_all_hour_ms);
        let words = match looked_up(&mine, server, now) {
            Lookup::Says(words) => words,
            Lookup::Due => true,
            Lookup::Other => false,
        };
        (!died && may && words).then_some(server)
    }

    /// THIS SERVICE'S OWN WORK HAS A LIMIT IN THE CALLS THE NODE BOUNDS
    /// BY NOTHING (a timer's call, and the hand-over of a block, which
    /// the node makes as it makes a timer's): set first thing, so that
    /// nothing here runs without one.
    fn own_limit() {
        let us = (clock(CLOCK_USED) / 1000).saturating_add(OWN_WORK_US);
        let us = i64::try_from(us).unwrap_or(i64::MAX).min(i64::MAX / 1000);
        psibase::native::set_max_cpu_time(MicroSeconds::from_ticks(us));
    }

    /// A CALL THAT ENDED IN AN APP'S SERVER, found by the next call of
    /// x-notify on the node's thread for timers and hand-overs (a
    /// question is open only while such a call runs): the time that was
    /// counted for it beforehand, all it might have taken, is righted to
    /// the time that passed since it was put, for the app and for all
    /// apps. The app stays left alone for the hour.
    fn right_dead_call(now: u64) {
        subjective_tx! {
            let open = AskingTable::new();
            if let Some(asking) = open.get_index_pk().get(&()) {
                open.erase(&());
                // (The steady clock begins again with the node: a time
                // from before is no time that passed, and all of it
                // stays counted.)
                let steady = clock(1) / 1000;
                let passed = match steady >= asking.since_us {
                    true => (steady - asking.since_us).min(asking.share_us),
                    false => asking.share_us,
                };
                let back = asking.share_us - passed;
                let table = ReaderTable::new();
                for app in [asking.app, ALL_APPS] {
                    if let Some(mut row) = table.get_index_pk().get(&app) {
                        row.used_us = row.used().without(back).used_us;
                        table.put(&row).unwrap();
                    }
                }
                figures(now, |figures| figures.ask_died += 1);
            }
        }
    }

    /// The network's address, from this service's own: the request's
    /// `Host` without its first label. IT IS THE OPERATOR'S WORD AND NOT
    /// THE CALLER'S: the node's HTTP service hands a service only the
    /// requests whose `Host` is `<service>.<one of the hosts the node was
    /// configured with>` (`XHttp.cpp`: `getRootHost` takes the root from
    /// the node's own list, and a request is the service's only where its
    /// `Host` is that root behind the service's name). A request with any
    /// other `Host` does not come here.
    fn root_of(request: &HttpRequest) -> String {
        match request.host.split_once('.') {
            Some((_, root)) => root.to_string(),
            None => request.host.clone(),
        }
    }

    // ---- who asks ----------------------------------------------------------

    /// The person: the account of the session whose token is in the
    /// request's `Authorization`. A cookie names nobody here: a page of
    /// another site can make a browser send one, and cannot send a token.
    fn person(request: &HttpRequest) -> Option<AccountNumber> {
        if !chain_booted() {
            return None;
        }
        let session: SessionInfo = ask(
            R_TRANSACT,
            method!("getSession"),
            psio::to_pssz(&(request.clone(),)),
        );
        session.bearer.then_some(session.user).flatten()
    }

    enum Proof {
        /// No device was named.
        None,
        /// The device is not one this node has.
        Gone,
        /// The secret is not the device's.
        Wrong,
        Device(Box<Device>),
    }

    /// The device a request names: `Authorization: Device <id>.<secret>`,
    /// or `X-Device: <id>.<secret>` beside a person's session.
    fn device_of(request: &HttpRequest) -> Proof {
        let named = request
            .get_header("authorization")
            .and_then(wire::device_authorization)
            .or_else(|| request.get_header("x-device").and_then(wire::device_proof));
        let Some((id, secret)) = named else {
            return Proof::None;
        };
        match DeviceTable::read().get_index_pk().get(&id) {
            None => Proof::Gone,
            Some(device) if device.secret == hash(&secret) => Proof::Device(Box::new(device)),
            Some(_) => Proof::Wrong,
        }
    }

    fn on_node_socket(socket: Option<i32>) -> bool {
        let Some(fd) = socket else { return false };
        let db = KvHandle::new(DbId::NativeSession, &[], KvMode::Read);
        let row: Option<SocketRow> = kv_get(&db, &socket_key(fd)).ok().flatten();
        matches!(
            row.map(|row| row.info),
            Some(SocketInfo::HttpSocketInfo(HttpSocketInfo {
                endpoint: Some(SocketEndpoint::LocalEndpoint(_)),
                ..
            }))
        )
    }

    /// Why this request is not the operator's; None: it is. THE
    /// OPERATOR'S DOORS ARE ANSWERED ON THE NODE'S OWN SOCKET AND ON NO
    /// OTHER, to what x-admin's own check admits, and to no page.
    fn not_the_operator(request: &HttpRequest, socket: Option<i32>) -> Option<HttpReply> {
        let no = |status: u16, message: &str| {
            Some(HttpReply {
                status,
                contentType: "text/plain".into(),
                body: message.as_bytes().to_vec().into(),
                headers: Vec::new(),
            })
        };
        if !on_node_socket(socket) {
            return no(403, "this door is answered on the node's own socket only");
        }
        if request.get_header("origin").is_some() {
            return no(403, "this door answers no page");
        }
        if let Some(refused) = XAdmin::call().checkAuth(request.clone(), socket) {
            return Some(refused);
        }
        if request.method == "POST"
            && !request
                .contentType
                .to_ascii_lowercase()
                .starts_with("application/json")
        {
            return no(415, "post application/json");
        }
        None
    }

    // ---- rows, inside a subjective transaction -----------------------------

    fn figures(now: u64, change: impl FnOnce(&mut Figures)) {
        let table = FiguresTable::new();
        let day = now / wire::DAY_MS;
        let mut row = table.get_index_pk().get(&day).unwrap_or(Figures {
            day,
            ..Default::default()
        });
        change(&mut row);
        table.put(&row).unwrap();
        // (Two days are kept: today's and yesterday's.)
        if let Some(old) = table.get_index_pk().iter().next() {
            if old.day + 1 < day {
                table.erase(&old.day);
            }
        }
    }

    fn state(change: impl FnOnce(&mut State)) -> State {
        let table = StateTable::new();
        let mut row = table.get_index_pk().get(&()).unwrap_or_default();
        change(&mut row);
        table.put(&row).unwrap();
        row
    }

    fn standing(account: AccountNumber, app: AccountNumber) -> Standing {
        StandingTable::read()
            .get_index_pk()
            .get(&(account, app))
            .unwrap_or(Standing {
                account,
                app,
                ..Default::default()
            })
    }

    fn notices_of(device: u64) -> Vec<Notice> {
        NoticeTable::read()
            .get_index_pk()
            .range((device, 0u64)..=(device, u64::MAX))
            .collect()
    }

    /// What waits for a device and is still worth telling: a notice whose
    /// block is older than a push service would hold a wake-up for
    /// (`hold_s`) is told no more, and goes. Inside a subjective
    /// transaction.
    fn fresh_notices(device: u64, now: u64, limits: &Limits) -> Vec<Notice> {
        let notices = NoticeTable::new();
        let hold = u64::from(limits.hold_s) * 1000;
        let (fresh, old): (Vec<Notice>, Vec<Notice>) = notices_of(device)
            .into_iter()
            .partition(|notice| now.saturating_sub(notice.at) <= hold);
        for notice in old {
            notices.erase(&notice.pk());
        }
        fresh
    }

    /// Takes a device away with all that is its own: its apps, what waits
    /// for it, what it said it has, what it was given. Inside a
    /// subjective transaction.
    ///
    /// A WAKE-UP THAT IS ON ITS WAY FOR IT IS SETTLED HERE, as one that
    /// did not leave: all it was charged is given back (each app's
    /// count for the account, and the push service's minute and each
    /// app's part of it), and the socket its answer would come on is
    /// forgotten: an answer that comes after is nobody's. And where the
    /// address never took a wake-up, it is counted for the account as
    /// one that was not taken (`Unproven`): removing a device and
    /// registering it again is no way to be tried sooner.
    fn remove_device(device: &Device, now: u64, config: &Config) {
        let id = device.id;
        let sendings = SendingTable::new();
        let mine: Vec<Sending> = sendings
            .get_index_by_device()
            .range((id, i32::MIN)..=(id, i32::MAX))
            .collect();
        for sending in mine {
            sendings.erase(&sending.socket);
        }
        if device.sending != 0 {
            let mut gone = device.clone();
            give_back(&mut gone, device.sending, true, config);
            probe_over(device, device.sending, config);
            if device.taken_under.is_none() {
                unproven_failed(device.account, now);
            }
            figures(now, |figures| figures.not_left += 1);
        }
        let notices = NoticeTable::new();
        for notice in notices_of(id) {
            notices.erase(&notice.pk());
        }
        let slots = SlotTable::new();
        let mine: Vec<Slot> = slots
            .get_index_pk()
            .range((id, AccountNumber::new(0))..=(id, AccountNumber::new(u64::MAX)))
            .collect();
        for slot in mine {
            slots.erase(&slot.pk());
        }
        let haves = HaveTable::new();
        let mine: Vec<Have> = haves
            .get_index_pk()
            .range((id, String::new())..)
            .take_while(|have| have.device == id)
            .collect();
        for have in mine {
            haves.erase(&have.pk());
        }
        let givens = GivenTable::new();
        let mine: Vec<Given> = givens
            .get_index_pk()
            .range((id, String::new())..)
            .take_while(|given| given.device == id)
            .collect();
        for given in mine {
            givens.erase(&given.pk());
        }
        DeviceTable::new().erase(&id);
        state(|state| state.devices = state.devices.saturating_sub(1));
        set_outlet();
    }

    const DEVICES_FULL: &str = "this account has as many devices as it may";
    const APPS_FULL: &str = "this device has as many apps as it may";

    /// Whether `app` has a place on the device, or may be given one.
    fn slot_room(device: u64, app: AccountNumber, limits: &Limits) -> bool {
        let slots = SlotTable::read();
        slots.get_index_pk().get(&(device, app)).is_some()
            || slots
                .get_index_pk()
                .range((device, AccountNumber::new(0))..=(device, AccountNumber::new(u64::MAX)))
                .take(limits.apps as usize)
                .count()
                < limits.apps as usize
    }

    /// Turns `app` on or off on a device. (An app that was never on has
    /// no place, and needs none to be off.) Inside a subjective
    /// transaction.
    fn set_slot(device: u64, app: AccountNumber, on: bool) {
        let slots = SlotTable::new();
        let slot = slots.get_index_pk().get(&(device, app));
        if slot.is_none() && !on {
            return;
        }
        let mut slot = slot.unwrap_or(Slot {
            device,
            app,
            ..Default::default()
        });
        slot.on = on;
        slots.put(&slot).unwrap();
    }

    // ---- an account's addresses that never took a wake-up (`Unproven`) -----

    /// When an address of `account` that never took a wake-up may be
    /// sent to: not while the account is left alone after one that was
    /// not taken, and not for a minute after one was decided whose
    /// outcome is not in. 0: at any time.
    fn unproven_until(account: AccountNumber) -> u64 {
        let Some(row) = UnprovenTable::read().get_index_pk().get(&account) else {
            return 0;
        };
        match row.trying {
            0 => row.hold,
            trying => row.hold.max(trying.saturating_add(RETRY_MS)),
        }
    }

    /// A wake-up for such an address was decided. Inside a subjective
    /// transaction.
    fn unproven_tried(account: AccountNumber, now: u64) {
        let table = UnprovenTable::new();
        let mut row = table.get_index_pk().get(&account).unwrap_or(Unproven {
            account,
            ..Default::default()
        });
        row.trying = now;
        table.put(&row).unwrap();
    }

    /// It was not taken: counted, and the account's addresses that
    /// never took a wake-up are left alone a minute longer than after
    /// the one before. Inside a subjective transaction.
    fn unproven_failed(account: AccountNumber, now: u64) {
        let table = UnprovenTable::new();
        let mut row = table.get_index_pk().get(&account).unwrap_or(Unproven {
            account,
            ..Default::default()
        });
        if now >= row.at.saturating_add(UNPROVEN_FORGET_MS) {
            row.failed = 0;
        }
        row.failed = row.failed.saturating_add(1);
        row.at = now;
        let wait = RETRY_MS.saturating_mul(u64::from(row.failed));
        row.hold = now.saturating_add(wait.min(UNANSWERED_MOST_MS));
        row.trying = 0;
        table.put(&row).unwrap();
    }

    /// What became of it is in, and is nothing the account is counted
    /// for: it was taken, or its push service refused for a time, or it
    /// never left this service. (A row that says nothing any more
    /// goes.) Inside a subjective transaction.
    fn unproven_settled(account: AccountNumber, now: u64) {
        let table = UnprovenTable::new();
        let Some(mut row) = table.get_index_pk().get(&account) else {
            return;
        };
        row.trying = 0;
        if row.hold <= now && now >= row.at.saturating_add(UNPROVEN_FORGET_MS) {
            table.erase(&account);
        } else {
            table.put(&row).unwrap();
        }
    }

    fn devices_of(account: AccountNumber) -> Vec<Device> {
        DeviceTable::read()
            .get_index_by_account()
            .range((account, 0u64)..=(account, u64::MAX))
            .collect()
    }

    // ---- when a device is woken --------------------------------------------

    /// A wake-up to send: decided, charged, and not yet on its way.
    struct Wake {
        device: u64,
        endpoint: wire::Endpoint,
        urgent: bool,
    }

    /// Looks at one device: wakes it, or says when to look again. Inside a
    /// subjective transaction.
    fn consider(id: u64, now: u64, config: &Config) -> Option<Wake> {
        let limits = &config.limits;
        let devices = DeviceTable::new();
        let mut device = devices.get_index_pk().get(&id)?;
        // (An address the node no longer sends to: the device goes.)
        let at = wire::Endpoint::parse(&device.endpoint)
            .and_then(|endpoint| Some((service_for(&endpoint, config).ok()?, endpoint)));
        let Some((name, endpoint)) = at else {
            remove_device(&device, now, config);
            return None;
        };
        // A WAKE-UP ON ITS WAY: the device is not looked at before what
        // its push service says is in, or a minute is over. After that
        // the wake-up never left (the call that was to send it ended
        // there) or was never answered: that is taken as a wake-up
        // nothing came back to (`settle`, 0), which is the node's
        // failure: what it was charged is given back, and what it was
        // for waits again.
        if device.sending != 0 {
            let until = device.sending.saturating_add(RETRY_MS);
            if now < until {
                device.look = until;
                devices.put(&device).unwrap();
                return None;
            }
            let sendings = SendingTable::new();
            let mine: Vec<Sending> = sendings
                .get_index_by_device()
                .range((id, i32::MIN)..=(id, i32::MAX))
                .collect();
            for sending in mine {
                sendings.erase(&sending.socket);
            }
            settle(id, 0, None, 0, now, config);
            device = devices.get_index_pk().get(&id)?;
        }
        if device.hold > now {
            device.look = device.hold;
            devices.put(&device).unwrap();
            return None;
        }
        let rows = fresh_notices(id, now, limits);
        // A NOTICE WHOSE APP IS STILL TO SAY HOW IT READS HOLDS THE
        // DEVICE'S WAKE-UP, for as long as the app has (`ask_s`) and no
        // longer: once a notice's time is up with nothing said, the
        // device is woken with what there is, so that no app's silence
        // keeps a device from being woken.
        let unwoken = || rows.iter().filter(|notice| !notice.woken);
        let late = unwoken().any(|notice| notice.ask_by != 0 && notice.ask_by <= now);
        let hold = unwoken()
            .filter(|notice| notice.ask_by > now)
            .map(|notice| notice.ask_by)
            .min();
        if let (false, Some(hold)) = (late, hold) {
            device.look = hold;
            devices.put(&device).unwrap();
            return None;
        }
        let waiting: Vec<wire::Waiting> = rows
            .iter()
            .filter(|notice| !notice.woken)
            .map(|notice| wire::Waiting {
                app: notice.app.value,
                due: notice.due,
                now: notice.now,
            })
            .collect();
        let services = ServiceTable::new();
        let mut service = services.get_index_pk().get(&name).unwrap_or(Service {
            name,
            ..Default::default()
        });
        let minute = now / wire::MINUTE_MS;
        let day = now / wire::DAY_MS;
        if service.minute.index != minute {
            service.apps.clear();
        }
        let mut apps: Vec<wire::AppNow> = Vec::new();
        for notice in &waiting {
            if apps.iter().any(|app| app.app == notice.app) {
                continue;
            }
            let app = AccountNumber::new(notice.app);
            let standing = standing(device.account, app);
            apps.push(wire::AppNow {
                app: notice.app,
                held: standing.held,
                quiet: limits.quiet_after > 0 && standing.unopened >= limits.quiet_after,
                quiet_used: standing.quiet_day.count(day) > 0,
                share: service
                    .apps
                    .iter()
                    .find(|used| used.app == app)
                    .map_or(0, |used| used.n),
            });
        }
        let bucket = device.bucket.at(now, limits);
        // (No days: the rule is off, and no device is "not seen".)
        let unseen = limits.unseen_days > 0
            && now.saturating_sub(device.seen) >= u64::from(limits.unseen_days) * wire::DAY_MS;
        let plan = wire::plan(
            now,
            &bucket,
            unseen,
            &waiting,
            &apps,
            &wire::ServiceNow {
                used: service.minute.count(minute),
                refused_until: service.refused_until,
                minute_end: (minute + 1) * wire::MINUTE_MS,
            },
            limits,
        );
        device.bucket = bucket;
        let (charged, urgent) = match plan {
            Plan::Idle => {
                device.look = u64::MAX;
                devices.put(&device).unwrap();
                return None;
            }
            Plan::Wait(then) => {
                device.look = then;
                devices.put(&device).unwrap();
                return None;
            }
            Plan::Wake { apps, urgent } => (apps, urgent),
        };
        // A PUSH SERVICE THAT REFUSED IS TRIED WITH ONE WAKE-UP when
        // its time is over: while what became of that one is not in (a
        // minute at most), no other goes to it. (The answers come after
        // the look: without this every device that is due would be sent
        // to before the first refusal is back.)
        let tried = service.refusals > 0
            && service.trying != 0
            && now < service.trying.saturating_add(RETRY_MS);
        // AN ADDRESS THAT NEVER TOOK A WAKE-UP WAITS WITH THE ACCOUNT'S
        // OTHERS LIKE IT (`Unproven`): not while the account is left
        // alone after one that was not taken, and one at a time.
        let unproven = device.taken_under.is_none();
        let until = match unproven {
            true => unproven_until(device.account),
            false => 0,
        };
        if tried || until > now {
            let probe = match tried {
                true => now.saturating_add(PROBE_WAIT_MS),
                false => 0,
            };
            device.look = until.max(probe);
            devices.put(&device).unwrap();
            return None;
        }
        if unproven {
            unproven_tried(device.account, now);
            // (Its turn among the account's others like it: `tried`.)
            device.tried = device.tried.saturating_add(1);
        }
        if service.refusals > 0 {
            service.trying = now;
        }
        // Everything the device has goes with this wake-up.
        let notices = NoticeTable::new();
        for mut notice in rows.into_iter().filter(|notice| !notice.woken) {
            notice.woken = true;
            notices.put(&notice).unwrap();
        }
        let standings = StandingTable::new();
        device.charged.clear();
        for app in charged {
            let app = AccountNumber::new(app);
            let mut row = standing(device.account, app);
            let quiet = limits.quiet_after > 0 && row.unopened >= limits.quiet_after;
            device.charged.push(Charged { app, quiet });
            row.hour.bump(now / wire::HOUR_MS);
            row.day.bump(day);
            if quiet {
                row.quiet_day.bump(day);
            }
            row.held = row.hour.n >= limits.app_hour || row.day.n >= limits.app_day;
            row.sent += 1;
            standings.put(&row).unwrap();
            match service.apps.iter_mut().find(|used| used.app == app) {
                Some(used) => used.n += 1,
                None => service.apps.push(AppUse { app, n: 1 }),
            }
        }
        service.minute.bump(minute);
        services.put(&service).unwrap();
        device.bucket.tokens = device.bucket.tokens.saturating_sub(1);
        // DECIDED AND COUNTED, AND SAID SO BEFORE IT IS SENT: if the call
        // ends where it is sent, the device is found at its next look
        // (above) and not left counted for a wake-up that never was.
        device.sending = now;
        device.look = now.saturating_add(RETRY_MS);
        devices.put(&device).unwrap();
        figures(now, |figures| figures.wakes += 1);
        Some(Wake {
            device: id,
            endpoint,
            urgent,
        })
    }

    /// GIVES BACK WHAT A WAKE-UP WAS CHARGED, where the wake-up is not
    /// the device's or the app's to answer for: the device's turn; each
    /// app's count for the account, in the hour and the day it was
    /// counted in (and the quiet app's one of the day; an app held for
    /// that count alone is held no longer); and, where the request never
    /// reached the push service (`service`), the service's minute and
    /// each app's part of it. `at` is when it was charged. Inside a
    /// subjective transaction; the device's row is the caller's to put.
    fn give_back(device: &mut Device, at: u64, service: bool, config: &Config) {
        let limits = &config.limits;
        device.bucket.tokens = (device.bucket.tokens + 1).min(limits.device_burst);
        let charged = std::mem::take(&mut device.charged);
        let less = |window: &mut wire::Window, index: u64| {
            if window.index == index {
                window.n = window.n.saturating_sub(1);
            }
        };
        let day = at / wire::DAY_MS;
        let standings = StandingTable::new();
        for one in &charged {
            let Some(mut row) = standings.get_index_pk().get(&(device.account, one.app)) else {
                continue;
            };
            less(&mut row.hour, at / wire::HOUR_MS);
            less(&mut row.day, day);
            if one.quiet {
                less(&mut row.quiet_day, day);
            }
            if row.held {
                row.held = row.hour.n >= limits.app_hour || row.day.n >= limits.app_day;
            }
            row.sent = row.sent.saturating_sub(1);
            standings.put(&row).unwrap();
        }
        if !service {
            return;
        }
        let name = wire::Endpoint::parse(&device.endpoint)
            .and_then(|endpoint| service_for(&endpoint, config).ok());
        let services = ServiceTable::new();
        let Some(mut row) = name.and_then(|name| services.get_index_pk().get(&name)) else {
            return;
        };
        if row.minute.index == at / wire::MINUTE_MS {
            row.minute.n = row.minute.n.saturating_sub(1);
            for one in &charged {
                if let Some(used) = row.apps.iter_mut().find(|used| used.app == one.app) {
                    used.n = used.n.saturating_sub(1);
                }
            }
            services.put(&row).unwrap();
        }
    }

    /// A wake-up that was decided and never left this service (the vault
    /// did not sign it): what it was for waits again, all it was charged
    /// is given back, and the device is not sent to for a minute. Inside
    /// a subjective transaction.
    fn unsent(id: u64, now: u64, config: &Config) {
        let until = now + RETRY_MS;
        let devices = DeviceTable::new();
        let Some(mut device) = devices.get_index_pk().get(&id) else {
            return;
        };
        let notices = NoticeTable::new();
        for mut notice in notices_of(id).into_iter().filter(|n| n.woken) {
            notice.woken = false;
            notices.put(&notice).unwrap();
        }
        let at = device.sending;
        give_back(&mut device, at, true, config);
        device.sending = 0;
        device.look = until;
        device.hold = until;
        if device.taken_under.is_none() {
            // (It never left this service: no try of the address.)
            device.tried = device.tried.saturating_sub(1);
        }
        devices.put(&device).unwrap();
        if device.taken_under.is_none() {
            unproven_settled(device.account, now);
        }
        probe_over(&device, at, config);
    }

    /// A wake-up that was decided at `at` for `device` is over without
    /// an answer of its push service's: if it was the one that tried a
    /// service that had refused, another may. Inside a subjective
    /// transaction.
    fn probe_over(device: &Device, at: u64, config: &Config) {
        let name = wire::Endpoint::parse(&device.endpoint)
            .and_then(|endpoint| service_for(&endpoint, config).ok());
        let services = ServiceTable::new();
        let Some(mut row) = name.and_then(|name| services.get_index_pk().get(&name)) else {
            return;
        };
        if row.trying != 0 && row.trying == at {
            row.trying = 0;
            services.put(&row).unwrap();
        }
    }

    /// What a push service said to a wake-up (`status`; 0: nothing came
    /// back, or it never left), taken in. `epoch` is the key that signed
    /// it. Inside a subjective transaction.
    ///
    /// ONLY WHAT A PUSH SERVICE ANSWERED COUNTS TOWARD GIVING A DEVICE
    /// UP. A wake-up that no push service answered is the node's failure
    /// (it has no way out, a name does not resolve, a socket does not
    /// open, the call that was to send ended), however often and for
    /// however long.
    fn settle(
        id: u64,
        status: u16,
        retry_after: Option<&str>,
        epoch: u32,
        now: u64,
        config: &Config,
    ) {
        let limits = &config.limits;
        let devices = DeviceTable::new();
        let Some(mut device) = devices.get_index_pk().get(&id) else {
            return;
        };
        // (When it was decided and charged.)
        let at = device.sending;
        device.sending = 0;
        if status != 0 {
            device.unanswered = 0;
        }
        // AN ADDRESS THAT NEVER TOOK A WAKE-UP: what became of this one
        // is the account's to be counted for (`Unproven`), unless it
        // was taken or the push service refused for a time.
        let unproven = device.taken_under.is_none();
        let account = device.account;
        match status {
            200..=299 | 429 | 500..=599 if unproven => unproven_settled(account, now),
            _ if unproven => unproven_failed(account, now),
            _ => {}
        }
        // THE PUSH SERVICE'S SIDE OF IT, kept for the service as one.
        //
        // What became of the one wake-up that tried it is in. A refusal
        // for a time (429, 5xx) is OBEYED FOR AS LONG AS IT SAYS AND
        // FOR A MINUTE AT THE LEAST (`Retry-After: 0` is not "at
        // once"), a minute longer after each refusal in a row, a
        // quarter of an hour at most: so a service that keeps refusing
        // is sent one wake-up when each wait is over, 11 in the first
        // hour and 4 an hour from then on. Only an answer to a wake-up
        // that was decided after the last wait was over counts in that
        // row or ends it: those that were on their way already are of
        // the same refusal. And a 2xx says the service takes what the
        // key that signed it signs.
        let refusal = matches!(status, 429 | 500..=599);
        let mut until = now + wire::retry_after_ms(retry_after, 0).max(RETRY_MS);
        let mut service_takes = false;
        let name = wire::Endpoint::parse(&device.endpoint)
            .and_then(|endpoint| service_for(&endpoint, config).ok());
        if let Some(name) = name {
            let services = ServiceTable::new();
            let mut service = services.get_index_pk().get(&name).unwrap_or(Service {
                name,
                ..Default::default()
            });
            if service.trying != 0 && service.trying == at {
                service.trying = 0;
            }
            let after = at >= service.refused_until;
            if (200..=299).contains(&status) {
                service.taken_under = Some(epoch);
            }
            service_takes = service.taken_under == Some(epoch);
            if refusal {
                if after {
                    service.refusals = service.refusals.saturating_add(1);
                }
                let least = RETRY_MS
                    .saturating_mul(u64::from(service.refusals.max(1)))
                    .min(UNANSWERED_MOST_MS);
                until = now + wire::retry_after_ms(retry_after, 0).max(least);
                service.refused_until = service.refused_until.max(until);
            } else if status != 0 && after {
                service.refusals = 0;
            }
            services.put(&service).unwrap();
        }
        // WHOSE FAILURE "NOT FROM THIS NODE" (401, 403) IS. Of the
        // registrant, where the address NEVER TOOK A WAKE-UP, under any
        // key, AND the push service takes what this key signs for
        // others: a browser subscribed under another key and registered
        // here is refused like that at will, and was never this node's
        // to wake. It counts toward giving the device up, like any
        // other refusal of the address. Of the node, where the device
        // took wake-ups before (the operator replaced the key, or the
        // service stopped accepting the node): not counted. And where
        // the service has taken nothing this key signed, nobody can
        // tell: not counted either (the account's back-off bounds the
        // tries of an address that never took one).
        let theirs = unproven && service_takes;
        // Not woken after all: what it has waits again.
        let again = |device: &mut Device, at: u64| {
            let notices = NoticeTable::new();
            for mut notice in notices_of(device.id).into_iter().filter(|n| n.woken) {
                notice.woken = false;
                notices.put(&notice).unwrap();
            }
            device.look = at;
        };
        // What came for the device while the wake-up was on its way is
        // looked at now; with nothing, there is nothing to do.
        let rest = |device: &mut Device| {
            let waits = notices_of(device.id).iter().any(|notice| !notice.woken);
            device.look = if waits { now } else { u64::MAX };
        };
        match status {
            // NOTHING CAME BACK, OR IT NEVER LEFT: counted for the
            // operator and against nobody. What it was for waits again;
            // the device's turn, each app's count for the account and
            // the push service's minute are given back; and the device
            // is left alone a minute longer after each in a row, a
            // quarter of an hour at most, so that a node that has no way
            // out does not try every device every minute. It is never
            // given up for this.
            0 => {
                give_back(&mut device, at, true, config);
                device.unanswered = device.unanswered.saturating_add(1);
                let wait = RETRY_MS.saturating_mul(u64::from(device.unanswered));
                let then = now + wait.min(UNANSWERED_MOST_MS);
                again(&mut device, then);
                device.hold = then;
                devices.put(&device).unwrap();
                figures(now, |figures| figures.not_left += 1);
            }
            200..=299 => {
                device.failed = 0;
                device.charged.clear();
                device.taken_under = Some(epoch);
                // (From here it is among those that are sent to first.)
                device.never = TOOK_ONE;
                device.tried = 0;
                rest(&mut device);
                devices.put(&device).unwrap();
                figures(now, |figures| figures.delivered += 1);
                // THE ACCOUNT'S OTHER ADDRESSES THAT NEVER TOOK A WAKE-UP
                // WAITED FOR THIS ONE (they go one at a time, and were
                // put off for as long as it might be on its way): it was
                // taken, so they are looked at now. (A person's second
                // new browser is not kept a minute by the rule that
                // bounds dead addresses. Whatever else holds one of them
                // is found again when it is looked at.)
                if unproven {
                    for mut other in devices_of(account) {
                        let waits = other.look > now && other.look != u64::MAX;
                        if other.id != id
                            && other.taken_under.is_none()
                            && other.sending == 0
                            && waits
                        {
                            other.look = now;
                            devices.put(&other).unwrap();
                        }
                    }
                }
            }
            // The push service no longer knows the device: it is gone.
            404 | 410 => {
                remove_device(&device, now, config);
                figures(now, |figures| figures.gone += 1);
            }
            // Asked to slow down, or the service is not well: obeyed for
            // as long as it says, a minute at the least and longer after
            // each in a row (above). The device's turn and each app's
            // count are given back: the wake-up goes again, and is
            // counted then. (The service's minute stays counted: the
            // request reached it.) Nothing of it is counted against the
            // device.
            429 | 500..=599 => {
                give_back(&mut device, at, false, config);
                again(&mut device, until);
                devices.put(&device).unwrap();
                figures(now, |figures| figures.refused += 1);
            }
            // THE PUSH SERVICE DID NOT TAKE IT FROM THIS NODE, AND IT IS
            // NOT THE REGISTRANT'S FAILURE (above): the key that signed
            // is not the one the browser subscribed under (the vault's
            // key was replaced), or the service does not accept the
            // node. That is not counted toward giving the device up,
            // nor the app's: the device's turn and each app's count are
            // given back, what waited waits again, the device is left
            // alone for ten minutes, and the operator sees the count.
            // (The dock finds a replaced key by `GET /key` and
            // registers again.)
            401 | 403 if !theirs => {
                let until = now + DENIED_MS;
                give_back(&mut device, at, false, config);
                again(&mut device, until);
                device.hold = until;
                devices.put(&device).unwrap();
                figures(now, |figures| figures.denied += 1);
            }
            // ANSWERED, AND REFUSED FOR WHAT IT IS (a redirect, any other
            // 4xx; and "not from this node" for an address that never
            // took a wake-up, where the service takes this node's for
            // others): the one answer that counts against the device.
            // It is not repeated; so many in a row give the device up.
            _ => {
                device.failed += 1;
                device.charged.clear();
                figures(now, |figures| figures.failed += 1);
                if device.failed >= limits.tries {
                    remove_device(&device, now, config);
                } else {
                    rest(&mut device);
                    devices.put(&device).unwrap();
                }
            }
        }
    }

    /// Sends one wake-up: NO CONTENT, signed for the device's push
    /// service with the key that was read. Its answer comes to `onPush`
    /// or `onFail`.
    fn send(wake: &Wake, key: (u32, [u8; 65]), contact: &str, now: u64, config: &Config) {
        let limits = &config.limits;
        let input = wire::vapid::signing_input(
            &wake.endpoint.audience(),
            now / 1000 + wire::vapid::LIFE_S,
            contact,
        );
        let signature = wire::vault::sign(&mut Node, key.0, &wire::vapid::digest(&input));
        let Ok(signature) = signature else {
            // THE VAULT DID NOT SIGN (locked, or its key replaced, since
            // the key was read): nothing is sent. That is the node's and
            // not the device's failure: it is not counted toward giving
            // the device up; what waited waits again, what was charged
            // is given back, and the device is looked at again in a
            // minute.
            subjective_tx! {
                unsent(wake.device, now, config);
                figures(now, |figures| figures.locked += 1);
            }
            return;
        };
        let authorization = wire::vapid::authorization(&input, &signature, &key.1);
        let ttl = limits.hold_s.to_string();
        let urgency = if wake.urgent { "high" } else { "normal" };
        let written =
            test_row().filter(|test| test.status != 0 && test.closed != wake.endpoint.authority());
        if let Some(test) = written {
            // (No seconds and no text: the push service says no time.)
            let retry_after = match test.retry_text.is_empty() {
                false => Some(test.retry_text.clone()),
                true => (test.retry_after != 0).then(|| test.retry_after.to_string()),
            };
            subjective_tx! {
                let table = SentTable::new();
                let n = table.get_index_pk().iter().next_back().map_or(0, |sent| sent.n + 1);
                table.put(&Sent {
                    n,
                    device: wake.device,
                    host: wake.endpoint.authority(),
                    target: wake.endpoint.target.clone(),
                    secure: wake.endpoint.secure,
                    authorization: authorization.clone(),
                    ttl: ttl.clone(),
                    urgency: urgency.to_string(),
                }).unwrap();
                settle(wake.device, test.status, retry_after.as_deref(), key.0, now, config);
            }
            return;
        }
        let request = HttpRequest {
            host: wake.endpoint.authority(),
            method: "POST".into(),
            target: wake.endpoint.target.clone().into(),
            contentType: String::new(),
            headers: vec![
                HttpHeader::new("TTL", &ttl),
                HttpHeader::new("Urgency", urgency),
                HttpHeader::new("Authorization", &authorization),
                HttpHeader::new("Content-Length", "0"),
            ],
            body: Vec::new().into(),
        };
        let tls = wake.endpoint.secure.then_some(TLSInfo {});
        let socket = XHttp::call().sendRequest(request, tls, None);
        subjective_tx! {
            XHttp::call().setCallback(socket, method!("onPush"), method!("onFail"));
            SendingTable::new().put(&Sending { socket, device: wake.device, epoch: key.0 }).unwrap();
        }
    }

    // ---- the looks that are arranged ---------------------------------------
    //
    // A TIMER'S CALLBACK CANNOT SET A TIMER (the node's timer service is
    // not entered again while it runs one). So `onTimer` and `onAsk` set
    // none, and every look is arranged ahead, by what is not a timer's
    // call: the node's hand-over, a door, a push service's answer.
    //
    // AND A WAKE-UP IS SENT IN A TIMER'S CALL ONLY (`tick`, from
    // `onTimer` and `onAsk`): the node's HTTP service ends the call that
    // asks it to send where no socket can be opened. The hand-over and
    // the doors send nothing: they leave the device due, and the look
    // that is arranged sends. So no block's events and nobody's request
    // end with one device's address.

    /// Arranges for the devices to be looked at at `at`. NOT IN A TIMER'S
    /// CALL.
    ///
    /// A LOOK THAT IS NOT FOR NOW IS FOR A WHOLE SECOND, the next one,
    /// and there is one look for a second: so the looks that many
    /// requests and blocks ask for within a second are one look, and A
    /// NOTICE GOES AT MOST A SECOND AFTER ITS TIME (and what the node's
    /// timer is late by). A look for now is not arranged where one is
    /// arranged within a second of now: one of the last second that has
    /// not been called yet is about to be, and one of the next second
    /// is at most a second away.
    fn arrange(now: u64, at: u64) {
        if at == u64::MAX {
            return;
        }
        match at <= now {
            true => arrange_at(now, now.saturating_sub(LOOK_SLACK_MS), now, LOOK_SLACK_MS),
            false => {
                let at = at.div_ceil(1000).saturating_mul(1000);
                arrange_at(now, at, at, 0)
            }
        }
    }

    /// A look at `at`, unless one is arranged from `from` to `slack`
    /// after `at`.
    ///
    /// ONE TRANSACTION: whether a look is near, whether there is room,
    /// the node's timer, the row and the count of rows are read and
    /// written together (the node's timer service may be called inside
    /// one, and what it wrote goes or stays with the rest). So two
    /// calls at once that ask for the same look arrange one, and count
    /// one. A ROW THAT IS THERE ALREADY ADDS NOTHING TO THE COUNT.
    ///
    /// NO MORE THAN `LOOKS_KEPT` ARE ARRANGED AT A TIME (`room_for`).
    ///
    /// THE DEVICES OF A LOOK THAT WAS NOT ARRANGED, OR GAVE WAY, HAVE NO
    /// LOOK AT THEIR TIME. Their time is in their rows, and they are
    /// found by the first look at or after it (a look looks at every
    /// device that is due), which is: the look that the next hand-over,
    /// request of somebody that is no reading, or push service's answer
    /// arranges for them once there is room (`arrange_looks` arranges
    /// for the soonest times, and each look that is over makes room);
    /// or, if none of those comes before their time, any later look.
    /// Until then they wait: best effort, as all of this is.
    fn arrange_at(now: u64, from: u64, at: u64, slack: u64) {
        crate::ARRANGING.with(|calls| calls.set(calls.get() + 1));
        // (Whether this call has counted the rows already. It is
        // written down after the transaction, and not in it: what a
        // transaction that is run again counted is gone with it.)
        let count = !crate::LOOKS_COUNTED.with(|counted| counted.get());
        let counted = tx(|| {
            let looks = LookTable::new();
            let near = looks
                .get_index_pk()
                .range(from..=at.saturating_add(slack))
                .next()
                .is_some();
            let mut counted = false;
            if !near && room_for(&looks, now, at, count, &mut counted) {
                // (A little late and never early: the look finds the
                // time come.)
                let wait_us = at
                    .saturating_sub(now)
                    .saturating_mul(1000)
                    .saturating_add(2_000);
                let time = (clock(1) / 1000).saturating_add(wait_us);
                let time =
                    MonotonicTimePointUSec::from_ticks(i64::try_from(time).unwrap_or(i64::MAX));
                let id: u64 = ask(
                    X_TIMER,
                    method!("runAt"),
                    psio::to_pssz(&(time, method!("onTimer"))),
                );
                let new = looks.get_index_pk().get(&at).is_none();
                looks.put(&Look { at, id }).unwrap();
                if new {
                    count_looks(1);
                }
            }
            counted
        });
        if counted {
            crate::LOOKS_COUNTED.with(|counted| counted.set(true));
        }
    }

    /// Whether a look at `at` may be arranged, MAKING ROOM FOR IT WHERE
    /// `LOOKS_KEPT` ARE ARRANGED. Inside a subjective transaction.
    ///
    /// The cap is checked against the count that is kept. WHERE THE
    /// COUNT SAYS THE CAP IS REACHED, THE ROWS ARE COUNTED AND THE COUNT
    /// IS RIGHTED TO THEM BEFORE ANY LOOK IS REFUSED OR GIVES WAY (once
    /// in a call, `count` says whether it is still to do and `counted`
    /// that it was done: after that the count is this call's own, kept
    /// with each row it puts or takes). So a count that came to be too high,
    /// by whatever way, refuses nothing: with no row behind it, it was
    /// the end of every look.
    ///
    /// With as many rows as that, the rows of looks that are over go
    /// first (a look whose time is over for more than a second was
    /// called, or its timer is gone with the node's run). If none is, A
    /// LOOK THAT IS SOONER THAN THE LAST OF THEM TAKES ITS PLACE (the
    /// last one's timer is cancelled), and one that is later than all
    /// is not arranged: with the looks that many, what is soonest is
    /// kept, so that a notice for now is not kept waiting by looks that
    /// are an hour away.
    fn room_for(looks: &LookTable, now: u64, at: u64, count: bool, counted: &mut bool) -> bool {
        let table = LooksTable::new();
        let mut row = table.get_index_pk().get(&()).unwrap_or_default();
        if row.n < LOOKS_KEPT {
            return true;
        }
        if count {
            *counted = true;
            let rows = looks
                .get_index_pk()
                .iter()
                .take(LOOKS_KEPT as usize + 1)
                .count() as u64;
            if rows != row.n {
                row.n = rows;
                table.put(&row).unwrap();
            }
            if rows < LOOKS_KEPT {
                return true;
            }
        }
        let over: Vec<Look> = looks
            .get_index_pk()
            .range(0..now.saturating_sub(LOOK_SLACK_MS))
            .take(LOOKS_KEPT as usize)
            .collect();
        if !over.is_empty() {
            for look in &over {
                looks.erase(&look.at);
            }
            count_looks(-(over.len() as i64));
            return true;
        }
        let last = looks.get_index_pk().iter().next_back();
        let Some(last) = last.filter(|last| last.at > at) else {
            return false;
        };
        let _: bool = ask(X_TIMER, method!("cancel"), psio::to_pssz(&(last.id,)));
        looks.erase(&last.at);
        count_looks(-1);
        true
    }

    /// A look at `at`, AND THE LOOKS AFTER IT THAT IT MAY NEED: a device
    /// whose time has come may have to wait for its push service's minute
    /// to end, or for its own next turn, and the look that finds that out
    /// cannot arrange the next. NOT IN A TIMER'S CALL.
    fn arrange_after(now: u64, at: u64, limits: &Limits) {
        if at == u64::MAX {
            return;
        }
        arrange(now, at);
        arrange(now, at.saturating_add(wire::MINUTE_MS + LOOK_SLACK_MS));
        arrange(
            now,
            at.saturating_add(u64::from(limits.device_every_s) * 1000 + LOOK_SLACK_MS),
        );
    }

    /// Arranges a look for every device that is to be looked at, the
    /// first of them first. NOT IN A TIMER'S CALL, and of the requests
    /// only after one of somebody that is not a reading (`serveSys`): a
    /// look is a timer of the node's, on its one thread. WHILE NOTIFICATIONS ARE OFF NOTHING IS LOOKED AT
    /// (`tick`), SO NO LOOK IS ARRANGED: a device that is due stays due
    /// until they are on again.
    ///
    /// FOR SO MANY TIMES AT MOST (`most`), the soonest: what a request
    /// can make this service do is bounded by that and not by how many
    /// devices wait. The times after them are arranged for by the calls
    /// that come after (and each look that is over makes room).
    fn arrange_looks(now: u64, most: usize) {
        let config = config();
        if config.off {
            return;
        }
        let limits = config.limits;
        let devices = DeviceTable::read();
        let by_look = devices.get_index_by_look();
        let mut times: Vec<u64> = Vec::new();
        // The devices that are due now: a look takes `LOOK_AT_ONCE` of
        // those a push service has taken a wake-up for, and ONE of those
        // none ever has (`tick`), and cannot arrange the next: so as many
        // looks as they need are arranged, one after the other.
        let due_of = |half: u8, most: usize| {
            by_look
                .range((half, 0u64, 0u32, 0u64)..=(half, now, u32::MAX, u64::MAX))
                .take(most)
                .count()
        };
        let due = due_of(TOOK_ONE, LOOK_AT_ONCE * DUE_LOOKS);
        let new = due_of(NEVER_TOOK, DUE_LOOKS);
        let mut from = now.saturating_add(1);
        if due + new > 0 {
            times.push(now);
            from = now.saturating_add(LOOK_SLACK_MS + 1);
        }
        // Those to be looked at later, each time once: the index is
        // entered again past every time that was taken (however many
        // devices share a time, one row of each half is read for it).
        while times.len() < most {
            let next = [TOOK_ONE, NEVER_TOOK]
                .into_iter()
                .filter_map(|half| {
                    by_look
                        .range((half, from, 0u32, 0u64)..(half, u64::MAX, 0u32, 0u64))
                        .next()
                        .map(|device| device.look)
                })
                .min();
            let Some(next) = next else {
                break;
            };
            times.push(next);
            from = next.saturating_add(LOOK_SLACK_MS + 1);
        }
        for at in times {
            arrange_after(now, at, &limits);
        }
        let turns = due.div_ceil(LOOK_AT_ONCE).max(new);
        if turns > 1 {
            let near = LookTable::read()
                .get_index_pk()
                .range(now..=now.saturating_add(LOOK_SLACK_MS))
                .take(turns)
                .count();
            for turn in near..turns {
                let at = now.saturating_add(turn as u64);
                arrange_at(now, at, at, 0);
            }
        }
    }

    /// Writes down how often arranging a look was gone through in this
    /// call (`arrange_at`), for the tests and the operator: at the end
    /// of a call that arranges. Not inside a subjective transaction.
    fn arranging_done() {
        crate::LOOKS_COUNTED.with(|counted| counted.set(false));
        let calls = crate::ARRANGING.with(|calls| calls.replace(0));
        if calls == 0 {
            return;
        }
        subjective_tx! {
            let table = LooksTable::new();
            let mut row = table.get_index_pk().get(&()).unwrap_or_default();
            row.calls += calls;
            table.put(&row).unwrap();
        }
    }

    /// The count of the looks that are arranged, changed by `by`. Inside
    /// a subjective transaction.
    fn count_looks(by: i64) {
        let table = LooksTable::new();
        let mut row = table.get_index_pk().get(&()).unwrap_or_default();
        row.n = row.n.saturating_add_signed(by);
        table.put(&row).unwrap();
    }

    /// Looks at the devices that are to be looked at now, and wakes those
    /// whose time has come. IN A TIMER'S CALL (and the test node's door):
    /// it sets no timer, and the call may end where a wake-up is sent.
    fn tick(now: u64) {
        let config = config();
        if config.off {
            return;
        }
        // THE DEVICES A PUSH SERVICE HAS TAKEN A WAKE-UP FOR FIRST (those
        // whose last wake-ups were not answered, or not taken, last
        // among them); THEN ONE THAT NONE EVER TOOK ONE FOR, and no more
        // of those in this call. The node's HTTP service may end the
        // call that asks it to send where no socket opens, and whether
        // a socket opens to a new device's address nobody knows: any
        // account can register one that passes for a push service's
        // and opens none, as often as it likes. So such a send is the
        // last of its call, and ends it for nobody else. A DEVICE THAT
        // WAS ONLY EVER REFUSED, OR NOT ANSWERED, IS ONE OF THESE, with
        // those that are new: it is not sent to before them for having
        // been answered.
        let (mut due, new) = {
            let devices = DeviceTable::read();
            let by_look = devices.get_index_by_look();
            let due: Vec<(u32, u32, u64)> = by_look
                .range((TOOK_ONE, 0u64, 0u32, 0u64)..=(TOOK_ONE, now, u32::MAX, u64::MAX))
                .take(LOOK_AT_ONCE)
                .map(|device| (device.unanswered, device.failed, device.id))
                .collect();
            // (Those that are due longest first, and of those due at the
            // same time the one tried least: an account's devices of
            // this kind wait for the same time, and the one that was
            // never tried goes before one that has failed. Looked at one
            // after the other until one is to be sent to: a device that
            // is only to wait is not the call's one.)
            let new: Vec<u64> = by_look
                .range((NEVER_TOOK, 0u64, 0u32, 0u64)..=(NEVER_TOOK, now, u32::MAX, u64::MAX))
                .take(LOOK_AT_ONCE)
                .map(|device| device.id)
                .collect();
            (due, new)
        };
        if due.is_empty() && new.is_empty() {
            return;
        }
        due.sort_by_key(|(unanswered, failed, _)| (*unanswered, *failed));
        let due: Vec<u64> = due.into_iter().map(|(_, _, id)| id).collect();
        // The key that signs, read once for all of them. With the vault
        // locked nothing can be signed: they are looked at again later.
        let key = wire::vault::key(&mut Node);
        let Ok(key) = key else {
            subjective_tx! {
                let devices = DeviceTable::new();
                for id in due.iter().chain(&new) {
                    if let Some(mut device) = devices.get_index_pk().get(id) {
                        device.look = now + RETRY_MS;
                        devices.put(&device).unwrap();
                    }
                }
                figures(now, |figures| figures.locked += 1);
            }
            return;
        };
        // Whom the push service may write to: the operator's word, or the
        // network's own address.
        let contact = match config.contact.is_empty() {
            false => config.contact.clone(),
            true => format!(
                "https://{}",
                StateTable::read()
                    .get_index_pk()
                    .get(&())
                    .unwrap_or_default()
                    .root
            ),
        };
        for id in due {
            let wake = tx(|| consider(id, now, &config));
            if let Some(wake) = wake {
                send(&wake, key, &contact, now, &config);
            }
        }
        for id in new {
            let wake = tx(|| consider(id, now, &config));
            if let Some(wake) = wake {
                send(&wake, key, &contact, now, &config);
                // (The others like it stay due: each has a look.)
                break;
            }
        }
    }

    // ---- the doors a person has --------------------------------------------

    fn device_json(device: &Device, here: Option<u64>) -> serde_json::Value {
        let apps: Vec<serde_json::Value> = SlotTable::read()
            .get_index_pk()
            .range((device.id, AccountNumber::new(0))..=(device.id, AccountNumber::new(u64::MAX)))
            .map(|slot| json!({ "app": slot.app.to_string(), "on": slot.on }))
            .collect();
        json!({
            "device": wire::device_text(device.id),
            "name": device.name,
            "added": device.added,
            "seen": device.seen,
            "here": here == Some(device.id),
            "apps": apps,
        })
    }

    fn serve_key(request: &HttpRequest) -> Option<HttpReply> {
        if config().off {
            return refused(request, 503, "off", "this node sends no notifications");
        }
        match wire::vault::key(&mut Node) {
            Ok((_, key)) => reply(request, 200, json!({ "key": wire::b64::encode(&key) })),
            Err(why) => refused(request, 503, "locked", &why),
        }
    }

    #[derive(serde::Deserialize)]
    struct Register {
        endpoint: String,
        secret: String,
        name: String,
        app: String,
    }

    fn serve_register(
        request: &HttpRequest,
        account: AccountNumber,
        now: u64,
    ) -> Option<HttpReply> {
        let config = config();
        if config.off {
            return refused(request, 503, "off", "this node sends no notifications");
        }
        let Ok(body) = serde_json::from_slice::<Register>(&request.body) else {
            return bad(request, "endpoint, secret, name and app");
        };
        let Some(endpoint) = wire::Endpoint::parse(&body.endpoint) else {
            return bad(request, "endpoint is not a push address");
        };
        if let Err(why) = service_for(&endpoint, &config) {
            return bad(request, why);
        }
        let Some(secret) = wire::secret_of_text(&body.secret) else {
            return bad(request, "secret is 32 bytes, base64url");
        };
        if body.name.chars().count() > wire::NAME_MAX {
            return bad(request, "name is 40 characters at most");
        }
        let Ok(app) = body.app.parse::<AccountNumber>() else {
            return bad(request, "app is not an account's name");
        };
        if app.value == 0 || app.to_string() != body.app {
            return bad(request, "app is not an account's name");
        }
        // ONE ADDRESS, HOWEVER IT WAS WRITTEN: what is kept, and what "one
        // address, one account" is keyed on, is the address in one form
        // (`Endpoint::normal`).
        let address = endpoint.normal();
        let endpoint_id = hash(address.as_bytes());
        // (The network's address goes into what is signed as whom a push
        // service may write to, where the operator named nobody. It is
        // the request's `Host` without this service's name, which is the
        // operator's word and not the caller's (`root_of`): a request
        // with another `Host` is not handed to this service. And it is
        // kept only if it is plainly a host's name.)
        let root = Some(root_of(request))
            .filter(|root| wire::Endpoint::parse(&format!("https://{root}/")).is_some());
        let id = tx(|| {
            if let Some(root) = &root {
                state(|state| state.root = root.clone());
            }
            let devices = DeviceTable::new();
            let held = devices.get_index_by_endpoint().get(&endpoint_id);
            // ONE ADDRESS, ONE ACCOUNT: another account's registration of
            // this browser goes first, with all that was its own.
            let mine = match held {
                Some(other) if other.account != account => {
                    remove_device(&other, now, &config);
                    None
                }
                held => held,
            };
            let id = match mine {
                Some(mut device) => {
                    if !slot_room(device.id, app, &config.limits) {
                        return Err(APPS_FULL);
                    }
                    device.secret = hash(&secret);
                    device.name = body.name.clone();
                    device.seen = now;
                    devices.put(&device).unwrap();
                    device.id
                }
                None if devices_of(account).len() >= config.limits.devices as usize => {
                    return Err(DEVICES_FULL);
                }
                None => {
                    let mut id = random_u64();
                    while id == 0 || devices.get_index_pk().get(&id).is_some() {
                        id = random_u64();
                    }
                    devices
                        .put(&Device {
                            id,
                            account,
                            endpoint: address.clone(),
                            endpoint_id: endpoint_id.clone(),
                            secret: hash(&secret),
                            name: body.name.clone(),
                            added: now,
                            seen: now,
                            bucket: wire::Bucket::full(now, &config.limits),
                            look: u64::MAX,
                            failed: 0,
                            last: None,
                            sending: 0,
                            hold: 0,
                            unanswered: 0,
                            charged: Vec::new(),
                            never: NEVER_TOOK,
                            taken_under: None,
                            tried: 0,
                        })
                        .unwrap();
                    state(|state| state.devices += 1);
                    id
                }
            };
            set_slot(id, app, true);
            set_outlet();
            Ok(id)
        });
        match id {
            Ok(id) => reply(request, 200, json!({ "device": wire::device_text(id) })),
            Err(why) => refused(request, 409, "full", why),
        }
    }

    /// The person's own device of that id.
    fn own_device(account: AccountNumber, id: &str) -> Option<Device> {
        let device = DeviceTable::read()
            .get_index_pk()
            .get(&wire::device_of_text(id)?)?;
        (device.account == account).then_some(device)
    }

    #[derive(serde::Deserialize)]
    struct SetApp {
        app: String,
        on: bool,
    }

    fn serve_app(request: &HttpRequest, device: &Device) -> Option<HttpReply> {
        let Ok(body) = serde_json::from_slice::<SetApp>(&request.body) else {
            return bad(request, "app and on");
        };
        let Ok(app) = body.app.parse::<AccountNumber>() else {
            return bad(request, "app is not an account's name");
        };
        if app.value == 0 || app.to_string() != body.app {
            return bad(request, "app is not an account's name");
        }
        let limits = config().limits;
        let fits = tx(|| {
            if body.on && !slot_room(device.id, app, &limits) {
                return false;
            }
            set_slot(device.id, app, body.on);
            if !body.on {
                // Muted here: what waited of it for this device does not.
                let notices = NoticeTable::new();
                for notice in notices_of(device.id).into_iter().filter(|n| n.app == app) {
                    notices.erase(&notice.pk());
                }
            }
            true
        });
        if !fits {
            return refused(request, 409, "full", APPS_FULL);
        }
        done(request)
    }

    #[derive(serde::Deserialize)]
    struct SetName {
        name: String,
    }

    fn serve_name(request: &HttpRequest, device: &Device) -> Option<HttpReply> {
        let Ok(body) = serde_json::from_slice::<SetName>(&request.body) else {
            return bad(request, "name");
        };
        if body.name.chars().count() > wire::NAME_MAX {
            return bad(request, "name is 40 characters at most");
        }
        subjective_tx! {
            let devices = DeviceTable::new();
            if let Some(mut row) = devices.get_index_pk().get(&device.id) {
                row.name = body.name.clone();
                devices.put(&row).unwrap();
            }
        }
        done(request)
    }

    // ---- the doors a device has --------------------------------------------

    fn shown_json(shown: &Shown) -> serde_json::Value {
        json!({
            "id": shown.id,
            "app": shown.app.to_string(),
            "title": shown.title,
            "text": shown.text,
            "path": shown.path,
            "at": shown.at,
            "count": shown.count,
        })
    }

    /// WHAT TO SHOW NOW: everything that waits for the device, the oldest
    /// first, and it waits no longer.
    fn serve_pending(request: &HttpRequest, device: &Device, now: u64) -> Option<HttpReply> {
        let limits = config().limits;
        let answer = tx(|| {
            let devices = DeviceTable::new();
            let notices = NoticeTable::new();
            let slots = SlotTable::new();
            let standings = StandingTable::new();
            let givens = GivenTable::new();
            let mut out: Vec<Shown> = Vec::new();
            let mut given = 0u64;
            let mut counted = 0u64;
            // (An app: what the device shows of it one by one already,
            // what is given one by one now, what counts, the newest.)
            let mut apps: Vec<(AccountNumber, u32, u32, u32, u64)> = Vec::new();
            for notice in fresh_notices(device.id, now, &limits) {
                notices.erase(&notice.pk());
                let place = match apps.iter().position(|(app, ..)| *app == notice.app) {
                    Some(place) => place,
                    None => {
                        let slot = slots
                            .get_index_pk()
                            .get(&(device.id, notice.app))
                            .filter(|slot| slot.on);
                        // (Muted since: nothing of it is given.)
                        let Some(slot) = slot else { continue };
                        apps.push((notice.app, slot.shown, 0, 0, 0));
                        apps.len() - 1
                    }
                };
                apps[place].4 = apps[place].4.max(notice.at);
                if apps[place].1 + apps[place].2 >= limits.one_by_one {
                    // Over what is shown one by one: it counts.
                    apps[place].3 += 1;
                    counted += 1;
                    continue;
                }
                apps[place].2 += 1;
                given += 1;
                // (The app did not say: the notice names the app.)
                let words = notice.words.clone().unwrap_or_else(|| Words {
                    title: notice.app.to_string(),
                    text: "New activity".to_string(),
                    path: String::new(),
                });
                let Words { title, text, path } = words;
                givens
                    .put(&Given {
                        device: device.id,
                        id: notice.id.clone(),
                        app: notice.app,
                        at: now,
                    })
                    .unwrap();
                out.push(Shown {
                    id: notice.id.clone(),
                    app: notice.app,
                    title,
                    text,
                    path,
                    at: notice.at,
                    count: 1,
                });
            }
            // (No more is kept of what a device was given than "opened"
            // can use.)
            let kept: Vec<Given> = givens
                .get_index_by_age()
                .range((device.id, 0u64, String::new())..)
                .take_while(|given| given.device == device.id)
                .collect();
            for old in kept.iter().take(kept.len().saturating_sub(GIVEN_KEPT)) {
                givens.erase(&old.pk());
            }
            for (app, _, one_by_one, over, at) in apps {
                let Some(mut slot) = slots.get_index_pk().get(&(device.id, app)) else {
                    continue;
                };
                slot.shown += one_by_one;
                if over > 0 {
                    slot.count += over;
                    slot.count_at = now;
                    out.push(Shown {
                        id: wire::count_id(&app.to_string()),
                        app,
                        title: app.to_string(),
                        text: format!("{} new", slot.count),
                        path: String::new(),
                        at,
                        count: slot.count,
                    });
                }
                slots.put(&slot).unwrap();
                let mut row = standing(device.account, app);
                row.given += u64::from(one_by_one + over);
                row.unopened += one_by_one + u32::from(over > 0);
                standings.put(&row).unwrap();
            }
            let last = match devices.get_index_pk().get(&device.id) {
                Some(mut row) => {
                    // (It asked: it is there, and nothing waits for it
                    // any more, whatever became of a wake-up on its way.
                    // AN ADDRESS THAT NEVER TOOK A WAKE-UP PROVES NOTHING
                    // BY ASKING: whoever registered it has its secret,
                    // and the refusals of its push service stay counted.)
                    row.seen = now;
                    if row.taken_under.is_some() {
                        row.failed = 0;
                    }
                    row.sending = 0;
                    row.charged.clear();
                    row.look = u64::MAX;
                    if let Some(newest) = out.last() {
                        row.last = Some(newest.clone());
                    }
                    devices.put(&row).unwrap();
                    row.last
                }
                None => None,
            };
            figures(now, |figures| {
                figures.given += given;
                figures.counted += counted;
            });
            json!({
                "notices": out.iter().map(shown_json).collect::<Vec<_>>(),
                "last": last.as_ref().map(shown_json),
            })
        });
        reply(request, 200, answer)
    }

    #[derive(serde::Deserialize)]
    struct HaveBody {
        ids: Vec<String>,
    }

    /// "I HAVE IT": the device showed these itself. Nothing is sent to it
    /// for them, whether the node has handed them over yet or not.
    fn serve_have(request: &HttpRequest, device: &Device, now: u64) -> Option<HttpReply> {
        let Ok(body) = serde_json::from_slice::<HaveBody>(&request.body) else {
            return bad(request, "ids");
        };
        if body.ids.len() > wire::HAVE_MAX
            || body.ids.iter().any(|id| wire::id_of_text(id).is_none())
        {
            return bad(request, "at most 64 ids of notices");
        }
        subjective_tx! {
            let notices = NoticeTable::new();
            let haves = HaveTable::new();
            for id in &body.ids {
                match notices.get_index_by_id().get(&(device.id, id.clone())) {
                    Some(notice) => notices.erase(&notice.pk()),
                    None => haves.put(&Have { device: device.id, id: id.clone(), at: now }).unwrap(),
                }
            }
            let kept: Vec<Have> = haves
                .get_index_by_age()
                .range((device.id, 0u64, String::new())..)
                .take_while(|have| have.device == device.id)
                .collect();
            let over = kept.len().saturating_sub(HAVE_KEPT);
            for (place, old) in kept.iter().enumerate() {
                if place < over || now.saturating_sub(old.at) > HAVE_MS {
                    haves.erase(&old.pk());
                }
            }
            let devices = DeviceTable::new();
            if let Some(mut row) = devices.get_index_pk().get(&device.id) {
                row.seen = now;
                devices.put(&row).unwrap();
            }
        }
        done(request)
    }

    #[derive(serde::Deserialize)]
    struct OpenedBody {
        id: String,
    }

    /// The person pressed it: the app is in good standing with them, and
    /// what was held back for it is not held any longer.
    fn serve_opened(request: &HttpRequest, device: &Device, now: u64) -> Option<HttpReply> {
        let Ok(body) = serde_json::from_slice::<OpenedBody>(&request.body) else {
            return bad(request, "id");
        };
        subjective_tx! {
            let givens = GivenTable::new();
            let slots = SlotTable::new();
            // WHAT WAS PRESSED IS SOMETHING THE DEVICE WAS GIVEN: a notice
            // by its id, or the app's counting notice where the app has
            // one here (its count is not 0). An app's name alone opens
            // nothing: its standing is not righted by a press that was
            // not of a notice.
            let slot = match body.id.strip_prefix("count.") {
                Some(name) => name
                    .parse::<AccountNumber>()
                    .ok()
                    .filter(|app| app.to_string() == name)
                    .and_then(|app| slots.get_index_pk().get(&(device.id, app)))
                    .filter(|slot| slot.count > 0),
                None => givens
                    .get_index_pk()
                    .get(&(device.id, body.id.clone()))
                    .and_then(|given| {
                        givens.erase(&given.pk());
                        slots.get_index_pk().get(&(device.id, given.app))
                    }),
            };
            let devices = DeviceTable::new();
            if let Some(mut slot) = slot {
                slot.shown = 0;
                slot.count = 0;
                slots.put(&slot).unwrap();
                let mut row = standing(device.account, slot.app);
                row.opened += 1;
                row.unopened = 0;
                row.held = false;
                StandingTable::new().put(&row).unwrap();
                figures(now, |figures| figures.opened += 1);
                // What waits for the account's devices is looked at again.
                for mut other in devices_of(device.account) {
                    other.look = other.look.min(now);
                    if other.id == device.id {
                        other.seen = now;
                    }
                    devices.put(&other).unwrap();
                }
            } else if let Some(mut row) = devices.get_index_pk().get(&device.id) {
                row.seen = now;
                devices.put(&row).unwrap();
            }
        }
        // (Nothing is sent in a request: the look that is arranged after
        // it sends what the account's devices now may have.)
        done(request)
    }

    // ---- the operator's doors ----------------------------------------------

    fn limits_json(limits: &Limits) -> serde_json::Value {
        serde_json::Value::Object(
            limits
                .named()
                .iter()
                .map(|(name, value)| (name.to_string(), json!(value)))
                .collect(),
        )
    }

    #[derive(serde::Deserialize)]
    struct SetConfig {
        on: Option<bool>,
        contact: Option<String>,
        services: Option<Vec<String>>,
        limits: Option<serde_json::Map<String, serde_json::Value>>,
    }

    fn serve_config(request: &HttpRequest) -> Option<HttpReply> {
        if request.method == "POST" {
            let Ok(set) = serde_json::from_slice::<SetConfig>(&request.body) else {
                return bad(request, "on, contact, services, limits");
            };
            let mut next = config();
            if let Some(on) = set.on {
                next.off = !on;
            }
            if let Some(contact) = set.contact {
                if !contact.is_empty() && !wire::contact_allowed(&contact) {
                    return bad(request, "contact is a mailto: or an https: address");
                }
                next.contact = contact;
            }
            if let Some(services) = set.services {
                let plain = |host: &String| {
                    wire::Endpoint::parse(&format!("https://{host}/"))
                        .is_some_and(|e| e.host == *host && e.port.is_none())
                };
                if services.len() > 32 || !services.iter().all(plain) {
                    return bad(request, "services are host names, 32 at most");
                }
                next.services = services;
            }
            for (name, value) in set.limits.unwrap_or_default() {
                let value = value.as_u64().and_then(|value| u32::try_from(value).ok());
                if !value.is_some_and(|value| next.limits.set(&name, value)) {
                    return bad(
                        request,
                        &format!("{name} is not a limit, or not a number it can be"),
                    );
                }
            }
            subjective_tx! {
                ConfigTable::new().put(&next).unwrap();
                set_outlet();
            }
        } else if request.method != "GET" {
            return refused(request, 405, "bad", "GET or POST /config");
        }
        let config = config();
        let key = wire::vault::key(&mut Node);
        let blocked: Vec<String> = AppRuleTable::read()
            .get_index_pk()
            .iter()
            .filter(|rule| rule.blocked)
            .take(1000)
            .map(|rule| rule.app.to_string())
            .collect();
        let state = StateTable::read()
            .get_index_pk()
            .get(&())
            .unwrap_or_default();
        reply(
            request,
            200,
            json!({
                "on": !config.off,
                "locked": key.is_err(),
                "key": key.ok().map(|(_, key)| wire::b64::encode(&key)),
                "contact": config.contact,
                "services": services_of(&config),
                "limits": limits_json(&config.limits),
                "blocked": blocked,
                "devices": state.devices,
            }),
        )
    }

    #[derive(serde::Deserialize)]
    struct SetAppRule {
        app: String,
        blocked: bool,
    }

    fn serve_apps(request: &HttpRequest) -> Option<HttpReply> {
        if request.method == "POST" {
            let Ok(set) = serde_json::from_slice::<SetAppRule>(&request.body) else {
                return bad(request, "app and blocked");
            };
            let Ok(app) = set.app.parse::<AccountNumber>() else {
                return bad(request, "app is not an account's name");
            };
            subjective_tx! {
                let rules = AppRuleTable::new();
                if set.blocked {
                    rules.put(&AppRule { app, blocked: true }).unwrap();
                    // What waited of it waits no longer.
                    let notices = NoticeTable::new();
                    let all: Vec<Notice> = notices.get_index_pk().iter().filter(|n| n.app == app).take(4096).collect();
                    for notice in all {
                        notices.erase(&notice.pk());
                    }
                } else {
                    rules.erase(&app);
                }
            }
            return done(request);
        }
        // Who answers for an app, and whether it is blocked.
        let asked = request.target.to_string();
        let app = asked
            .split_once("?app=")
            .and_then(|(_, app)| app.parse::<AccountNumber>().ok());
        let Some(app) = app else {
            return bad(request, "GET /apps?app=<name>");
        };
        let now = now_ms();
        let reader = chain_booted().then(|| reader_of(app)).flatten();
        reply(
            request,
            200,
            json!({
                "app": app.to_string(),
                "blocked": blocked(app),
                "reader": reader.map(|server| server.to_string()),
                // Whether that server words notices at all (its schema
                // declares `noticeFor`), AS IT WAS LOOKED UP: null where
                // it was not, within the hour, for the server the app
                // names now (a reading reads no schema); whether it is
                // asked how the app's events read now; and what the
                // app's answers, and all apps', have of the node's time
                // this hour.
                "words": reader.and_then(|server| match looked_up(&asking_of(app), server, now) {
                    Lookup::Says(words) => Some(words),
                    _ => None,
                }),
                "asked": asked_of(app).is_some(),
                "usedMs": asking_of(app).used().at(now_ms()).used_us / 1000,
                "allUsedMs": asking_of(ALL_APPS).used().at(now_ms()).used_us / 1000,
            }),
        )
    }

    fn figures_json(figures: &Figures) -> serde_json::Value {
        json!({
            "day": figures.day,
            "blocks": figures.blocks, "events": figures.events,
            "stale": figures.stale, "blocked": figures.blocked,
            "kept": figures.kept, "had": figures.had, "full": figures.full,
            "wakes": figures.wakes, "delivered": figures.delivered,
            "refused": figures.refused, "failed": figures.failed, "gone": figures.gone,
            "given": figures.given, "counted": figures.counted, "opened": figures.opened,
            "locked": figures.locked, "denied": figures.denied,
            "asked": figures.asked, "askDied": figures.ask_died,
            "same": figures.same,
            "schemaReads": figures.schema_reads,
            "notLeft": figures.not_left,
        })
    }

    fn serve_figures(request: &HttpRequest) -> Option<HttpReply> {
        let days: Vec<serde_json::Value> = FiguresTable::read()
            .get_index_pk()
            .iter()
            .map(|figures| figures_json(&figures))
            .collect();
        let services: Vec<serde_json::Value> = ServiceTable::read()
            .get_index_pk()
            .iter()
            .take(64)
            .map(|service| {
                json!({
                    "service": service.name,
                    "minute": service.minute.n,
                    "refusedUntil": service.refused_until,
                    "refusals": service.refusals,
                    "takenUnder": service.taken_under,
                })
            })
            .collect();
        reply(request, 200, json!({ "days": days, "services": services }))
    }

    /// What each app used for one account: the log of usage.
    fn serve_usage(request: &HttpRequest) -> Option<HttpReply> {
        let asked = request.target.to_string();
        let account = asked
            .split_once("?account=")
            .and_then(|(_, account)| account.parse::<AccountNumber>().ok());
        let Some(account) = account else {
            return bad(request, "GET /usage?account=<name>");
        };
        let apps: Vec<serde_json::Value> = StandingTable::read()
            .get_index_pk()
            .range((account, AccountNumber::new(0))..=(account, AccountNumber::new(u64::MAX)))
            .map(|row| {
                json!({
                    "app": row.app.to_string(),
                    "sent": row.sent, "given": row.given, "opened": row.opened,
                    "unopened": row.unopened, "held": row.held,
                    "hour": row.hour.n, "day": row.day.n,
                })
            })
            .collect();
        reply(
            request,
            200,
            json!({ "account": account.to_string(), "devices": devices_of(account).len(), "apps": apps }),
        )
    }

    #[derive(serde::Deserialize)]
    struct SetTest {
        status: Option<u16>,
        #[serde(rename = "retryAfter")]
        retry_after: Option<u32>,
        #[serde(rename = "skewMs")]
        skew_ms: Option<u64>,
        closed: Option<String>,
        /// False: the devices are not looked at after.
        look: Option<bool>,
        /// The `Retry-After` the push service says, as it writes it.
        #[serde(rename = "retryAfterText")]
        retry_text: Option<String>,
        /// The count that is kept of the looks, set to this whatever
        /// the rows are: as after two calls at once that arranged the
        /// same look.
        #[serde(rename = "looksCounted")]
        looks_counted: Option<u64>,
        /// A wake-up on its way to a device, on this socket: as after a
        /// send whose socket opened. (A simulated node opens none.)
        sending: Option<PlantSending>,
    }

    #[derive(serde::Deserialize)]
    struct PlantSending {
        socket: i32,
        device: String,
    }

    /// ONLY ON A TEST NODE: what its wake-ups are answered with instead
    /// of being sent, how far ahead its clock runs, the host no socket
    /// opens to, and what it did not send. A POST looks at the devices
    /// after, as the timer's calls do (as many as are arranged for the
    /// devices due at one time), unless it says `"look": false` (where
    /// a look would end in a wake-up that cannot leave).
    fn serve_test(request: &HttpRequest) -> Option<HttpReply> {
        if !test_node() {
            return refused(request, 404, "bad", "not a test node");
        }
        if request.method == "POST" {
            let Ok(set) = serde_json::from_slice::<SetTest>(&request.body) else {
                return bad(request, "status, retryAfter, skewMs");
            };
            // (The key a wake-up the test writes down as on its way was
            // signed with: the node's now.)
            let epoch = match set.sending.is_some() {
                true => wire::vault::key(&mut Node).map_or(0, |key| key.0),
                false => 0,
            };
            subjective_tx! {
                let table = TestTable::new();
                let mut row = table.get_index_pk().get(&()).unwrap_or_default();
                if let Some(status) = set.status {
                    row.status = status;
                }
                if let Some(retry_after) = set.retry_after {
                    row.retry_after = retry_after;
                }
                if let Some(skew_ms) = set.skew_ms {
                    row.skew_ms = skew_ms;
                }
                if let Some(closed) = &set.closed {
                    row.closed = closed.clone();
                }
                if let Some(retry_text) = &set.retry_text {
                    row.retry_text = retry_text.clone();
                }
                table.put(&row).unwrap();
                if let Some(n) = set.looks_counted {
                    let looks = LooksTable::new();
                    let mut row = looks.get_index_pk().get(&()).unwrap_or_default();
                    row.n = n;
                    looks.put(&row).unwrap();
                }
                if let Some(device) = set.sending.as_ref().and_then(|plant| {
                    Some((plant.socket, wire::device_of_text(&plant.device)?))
                }) {
                    SendingTable::new().put(&Sending { socket: device.0, device: device.1, epoch }).unwrap();
                }
            }
            // (As many looks as are arranged for the devices that are
            // due at one time: a simulated node fires no timer.)
            if set.look != Some(false) {
                let now = now_ms();
                for _ in 0..DUE_LOOKS {
                    tick(now);
                }
            }
        }
        let sent: Vec<serde_json::Value> = SentTable::read()
            .get_index_pk()
            .iter()
            .map(|sent| {
                json!({
                    "device": wire::device_text(sent.device),
                    "host": sent.host, "target": sent.target, "secure": sent.secure,
                    "authorization": sent.authorization, "ttl": sent.ttl, "urgency": sent.urgency,
                })
            })
            .collect();
        let notices: Vec<serde_json::Value> = NoticeTable::read()
            .get_index_pk()
            .iter()
            .take(1024)
            .map(|notice| {
                json!({
                    "device": wire::device_text(notice.device),
                    "id": notice.id, "app": notice.app.to_string(),
                    "due": notice.due, "now": notice.now, "woken": notice.woken,
                    "askBy": notice.ask_by,
                })
            })
            .collect();
        let looks: Vec<serde_json::Value> = DeviceTable::read()
            .get_index_pk()
            .iter()
            .take(1024)
            .map(|device| {
                json!({
                    "device": wire::device_text(device.id),
                    "look": device.look, "tokens": device.bucket.tokens, "failed": device.failed,
                    "sending": device.sending, "hold": device.hold,
                    "unanswered": device.unanswered, "never": device.never == NEVER_TOOK,
                    "takenUnder": device.taken_under, "tried": device.tried,
                })
            })
            .collect();
        let outlet: Option<MarkedOutletRow> = kv_get(
            &KvHandle::open_direct(DbId::NativeSubjective, &[], KvMode::Read),
            &marked_outlet_key(),
        )
        .ok()
        .flatten();
        let looks_row = LooksTable::read()
            .get_index_pk()
            .get(&())
            .unwrap_or_default();
        reply(
            request,
            200,
            json!({
                "now": now_ms(),
                "sent": sent,
                "notices": notices,
                "devices": looks,
                // The looks that are arranged: when each is for.
                "looks": LookTable::read().get_index_pk().iter().take(1024).map(|look| look.at).collect::<Vec<u64>>(),
                // How many the service counts, and how often arranging
                // one was gone through.
                "looksCounted": looks_row.n,
                "arranging": looks_row.calls,
                // The wake-ups whose answers are awaited, by socket.
                "sendings": SendingTable::read().get_index_pk().iter().take(1024).count(),
                // What is kept for an account of its addresses that
                // never took a wake-up.
                "unproven": UnprovenTable::read().get_index_pk().iter().take(1024).map(|row| json!({
                    "account": row.account.to_string(), "failed": row.failed,
                    "at": row.at, "hold": row.hold, "trying": row.trying,
                })).collect::<Vec<_>>(),
                "outlet": outlet.map(|row| row.on),
            }),
        )
    }

    // ---- what the node calls -----------------------------------------------

    /// THE MARKED EVENTS OF A BLOCK THAT IS FINAL, from the node and from
    /// nobody else: a notice is kept for each device of each reader that
    /// has the event's app on.
    #[action]
    fn marked(block: MarkedBlock) {
        if get_sender() != AccountNumber::new(0) {
            abort_message("Only the node hands marked events to x-notify");
        }
        own_limit();
        let now = now_ms();
        right_dead_call(now);
        let config = config();
        let limits = &config.limits;
        let events = block.events.len() as u64;
        let at = u64::try_from(block.time / 1000).unwrap_or(0);
        // The apps of this block whose servers are to be asked, and how
        // many notices wait for that.
        let mut asking_apps: Vec<AccountNumber> = Vec::new();
        let mut asking_notices = 0usize;
        let mut times: Vec<u64> = Vec::new();
        // Whether each app of this block is asked: decided once a block.
        let mut decided: Vec<(AccountNumber, bool)> = Vec::new();
        if config.off {
            // (The row that asked for this is taken away.)
            subjective_tx! { set_outlet(); }
            return;
        }
        if now.saturating_sub(at) > u64::from(limits.stale_s) * 1000 {
            subjective_tx! {
                figures(now, |figures| {
                    figures.blocks += 1;
                    figures.events += events;
                    figures.stale += events;
                });
            }
            return;
        }
        subjective_tx! {
            figures(now, |figures| {
                figures.blocks += 1;
                figures.events += events;
            });
        }
        for event in &block.events {
            let app = event.service;
            let Some(step) = ui_event_soon(event.r#type) else {
                continue;
            };
            if blocked(app) {
                subjective_tx! { figures(now, |figures| figures.blocked += 1); }
                continue;
            }
            let id = wire::id_text(&wire::notice_id(&wire::NoticeKey {
                block: block.block,
                service: app.value,
                r#type: event.r#type,
                data: event.data.clone(),
            }));
            let mut readers = event.readers.clone();
            readers.sort_by_key(|reader| reader.value);
            readers.dedup();
            // AN EVENT NOBODY HERE IS TOLD ASKS NOTHING OF ANYBODY: no
            // server is looked up for it and nothing is kept of its app.
            let told = {
                let slots = SlotTable::read();
                readers.iter().any(|reader| {
                    devices_of(*reader).iter().any(|device| {
                        slots
                            .get_index_pk()
                            .get(&(device.id, app))
                            .is_some_and(|slot| slot.on)
                    })
                })
            };
            if !told {
                continue;
            }
            // Whether the app's server is asked how it reads: FROM THE
            // APP'S ROW, NO SCHEMA IS READ IN A HAND-OVER (`asked_of`).
            // (Not for more data than is kept for it to read back.)
            let asked = match decided.iter().find(|(of, _)| *of == app) {
                Some((_, asked)) => *asked,
                None => {
                    let asked = asked_of(app).is_some();
                    decided.push((app, asked));
                    asked
                }
            };
            let ask_by = match event.data.len() <= wire::DATA_MAX && asked {
                true => now + u64::from(limits.ask_s) * 1000,
                false => 0,
            };
            for reader in readers {
                let mut asked_here = 0usize;
                subjective_tx! {
                    let devices = DeviceTable::new();
                    let notices = NoticeTable::new();
                    let haves = HaveTable::new();
                    let slots = SlotTable::read();
                    let mut kept = 0u64;
                    let mut had = 0u64;
                    let mut full = 0u64;
                    let mut same = 0u64;
                    let mut claimed = false;
                    let mut asking = 0usize;
                    for mut device in devices_of(reader) {
                        let Some(slot) = slots.get_index_pk().get(&(device.id, app)).filter(|slot| slot.on) else {
                            continue;
                        };
                        // The device showed it already, from its socket.
                        if let Some(have) = haves.get_index_pk().get(&(device.id, id.clone())) {
                            haves.erase(&have.pk());
                            had += 1;
                            continue;
                        }
                        // (A notice's id is its block, app, type and data:
                        // a second event with all of that the same is the
                        // same notice. It is counted, not kept twice.)
                        if notices.get_index_by_id().get(&(device.id, id.clone())).is_some() {
                            same += 1;
                            continue;
                        }
                        let waiting = notices_of(device.id);
                        if waiting.len() >= limits.pending as usize {
                            full += 1;
                            continue;
                        }
                        // A NOTICE THAT WILL ONLY COUNT IS NOT ASKED ABOUT:
                        // nobody is told its words. (With what the device
                        // shows of the app one by one and what waits for
                        // it, this one is over what is shown one by one.)
                        let of_app = waiting.iter().filter(|notice| notice.app == app).count();
                        let counts = slot.shown as usize + of_app >= limits.one_by_one as usize;
                        let ask_by = if counts { 0 } else { ask_by };
                        // "Now" is the app's to claim a few times an hour
                        // for an account; past that it waits as the rest.
                        let mut row = standing(reader, app);
                        let mut now_claimed = step == UI_EVENT_SOON_NOW;
                        let mut seconds = UI_EVENT_SOON_SECONDS[usize::from(step)];
                        if now_claimed && !claimed {
                            let hour = now / wire::HOUR_MS;
                            let day = now / wire::DAY_MS;
                            if row.now_hour.count(hour) >= limits.now_hour
                                || row.now_day.count(day) >= limits.now_day
                            {
                                now_claimed = false;
                                seconds = limits.now_demoted_s;
                            } else {
                                row.now_hour.bump(hour);
                                row.now_day.bump(day);
                                StandingTable::new().put(&row).unwrap();
                                claimed = true;
                            }
                        }
                        let mut due = wire::due(now, seconds);
                        // An app that counts changes its number at most so often.
                        if slot.shown >= limits.one_by_one && due != u64::MAX {
                            due = due.max(slot.count_at + u64::from(limits.count_every_s) * 1000);
                        }
                        let seq = state(|state| state.seq += 1).seq;
                        notices.put(&Notice {
                            device: device.id,
                            seq,
                            id: id.clone(),
                            app,
                            kind: event.r#type,
                            data: if ask_by != 0 { event.data.clone() } else { Vec::new() },
                            block: block.block,
                            at,
                            due,
                            now: now_claimed,
                            woken: false,
                            words: None,
                            ask_by,
                        }).unwrap();
                        asking += usize::from(ask_by != 0);
                        // (When it must have gone by: a look is arranged
                        // for then, below.)
                        let by = due.max(ask_by);
                        if due != u64::MAX && by > now && !times.contains(&by) && times.len() < LOOKS_AT_ONCE {
                            times.push(by);
                        }
                        device.look = device.look.min(now);
                        devices.put(&device).unwrap();
                        kept += 1;
                    }
                    if kept + had + full + same > 0 {
                        figures(now, |figures| {
                            figures.kept += kept;
                            figures.had += had;
                            figures.full += full;
                            figures.same += same;
                        });
                    }
                    asked_here = asked_here.max(asking);
                }
                asking_notices += asked_here;
                if asked_here > 0 && !asking_apps.contains(&app) {
                    asking_apps.push(app);
                }
            }
        }
        if !asking_apps.is_empty() {
            arm_ask(asking_apps.len() + asking_notices / ASK_AT_ONCE);
        }
        // NOTHING IS SENT HERE: the devices this block has something for
        // are due, and the looks are arranged that send. The looks this
        // block's notices need: when each must have gone by (a device
        // that waits for an app's words is looked at when they are
        // there, and that look cannot arrange this one), and now, for
        // every device that is to be looked at.
        for at in times {
            arrange_after(now, at, limits);
        }
        arrange_looks(now, LOOKS_AT_ONCE);
        arranging_done();
    }

    /// Arranges the timer's calls that ask apps how what waits reads:
    /// `calls` of them (at most `ASK_CALLS_MOST`) and the one that
    /// closes, one after the other from now. NOT IN A TIMER'S CALL.
    fn arm_ask(calls: usize) {
        let now = clock(1) / 1000;
        for call in 0..=calls.min(ASK_CALLS_MOST) as u64 {
            let at = now.saturating_add(call * ASK_STEP_US);
            let at = i64::try_from(at).unwrap_or(i64::MAX);
            let _: u64 = ask(
                X_TIMER,
                method!("runAt"),
                psio::to_pssz(&(MonotonicTimePointUSec::from_ticks(at), method!("onAsk"))),
            );
        }
    }

    /// What an app's server said, as a notice may have it: a title, at
    /// most so many characters of each line, and a path that stays in
    /// the app. A LINE WITH A CONTROL CHARACTER IN WHAT WOULD BE SHOWN OF
    /// IT IS NO WORDS: the notice names the app. (The title is wholly
    /// the app's: whose notice it is, the dock says itself, from the
    /// notice's `app`. Characters that are written as nothing or turn
    /// the text around them are for the dock's plain-text rule, where a
    /// line is shown.)
    fn words_of(said: Option<crate::NoticeText>) -> Option<Words> {
        let said = said.filter(|said| !said.title.is_empty())?;
        let title = wire::cut(&said.title, wire::LINE_MAX);
        let text = wire::cut(&said.text, wire::LINE_MAX);
        if !wire::line_allowed(&title) || !wire::line_allowed(&text) {
            return None;
        }
        Some(Words {
            title,
            text,
            path: Some(said.path)
                .filter(|path| wire::path_allowed(path))
                .unwrap_or_default(),
        })
    }

    /// AN APP IS ASKED HOW WHAT WAITS READS, by the timer and in no
    /// request of a device or call of the node: A SERVER WHOSE CODE DIES
    /// ENDS THIS CALL AND NOTHING ELSE. ONE APP A CALL: of the apps whose
    /// notices wait for words and that can be asked, THE ONE ASKED
    /// LONGEST AGO (so an app that is slow, or has many notices, is not
    /// asked call after call before another is asked once). An app
    /// whose code dies ends the call that asked it and keeps no other
    /// app's words back: the next call asks the next app. Its row says
    /// that it died before it is asked, so no later call asks it; what
    /// waited for its words is told without them.
    ///
    /// THE SERVER'S SCHEMA IS READ HERE AND NOWHERE ELSE, where the
    /// app's row does not say whether the server words notices
    /// (`server_words`): after the question is written down as open and
    /// under the app's limit, as the server's own code is run.
    #[action]
    fn onAsk(_id: u64) {
        if get_sender() != X_TIMER {
            abort_message("Wrong sender");
        }
        own_limit();
        let now = now_ms();
        right_dead_call(now);
        // THE NOTICES THAT CAN STILL BE ASKED ABOUT, the oldest first. A
        // notice whose time to be asked about is up is asked about no
        // more (its device is woken with what there is, `consider`): it
        // is not among them, so no app's old notices fill a call.
        let waiting: Vec<Notice> = NoticeTable::read()
            .get_index_by_ask()
            .range((now.saturating_add(1), 0u64, 0u64)..)
            .take(ASK_AT_ONCE)
            .collect();
        if waiting.is_empty() {
            return;
        }
        // Takes an answer in: every notice of that event for that account
        // has its words, waits for nobody, and its device is looked at.
        let answered = |account: AccountNumber, id: &str, words: Option<Words>| {
            subjective_tx! {
                let notices = NoticeTable::new();
                let devices = DeviceTable::new();
                for mut device in devices_of(account) {
                    let Some(mut notice) = notices.get_index_by_id().get(&(device.id, id.to_string())) else {
                        continue;
                    };
                    notice.words = words.clone();
                    notice.ask_by = 0;
                    notice.data = Vec::new();
                    notices.put(&notice).unwrap();
                    device.look = device.look.min(now);
                    devices.put(&device).unwrap();
                }
            }
        };
        // The apps of what waits, each once: those nobody can be asked
        // for any more (what waits for their words waits no longer), and
        // of the others the one that was asked longest ago, with its
        // server (the first of them where several were asked at the same
        // time, or never). The rest are the next calls'.
        let mut apps: Vec<(AccountNumber, Option<AccountNumber>)> = Vec::new();
        for notice in &waiting {
            if !apps.iter().any(|(app, _)| *app == notice.app) {
                apps.push((notice.app, asked_of(notice.app)));
            }
        }
        let chosen: Option<(AccountNumber, AccountNumber)> = apps
            .iter()
            .filter_map(|(app, server)| server.map(|server| (*app, server)))
            .min_by_key(|(app, _)| asking_of(*app).asked);
        // Each question once: an event reads one way for an account,
        // whichever of its devices a notice is for.
        let mut questions: Vec<(AccountNumber, String, u64, Vec<u8>)> = Vec::new();
        for notice in &waiting {
            let nobody = apps
                .iter()
                .any(|(app, server)| *app == notice.app && server.is_none());
            let mine = chosen.is_some_and(|(app, _)| app == notice.app);
            if !nobody && !mine {
                continue;
            }
            let Some(device) = DeviceTable::read().get_index_pk().get(&notice.device) else {
                continue;
            };
            if nobody {
                answered(device.account, &notice.id, None);
            } else if !questions
                .iter()
                .any(|(account, id, ..)| (*account, id) == (device.account, &notice.id))
            {
                questions.push((
                    device.account,
                    notice.id.clone(),
                    notice.kind,
                    notice.data.clone(),
                ));
            }
        }
        if let Some((app, server)) = chosen {
            // THE NODE BOUNDS A TIMER'S CALL BY NOTHING, so this call
            // bounds itself before it runs code that is not the node's:
            // the app's server has `ask_ms` of the node's time from
            // where it is first asked. (The node's limit and its clock
            // of what a call has used are one count, from the call's
            // start.) A server that is still running then ends this
            // call, as one whose code dies does.
            let limits = config().limits;
            let used_us = || clock(CLOCK_USED) / 1000;
            let limit_at = |us: u64| {
                let us = i64::try_from(us).unwrap_or(i64::MAX).min(i64::MAX / 1000);
                psibase::native::set_max_cpu_time(MicroSeconds::from_ticks(us));
            };
            let share = u64::from(limits.ask_ms) * 1000;
            // Whether the server's schema is read first: the app's row
            // does not say whether it words notices.
            let read = !matches!(looked_up(&asking_of(app), server, now), Lookup::Says(_));
            // THE TIME IS COUNTED BEFORE IT IS USED, as of a server that
            // takes all it has and never comes back (which ends this
            // call here), for the app and for all apps, and the question
            // is written down as open; both are righted when the answers
            // are back, and by the next call if they never are
            // (`right_dead_call`). The read of a schema is counted
            // before it is made, too.
            subjective_tx! {
                let table = ReaderTable::new();
                for (of, died) in [(app, now), (ALL_APPS, 0)] {
                    let mut row = table.get_index_pk().get(&of).unwrap_or_default();
                    let used = row.used().at(now).with(share);
                    row.app = of;
                    row.died = died;
                    row.asked = now;
                    row.hour = used.hour;
                    row.used_us = used.used_us;
                    table.put(&row).unwrap();
                }
                AskingTable::new().put(&Asking {
                    app,
                    since_us: clock(1) / 1000,
                    share_us: share,
                }).unwrap();
                figures(now, |figures| {
                    figures.asked += 1;
                    figures.schema_reads += u64::from(read);
                });
            }
            let before = used_us();
            limit_at(before.saturating_add(share));
            // (What the schema says is kept at once: if the server's
            // code then dies, it is not read again when the hour of
            // that is over.)
            let words = !read || {
                let words = server_words(server);
                subjective_tx! {
                    let table = ReaderTable::new();
                    let mut row = table.get_index_pk().get(&app).unwrap_or_default();
                    row.app = app;
                    row.server = server;
                    row.words = words;
                    row.checked = now;
                    table.put(&row).unwrap();
                }
                words
            };
            let mut said: Vec<Option<crate::NoticeText>> = Vec::new();
            if words {
                for (account, _, kind, data) in &questions {
                    said.push(ask(
                        server,
                        method!("noticeFor"),
                        psio::to_pssz(&(*account, *kind, data.clone())),
                    ));
                    // NO FURTHER QUESTION ONCE HALF ITS TIME IS USED: an
                    // app that answers is not ended for the number of
                    // its events. What is left waits for the next call.
                    if used_us().saturating_sub(before) >= share / 2 {
                        break;
                    }
                }
            }
            let took = used_us().saturating_sub(before).min(share);
            // THIS SERVICE'S OWN WORK AFTER IS NOT THE APP'S: a limit
            // once set can only be replaced, so it is replaced, as soon
            // as the answers are back, by this service's own; and only
            // then are the answers written. (A server that does not
            // word notices after all was asked nothing: what waited for
            // it waits no longer.)
            limit_at(used_us().saturating_add(OWN_WORK_US));
            match words {
                true => {
                    for ((account, id, ..), said) in questions.iter().zip(said) {
                        answered(*account, id, words_of(said));
                    }
                }
                false => {
                    for (account, id, ..) in &questions {
                        answered(*account, id, None);
                    }
                }
            }
            subjective_tx! {
                let table = ReaderTable::new();
                for of in [app, ALL_APPS] {
                    if let Some(mut row) = table.get_index_pk().get(&of) {
                        row.died = 0;
                        row.used_us = row.used().without(share - took).used_us;
                        table.put(&row).unwrap();
                    }
                }
                AskingTable::new().erase(&());
            }
        }
        tick(now);
    }

    /// A look that was arranged: its time has come.
    #[action]
    fn onTimer(id: u64) {
        if get_sender() != X_TIMER {
            abort_message("Wrong sender");
        }
        own_limit();
        let now = now_ms();
        right_dead_call(now);
        subjective_tx! {
            let table = LookTable::new();
            let over: Vec<Look> = table
                .get_index_pk()
                .iter()
                .take_while(|look| look.at <= now || look.id == id)
                .collect();
            count_looks(-(over.len() as i64));
            for look in over {
                table.erase(&look.at);
            }
            // WITH NO LOOK LEFT THE COUNT IS NONE, whatever it read: a
            // count that came to be wrong is righted here too, each
            // time the looks run out.
            if table.get_index_pk().iter().next().is_none() {
                let counts = LooksTable::new();
                if let Some(mut row) = counts.get_index_pk().get(&()).filter(|row| row.n != 0) {
                    row.n = 0;
                    counts.put(&row).unwrap();
                }
            }
        }
        tick(now);
    }

    fn answered(socket: i32, status: u16, retry_after: Option<String>) {
        let now = now_ms();
        let config = config();
        subjective_tx! {
            let table = SendingTable::new();
            if let Some(sending) = table.get_index_pk().get(&socket) {
                table.erase(&socket);
                settle(sending.device, status, retry_after.as_deref(), sending.epoch, now, &config);
            }
        }
        // (A push service's answer is not a timer's call.)
        arrange_looks(now, LOOKS_A_REQUEST);
        arranging_done();
    }

    /// A push service answered a wake-up.
    #[action]
    fn onPush(socket: i32, reply: HttpReply) {
        if get_sender() != X_HTTP {
            abort_message("Wrong sender");
        }
        let retry_after = reply
            .headers
            .iter()
            .find(|header| header.matches("retry-after"))
            .and_then(|header| header.value.to_str().ok())
            .map(|value| value.to_string());
        answered(socket, reply.status, retry_after);
    }

    /// A wake-up got no answer.
    #[action]
    fn onFail(socket: i32, reply: Option<HttpReply>) {
        if get_sender() != X_HTTP {
            abort_message("Wrong sender");
        }
        answered(socket, reply.map_or(0, |reply| reply.status), None);
    }

    #[action]
    fn serveSys(request: HttpRequest, socket: Option<i32>) -> Option<HttpReply> {
        if get_sender() != X_HTTP {
            abort_message("Wrong sender");
        }
        let reading = request.method == "GET";
        let mut somebody = false;
        let reply = serve(request, socket, &mut somebody);
        // (A request is not a timer's call: what is to be looked at, and
        // has no look arranged, has one now.) ONLY AFTER A REQUEST THAT
        // PASSED A DOOR'S CHECK AND IS NOT A READING: one that proved
        // the operator, a person or a device, and is not a GET. The key,
        // a page's question whether it may ask and every refusal arrange
        // nothing: nobody buys a timer of the node's by asking. And a
        // reading arranges nothing, whoever reads: what the operator, a
        // person or a test looks at is as it was after the look.
        if somebody && !reading {
            arrange_looks(now_ms(), LOOKS_A_REQUEST);
            arranging_done();
        }
        reply
    }

    /// `somebody` is set where the request proved who asks.
    fn serve(request: HttpRequest, socket: Option<i32>, somebody: &mut bool) -> Option<HttpReply> {
        let path = request.path().to_string();
        let operator = OPERATOR.contains(&path.as_str());
        // WHOSE PAGE ASKS, before anything is answered: an app's page is
        // refused whatever token or secret it sends.
        let page = wire::caller(request.get_header("origin"), &root_of(&request));
        if request.method == "OPTIONS" {
            // (A page's question whether it may ask. Of the operator's
            // doors, and of a door that is not for it: no.)
            if operator || !page_may(page, &path) {
                return Some(HttpReply {
                    status: 403,
                    contentType: String::new(),
                    body: Vec::new().into(),
                    headers: Vec::new(),
                });
            }
            return Some(HttpReply {
                status: 200,
                contentType: String::new(),
                body: Vec::new().into(),
                headers: headers(&request),
            });
        }
        if operator {
            if let Some(no) = not_the_operator(&request, socket) {
                return Some(no);
            }
            *somebody = true;
            return match path.as_str() {
                "/config" => serve_config(&request),
                "/apps" => serve_apps(&request),
                "/figures" => serve_figures(&request),
                "/usage" => serve_usage(&request),
                _ => serve_test(&request),
            };
        }
        if !page_may(page, &path) {
            return not_this_page();
        }
        let post = request.method == "POST";
        let json_body = request
            .contentType
            .to_ascii_lowercase()
            .starts_with("application/json");
        if post && !json_body {
            return refused(&request, 415, "bad", "post application/json");
        }
        // The device itself (`Authorization: Device`), where a path has a
        // door of the device's and one of the person's.
        let itself = request
            .get_header("authorization")
            .is_some_and(|header| header.starts_with("Device "));
        match (request.method.as_str(), path.as_str()) {
            ("GET", "/key") => return serve_key(&request),
            // A DEVICE'S DOORS: the device itself, by its secret in
            // `Authorization: Device`. No person is asked for, and a
            // secret beside a person's session (`X-Device`) opens none
            // of them.
            ("POST", "/pending") | ("POST", "/opened") | ("POST", "/have") => {
                let device = match itself {
                    true => device_of(&request),
                    false => Proof::None,
                };
                let device = match device {
                    Proof::Device(device) => device,
                    Proof::Gone => {
                        return refused(&request, 410, "gone", "this node does not know the device")
                    }
                    _ => return refused(&request, 401, "unknown", "a device's id and secret"),
                };
                *somebody = true;
                let now = now_ms();
                return match path.as_str() {
                    "/pending" => serve_pending(&request, &device, now),
                    "/opened" => serve_opened(&request, &device, now),
                    _ => serve_have(&request, &device, now),
                };
            }
            // A DOOR THAT GIVES AND FORGETS, OR CHANGES ANYTHING, IS NOT
            // OPENED BY A REQUEST A PAGE CAN HAVE A BROWSER MAKE BY
            // ITSELF: a device's doors are POST, with the secret in a
            // header.
            (_, "/pending") | (_, "/opened") | (_, "/have") => {
                return refused(
                    &request,
                    405,
                    "bad",
                    "POST, with the device's proof in a header",
                )
            }
            _ => {}
        }
        // A device removes itself with its secret alone, from Home: for a
        // sign-out, when the session is gone already. The person removes
        // one from the host page.
        if let ("DELETE", Some(id)) = (request.method.as_str(), path.strip_prefix("/devices/")) {
            let own = if itself {
                if page == wire::Caller::Supervisor {
                    return not_this_page();
                }
                match device_of(&request) {
                    Proof::Device(device) if wire::device_text(device.id) == id => Some(*device),
                    Proof::Gone => {
                        return refused(
                            &request,
                            410,
                            "gone",
                            "this node does not know the device",
                        );
                    }
                    _ => None,
                }
            } else {
                if page == wire::Caller::Home {
                    return not_this_page();
                }
                person(&request).and_then(|account| own_device(account, id))
            };
            let Some(device) = own else {
                return refused(
                    &request,
                    401,
                    "unknown",
                    "the device itself, or the person it is of",
                );
            };
            *somebody = true;
            let now = now_ms();
            let config = config();
            subjective_tx! {
                if let Some(row) = DeviceTable::read().get_index_pk().get(&device.id) {
                    remove_device(&row, now, &config);
                }
            }
            return done(&request);
        }
        // (What is left of a path that has a door of each is the
        // person's: `/devices/<id>` asked with anything but DELETE.)
        if page == wire::Caller::Home {
            return not_this_page();
        }
        // The rest are the person's.
        let Some(account) = person(&request) else {
            return refused(
                &request,
                401,
                "unknown",
                "sign in: the session's token in Authorization",
            );
        };
        *somebody = true;
        let now = now_ms();
        match (request.method.as_str(), path.as_str()) {
            ("POST", "/devices") => serve_register(&request, account, now),
            ("GET", "/devices") => {
                let here = match device_of(&request) {
                    Proof::Device(device) => Some(device.id),
                    _ => None,
                };
                let devices: Vec<serde_json::Value> = devices_of(account)
                    .iter()
                    .map(|device| device_json(device, here))
                    .collect();
                reply(&request, 200, json!({ "devices": devices }))
            }
            ("POST", rest) => {
                let parts: Vec<&str> = rest.split('/').collect();
                let (id, door) = match parts.as_slice() {
                    ["", "devices", id, door] => (*id, *door),
                    _ => return refused(&request, 404, "bad", "no such door"),
                };
                let Some(device) = own_device(account, id) else {
                    return refused(&request, 404, "bad", "not a device of this account");
                };
                match door {
                    "apps" => serve_app(&request, &device),
                    "name" => serve_name(&request, &device),
                    _ => refused(&request, 404, "bad", "no such door"),
                }
            }
            _ => refused(&request, 404, "bad", "no such door"),
        }
    }
}
