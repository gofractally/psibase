//! What the key roots directory (`key-roots`) and its client plugin both
//! say: the kinds of a published key, and the service's UI events.
//! Declarations only: the service emits a value, the plugin decodes the
//! same value, and what each does with it is its own code.

/// A key an account publishes for an app, of the plain kind: 33 bytes, a
/// compressed point.
pub const KIND_PLAIN: u8 = 1;
/// Of the extended kind: 65 bytes, a compressed point and its chain code.
pub const KIND_EXTENDED: u8 = 2;

/// The bytes of the data of a [`ui::KeyRootsUi::KeyPublished`]: one byte
/// that says how long the record's fixed part is, then two account
/// numbers (8 each), the kind (1) and `on` (1). Every member is of a
/// fixed size, so every event is exactly this long. A test holds this
/// number against the event's declared type and against a packed event.
pub const KEY_PUBLISHED_DATA: usize = 1 + 8 + 8 + 1 + 1;

/// The bytes one `KeyPublished` puts into its block's buffer: the event's
/// record as the service hands it to the node, with its one reader, the
/// emitting service, which event it is, and the data. The node stores
/// none of it. A test holds this number against the record as it is
/// packed.
pub const KEY_PUBLISHED_RECORD: usize = 58;

/// THE SERVICE'S UI EVENTS.
pub mod ui {
    use psibase::AccountNumber;

    #[psibase::ui_events]
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum KeyRootsUi {
        /// THE KEY `account` PUBLISHES FOR `app` IS ANOTHER THAN IT WAS: a
        /// row of the directory's table of app keys was written
        /// (`on`: the account has a key for the app now, of `kind`) or
        /// removed (`on` false: it has none; `kind` is the kind of the
        /// row that was removed). Sent TO `account` AND NOBODY ELSE.
        ///
        /// It is said only where the row changed: publishing over a row
        /// that is there, and removing a row that is not, say nothing. A
        /// key is replaced by removing it and publishing another: that is
        /// two events (`on` false, then `on` true).
        ///
        /// It carries no key: a reader that shows the account's keys asks
        /// the directory's query service for them, once, at the block the
        /// event is delivered with.
        ///
        /// - `kind`: [`crate::KIND_PLAIN`] or [`crate::KIND_EXTENDED`].
        #[bit(0)]
        KeyPublished {
            account: AccountNumber,
            app: AccountNumber,
            kind: u8,
            on: bool,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::ui::KeyRootsUi;
    use super::{KEY_PUBLISHED_DATA, KEY_PUBLISHED_RECORD};
    use psibase::{AccountNumber, UiEvents};
    use psio::pssz::schema_ir::{AnyType, AnyValue, Schema, SchemaBuilder};

    /// The packed size of a value of this type, if every part of it is of
    /// a fixed size (`None`: some part is not).
    fn fixed(types: &Schema, node: &AnyType, depth: usize) -> Option<u64> {
        if depth > 24 {
            return None;
        }
        let of = |node: &AnyType| fixed(types, node, depth + 1);
        match &node.value {
            AnyValue::Type(named) => of(types.get(&named.r#type)?),
            AnyValue::Int(int) => Some((int.bits as u64 + 7) / 8),
            AnyValue::Custom(custom) => of(&custom.r#type),
            AnyValue::Enum(inner) => of(&inner.r#type),
            AnyValue::Nested(inner) => of(&inner.r#type),
            AnyValue::Object(o) => o.members.iter().map(|m| of(&m.r#type)).sum(),
            AnyValue::Struct(s) => s.members.iter().map(|m| of(&m.r#type)).sum(),
            _ => None,
        }
    }

    // FAULT: a member of the event is given a type without a fixed size
    // (a text, a list), or a member is added, and the stated cost of an
    // event is no longer what one costs.
    #[test]
    fn the_event_is_of_one_fixed_size_and_that_is_the_number_stated() {
        let mut builder = SchemaBuilder::new();
        let events = KeyRootsUi::ui_schema(&mut builder);
        let types = builder.finish();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].name, "KeyPublished");
        // (The members; the record's data has one byte before them.)
        assert_eq!(
            fixed(&types, &events[0].r#type, 0),
            Some(KEY_PUBLISHED_DATA as u64 - 1)
        );
        let event = KeyRootsUi::KeyPublished {
            account: AccountNumber::from_exact("alice").unwrap(),
            app: AccountNumber::from_exact("chat").unwrap(),
            kind: super::KIND_EXTENDED,
            on: true,
        };
        assert_eq!(event.ui_event_bit(), 0);
        let reader = [AccountNumber::from_exact("alice").unwrap()];
        let data = event.into_data();
        assert_eq!(data.len(), KEY_PUBLISHED_DATA);
        assert_eq!(
            psibase::pack_history_event(Some(&reader), 1, &data).len(),
            KEY_PUBLISHED_RECORD
        );
    }
}
