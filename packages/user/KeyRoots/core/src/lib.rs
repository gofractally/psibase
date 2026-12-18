//! What the key roots directory (`key-roots`) and its client plugin both
//! say: the kinds of a published key, and the service's UI events.
//! Declarations only: the service emits a value, the plugin decodes the
//! same value, and what each does with it is its own code.

// THE KINDS OF AN ACCOUNT'S PUBLISHED KEY ROWS. 1 and 2 are the kinds of
// an app key as the directory stores them (`AppKey::kind`, an argument of
// `publishAppKey`, which takes no other number). 3 and 4 name the two
// rows that are the account's own and are stored in tables of their own:
// they are never a stored kind, and no app key can have them. (0 is not a
// kind of the directory: a page uses it for "no row".)

/// The key an account publishes for an app (`AppKey`), plain: 33 bytes, a
/// compressed point.
pub const KIND_PLAIN: u8 = 1;
/// The key an account publishes for an app (`AppKey`), extended: 65
/// bytes, a compressed point and its chain code.
pub const KIND_EXTENDED: u8 = 2;
/// The account's own row (`Account`): its first-contact key. No app.
pub const KIND_ACCOUNT: u8 = 3;
/// The account's two key roots (`Roots`), the pair `set` writes. No app.
pub const KIND_ROOTS: u8 = 4;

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
        /// A PUBLISHED KEY ROW OF `account` IS ANOTHER THAN IT WAS: it was
        /// written (`on`: the account has the row now) or removed (`on`
        /// false: it has none). Sent TO `account` AND NOBODY ELSE.
        ///
        /// - `kind` [`crate::KIND_PLAIN`] or [`crate::KIND_EXTENDED`]: the
        ///   account's key for `app`, of that kind (for a removal: the
        ///   kind of the row that was removed). An app key is replaced by
        ///   removing it and publishing another: two events.
        /// - `kind` [`crate::KIND_ACCOUNT`]: the account's own row, its
        ///   first-contact key. `app` is no account (0).
        /// - `kind` [`crate::KIND_ROOTS`]: the account's key roots were
        ///   set or replaced. `app` is no account (0). Always `on`: roots
        ///   are never removed.
        ///
        /// It is said only where the stored row changed: an action that
        /// finds the row there and leaves it, or removes a row that is
        /// not there, says nothing.
        ///
        /// It carries no key: a reader that shows the account's keys asks
        /// the directory's query service for them, once, at the block the
        /// event is delivered with.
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
        // The four kinds are four numbers, and none is 0.
        let kinds = [
            super::KIND_PLAIN,
            super::KIND_EXTENDED,
            super::KIND_ACCOUNT,
            super::KIND_ROOTS,
        ];
        assert_eq!(kinds, [1, 2, 3, 4]);
    }
}
