//! Pack scripted actions using the exact schema shipped next to each service
//! module. JSON is read with the same psio custom types as the Psibase CLI.
//! The sender comes from the scenario, never from the argument object.
use psibase::{AccountNumber, Action, MethodNumber, ServiceInfo, ServiceSchema};
use psio::pssz::schema_ir::{AnyType, AnyValue, Schema};
use serde_json::Value;
use std::sync::OnceLock;

pub(crate) fn schema(service: &str) -> Result<&'static ServiceSchema, String> {
    // Cache each contract independently. Avoid re-reading a schema for
    // every step and never load a contract selected by an arbitrary path.
    macro_rules! contracts {
        ($($name:literal),*) => {
            match service {
                $($name => {
                    static ENTRY: OnceLock<Result<ServiceSchema, String>> = OnceLock::new();
                    ENTRY.get_or_init(|| {
                        let info: ServiceInfo = psio::from_ijson(include_str!(concat!("../kit/", $name, ".json")))
                            .map_err(|e| format!("Invalid {service} schema: {e}"))?;
                        let schema = info.schema.ok_or_else(|| format!("Missing schema for {service}"))?;
                        if schema.service.to_string() != service {
                            return Err(format!("Wrong service in {service} schema"));
                        }
                        Ok(schema)
                    }).as_ref().map_err(Clone::clone)
                },)*
                _ => Err(format!("Unknown script service {service}")),
            }
        };
    }
    contracts!("tickets", "tokens", "terms", "nft", "accounts")
}

// The standard wire reader skips unknown object members for forward
// compatibility. A test script should catch misspelled argument names.
fn check_names(schema: &Schema, ty: &AnyType, value: &Value, path: &str) -> Result<(), String> {
    let resolved = schema.resolve(ty).map_err(|e| e.to_string())?;
    let members = match (&resolved.value, value) {
        (AnyValue::Object(o), Value::Object(_)) => &o.members,
        (AnyValue::Struct(o), Value::Object(_)) => &o.members,
        (AnyValue::Option(o), _) if !value.is_null() => {
            return check_names(schema, &o.r#type, value, path)
        }
        (AnyValue::List(a), Value::Array(items)) => {
            for (i, item) in items.iter().enumerate() {
                check_names(schema, &a.r#type, item, &format!("{path}[{i}]"))?;
            }
            return Ok(());
        }
        _ => return Ok(()),
    };
    if let Value::Object(fields) = value {
        for (name, value) in fields {
            let field = members
                .iter()
                .find(|m| &m.name == name)
                .ok_or_else(|| format!("Unknown argument {path}.{name}"))?;
            check_names(schema, &field.r#type, value, &format!("{path}.{name}"))?;
        }
    }
    Ok(())
}

pub fn pack(
    sender: AccountNumber,
    service: &str,
    method: &str,
    args: &Value,
) -> Result<Action, String> {
    let schema = schema(service)?;
    if !args.is_object() {
        return Err(format!(
            "{service}::{method} expects a named argument object"
        ));
    }
    let method_id = MethodNumber::from_name(method);
    let (_, ty) = schema
        .action(method_id)
        .ok_or_else(|| format!("Unknown action {service}::{method}"))?;
    check_names(
        &schema.types,
        &ty.params,
        args,
        &format!("{service}::{method}"),
    )?;
    let data = psio::pssz::dynamic::json_to_pssz_with::<psio::IJson>(
        &schema.types,
        &ty.params,
        args.to_string().as_bytes(),
        &psibase::schema_handlers(),
    )
    .map_err(|e| format!("{service}::{method}: {e}"))?;
    Ok(Action {
        sender,
        service: schema.service,
        method: method_id,
        rawData: data,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn roundtrip_native_actions() {
        let fixture: Value = serde_json::from_str(include_str!("../kit/native.json")).unwrap();
        let steps = fixture["steps"].as_array().unwrap();
        let mut count = 0;
        for step in steps {
            for a in step["actions"].as_array().unwrap() {
                let sender = AccountNumber::from_exact(a["sender"].as_str().unwrap()).unwrap();
                let service = a["service"].as_str().unwrap();
                let method = a["method"].as_str().unwrap();
                let bytes = psio::from_hex(a["bytes"].as_str().unwrap()).unwrap();
                let entry = schema(service).unwrap();
                let (_, ty) = entry.action(MethodNumber::from_name(method)).unwrap();
                let (text, _) = psio::pssz::dynamic::pssz_to_json_with::<psio::IJson>(
                    &entry.types,
                    &ty.params,
                    &bytes,
                    &psibase::schema_handlers(),
                )
                .unwrap();
                let args = serde_json::from_str(&text).unwrap();
                let action = pack(sender, service, method, &args).unwrap();
                assert_eq!(action.rawData, bytes, "{service}::{method} {text}");
                assert_eq!(action.sender, sender);
                assert_eq!(action.service, entry.service);
                count += 1;
            }
        }
        assert!(count >= steps.len() && count > 0);
    }

    #[test]
    fn named_arguments_and_contracts() {
        let sender = psibase::account!("alice");
        let assign = |args| pack(sender, "tickets", "assign", &args);
        let a = assign(json!({"active":true,"account":"door","event":"1"})).unwrap();
        assert_eq!(
            psio::to_hex(&a.rawData),
            "110100000000000000000000000078263601"
        );
        assert!(assign(json!([1, "door", true])).is_err());
        assert!(assign(json!({"event":1,"account":"door"})).is_err());
        assert!(assign(json!({"event":1,"account":"door","active":"yes"})).is_err());
        assert!(assign(json!({"event":1,"account":"door","active":true,"sender":"bob"})).is_err());
        assert!(pack(
            sender,
            "tickets",
            "list",
            &json!({"id":1,"prices":[{"amount":3,"token":2,"fee":1}]})
        )
        .is_err());
        assert!(pack(sender, "transact", "execTrx", &json!({})).is_err());
        assert!(pack(sender, "tickets", "missing", &json!({})).is_err());
        assert!(pack(sender, "accounts", "exists", &json!({"name":"bob"})).is_ok());
        assert!(pack(sender,"terms","serveSys",&json!({"request":{"host":"terms.localhost","method":"GET","target":"/","contentType":"","headers":[],"body":""},"user":"door"})).is_ok());
    }
}
