use crate::bindings::host::types::types::{Error, PluginId};
use crate::bindings::supervisor::bridge::{
    intf as Supervisor,
    types::{self as BridgeTypes, BodyTypes, Header, HttpRequest, HttpResponse},
};
use crate::errors::ErrorType::BadResponse;

impl From<BridgeTypes::PluginId> for PluginId {
    fn from(e: BridgeTypes::PluginId) -> Self {
        PluginId {
            service: e.service,
            plugin: e.plugin,
        }
    }
}

impl From<BridgeTypes::Error> for Error {
    fn from(e: BridgeTypes::Error) -> Self {
        Error {
            code: e.code,
            producer: e.producer.into(),
            message: e.message,
        }
    }
}

fn extract_json_body(res: HttpResponse) -> Result<String, Error> {
    if !(200..300).contains(&res.status) {
        let detail = match res.body {
            Some(BodyTypes::Text(t)) | Some(BodyTypes::Json(t)) if !t.is_empty() => {
                format!("HTTP {}: {}", res.status, t)
            }
            _ => format!("HTTP {}", res.status),
        };
        return Err(BadResponse(detail).into());
    }
    match res.body {
        Some(BodyTypes::Json(body)) => Ok(body),
        _ => Err(BadResponse("Invalid body type".to_string()).into()),
    }
}

fn send_json_request(req: &HttpRequest) -> Result<String, Error> {
    extract_json_body(Supervisor::send_request(req, false)?)
}

pub(super) fn get_json(uri: String) -> Result<String, Error> {
    send_json_request(&HttpRequest {
        uri,
        method: "GET".to_string(),
        headers: vec![Header {
            key: "Accept".to_string(),
            value: "application/json".to_string(),
        }],
        body: None,
    })
}

pub(super) fn post_bytes_get_json(uri: String, body: Vec<u8>) -> Result<String, Error> {
    send_json_request(&HttpRequest {
        uri,
        method: "POST".to_string(),
        headers: vec![Header {
            key: "Content-Type".to_string(),
            value: "application/octet-stream".to_string(),
        }],
        body: Some(BodyTypes::Bytes(body)),
    })
}
