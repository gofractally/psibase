#[allow(warnings)]
mod bindings;
use bindings::*;

use auth_delegate::plugin::api::new_account;
use bindings::host::accounts::api::get_current_user;
use exports::workshop::plugin::{
    app::{File, Guest as App},
    development::Guest as Development,
    registry::{AppMetadata, Guest as Registry},
};
use host::types::types::Error;
use psibase::MethodNumber;
use transact::plugin::api::set_propose_latch;

use crate::trust::*;

psibase::define_trust! {
    descriptions {
        Low => "",
        Medium => "
            - Create new apps
            - Configure app cache behavior
        ",
        High => "
            - Publish and manage app metadata
            - Upload and manage app assets and service code
        ",
    }
    functions {
        Low => [],
        Medium => [create_app, set_cache_mode],
        High => [set_app_metadata, publish_app, unpublish_app, upload, upload_tree, enable_spa, set_csp, delete_csp, remove, set_service_code],
        Max => [],
    }
}

struct WorkshopPlugin;

impl App for WorkshopPlugin {
    fn upload(app: String, file: File, compression_quality: u8) -> Result<(), Error> {
        assert_authorized(FunctionName::upload)?;
        set_propose_latch(Some(&app)).unwrap();
        sites::plugin::api::upload(&file, compression_quality)
    }

    fn upload_tree(app: String, files: Vec<File>, compression_quality: u8) -> Result<u16, Error> {
        assert_authorized(FunctionName::upload_tree)?;
        set_propose_latch(Some(&app)).unwrap();

        sites::plugin::api::upload_tree(&files, compression_quality)
    }

    fn enable_spa(app: String, enable: bool) -> Result<(), Error> {
        assert_authorized(FunctionName::enable_spa)?;
        set_propose_latch(Some(&app)).unwrap();

        sites::plugin::api::enable_spa(enable)
    }

    fn set_csp(app: String, path: String, csp: String) -> Result<(), Error> {
        assert_authorized(FunctionName::set_csp)?;
        set_propose_latch(Some(&app)).unwrap();
        sites::plugin::api::set_csp(&path, &csp)
    }

    fn set_cache_mode(app: String, enable: bool) -> Result<(), Error> {
        assert_authorized(FunctionName::set_cache_mode)?;
        set_propose_latch(Some(&app)).unwrap();
        sites::plugin::api::set_cache_mode(enable)
    }

    fn set_service_code(app: String, code: Vec<u8>) -> Result<(), Error> {
        assert_authorized(FunctionName::set_service_code)?;
        set_propose_latch(Some(&app)).unwrap();
        // `code` is the module as it was compiled. The chain stores code as
        // one Brotli stream whose uploader states what it inflates to: the
        // module is put in such a stream as it is, not compressed. (No
        // bytes remove the app's code, and state no size.)
        let size = code.len() as u32;
        let stored = if code.is_empty() {
            Vec::new()
        } else {
            psibase::code_not_compressed(&code)
        };
        setcode::plugin::api::set_service_code(&app, size, &stored);
        Ok(())
    }

    fn delete_csp(app: String, path: String) -> Result<(), Error> {
        assert_authorized(FunctionName::delete_csp)?;
        set_propose_latch(Some(&app)).unwrap();
        sites::plugin::api::delete_csp(&path)
    }

    fn remove(app: String, path: String) -> Result<(), Error> {
        assert_authorized(FunctionName::remove)?;
        set_propose_latch(Some(&app)).unwrap();
        sites::plugin::api::remove(&path)
    }
}

impl Registry for WorkshopPlugin {
    fn create_app(app: String) -> Result<(), Error> {
        assert_authorized(FunctionName::create_app)?;
        new_account(&app, &get_current_user().unwrap())?;
        Ok(())
    }

    fn set_app_metadata(app: String, metadata: AppMetadata) {
        assert_authorized(FunctionName::set_app_metadata).unwrap();
        set_propose_latch(Some(&app)).unwrap();
        registry::plugin::developer::set_metadata(&metadata);
    }

    fn publish_app(app: String) {
        assert_authorized(FunctionName::publish_app).unwrap();
        set_propose_latch(Some(&app)).unwrap();
        registry::plugin::developer::publish();
    }

    fn unpublish_app(app: String) {
        assert_authorized(FunctionName::unpublish_app).unwrap();
        set_propose_latch(Some(&app)).unwrap();
        registry::plugin::developer::unpublish();
    }
}

impl Development for WorkshopPlugin {
    fn is_valid_method_name(name: String) -> bool {
        // Workshop asks if the spelling can be recovered without a schema.
        // Every valid nonzero direct code round-trips in lowercase.
        let id = MethodNumber::from_name(&name);
        id.value != 0 && !id.is_hashed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_readable_method_names_pass() {
        for name in ["setCode", "read_v2", "a1"] {
            assert!(WorkshopPlugin::is_valid_method_name(name.into()));
        }
        for name in [
            "",
            "a-b",
            "#8000000000000000",
            "#bad",
            "someVeryLongMethodNameThatHashes",
        ] {
            assert!(!WorkshopPlugin::is_valid_method_name(name.into()));
        }
    }
}

bindings::export!(WorkshopPlugin with_types_in bindings);
