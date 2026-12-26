// Build typed consumers from passive PSIO Schema IR. No publisher source,
// compiler flags, includes or executable code are evaluated by this exporter.
import { PsszSchema } from "./sdk/pql/pssz.js";

const encoder = new TextEncoder();
const decoder = new TextDecoder("utf-8", { fatal: true });
const fail = message => { throw Error("Service bindings: " + message); };
const identifier = name => {
  if (typeof name !== "string" || !/^(?:[A-Za-z]|_[a-z])[A-Za-z0-9_]{0,95}$/.test(name) || name.includes("__"))
    fail("unsupported identifier " + JSON.stringify(name));
  return name;
};
const cppWords = new Set(("alignas alignof and and_eq asm auto bitand bitor break case catch char char8_t char16_t char32_t class compl concept const consteval constexpr constinit const_cast continue co_await co_return co_yield decltype default delete do double dynamic_cast else enum explicit export extern false float for friend goto if inline int long mutable namespace new noexcept not not_eq nullptr operator or or_eq private protected public register reinterpret_cast requires return short signed sizeof static static_assert static_cast struct switch template this thread_local throw true try typedef typeid typename union unsigned using virtual void volatile wchar_t while xor xor_eq").split(" "));
const rustWords = new Set(("as async await break const continue crate dyn else enum extern false fn for if impl in let loop match mod move mut pub ref return self Self static struct super trait true type unsafe use where while abstract become box do final macro override priv typeof unsized virtual yield try").split(" "));
function cppName(name) {
  if (cppWords.has(identifier(name))) fail("reserved C++ name " + name);
  return name;
}
function rustName(name) {
  if (["self","Self","crate","super"].includes(name)) fail("reserved Rust name " + name);
  return rustWords.has(identifier(name)) ? "r#" + name : name;
}
const names = obj => Object.keys(obj ?? {}).sort();
const attribute = (attrs, name) => attrs?.find(a => a.name === name)?.value;
const num = n => {
  if (!/^(0|[1-9][0-9]{0,9})$/.test(String(n)) || Number(n)>4294967295) fail("invalid size or integer default");
  return Number(n);
};
const custom = new Map([
  ["IPAddress", ["psibase::IPAddress", "psibase::IPAddress", '{ type: "IPV4Address", value: { bytes: Uint8Array } } | { type: "IPV6Address", value: { bytes: Uint8Array, zone: number } }',"psibase/SocketInfo.hpp"]],
  ["SocketEndpoint", ["psibase::SocketEndpoint", "psibase::SocketEndpoint", '{ type: "IPV4Endpoint" | "IPV6Endpoint" | "LocalEndpoint", value: unknown }',"psibase/SocketInfo.hpp"]],
  ["AccountNumber", ["psibase::AccountNumber", "psibase::AccountNumber", "{ value: bigint }"]],
  ["MethodNumber", ["psibase::MethodNumber", "psibase::MethodNumber", "{ value: bigint }"]],
  ["ServiceMethod", ["psibase::ServiceMethod", "psibase::ServiceMethod", "{ service: { value: bigint }, method: { value: bigint } }","psibase/nativeTables.hpp"]],
  ["Action", ["psibase::Action", "psibase::Action", "{ sender: { value: bigint }, service: { value: bigint }, method: { value: bigint }, rawData: Uint8Array }","psibase/block.hpp"]],
  ["TokenName", ["psibase::TokenName", "psibase::services::token_types::TokenName", "{ value: bigint }","psibase/TokenName.hpp"]],
  ["Tag", ["psibase::Tag", "psibase::services::tokens::Tag", "bigint","psibase/TokenNumbers.hpp"]],
  ["Seq", ["psibase::Seq", "psibase::services::tokens::Seq", "bigint","psibase/TokenNumbers.hpp"]],
  ["Precision", ["UserService::Precision","psibase::services::token_types::Precision","number","services/user/tokenTypes.hpp"]],
  ["SubjectPublicKeyInfo", ["SystemService::AuthSig::SubjectPublicKeyInfo","psibase::services::auth_sig::SubjectPublicKeyInfo","Uint8Array","services/system/Spki.hpp"]],
  ["duration-nanos",["std::chrono::nanoseconds","psio::time::Duration<psio::time::Nanos>","bigint","psibase/time.hpp"]],
  ["duration-micros",["psibase::MicroSeconds","psibase::MicroSeconds","bigint","psibase/time.hpp"]],
  ["duration-seconds",["psibase::Seconds","psibase::Seconds","bigint","psibase/time.hpp"]],
  ["monotonic-micros",["psibase::MonotonicTimePointUSec","psibase::MonotonicTimePointUSec","bigint","psibase/time.hpp"]],
  ["time-point-micros",["psibase::TimePointUSec","psibase::TimePointUSec","bigint","psibase/time.hpp"]],
  ["time-point-seconds",["psibase::TimePointSec","psibase::TimePointSec","bigint","psibase/time.hpp"]],
]);
const apiName = account => {
  if (typeof account !== "string" || !/^[a-z][a-z0-9]*(?:-[a-z0-9]+)*(?:\+[0-9]+)?$/.test(account) || account.length > 40)
    fail("invalid service account");
  const stem = account.replace("+", "-sub-");
  return { stem, ns: cppName(stem.replaceAll("-","_")), title: stem.split("-").map(p=>p[0].toUpperCase()+p.slice(1)).join("") };
};

