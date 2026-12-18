//! The SDK conformance service (account `sdkconform`; a second instance of
//! the same module is `sdkpeer`). Each action is one thing an SDK does
//! above the host API: decoding arguments, encoding a return value, tables
//! and their keys, calls, refusals, events. Its C++ twin has the same
//! actions and tables; the node's test compares the two.

#[psibase::service_tables]
pub mod tables {
    use psibase::*;

    #[table(name = "NoteTable", index = 0)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Note {
        pub id: u32,
        pub owner: AccountNumber,
        pub note: String,
    }
    impl Note {
        #[primary_key]
        fn pk(&self) -> u32 {
            self.id
        }
        #[secondary_key(1)]
        fn by_owner(&self) -> (AccountNumber, u32) {
            (self.owner, self.id)
        }
        // (a key as long as the note: the SDK's rule for a long key)
        #[secondary_key(2)]
        fn by_note(&self) -> (String, u32) {
            (self.note.clone(), self.id)
        }
    }

    // One row after table 0: a walk of table 0 with a wrong upper bound
    // would reach it
    #[table(name = "NextTable", index = 1)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Next {
        pub id: u32,
    }
    impl Next {
        #[primary_key]
        fn pk(&self) -> u32 {
            self.id
        }
    }

    // A singleton: its key is no bytes
    #[table(name = "OneTable", index = 2)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct One {
        pub value: u64,
    }
    impl One {
        #[primary_key]
        fn pk(&self) {}
    }

    // Table 3 is the raw rows of putNew / putExisting / rawPut: written
    // through a handle on its prefix, never through this type (the tables
    // of a service are numbered without a gap).
    #[table(name = "RawTable", index = 3)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Raw {
        pub key: Vec<u8>,
    }
    impl Raw {
        #[primary_key]
        fn pk(&self) -> Vec<u8> {
            self.key.clone()
        }
    }

    // A secondary key that is the tag alone: two rows cannot share one
    #[table(name = "TagTable", index = 4)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Tag {
        pub id: u32,
        pub tag: String,
    }
    impl Tag {
        #[primary_key]
        fn pk(&self) -> u32 {
            self.id
        }
        #[secondary_key(1)]
        fn by_tag(&self) -> String {
            self.tag.clone()
        }
    }
}

#[allow(non_snake_case, unused_variables)]
#[psibase::service(name = "sdkconform", tables = "tables")]
pub mod service {
    use crate::tables::*;
    use psibase::*;

    // 1. Arguments in, the same out
    #[action]
    fn echo(
        a: u8,
        b: u32,
        c: u64,
        s: String,
        o: Option<u32>,
        v: Vec<(AccountNumber, String)>,
    ) -> (
        u8,
        u32,
        u64,
        String,
        Option<u32>,
        Vec<(AccountNumber, String)>,
    ) {
        (a, b, c, s, o, v)
    }

    // 2. No arguments
    #[action]
    fn nothing() {}

    // 5, 6. A table with a secondary index
    #[action]
    fn put(id: u32, owner: AccountNumber, note: String) {
        NoteTable::read_write()
            .put(&Note { id, owner, note })
            .unwrap();
    }

    #[action]
    fn get(id: u32) -> Option<Note> {
        NoteTable::read().get_index_pk().get(&id)
    }

    #[action]
    fn remove(id: u32) {
        NoteTable::read_write().erase(&id);
    }

    #[action]
    fn byOwner(owner: AccountNumber) -> Vec<Note> {
        NoteTable::read()
            .get_index_by_owner()
            .range((owner, 0)..=(owner, u32::MAX))
            .collect()
    }

    /// The rows with lower <= id < upper, from the low end or the high, at
    /// most `limit`
    #[action]
    fn range(lower: u32, upper: u32, reverse: bool, limit: u32) -> Vec<Note> {
        let index = NoteTable::read().get_index_pk();
        let rows = index.range(lower..upper);
        if reverse {
            rows.rev().take(limit as usize).collect()
        } else {
            rows.take(limit as usize).collect()
        }
    }

    /// Removes the rows with lower <= id < upper: how many
    #[action]
    fn removeRange(lower: u32, upper: u32) -> u32 {
        let table = NoteTable::read_write();
        let rows: Vec<Note> = table.get_index_pk().range(lower..upper).collect();
        for row in &rows {
            table.remove(row);
        }
        rows.len() as u32
    }

    #[action]
    fn nextPut(id: u32) {
        NextTable::read_write().put(&Next { id }).unwrap();
    }

    // The singleton
    #[action]
    fn onePut(value: u64) {
        OneTable::read_write().put(&One { value }).unwrap();
    }

    #[action]
    fn oneGet() -> Option<u64> {
        OneTable::read()
            .get_index_pk()
            .get(&())
            .map(|row| row.value)
    }

    #[action]
    fn oneRemove() {
        OneTable::read_write().erase(&());
    }

    // A row written only if there is none / only if there is one, in a
    // table of raw rows (table 3): whether it was written
    #[action]
    fn putNew(key: Vec<u8>, value: Vec<u8>) -> bool {
        kv_put_new_bytes(&raw_table(), &key, &value)
    }

