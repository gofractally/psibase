//! Public-room stream. A nonzero id introduces this subscription. Subsequent
//! updates only change assigned neighbors or carry addressed signaling.
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
#[derive(Clone, Debug, PsszPack, PsszUnpack, JsonText, ToPsszSchema)]
pub struct Signal {
    /// Destination on send, source on receive.
    pub peer: u64,
    pub attempt: u64,
    pub answer: bool,
    #[psio(max = 3800)]
    pub description: String,
}
#[derive(Clone, Debug, PsszPack, PsszUnpack, JsonText, ToPsszSchema)]
pub struct Join {
    #[psio(max = 31)]
    pub room: String,
    pub key: Vec<u8>,
}
#[derive(Clone, Debug, PartialEq, PsszPack, PsszUnpack, JsonText, ToPsszSchema)]
pub struct Member {
    pub id: u64,
    pub key: Vec<u8>,
}
#[derive(Clone, Debug, PsszPack, PsszUnpack, JsonText, ToPsszSchema)]
pub struct PeerUpdate {
    pub id: u64,
    pub peers: Vec<Member>,
    pub removed: Vec<u64>,
    pub signals: Vec<Signal>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use psio::{from_pssz, to_pssz};

    fn hex(bytes: Vec<u8>) -> String {
        bytes.iter().map(|v| format!("{v:02x}")).collect()
    }

    #[test]
    fn sdk_messages() {
        let mut key = vec![17; 33];
        key[0] = 2;
        let join = Join {
            room: "trade".into(),
            key,
        };
        assert_eq!(
            hex(to_pssz(&join)),
            "08000000080000000d000000747261646502".to_string() + &"11".repeat(32)
        );
        let signal = Signal {
            peer: u64::MAX - 1,
            attempt: (1 << 53) + 1,
            answer: true,
            description: "v=0".into(),
        };
        assert_eq!(
            hex(to_pssz(&signal)),
            "1300feffffffffffffff0100000000002000011300763d30"
        );
        let update = PeerUpdate {
            id: u64::MAX,
            peers: vec![],
            removed: vec![42],
            signals: vec![signal],
        };
        let bytes = to_pssz(&update);
        let read = from_pssz::<PeerUpdate>(&bytes).unwrap();
        assert_eq!(read.id, u64::MAX);
        assert_eq!(read.signals[0].attempt, (1 << 53) + 1);
        assert_eq!(hex(bytes), "14000000ffffffffffffffff14000000140000001c0000002a00000000000000040000001300feffffffffffffff0100000000002000011300763d30");
    }
}