// Instantiate this only in a consumer that also has a local declaration.
// PSIO compares the reflected argument tuple with its bounds and annotations.
// A name lookup permits different declaration order on the producer.
function matcher(title) {
  return `
template<class Implementation, std::size_t I>
consteval bool matches_action() {
  using Expected = psio::reflect<${title}>;
  using Actual = psio::reflect<Implementation>;
  constexpr auto J = Actual::find_method_index(Expected::template method_name<I>);
  if constexpr (J == Actual::method_count) return false;
  else {
    using A = Expected::template method_arg_tuple<I>;
    using B = typename Actual::template method_arg_tuple<J>;
    using R = psio::method_result_t<${title}, I>;
    using S = psio::method_result_t<Implementation, J>;
    if constexpr (std::tuple_size_v<A> != std::tuple_size_v<B>) return false;
    else if constexpr (Expected::template method_param_names<I> != Actual::template method_param_names<J>) return false;
    else if constexpr (!psio::pssz_evolves_from<A, B> || !psio::pssz_evolves_from<B, A>) return false;
    else if constexpr (std::is_void_v<R> || std::is_void_v<S>) return std::is_same_v<R, S>;
    else return psio::pssz_evolves_from<R, S> && psio::pssz_evolves_from<S, R>;
  }
}

template<class Implementation, psio::fixed_string... Names>
consteval bool matches_required() {
  using Expected = psio::reflect<${title}>;
  if constexpr (!sizeof...(Names) || Implementation::service != ${title}::service ||
                ((Expected::find_method_index(Names) == Expected::method_count) || ...)) return false;
  else return (matches_action<Implementation, Expected::find_method_index(Names)>() && ...);
}

template<class Implementation, bool AllowExtra = false>
consteval bool matches() {
  using Expected = psio::reflect<${title}>;
  if constexpr (Implementation::service != ${title}::service ||
                (!AllowExtra && psio::reflect<Implementation>::method_count != Expected::method_count)) return false;
  else return []<std::size_t... I>(std::index_sequence<I...>) {
    return (matches_action<Implementation, I>() && ...);
  }(std::make_index_sequence<Expected::method_count>{});
}
`;
}

