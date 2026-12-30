use psinode::options::{self, Environment, Outcome};
use psinode::run::{run, NodeHandle, Running, Subsystem};
use psinode::settings::Settings;
use psinode::startup::prepare;
use psinode_native::socket::{CloseCode, ConnectionBase, ReadHandler, WriteHandler};
use psinode_net::{decode_native, Message};
use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;
use tokio::sync::oneshot;

#[derive(Debug, PartialEq)]
enum Event {
    ReadAgain,
    Closed(CloseCode),
    Stopped,
}

struct Peer {
    events: mpsc::Sender<Event>,
    init: RefCell<Option<Vec<u8>>>,
    ready: RefCell<Option<oneshot::Sender<()>>>,
    pending: RefCell<Option<ReadHandler>>,
}

impl ConnectionBase for Peer {
    fn async_write(&self, frame: Vec<u8>, done: Option<WriteHandler>) {
        if matches!(decode_native(&frame), Ok(Some(Message::Init(_)))) {
            self.init.replace(Some(frame));
        }
        if let Some(done) = done {
            done(true);
        }
    }

    fn async_read(&self, callback: ReadHandler) {
        if let Some(init) = self.init.take() {
            tokio::task::spawn_local(async move { callback(Some(init)) });
        } else {
            self.pending.replace(Some(callback));
            self.events.send(Event::ReadAgain).unwrap();
            let _ = self.ready.take().unwrap().send(());
        }
    }

    fn close(&self, code: CloseCode) {
        self.pending.take();
        self.events.send(Event::Closed(code)).unwrap();
    }
}

struct Adapter(mpsc::Sender<Event>);

impl Subsystem for Adapter {
    fn name(&self) -> &'static str {
        "memory-peer"
    }

    fn start(self: Box<Self>, handle: NodeHandle) -> Result<Box<dyn Running>, String> {
        let events = self.0.clone();
        tokio::spawn(async move {
            let (ready, read_again) = oneshot::channel();
            let queued = handle
                .call(move |node| {
                    node.add_peer(Rc::new(Peer {
                        events,
                        init: RefCell::default(),
                        ready: RefCell::new(Some(ready)),
                        pending: RefCell::default(),
                    }))
                })
                .await;
            if queued == Some(true) {
                let _ = tokio::time::timeout(Duration::from_secs(5), read_again).await;
            }
            if queued.is_some() {
                assert!(std::process::Command::new("kill")
                    .args(["-TERM", &std::process::id().to_string()])
                    .status()
                    .unwrap()
                    .success());
            }
        });
        Ok(self)
    }
}

impl Running for Adapter {
    fn stop(self: Box<Self>) -> Pin<Box<dyn Future<Output = ()> + Send>> {
        self.0.send(Event::Stopped).unwrap();
        Box::pin(async {})
    }
}

#[test]
fn a_subsystem_hands_a_peer_to_the_node_without_http() {
    let dir = tempfile::tempdir().unwrap();
    let env = Environment {
        current_dir: dir.path().to_owned(),
        prefix: dir.path().join("no-installation"),
        passphrase: None,
    };
    let args = ["db", "--insecure-test-mode"].map(String::from);
    let Outcome::Run(options) = options::parse(&args, &env) else {
        panic!("expected run options");
    };
    let startup = prepare(&options, &env.current_dir, None, None).unwrap();
    let settings = Settings::new(&options, &startup, None).unwrap();
    assert!(settings.peers.is_empty());
    let (events, received) = mpsc::channel();
    let code = run(
        &options,
        &startup,
        &settings,
        &dir.path().join("no-template"),
        vec![Box::new(Adapter(events))],
    );
    assert_eq!(code, Ok(0));
    assert_eq!(
        received.try_iter().collect::<Vec<_>>(),
        [
            Event::ReadAgain,
            Event::Closed(CloseCode::Shutdown),
            Event::Stopped
        ]
    );
}
