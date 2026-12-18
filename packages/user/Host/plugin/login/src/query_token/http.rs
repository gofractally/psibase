use crate::bindings::host::types::types::{Error, PluginId};
use crate::bindings::supervisor::bridge::{
    intf as Supervisor,
    types::{self as BridgeTypes, BodyTypes, Header, HttpRequest},
};
use crate::errors::ErrorType::BadResponse;

impl From<BridgeTypes::Error> for Error {
    fn from(e: BridgeTypes::Error) -> Self {
        Error {
            code: e.code,
            producer: PluginId {
                service: e.producer.service,
                plugin: e.producer.plugin,
            },
            message: e.message,
        }
    }
}

fn json_of(req: HttpRequest) -> Result<String, Error> {
    match Supervisor::send_request(&req, false)?.body {
        Some(BodyTypes::Json(body)) => Ok(body),
        _ => Err(BadResponse("Http response body absent or wrong type").into()),
    }
}

fn header(key: &str, value: &str) -> Header {
    Header {
        key: key.to_string(),
        value: value.to_string(),
    }
}

pub(super) fn get_json(uri: String) -> Result<String, Error> {
    json_of(HttpRequest {
        uri,
        method: "GET".to_string(),
        headers: vec![header("Accept", "application/json")],
        body: None,
    })
}

pub(super) fn post_bytes(uri: String, body: Vec<u8>) -> Result<String, Error> {
    json_of(HttpRequest {
        uri,
        method: "POST".to_string(),
        headers: vec![header("Content-Type", "application/octet-stream")],
        body: Some(BodyTypes::Bytes(body)),
    })
}