// Use the network SDK's codec for test vectors. These examples exercise the
// ABI only. They aren't calls for submission and carry no account authority.
function testVectors(schema, lookup, unwrap) {
  const codec=PsszSchema.fromJson(JSON.stringify(schema.types));
  let budget=65536;
  function sample(t,depth=0) {
    if(--budget<0 || depth>96) fail("test vector size limit exceeded");
    const child=t=>sample(t,depth+1);
    const [[kind,arg]]=Object.entries(t.value);
    switch(kind) {
      case "Type":return child(lookup(arg.type));
      case "Object":return attribute(arg.attributes,"tuple")==="positional"?arg.members.map(m=>child(m.type)):Object.fromEntries(arg.members.map(m=>[m.name,child(m.type)]));
      case "Variant":return {type:arg.members[0].name,value:child(arg.members[0].type)};
      case "Tuple":return arg.members.map(child);
      case "Nested":return child(arg.type);
      case "Int":return arg.bits>32?1n:1;
      case "Enum":return arg.members[0].value;
      case "Option":return null;
      case "BoundedList":
      case "List":return arg.maxCount===0 || depth>12?[]:[child(arg.type)];
      case "Array":
        if(num(arg.len)>budget)fail("test vector array too large");
        return Array.from({length:arg.len},()=>child(arg.type));
      case "Custom": {
        if(arg.id==="map")return new Map();
        if(arg.id==="bool")return true;
        if(arg.id==="utf8")return "a";
        if(arg.id==="string" || arg.id==="hex") {
          const len=num(unwrap(arg.type).Array?.len??1);
          if((budget-=len)<0)fail("test vector byte array too large");
          return new Uint8Array(len).fill(65);
        }
        if(/^(time-point|duration|monotonic)-/.test(arg.id))return 1n;
        return child(arg.type);
      }
      default:fail("missing test vector generator for "+kind);
    }
  }
  const hex=bytes=>Array.from(bytes,b=>b.toString(16).padStart(2,"0")).join("");
  function vector(type) {
    const root=codec.type(type.value.Type?.type??type.value);
    const bytes=root.encodeChecked(sample(type));
    const value=root.decode(bytes);
    const validHex=hex(bytes);
    if(hex(root.encodeChecked(value))!==validHex)fail("test vector failed to round trip");
    // Truncating a list can still be legal. Include negative cases only
    // when the reference decoder actually rejects the shorter value.
    const shorter=bytes.subarray(0,-1);
    return {ijson:root.psszToJson(bytes),validHex,...(root.validate(shorter).ok?{}:{invalidHex:hex(shorter)})};
  }
  const actions=Object.fromEntries(names(schema.actions).map(name=>{
    const {params,result}=schema.actions[name];
    return [name,{params:vector(params),result:result?vector(result):null}];
  }));
  return JSON.stringify({version:1,service:schema.service,actions},null,2)+"\n";
}

