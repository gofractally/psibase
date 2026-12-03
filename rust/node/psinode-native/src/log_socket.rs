//! `LogSocket.{hpp,cpp}`: socket 1 (`SocketRow::LOG`). A node-local service
//! sends `LogMessage`s to it and they become records of the node's log, on
//! the channel `service`.
//!
//! The log itself is not part of this crate (`psinode-config` has the
//! node's logging and is a member of the other workspace): the socket is
//! given the function that takes a record.

use crate::db::Writer;
use crate::error::{check, Error, Result};
use crate::socket::{Socket, SocketBase};
use psibase::{LogMessage, LogSocketInfo, SocketInfo};
use std::rc::Rc;

/// Takes one record of the channel `service`.
pub type LogSink = Box<dyn Fn(&LogMessage)>;

pub struct LogSocket {
    base: SocketBase,
    sink: LogSink,
}

impl Socket for LogSocket {
    fn base(&self) -> &SocketBase {
        &self.base
    }
    fn send(self: Rc<Self>, _writer: &Writer, data: &[u8], _flags: u32) -> Result<()> {
        let record: LogMessage =
            psio::from_pssz(data).map_err(|e| Error::msg(format!("LogMessage: {e}")))?;
        check(record.severity <= LogMessage::CRITICAL, "Unknown severity")?;
        (self.sink)(&record);
        Ok(())
    }
    fn info(&self) -> SocketInfo {
        SocketInfo::LogSocketInfo(LogSocketInfo {})
    }
}

/// C++ `makeLogSocket`.
pub fn make_log_socket(sink: LogSink) -> Rc<dyn Socket> {
    Rc::new(LogSocket {
        base: SocketBase::new(),
        sink,
    })
}
