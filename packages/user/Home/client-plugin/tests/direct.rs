use home_client_plugin::__dispatcher as plugin;
use psibase_client_plugin::{
    envelope::{Envelope, ERROR, HOST, OK},
    rt::{self, testing as broker},
    store::{Store, Write},
};

#[derive(Default)]
struct Device {
    storage: Store,
    alerts: usize,
}

impl Device {
    fn login(&self, account: &str) {
        broker::reset();
        broker::login(plugin, account, "home", "c0ffee");
    }

    fn call(
        &mut self,
        sender: &str,
        origin: &str,
        method: &str,
        body: Vec<u8>,
    ) -> Result<Vec<u8>, String> {
        rt::deliver(
            Envelope {
                instance: rt::instance(),
                request: 929,
                from: sender.to_string(),
                origin: Some(origin.to_string()),
                method: method.to_string(),
                body,
                ..Envelope::default()
            },
            plugin,
        );
        let mut result = None;
        for _ in 0..10 {
            let requests = broker::sent();
            if requests.is_empty() {
                break;
            }
            for m in requests {
                if m.in_reply_to == Some(929) {
                    assert!(m.method == OK || m.method == ERROR);
                    result = Some(if m.method == OK {
                        Ok(m.body)
                    } else {
                        Err(String::from_utf8_lossy(&m.body).into_owned())
                    });
                } else if m.method == "installs_changed" {
                    assert_eq!(m.body, psio::to_pssz(&()));
                    self.alerts += 1;
                } else if m.request != 0 && m.in_reply_to.is_none() {
                    assert_eq!(m.to, HOST);
                    let bytes = match m.method.as_str() {
                        "table_get" => {
                            let (table, key): (String, Vec<u8>) = psio::from_pssz(&m.body).unwrap();
                            assert_eq!(table, "shared/v1/DirectInstalls");
                            psio::to_pssz(&self.storage.get(&table, &key))
                        }
                        "table_apply" => {
                            let (writes,): (Vec<Write>,) = psio::from_pssz(&m.body).unwrap();
                            assert_eq!(writes.len(), 1);
                            assert!(writes[0].check);
                            assert_eq!(writes[0].table, "shared/v1/DirectInstalls");
                            assert_eq!(writes[0].key, vec![0]);
                            psio::to_pssz(&self.storage.apply(&writes))
                        }
                        _ => panic!("unexpected host operation {}", m.method),
                    };
                    broker::reply(plugin, m.request, OK, bytes);
                }
            }
        }
        result.expect("answer")
    }

    fn read(&mut self, who: &str) -> Result<Vec<u8>, String> {
        self.call(
            "home/view",
            "home",
            "direct_installs",
            psio::to_pssz(&(who.to_string(),)),
        )
        .map(|bytes| psio::from_pssz(&bytes).unwrap())
    }

    fn put(&mut self, old: Vec<u8>, next: Vec<u8>) -> Result<bool, String> {
        self.call(
            "home/view",
            "home",
            "save_direct_installs",
            psio::to_pssz(&("alice".to_string(), old, next)),
        )
        .map(|bytes| psio::from_pssz(&bytes).unwrap())
    }
}

#[test]
fn sealed_settings_survive_reload_and_refuse_stale_writes() {
    let mut alice = Device::default();
    alice.login("alice");
    assert_eq!(alice.read("alice").unwrap(), Vec::<u8>::new());
    let sealed = vec![1, 2, 3, 4];
    assert!(alice.put(vec![], sealed.clone()).unwrap());
    alice.login("alice");
    assert_eq!(alice.read("alice").unwrap(), sealed);
    assert!(!alice.put(vec![], vec![5]).unwrap());
    assert!(alice.put(sealed, vec![8]).unwrap());
    assert_eq!(alice.read("alice").unwrap(), vec![8]);
    assert!(alice.put(vec![8], vec![]).is_err());
    assert!(alice.put(vec![8], vec![42; 8_193]).is_err());
}

#[test]
fn another_view_or_account_cannot_read_or_overwrite_the_list() {
    let mut device = Device::default();
    device.login("alice");
    assert!(device.put(vec![], vec![11]).unwrap());
    for (sender, origin) in [
        ("chat/view", "home"),
        ("home/view", "chat"),
        ("chat", "home"),
    ] {
        assert!(device
            .call(
                sender,
                origin,
                "direct_installs",
                psio::to_pssz(&("alice".to_string(),))
            )
            .is_err());
        assert!(device
            .call(
                sender,
                origin,
                "save_direct_installs",
                psio::to_pssz(&("alice".to_string(), vec![11u8], vec![18u8]))
            )
            .is_err());
    }
    device.login("carol");
    assert!(device.read("alice").is_err());
    assert!(device.put(vec![11], vec![42]).is_err());
    device.login("alice");
    assert_eq!(device.read("alice").unwrap(), vec![11]);
}

#[test]
fn same_account_sync_invalidates_only_the_direct_install_list() {
    let mut device = Device::default();
    device.login("alice");
    for (table, alerts) in [("other", 0), ("shared/v1/DirectInstalls", 1)] {
        device
            .call(
                "home/view",
                "home",
                "shared_changed",
                psio::to_pssz(&(table.to_string(), vec![vec![0u8]])),
            )
            .unwrap();
        assert_eq!(device.alerts, alerts);
    }
}