export function generateBindings(schemaBytes,{vectors=false}={}) {
  if(schemaBytes.byteLength > 2*1024*1024)fail("schema too large");
  const raw = JSON.parse(decoder.decode(schemaBytes));
  const schema = raw?.schema ?? raw;
  const {stem,ns,title} = apiName(schema?.service);
  if(!Array.isArray(schema.types?.types) || schema.types.ir_version!==1 || !schema.actions || typeof schema.actions!=="object" || Array.isArray(schema.actions))
    fail("expected PSIO service contract and versioned types");
  const definitions = new Map();
  for (const item of schema?.types?.types ?? []) {
    if (typeof item.name !== "string" || !item.type?.value || definitions.has(item.name))
      fail("invalid or duplicate type " + item.name);
    definitions.set(item.name, item.type);
  }
  const cpp = [], rust = [], ts = [];
  const headers = new Set(["psibase/psibase.hpp", "psio/pssz.hpp"]);
  const declared = new Map(), seen = new Set(), reserved = new Set([title]);
  const triple = (cpp,rs,ts,attr="")=>({cpp,rs,ts,attr});
  const lookup = name => definitions.get(name) ?? fail("missing type " + name);
  // C++ identifiers cannot be keywords. Keep the actual wire names in
  // reflection as well as in the Rust and TypeScript declarations.
  const local = name=>cppWords.has(identifier(name))?name+"_":name;
  function reflect(key,fields,declaration,methods=false) {
    const escaped=fields.filter(f=>local(f.name)!==f.name);
    if(!escaped.length)return declaration;
    const names=fields.map(f=>'"'+f.name+'"').join(", ");
    const array=key+(methods?"Method":"Field")+"WireNames";
    const macros=methods?
      [["PSIO_REFLECT_METHOD_NAME_ELEM_", "BOOST_PP_COMMA_IF(I) "+array+"[I]"]]:
      [["PSIO_REFLECT_MEMBER_NAME_CASE_","if constexpr (Idx == (I)) return "+array+"[I];"],
       ["PSIO_REFLECT_NAME_ARRAY_ELEM_", "BOOST_PP_COMMA_IF(I) "+array+"[I]"]];
    // PSIO currently stringizes C++ identifiers. Override only the name
    // emitters for this declaration, restoring them immediately. The
    // assertions also reject an SDK update which changes these hooks.
    return [
      "inline constexpr std::array<std::string_view, "+fields.length+"> "+array+"{"+names+"};",
      ...macros.flatMap(([macro,value])=>['#pragma push_macro("'+macro+'")','#undef '+macro,'#define '+macro+'(r, _, I, item) '+value]),
      declaration,
      ...macros.map(([macro])=>'#pragma pop_macro("'+macro+'")'),
      ...escaped.map(f=>'static_assert(psio::reflect<'+key+'>::'+(methods?'method':'member')+'_name<'+fields.indexOf(f)+'> == "'+f.name+'");')
    ].join("\n");
  }
  function unwrap(t) {
    for (let i=0;i<64;++i) {
      if (!t?.value?.Type) return t?.value;
      t=lookup(t.value.Type.type);
    }
    fail("cyclic or excessively nested type alias");
  }
  function declaredName(name) {
    if (name === title) return name+"Record";
    return /^@[0-9]+$/.test(name) ? "Record"+name.slice(1) : cppName(name);
  }
  const eventFields=new Set();
  for(const group of ["history","merkle"])
    for(const event of Object.values(schema[group]??{}))
      for(const field of unwrap(event.type)?.Object?.members??[])
        eventFields.add(field.type.value.Type?.type);
  function ref(name,depth) {
    const type = lookup(name);
    const def = type.value;
    const anonymous = /^@[0-9]+$/.test(name);
    const key = declaredName(name);
    if(declared.has(name))return declared.get(name);
    if (seen.has(name)) fail("recursive type " + name + " needs an explicit adapter");
    seen.add(name);
    let value;
    const enumeration = def.Enum??def.Custom?.type?.value?.Enum;
    if(name==="ServiceSchema" && schema.service==="packages") {
      // The SDK owns this recursive meta-schema, including Box<AnyType>.
      headers.add("psibase/schema.hpp");
      value=triple("psibase::ServiceSchema","psibase::ServiceSchema","{ service: { value: bigint }, types: unknown, actions: ReadonlyMap<string, unknown>, history: ReadonlyMap<string, unknown>, merkle: ReadonlyMap<string, unknown>, database: unknown }");
    } else if(def.Variant) {
      if(reserved.has(key))fail("duplicate binding name " + key);
      reserved.add(key);
      const alternatives=members(def.Variant,depth+1);
      if(!alternatives.length || alternatives.some(a=>a.type.attr))fail("unsupported variant payload");
      headers.add("variant");
      cpp.push("using "+key+" = std::variant<"+alternatives.map(a=>a.type.cpp).join(", ")+">;");
      if(alternatives.some(a=>a.name!==a.type.cpp)) {
        if(alternatives.every(a=>!reserved.has(a.type.cpp)))fail("variant labels need a local payload type");
        cpp.push("}","template<> struct psio::variant_labels<pside::interfaces::"+ns+"::"+key+"> {",
          "  static constexpr std::array<std::string_view, "+alternatives.length+"> names{"+alternatives.map(a=>'"'+a.name+'"').join(", ")+"};",
          "};","namespace pside::interfaces::"+ns+" {");
      }
      rust.push("#[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText, psio::Serde)]",
        "pub enum "+rustName(key)+" { "+alternatives.map(a=>rustName(a.name)+"("+a.type.rs+")").join(", ")+" }");
      ts.push("export type "+key+" = "+alternatives.map(a=>'{ type: "'+a.name+'", value: '+a.type.ts+' }').join(" | ")+";");
      value=triple(key,rustName(key),key);
    } else if (enumeration) {
      const enumName=def.Enum?key:cppName(def.Custom.id);
      if(reserved.has(enumName))fail("duplicate binding name " + enumName);
      reserved.add(enumName);
      const type=unwrap(enumeration.type)?.Int;
      const members=enumeration.members;
      if(!type || type.bits>32 || !members?.length)fail("unsupported enumeration "+enumName);
      const repr=render(enumeration.type,depth+1);
      const values=new Set(), memberNames=new Set();
      const min=type.isSigned?-(2**(type.bits-1)):0;
      for(const {name,value} of members) {
        if(!Number.isSafeInteger(value)|| value<min || value>=min+2**type.bits || values.has(value) || memberNames.has(cppName(name)))
          fail("invalid enumerator of "+enumName);
        values.add(value);memberNames.add(name);
      }
      const body=members.map(m=>m.name+" = "+m.value).join(", ");
      cpp.push("enum class "+enumName+" : "+repr.cpp+" { "+body+" };",
        "PSIO_REFLECT_ENUM("+enumName+", "+members.map(m=>m.name).join(", ")+")");
      rust.push("#[allow(non_camel_case_types)]","#[repr("+repr.rs+")]",
        "#[derive(Debug, Clone, Copy, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText, psio::Serde)]");
      if(def.Custom)rust.push('#[psio(custom = "'+enumName+'")]');
      rust.push("pub enum "+rustName(enumName)+" { "+members.map(m=>rustName(m.name)+" = "+m.value).join(", ")+" }");
      ts.push("export enum "+enumName+" { "+body+" }");
      value=triple(enumName,rustName(enumName),enumName);
    } else if (def.Object) {
      if(reserved.has(key))fail("duplicate binding name " + key);
      reserved.add(key);
      const fields=members(def.Object, depth+1);
      const flags=typeFlags(def.Object.attributes);
      // The Transact service's native Claim holds raw bytes in vector<char>.
      // PSIO gives vector<uint8_t> the same encoding but a distinct C++ identity.
      if(schema.service==="transact" && key==="Claim") {
        const raw=fields.find(f=>f.name==="rawData");
        if(raw?.type.cpp==="std::vector<std::uint8_t>")raw.type={...raw.type,cpp:"std::vector<char>"};
      }
      cpp.push("struct "+key+" {\n"+fields.map(f=>"  "+f.type.cpp+" "+local(f.name)+";").join("\n")+"\n};");
      cpp.push(reflect(key,fields,"PSIO_REFLECT("+[key,...flags.cpp,...fields.map(f=>f.annotated)].join(", ")+")")+"\n");
      // psibase::service treats an Audience argument as a request to
      // stream this event to those accounts. That hook needs the SDK type.
      if(eventFields.has(name) && name==="Audience") {
        if(fields.map(f=>f.name+":"+f.type.rs).join(",")!=="readers:Vec<AccountNumber>,everyone:bool"||flags.rust.length)
          fail("invalid event Audience shape");
        rust.push("pub type Audience = psibase::Audience;");
      } else {
      if(eventFields.has(name))rust.push("#[derive(async_graphql::SimpleObject)]");
      rust.push("#[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText, psio::Serde)]");
      if(flags.rust.length)rust.push("#[psio("+flags.rust.join(", ")+")]");
      rust.push("pub struct "+rustName(key)+" {\n"+fields.map(f=>"    "+f.annotation+"pub "+rustName(f.name)+": "+f.type.rs+",").join("\n")+"\n}\n");
      }
      ts.push("export interface "+key+" {\n"+fields.map(f=>"  "+f.name+": "+f.type.ts+";").join("\n")+"\n}\n");
      value = triple(key,rustName(key),key);
    } else {
      value=render(type,depth+1);
      if (!anonymous) {
        if(reserved.has(key))fail("duplicate binding name " + key);
        reserved.add(key);
        // A named integer alias is a transparent newtype in PSIO. C++ SDK
        // declarations qualify these wire identities with the service name.
        if(def.Type && unwrap(type)?.Int) {
          const name=title+key;
          cpp.push("struct "+name+" { "+value.cpp+" value; };",
            "PSIO_REFLECT("+name+", transparent(), value)",
            "using "+key+" = "+name+";");
          rust.push("#[derive(Debug, Clone, Copy, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText, psio::Serde)]",
            "#[psio(transparent)]", "pub struct "+rustName(key)+"(pub "+value.rs+");");
        } else {
          cpp.push("using "+key+" = "+value.cpp+";");
          rust.push("pub type "+rustName(key)+" = "+value.rs+";");
        }
        ts.push("export type "+key+" = "+value.ts+";");
        value=triple(key,rustName(key),key,value.attr);
      }
    }
    declared.set(name,value);
    seen.delete(name);
    return value;
  }
  function render(type,depth=0) {
    if (depth>96)fail("excessive type depth");
    const node=type?.value;
    if(!node || Object.keys(node).length!==1)fail("invalid PSIO type");
    const [kind] = Object.keys(node);
    const arg = node[kind];
    const inner = ()=>render(arg.type,depth+1);
    switch(kind) {
      case "Type":return ref(arg.type,depth);
      case "Int": {
        if(![8,16,32,64,128].includes(arg.bits))fail("unsupported integer width");
        const sign=arg.isSigned?"":"u";
        return triple(arg.bits===128 ? (sign?"__uint128_t":"__int128_t") : "std::"+sign+"int"+arg.bits+"_t",(sign||"i")+arg.bits,arg.bits>32?"bigint":"number");
      }
      case "Custom": {
        if(arg.id==="bool") return triple("bool","bool","boolean");
        if(arg.id==="utf8") {
          const t=unwrap(arg.type);
          if(t.BoundedList?.maxCount===80){headers.add("psibase/Memo.hpp"); return triple("psibase::Memo","psibase::Memo","string")}
          if(t.BoundedList) {
            const max=num(t.BoundedList.maxCount);
            return triple("std::string","psio::pssz::BoundedString<"+max+">","string","utf8 | max<"+max+">");
          }
          if(!t.List)fail("unsupported UTF-8 string");
          return triple("std::string","String","string","utf8");
        }
        if(arg.id==="string")return triple("std::string","psio::pssz::RawString","Uint8Array");
        if(arg.id==="hex")return {...inner(),ts:"Uint8Array"};
        if(!custom.has(arg.id))fail("unsupported custom type " + arg.id);
        const [cpp,rs,ts,header]=custom.get(arg.id);
        if(header)headers.add(header);
        if(arg.id==="time-point-seconds"&&unwrap(arg.type).Int?.bits===32)
          return triple("psibase::TimePointSec32","psibase::TimePointSec32","bigint");
        return triple(cpp,rs,ts);
      }
      case "Tuple": {
        const v=arg.members.map(t=>render(t,depth+1));
        if(v.some(item=>item.attr))fail("unsupported tuple annotation");
        return triple("std::tuple<"+v.map(i=>i.cpp).join(", ")+">","("+v.map(i=>i.rs).join(", ")+(v.length===1?",":"")+")","["+v.map(i=>i.ts).join(", ")+"]");
      }
      case "Nested": {
        const v=inner();
        if(v.attr || Object.keys(arg).length!==1)fail("unsupported nested value policy");
        return triple("psio::nested<"+v.cpp+">","psio::pssz::Nested<"+v.rs+">",v.ts);
      }
      case "Option": {
        const v=inner();
        return triple("std::optional<"+v.cpp+">","Option<"+v.rs+">",v.ts+" | null",v.attr);
      }
      case "Array":
      case "BoundedList":
      case "List": {
        const v=inner(), array=kind==="Array";
        const size=array?num(arg.len):0;
        if(kind==="BoundedList") {
          const max=num(arg.maxCount);
          return triple("std::vector<"+v.cpp+">","psio::pssz::BoundedList<"+v.rs+", "+max+">","ReadonlyArray<"+v.ts+">",
            "max<"+max+">"+(v.attr?" | element("+v.attr+")":""));
        }
        return triple(array?"std::array<"+v.cpp+", "+size+">":"std::vector<"+v.cpp+">",
          array?"["+v.rs+"; "+size+"]":"Vec<"+v.rs+">",
          "ReadonlyArray<"+v.ts+">", v.attr?"element("+v.attr+")":"");
      }
      default: fail("unsupported PSIO type " + kind);
    }
  }
  function members(obj,depth=0,params=false) {
    if(!Array.isArray(obj?.members))fail("expected named parameters");
    const seenNames = new Set();
    const positional=params && attribute(obj.attributes,"tuple")==="positional";
    return obj.members.map((f,i)=>{
      const name=positional&&f.name===String(i)?"arg"+i:identifier(f.name);
      if(seenNames.has(local(name)))fail("duplicate member " + name);
      seenNames.add(local(name));
      if(f.attributes?.some(a=>a.name!=="default"))fail("unsupported attribute on "+name);
      const type=render(f.type,depth+1);
      const val=attribute(f.attributes,"default");
      const tags=type.attr?[type.attr]:[];
      if(val!=null)tags.push("psio::spec::default_val<"+num(val)+">");
      const reflected=params?name:local(name);
      return { name,type,annotated:tags.length?"attr("+reflected+", "+tags.join(" | ")+")":reflected,
        annotation:val!=null?"#[psio(default = "+num(val)+")] ":"" };
    });
  }
  function typeFlags(attributes) {
    const cpp=[],rust=[];
    for(const {name,value} of attributes??[]) {
      if(name==="definitionWillNotChange") {
        cpp.push("definitionWillNotChange()");
        rust.push("definition_will_not_change");
      } else if (name==="maxDynamicData"||name==="maxFields") {
        cpp.push(name+"("+num(value)+")");
        rust.push((name==="maxFields"?"max_fields":"max_dynamic_data")+" = "+num(value));
      } else if(name!=="tuple") fail("unsupported record attribute " + name);
    }
    return {cpp,rust};
  }
  const actions = [], events = [];
  for(const group of ["actions","history","merkle"]) {
    for(const name of names(schema[group])) {
      const action = schema[group][name];
      identifier(name);
      const obj = unwrap(group==="actions"?action.params:action.type)?.Object;
      const args = members(obj,0,true);
      const result = action.result ? {...render(action.result)} : triple("void","()","void");
      if(schema.service==="transact" && name==="runAs" && result.cpp==="std::vector<std::uint8_t>")result.cpp="std::vector<char>";
      const flags = typeFlags(obj.attributes);
      const reflectArgs=[local(name),...(attribute(obj.attributes,"tuple")==="positional"?[]:args.map(a=>a.annotated)),...flags.cpp];
      if(result.attr)reflectArgs.push("returns("+result.attr+")");
      const c=result.cpp+" "+local(name)+"("+args.map(a=>a.type.cpp+" "+local(a.name)).join(", ")+");";
      const r=(group==="actions"?"#[action]\n    fn ":"#[event("+group+")]\n    pub fn ")+rustName(name)+"("+args.map(a=>rustName(a.name)+": "+a.type.rs).join(", ")+")"+(action.result?" -> "+result.rs:"")+" { unimplemented!() }";
      const t=name+"("+args.map(a=>a.name+": "+a.type.ts).join(", ")+"): "+result.ts+";";
      const named = name+"("+(args.length?"args: { "+args.map(a=>a.name+": "+a.type.ts).join("; ")+" }":"")+"): Promise<"+result.ts+">;";
      (group==="actions"?actions:events).push({group,name,c,r,t,named,reflection:"method("+reflectArgs.join(", ")+")"});
    }
  }
  const eventDefs=[],eventReflect=[];
  for(const group of ["history","merkle"]) {
    const items=events.filter(a=>a.group===group);
    if (!items.length) continue;
    eventDefs.push("    struct "+group[0].toUpperCase()+group.slice(1)+" {\n"+items.map(a=>"      "+a.c).join("\n")+"\n    };");
    eventReflect.push("PSIBASE_REFLECT_"+group.toUpperCase()+"_EVENTS("+title+", "+items.map(a=>a.reflection).join(", ")+")");
  }
  const cppSource=[
    "// Generated from the deployed PSIO service contract.",
    "#pragma once", ...["array","cstdint","optional","string","tuple","type_traits","utility","vector",...[...headers].sort()].map(h=>"#include <"+h+">"),
    "", "namespace pside::interfaces::"+ns+" {", ...cpp,
    "", "struct "+title+" : psibase::Service {",
    '  static constexpr auto service = psibase::AccountNumber("'+schema.service+'");',
    ...actions.map(a=>"  "+a.c),
    ...(eventDefs.length?["  struct Events {",...eventDefs,"  };"]:[]),
    "};",reflect(title,actions,"PSIO_REFLECT("+[title,...actions.map(a=>a.reflection)].join(",\n  ")+")",true),
    ...eventReflect,matcher(title),"}",""
  ].join("\n");
  const rustSource=[
    "// Generated from the deployed PSIO service contract.",
    "#![allow(non_snake_case)]","",...rust,"",
    '#[psibase::service(name = "'+schema.service+'", dispatch = false)]',
    "#[allow(unused_variables, unused_imports)]", "pub mod Service {","    use super::*;",
    ...[...actions,...events].map(a=>"    "+a.r),"}",""
  ].join("\n");
  const tsSource=[
    "// TypeScript declarations for decoded PSIO calls.",
    ...ts,"export interface "+title+"Actions {",
    ...actions.map(a=>"  "+a.t),"}","",
    "/** Named service operations for an authorized adapter. No signing authority is implied. */",
    "export interface Service {",...actions.map(a=>"  "+a.named),"}",""
  ].join("\n");
  const cargo='[package]\nname = "pside-'+stem+'"\nversion = "0.1.0"\nedition = "2021"\npublish = false\n\n[dependencies]\npsibase.workspace = true\npsio.workspace = true\nserde.workspace = true\n';
  const files = new Map([
    ["cpp/include/services/user/"+title+".hpp",encoder.encode(cppSource)],
    ["rust/Cargo.toml",encoder.encode(cargo+(events.length?"async-graphql.workspace = true\n":""))],
    ["rust/src/lib.rs",encoder.encode(rustSource)],
    ["typescript/index.d.ts",encoder.encode(tsSource)],
  ]);
  if(vectors)files.set("vectors/pssz.json",encoder.encode(testVectors(schema,lookup,unwrap)));
  return files;
}