    #[action]
    fn putExisting(key: Vec<u8>, value: Vec<u8>) -> bool {
        kv_put_existing_bytes(&raw_table(), &key, &value)
    }

    fn raw_table() -> KvHandle {
        let mut prefix = get_service().value.to_be_bytes().to_vec();
        prefix.extend_from_slice(&[0, 3]);
        KvHandle::new(DbId::Service, &prefix, KvMode::ReadWrite)
    }

    // 7. Who is asking, and of whom
    #[action]
    fn who() -> (AccountNumber, AccountNumber) {
        (get_sender(), get_service())
    }

    // 8. A typed call of another instance, and of this one
    #[action]
    fn callEcho(service: AccountNumber, s: String) -> String {
        Wrapper::call_to(service)
            .echo(1, 2, 3, s, None, Vec::new())
            .3
    }

    #[action]
    fn callSelf() {
        Wrapper::call().nothing();
    }

    // The same with the guard lifted: the call back is let in
    #[action]
    fn callSelfAllowed() -> (AccountNumber, AccountNumber) {
        let _reentry = recurse();
        Wrapper::call().who()
    }

    // The order of the refusals: this service re-entered with a method it
    // does not have, and with a method it has and bytes that do not decode
    #[action]
    fn reenter(method: MethodNumber, args: Vec<u8>, allowed: bool) {
        let _reentry = if allowed { Some(recurse()) } else { None };
        call_or_abort(get_service(), get_service(), method, &args, 0);
    }

    // 9. A callee that aborts
    #[action]
    fn fail(text: String) {
        abort_message(&text)
    }

    #[action]
    fn callFail(service: AccountNumber, text: String) {
        Wrapper::call_to(service).fail(text);
    }

    // 10. The SDK's check, and a failure that is no abort of the service's
    #[action]
    fn check(ok: bool, text: String) {
        if !ok {
            abort_message(&text)
        }
    }

    #[action]
    fn trap() {
        let none: Option<u32> = None;
        // (not known at compile time, so the panic is not folded away)
        if get_sender() != get_service() {
            none.unwrap();
        }
    }

    // 11. A return value of any size, here and through a call
    #[action]
    fn big(n: u32) -> Vec<u8> {
        (0..n).map(|i| (i % 251) as u8).collect()
    }

    #[action]
    fn callBig(service: AccountNumber, n: u32) -> u32 {
        let bytes = Wrapper::call_to(service).big(n);
        let ok = bytes.iter().enumerate().all(|(i, b)| *b == (i % 251) as u8);
        if !ok {
            abort_message("the answer is not what was returned")
        }
        bytes.len() as u32
    }

    // 12. Events
    #[action]
    fn emit(a: u32, s: String) {
        Wrapper::emit().history().noted(a, s);
    }

    #[event(history)]
    fn noted(a: u32, s: String) {}

    // 13. The status row
    #[action]
    fn status() -> (u32, i64) {
        let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
        let status = kv_get::<StatusRow, _>(&native, &status_key())
            .unwrap()
            .unwrap();
        (
            status.current.blockNum,
            // Seconds, as the C++ twin returns them (a block's time is a u32).
            i64::from(status.current.time.since_epoch().ticks()),
        )
    }

    // SECOND ROUND

    // 15. A secondary key two rows would share
    #[action]
    fn tagPut(id: u32, tag: String) {
        if let Err(error) = TagTable::read_write().put(&Tag { id, tag }) {
            abort_message(&error.to_string())
        }
    }

    // 16. Raw rows (table 3) written whatever is there, and a range of
    // them removed by the host: how many, and whether more are left
    #[action]
    fn rawPut(key: Vec<u8>, value: Vec<u8>) {
        kv_put_bytes(&raw_table(), &key, &value);
    }

    #[action]
    fn rawRemoveRange(lower: Vec<u8>, upper: Vec<u8>, maxRows: u32) -> (u32, bool) {
        kv_remove_range(&raw_table(), &lower, &upper, 0, maxRows)
    }

    // 17. Who is asking is the same after a call returned
    #[action]
    fn callThenWho(service: AccountNumber) -> (AccountNumber, AccountNumber) {
        Wrapper::call_to(service).nothing();
        (get_sender(), get_service())
    }

    // 18. This service calling itself `depth` times more: how deep it got
    #[action]
    fn nest(depth: u32) -> u32 {
        if depth == 0 {
            return 0;
        }
        let _reentry = recurse();
        Wrapper::call().nest(depth - 1) + 1
    }

    // 14. A handle the db service granted, used
    #[action]
    fn readRaw(db: u32, prefix: Vec<u8>, key: Vec<u8>) -> Option<Vec<u8>> {
        let Some(db) = DbId::from_u32(db) else {
            abort_message("no such database")
        };
        let handle = KvHandle::new(db, &prefix, KvMode::Read);
        kv_get_bytes(&handle, &key)
    }
}
