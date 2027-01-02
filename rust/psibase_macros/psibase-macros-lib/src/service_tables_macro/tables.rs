use darling::FromMeta;
use proc_macro2::Span;
use proc_macro_error::emit_error;
use quote::quote;
use syn::{
    parse_quote, AttrStyle, Attribute, Block, Expr, Field, Ident, ImplItem, Item, ItemImpl,
    ItemStruct, Member, ReturnType, Stmt,
};

#[derive(Debug, FromMeta)]
#[darling(default)]
struct TableOptions {
    name: String,
    record: Option<String>,
    index: u16,
    db: String,
}

impl Default for TableOptions {
    fn default() -> Self {
        TableOptions {
            name: "".into(),
            record: None,
            index: 0,
            db: "Service".into(),
        }
    }
}

enum KeyMember {
    Index(u32),
    Name(String),
}

struct KeySchemaData {
    fields: Vec<Vec<KeyMember>>,
}

impl KeySchemaData {
    fn from_field(index: u32) -> Self {
        KeySchemaData {
            fields: vec![vec![KeyMember::Index(index)]],
        }
    }
    fn empty() -> Self {
        KeySchemaData { fields: Vec::new() }
    }
    fn opaque() -> Self {
        // TODO: represent transformation
        KeySchemaData {
            fields: vec![Vec::new()],
        }
    }
    fn schema(
        &self,
        psibase_mod: &proc_macro2::TokenStream,
        record: &proc_macro2::TokenStream,
    ) -> proc_macro2::TokenStream {
        let mut result = quote! {};
        for field in &self.fields {
            let mut path = quote! {};
            for member in field {
                path = match member {
                    KeyMember::Index(idx) => quote! { #path #idx, },
                    KeyMember::Name(name) => {
                        quote! { #path #psibase_mod::member_index::<#record>(#name), }
                    }
                }
            }
            result = quote! { #result #psibase_mod::FieldId { path: vec![ #path ], transform: None, r#type: None }, }
        }
        quote! { vec![ #result ] }
    }
}

struct PkIdentData {
    ident: Ident,
    ty: proc_macro2::TokenStream,
    call_ident: proc_macro2::TokenStream,
    schema: KeySchemaData,
}

impl PkIdentData {
    fn new(
        ident: Ident,
        ty: proc_macro2::TokenStream,
        call_ident: proc_macro2::TokenStream,
        schema: KeySchemaData,
    ) -> Self {
        Self {
            ident,
            ty,
            call_ident,
            schema,
        }
    }
}

struct SkIdentData {
    ident: Ident,
    idx: u8,
    ty: proc_macro2::TokenStream,
    schema: KeySchemaData,
}

impl SkIdentData {
    fn new(ident: Ident, idx: u8, ty: proc_macro2::TokenStream, schema: KeySchemaData) -> Self {
        Self {
            ident,
            idx,
            ty,
            schema,
        }
    }
}

/// The path of the psio crate as generated code names it.
fn psio_path(psibase_mod: &proc_macro2::TokenStream) -> proc_macro2::TokenStream {
    if psibase_mod.to_string() == "crate" {
        quote! { ::psio }
    } else {
        quote! { #psibase_mod::psio }
    }
}

pub fn is_table_attr(attr: &Attribute) -> bool {
    if let AttrStyle::Outer = attr.style {
        if attr.meta.path().is_ident("table") {
            return true;
        }
    }
    false
}

pub struct TableName {
    pub table: proc_macro2::TokenStream,
    pub record: proc_macro2::TokenStream,
    pub keys_on_table: bool,
}

pub fn process_service_tables(
    psibase_mod: &proc_macro2::TokenStream,
    table_record_struct_name: &Ident,
    items: &mut Vec<Item>,
    table_idxs: &Vec<usize>,
    table_names: &mut Vec<TableName>,
) -> Result<u16, ()> {
    let mut pk_data: Option<PkIdentData> = None;
    let mut secondary_keys = Vec::new();
    let mut table_options: Option<TableOptions> = None;
    let mut table_vis = None;
    let mut preset_table_record: Option<syn::Type> = None;

    let mut field_names: Vec<String> = Vec::new();

    for idx in table_idxs {
        match &mut items[*idx] {
            Item::Struct(s) => {
                process_table_attrs(s, &mut table_options)?;
                let record = table_options.as_ref().and_then(|opts| opts.record.as_ref());
                let named = table_options
                    .as_ref()
                    .is_some_and(|opts| !opts.name.is_empty());
                if let Some(record) = record {
                    match syn::parse_str::<syn::Type>(record) {
                        Ok(record) => preset_table_record = Some(record),
                        Err(_) => {
                            emit_error!(s.ident, "`record` names the type of the table's rows");
                            return Err(());
                        }
                    }
                    if !s.fields.is_empty() {
                        emit_error!(
                            s.ident,
                            "a table over a record has no fields: its rows are the record's"
                        );
                        return Err(());
                    }
                    if named {
                        emit_error!(
                            s.ident,
                            "a table over a record is named by its struct: `name` does not go beside `record`"
                        );
                        return Err(());
                    }
                    let fields_named: syn::FieldsNamed = parse_quote! {{
                        db: #psibase_mod::KvHandle,
                        prefix: Vec<u8>,
                        own: bool
                    }};
                    s.fields = syn::Fields::Named(fields_named);
                    s.semi_token = None;
                } else {
                    process_table_fields(s, &mut pk_data, &mut field_names)?;
                }
                table_vis = Some(s.vis.clone());
                Ok(())
            }
            Item::Impl(i) => process_table_impls(
                i,
                &mut pk_data,
                &mut secondary_keys,
                &field_names,
                preset_table_record.is_some(),
            ),
            item => {
                emit_error!(item, "Unknown table item to be processed");
                Ok(())
            }
        }?
    }

    if table_options.is_none() {
        emit_error!(table_record_struct_name, "Table name and index not defined");
        return Err(());
    }
    let table_options = table_options.unwrap();

    if pk_data.is_none() {
        emit_error!(
            table_record_struct_name,
            "Table record has not defined a primary key"
        );
        return Err(());
    }

    secondary_keys.sort_by_key(|sk| sk.idx);
    let psio = psio_path(psibase_mod);
    let mut sks_fns = quote! {};
    let mut sks = quote! {};
    let sks_len = secondary_keys.len() as u8;
    let index_record = match &preset_table_record {
        Some(record) => quote! { #record },
        None => quote! { #table_record_struct_name },
    };
    for (idx, secondary_key) in secondary_keys.iter().enumerate() {
        let sk_ident = &secondary_key.ident;
        let sk_idx = secondary_key.idx;
        let sk_ty = &secondary_key.ty;

        let expected_idx = idx + 1;
        if sk_idx as usize != expected_idx {
            emit_error!(sk_ident, format!("Missing expected secondary index {}; indexes may not have gaps and may not be removed or reordered", expected_idx));
        }

        sks = if preset_table_record.is_some() {
            quote! { #sks #psibase_mod::RawKey::new(#psio::to_key(&#table_record_struct_name::#sk_ident(record))), }
        } else {
            quote! { #sks #psibase_mod::RawKey::new(#psio::to_key(&self.#sk_ident())), }
        };

        let sk_fn_name = Ident::new(&format!("get_index_{}", sk_ident), Span::call_site());

        sks_fns = if preset_table_record.is_some() {
            quote! {
                #sks_fns
                pub fn #sk_fn_name(&self) -> #psibase_mod::TableIndex<#sk_ty, #index_record> {
                    self.get_index(#sk_idx)
                }
            }
        } else {
            quote! {
                #sks_fns
                pub fn #sk_fn_name(&self) -> #psibase_mod::TableIndex<#sk_ty, #index_record> {
                    use #psibase_mod::Table;
                    self.get_index(#sk_idx)
                }
            }
        }
    }

    let pk_data = pk_data.unwrap();
    let pk_ty = &pk_data.ty;
    let db = Ident::new(&table_options.db, Span::mixed_site());
    let (table_record_impl, indexed) = match &preset_table_record {
        Some(record) => {
            let table = table_record_struct_name;
            let pk_ident = &pk_data.ident;
            (
                quote! {
                    impl #psibase_mod::RecordKeys for #table {
                        type Record = #record;
                        type PrimaryKey = #pk_ty;
                        const SECONDARY_KEYS: u8 = #sks_len;
                        const DB: #psibase_mod::DbId = #psibase_mod::DbId::#db;

                        fn get_primary_key(record: &#record) -> #psibase_mod::RawKey {
                            #psibase_mod::RawKey::new(#psio::to_key(&#table::#pk_ident(record)))
                        }

                        #[allow(unused_variables)]
                        fn get_secondary_keys(record: &#record) -> Vec<#psibase_mod::RawKey> {
                            vec![#sks]
                        }
                    }
                },
                quote! { #table },
            )
        }
        None => {
            let pk_call_ident = &pk_data.call_ident;
            (
                quote! {
                    impl #psibase_mod::TableRecord for #table_record_struct_name {
                        type PrimaryKey = #pk_ty;
                        const SECONDARY_KEYS: u8 = #sks_len;
                        const DB: #psibase_mod::DbId = #psibase_mod::DbId::#db;

                        fn get_primary_key(&self) -> #psibase_mod::RawKey {
                            #psibase_mod::RawKey::new(#psio::to_key(&self.#pk_call_ident))
                        }

                        fn get_secondary_keys(&self) -> Vec<#psibase_mod::RawKey> {
                            vec![#sks]
                        }
                    }
                },
                quote! { #table_record_struct_name },
            )
        }
    };

    items.push(parse_quote! {#table_record_impl});

    let pk_schema = pk_data.schema.schema(psibase_mod, &index_record);
    let mut index_schema = quote! { #pk_schema };

    for sk in &secondary_keys {
        let sk_schema = sk.schema.schema(psibase_mod, &index_record);
        index_schema = quote! { #index_schema, #sk_schema };
    }

    items.push(parse_quote! {
        impl #psibase_mod::ToIndexSchema for #indexed {
            fn to_schema(builder: &mut #psio::pssz::schema_ir::SchemaBuilder) -> Vec<#psibase_mod::IndexInfo> {
                vec![#index_schema]
            }
        }
    });

    let table_index = table_options.index;
    let table_index = quote! { #table_index };

    let (table_name_id, record_name_id) = if let Some(record) = &preset_table_record {
        (table_record_struct_name.clone(), quote! { #record })
    } else {
        let table_name = Ident::new(table_options.name.as_str(), table_record_struct_name.span());
        let table_struct = quote! {
            #table_vis struct #table_name {
                db: #psibase_mod::KvHandle,
                prefix: Vec<u8>,
                own: bool,
            }
        };
        items.push(parse_quote! {#table_struct});
        (table_name, quote! { #table_record_struct_name })
    };

    table_names.push(TableName {
        table: quote! { #table_name_id },
        record: quote! { #record_name_id },
        keys_on_table: preset_table_record.is_some(),
    });

    // TODO: This specific naming convention is a bit of a hack. Figure out a way of using an associated type
    let table_record_type_id = Ident::new(
        format!("{}Record", table_name_id).as_str(),
        table_record_struct_name.span(),
    );

    let table_record_type_impl = quote! {
        type #table_record_type_id = #record_name_id;
    };
    items.push(parse_quote! {#table_record_type_impl});

    let table_of = if preset_table_record.is_some() {
        quote! { #psibase_mod::Table<#psibase_mod::Keyed<#table_name_id>> }
    } else {
        quote! { #psibase_mod::Table<#record_name_id> }
    };
    let table_impl = quote! {
        impl #table_of for #table_name_id {
            const TABLE_INDEX: u16 = #table_index;
            const SERVICE: #psibase_mod::AccountNumber = <TablesWrapper as #psibase_mod::ServiceTablesWrapper>::SERVICE;

            fn from_handle_owned(handle: #psibase_mod::KvHandle, own: bool) -> Self {
                #table_name_id{db: handle, prefix: Vec::new(), own}
            }

            fn is_own(&self) -> bool {
                self.own
            }

            fn prefix(&self) -> &[u8] {
                &self.prefix
            }

            fn handle(&self) -> &#psibase_mod::KvHandle {
                &self.db
            }
        }
    };
    items.push(parse_quote! {#table_impl});

    let of_the_record = if preset_table_record.is_some() {
        let rows = quote! { #psibase_mod::Table<#psibase_mod::Keyed<#table_name_id>> };
        quote! {
            /// One of the table's indexes: 0 is the primary key's.
            pub fn get_index<Key: #psio::key::KeyPack>(
                &self,
                idx: u8,
            ) -> #psibase_mod::TableIndex<Key, #record_name_id> {
                <Self as #rows>::get_index::<Key>(self, idx).records()
            }

            /// The index of the primary key.
            pub fn get_index_pk(&self) -> #psibase_mod::TableIndex<#pk_ty, #record_name_id> {
                self.get_index(0)
            }

            /// Puts a record in the table.
            pub fn put(&self, record: &#record_name_id) -> Result<(), #psibase_mod::TableError> {
                <Self as #rows>::put(self, #psibase_mod::Keyed::of(record))
            }

            /// Removes a record from the table.
            pub fn remove(&self, record: &#record_name_id) {
                <Self as #rows>::remove(self, #psibase_mod::Keyed::of(record))
            }
        }
    } else {
        quote! {}
    };
    let table_struct_impl = quote! {
        impl #table_name_id {
            #of_the_record
            #sks_fns
        }
    };
    items.push(parse_quote! {#table_struct_impl});
    Ok(table_options.index)
}

pub fn process_table_schema_root(
    psibase_mod: &proc_macro2::TokenStream,
    items: &mut Vec<Item>,
    tables: Vec<TableName>,
) {
    let psio = psio_path(psibase_mod);
    let mut schema_init = proc_macro2::TokenStream::new();
    for TableName {
        table,
        record,
        keys_on_table,
    } in tables
    {
        let name = format!("{}", table);
        schema_init = if keys_on_table {
            quote! {
                #schema_init
                let table = <#table as #psibase_mod::Table<#psibase_mod::Keyed<#table>>>::TABLE_INDEX;
                let r#type = builder.insert::<#record>().expect("a table row has a schema");
                let indexes = <#table as #psibase_mod::ToIndexSchema>::to_schema(builder);
                let info = #psibase_mod::TableInfo{name: Some(#name.to_string()), table, r#type, indexes };
                result.entry(#psibase_mod::db_name(<#table as #psibase_mod::RecordKeys>::DB)).or_insert(Vec::new()).push(info);
            }
        } else {
            quote! {
                #schema_init
                let table = <#table as #psibase_mod::Table<#record>>::TABLE_INDEX;
                let r#type = builder.insert::<#record>().expect("a table row has a schema");
                let indexes = <#record as #psibase_mod::ToIndexSchema>::to_schema(builder);
                let info = #psibase_mod::TableInfo{name: Some(#name.to_string()), table, r#type, indexes };
                result.entry(#psibase_mod::db_name(<#record as #psibase_mod::TableRecord>::DB)).or_insert(Vec::new()).push(info);
            }
        }
    }
    items.push(parse_quote! {
        pub struct TablesWrapper;
    });
    items.push(parse_quote! {
        impl #psibase_mod::ToDatabaseSchema for TablesWrapper {
            fn to_schema(builder: &mut #psio::pssz::schema_ir::SchemaBuilder) -> Option<#psibase_mod::DatabaseMap> {
                let mut result = #psibase_mod::DatabaseMap::new();
                #schema_init
                Some(result)
            }
        }
    });
}

fn process_table_attrs(
    table_struct: &mut ItemStruct,
    table_options: &mut Option<TableOptions>,
) -> Result<(), ()> {
    // Parse table name and remove #[table]
    if let Some(i) = table_struct.attrs.iter().position(is_table_attr) {
        let attr = &table_struct.attrs[i];

        match TableOptions::from_meta(&attr.meta) {
            Ok(options) => {
                *table_options = Some(options);
            }
            Err(err) => {
                emit_error!(attr, format!("Invalid service table attribute, expected `#[table(name = \"TableName\", index = N)]\n{}`", err));
                return Err(());
            }
        };

        // TODO: Think about this sugar attribute #[table(TableName, 1)]
        // *table_name = syn::parse2::<Group>(attr.tokens.clone())
        //     .and_then(|group| syn::parse2::<Ident>(group.stream()))
        //     .map(|ident| quote! {#ident})
        //     .unwrap_or_else(|_| {
        //         abort!(
        //             attr,
        //             "Invalid service table attribute, expected is `#[table(TableName)]`"
        //         )
        //     });

        table_struct.attrs.remove(i);
    }
    Ok(())
}

fn process_table_fields(
    table_record_struct: &mut ItemStruct,
    pk_data: &mut Option<PkIdentData>,
    field_names: &mut Vec<String>,
) -> Result<(), ()> {
    for (field_idx, field) in table_record_struct.fields.iter_mut().enumerate() {
        let mut removable_attr_idxs = Vec::new();

        for (field_attr_idx, field_attr) in field.attrs.iter().enumerate() {
            if field_attr.style == AttrStyle::Outer
                && field_attr.meta.path().is_ident("primary_key")
            {
                process_table_pk_field(pk_data, field, field_idx as u32)?;
                removable_attr_idxs.push(field_attr_idx);
            }
        }

        if let Some(name) = &field.ident {
            field_names.push(name.to_string());
        }

        for i in removable_attr_idxs {
            field.attrs.remove(i);
        }
    }
    Ok(())
}

enum KeyRow<'a> {
    Receiver(&'a Vec<String>),
    Parameter(String),
}

impl KeyRow<'_> {
    fn name(&self) -> &str {
        match self {
            KeyRow::Receiver(_) => "self",
            KeyRow::Parameter(name) => name,
        }
    }

    fn member(&self, member: &Member) -> Option<KeyMember> {
        match (self, member) {
            (KeyRow::Receiver(field_names), Member::Named(ident)) => {
                let name = ident.to_string();
                field_names
                    .iter()
                    .position(|item| item == &name)
                    .map(|idx| KeyMember::Index(idx as u32))
            }
            (KeyRow::Parameter(_), Member::Named(ident)) => {
                use syn::ext::IdentExt;
                Some(KeyMember::Name(ident.unraw().to_string()))
            }
            (_, Member::Unnamed(index)) => Some(KeyMember::Index(index.index)),
        }
    }
}

fn make_key_field(expr: &Expr, row: &KeyRow) -> Vec<KeyMember> {
    let mut names = Vec::new();
    let mut current = expr;
    loop {
        match current {
            Expr::Path(expr) => {
                if expr.path.leading_colon.is_some()
                    || expr.path.segments.len() != 1
                    || expr.path.segments[0].ident.to_string() != row.name()
                {
                    emit_error!(expr, "Only fields can be used in keys");
                    return Vec::new();
                }
                break;
            }
            Expr::Field(field) => {
                names.push(&field.member);
                current = &*field.base;
            }
            Expr::MethodCall(call) => {
                if call.args.is_empty() && call.method.to_string() == "clone" {
                    current = &*call.receiver;
                } else {
                    emit_error!(expr, "Only fields can be used in keys");
                    return Vec::new();
                }
            }
            _ => {
                emit_error!(expr, "Only fields can be used in keys");
                return Vec::new();
            }
        }
    }
    names.reverse();
    if names.len() > 1 {
        emit_error!(expr, "Only direct members can be used in keys")
    }
    let mut result = Vec::new();
    if names.len() == 1 {
        if let Some(member) = row.member(names[0]) {
            result.push(member);
        } else {
            emit_error!(&names[0], "Can't find field index");
        }
    }
    result
}

fn append_key_field(expr: &Expr, row: &KeyRow, out: &mut Vec<Vec<KeyMember>>) {
    match expr {
        Expr::Tuple(tuple) => {
            for elem in &tuple.elems {
                append_key_field(elem, row, out)
            }
        }
        Expr::Paren(paren) => append_key_field(&*paren.expr, row, out),
        Expr::Reference(reference) => append_key_field(&*reference.expr, row, out),
        _ => out.push(make_key_field(expr, row)),
    }
}

fn process_key_schema(body: &Block, row: &KeyRow) -> KeySchemaData {
    if body.stmts.len() > 1 {
        emit_error!(body, "Key must not contain multiple statements");
        return KeySchemaData::opaque();
    }
    if let Stmt::Expr(expr, None) = &body.stmts[0] {
        let mut result = KeySchemaData { fields: Vec::new() };
        append_key_field(expr, row, &mut result.fields);
        result
    } else {
        emit_error!(body, "Key must be a tuple of fields");
        KeySchemaData::opaque()
    }
}

fn record_parameter(sig: &syn::Signature) -> Option<String> {
    if sig.inputs.len() != 1 {
        return None;
    }
    match &sig.inputs[0] {
        syn::FnArg::Typed(param) => match &*param.pat {
            syn::Pat::Ident(name) => Some(name.ident.to_string()),
            _ => None,
        },
        syn::FnArg::Receiver(_) => None,
    }
}

fn process_table_impls(
    table_impl: &mut ItemImpl,
    pk_data: &mut Option<PkIdentData>,
    secondary_keys: &mut Vec<SkIdentData>,
    field_names: &Vec<String>,
    keys_on_table: bool,
) -> Result<(), ()> {
    for impl_item in table_impl.items.iter_mut() {
        if let ImplItem::Fn(method) = impl_item {
            let mut removable_attr_idxs = Vec::new();
            let is_key = method.attrs.iter().any(|attr| {
                attr.style == AttrStyle::Outer
                    && (attr.meta.path().is_ident("primary_key")
                        || attr.meta.path().is_ident("secondary_key"))
            });
            let row = if !keys_on_table {
                KeyRow::Receiver(field_names)
            } else if let Some(name) = record_parameter(&method.sig) {
                KeyRow::Parameter(name)
            } else {
                if is_key {
                    emit_error!(
                        method.sig,
                        "A key of a table declared over a record takes the record alone: `fn key(row: &Record) -> Key`"
                    );
                }
                continue;
            };
            // `#[computed_key]` beside `#[secondary_key(n)]`: the key is
            // worked out from the row (a hash of a field, a field or a
            // default), not a tuple of its fields. The schema says nothing
            // of what it is made of.
            let computed = method.attrs.iter().any(|attr| {
                attr.style == AttrStyle::Outer && attr.meta.path().is_ident("computed_key")
            });
            let key_schema = |body: &Block| {
                if computed {
                    KeySchemaData::opaque()
                } else {
                    process_key_schema(body, &row)
                }
            };

            for (attr_idx, attr) in method.attrs.iter().enumerate() {
                if attr.style == AttrStyle::Outer {
                    if attr.meta.path().is_ident("computed_key") {
                        removable_attr_idxs.push(attr_idx);
                    } else if attr.meta.path().is_ident("primary_key") {
                        let pk_method = &method.sig.ident;
                        check_unique_pk(pk_data, pk_method)?;

                        if let ReturnType::Type(_, return_type) = &method.sig.output {
                            let pk_type = quote! {#return_type};
                            let pk_call = quote! {#pk_method()};
                            *pk_data = Some(PkIdentData::new(
                                pk_method.clone(),
                                pk_type,
                                pk_call,
                                process_key_schema(&method.block, &row),
                            ));
                        } else {
                            let pk_type = quote! {()};
                            let pk_call = quote! {#pk_method()};
                            *pk_data = Some(PkIdentData::new(
                                pk_method.clone(),
                                pk_type,
                                pk_call,
                                KeySchemaData::empty(),
                            ));
                        }

                        removable_attr_idxs.push(attr_idx);
                    } else if attr.meta.path().is_ident("secondary_key") {
                        if let Ok(lit) = attr.parse_args::<syn::LitInt>() {
                            if let Ok(idx) = lit.base10_parse::<u8>() {
                                if idx == 0 {
                                    emit_error!(method, "Index 0 is reserved for Primary Key, secondary keys needs to be at least 1");
                                    continue;
                                }

                                if let ReturnType::Type(_, return_type) = &method.sig.output {
                                    let sk_method = &method.sig.ident;
                                    let sk_type = quote! {#return_type};
                                    secondary_keys.push(SkIdentData::new(
                                        sk_method.clone(),
                                        idx,
                                        sk_type,
                                        key_schema(&method.block),
                                    ));
                                } else {
                                    emit_error!(method, "Invalid secondary key return type, make sure it is a psio key.");
                                    continue;
                                }
                            } else {
                                emit_error!(
                                    method,
                                    "Invalid secondary key index number it needs to be a valid u8."
                                );
                                continue;
                            }
                        } else {
                            emit_error!(method, "Unable to parse secondary key index number.");
                            continue;
                        }

                        removable_attr_idxs.push(attr_idx);
                    }
                }
            }

            // (last first: an index is of the list as it was)
            for i in removable_attr_idxs.into_iter().rev() {
                method.attrs.remove(i);
            }
        }
    }
    Ok(())
}

fn check_unique_pk(pk_data: &Option<PkIdentData>, item_ident: &Ident) -> Result<(), ()> {
    if pk_data.is_some() {
        emit_error!(
            item_ident,
            format!(
                "Primary key already set on {}.",
                pk_data.as_ref().unwrap().ident
            )
        );
        return Err(());
    }
    Ok(())
}

fn process_table_pk_field(
    pk_data: &mut Option<PkIdentData>,
    field: &Field,
    field_idx: u32,
) -> Result<(), ()> {
    let pk_field_ident = field
        .ident
        .as_ref()
        .expect("Attempt to add a Primary key field with no ident");
    check_unique_pk(pk_data, pk_field_ident)?;

    let pk_fn_name = quote! {#pk_field_ident};
    let pk_type = &field.ty;
    let pk_type = quote! {#pk_type};

    *pk_data = Some(PkIdentData::new(
        pk_field_ident.clone(),
        pk_type,
        pk_fn_name,
        KeySchemaData::from_field(field_idx),
    ));
    Ok(())
}
