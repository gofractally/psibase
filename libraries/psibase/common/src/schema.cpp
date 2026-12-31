#include <psibase/schema.hpp>

#include <psibase/ContentId.hpp>
#include <psibase/TokenName.hpp>
#include <psibase/TokenNumbers.hpp>
#include <psibase/check.hpp>
#include <psibase/crypto.hpp>

namespace st = psio::schema_types;

namespace
{
   // A DECIMAL ON THE WIRE (`UserService::Decimal`; in Rust
   // `psibase::services::token_types::Decimal`): the record of a quantity,
   // which is itself the record of one 64-bit number, and of the number of
   // the quantity's digits that are decimal places, 0 to 8. The type is the
   // Tokens package's (<services/user/tokenTypes.hpp>), which this library
   // does not include, so its handler is written here over these two, which
   // are its members as the wire has them. tests/rust_twins.cpp holds this
   // handler to the type's own bytes and text, and to Rust's.
   struct DecimalQuantityWire
   {
      std::uint64_t value = 0;
      PSIO_REFLECT(DecimalQuantityWire, value)
   };
   struct DecimalWire
   {
      DecimalQuantityWire quantity;
      std::uint8_t        precision = 0;
      PSIO_REFLECT(DecimalWire, quantity, precision)
   };
   constexpr std::uint8_t decimalMaxPrecision = 8;

   // The words of `Precision`'s own invariant, in C++ and in Rust.
   psio::codec_status decimalPrecisionOutOfRange(std::uint8_t precision)
   {
      return psio::codec_fail_owned("Value " + std::to_string(precision) +
                                        " outside allowed Precision range: 0 to " +
                                        std::to_string(decimalMaxPrecision),
                                    0, "Precision");
   }

   psio::codec_status decimalRead(std::span<const char> pssz, DecimalWire& value)
   {
      bool unknown = false;
      if (auto status = psio::decode_pssz_checked(psio::pssz{}, pssz, value, unknown); !status.ok())
         return status;
      if (value.precision > decimalMaxPrecision)
         return decimalPrecisionOutOfRange(value.precision);
      return psio::codec_ok();
   }

   // The quantity written with exactly `precision` digits after the point,
   // and no point at precision 0: what `Decimal::str()` writes ("12.50" is
   // 1250 at 2, "0.0005" is 5 at 4, "7" is 7 at 0).
   psio::codec_status decimalToText(std::span<const char> pssz, std::string& text)
   {
      DecimalWire value;
      if (auto status = decimalRead(pssz, value); !status.ok())
         return status;
      std::string digits = std::to_string(value.quantity.value);
      if (value.precision == 0)
      {
         text += digits;
         return psio::codec_ok();
      }
      if (digits.size() <= value.precision)
         digits.insert(0, value.precision + 1 - digits.size(), '0');
      const std::size_t whole = digits.size() - value.precision;
      text.append(digits, 0, whole);
      text += '.';
      text.append(digits, whole, value.precision);
      return psio::codec_ok();
   }

   // Every spelling `Decimal::parse` reads, and Rust's `FromStr`: digits
   // with at most one point, at least one digit, at most 8 digits after the
   // point, and a quantity that fits 64 bits. The digits after the point
   // are the precision ("12.5" and "12.50" are two values); a missing whole
   // part (".5"), a trailing point ("5.") and leading zeros are read.
   psio::codec_status decimalFromText(std::string_view text, std::vector<char>& pssz)
   {
      const auto notOne = []
      { return psio::codec_fail("Decimal: not a decimal number", 0, "Decimal"); };
      const auto             dot      = text.find('.');
      const std::string_view whole    = text.substr(0, dot);
      const std::string_view fraction = dot == std::string_view::npos ? std::string_view{}
                                                                      : text.substr(dot + 1);
      constexpr std::uint64_t max = ~std::uint64_t{0};
      if (whole.empty() && fraction.empty())
         return notOne();
      if (fraction.size() > decimalMaxPrecision)
         return notOne();
      auto number = [](std::string_view digits, std::uint64_t& out)
      {
         out = 0;
         for (char c : digits)
         {
            if (c < '0' || c > '9')
               return false;
            const std::uint64_t digit = static_cast<std::uint64_t>(c - '0');
            if (out > (max - digit) / 10)
               return false;
            out = out * 10 + digit;
         }
         return true;
      };
      std::uint64_t wholeValue    = 0;
      std::uint64_t fractionValue = 0;
      if (!number(whole, wholeValue) || !number(fraction, fractionValue))
         return notOne();
      std::uint64_t scale = 1;
      for (std::size_t i = 0; i < fraction.size(); ++i)
         scale *= 10;
      if (wholeValue > max / scale)
         return notOne();
      const std::uint64_t scaled = wholeValue * scale;
      if (fractionValue > max - scaled)
         return notOne();
      const DecimalWire value{{scaled + fractionValue},
                              static_cast<std::uint8_t>(fraction.size())};
      return psio::encode_pssz_checked(psio::pssz{}, value, pssz);
   }

   // Whether bytes of the wire are a decimal: a precision above 8 is none.
   psio::codec_status decimalCheck(std::span<const char> pssz)
   {
      DecimalWire value;
      return decimalRead(pssz, value);
   }
}  // namespace

psio::pssz_ir::CustomHandlers psibase::psibase_types()
{
   psio::pssz_ir::CustomHandlers result;
   result.add<AccountNumber>();
   result.add<MethodNumber>();
   result.add<TokenName>();
   result.add<ContentId>();
   result.add<Amount>();
   result.add<Volume>();
   result.add<Tag>();
   result.add<Seq>();
   result.add<Checksum256>();
   result.add("Decimal", psio::pssz_ir::CustomHandlers::Handler{
                             .to_text = decimalToText, .from_text = decimalFromText, .check = decimalCheck});
   return result;
}

const st::AnyType* psibase::getFieldType(const st::Schema&              schema,
                                         const st::AnyType&             type,
                                         std::span<const std::uint32_t> path,
                                         const char*&                   msg)
{
   // Named types and custom wrappers are followed; a schema that passed
   // validate_schema has no alias cycle, and the hop count bounds one that
   // did not.
   auto peel = [&](const st::AnyType* t) -> const st::AnyType*
   {
      for (std::size_t hops = 0; t && hops <= 2 * schema.types.size() + 64; ++hops)
      {
         if (std::holds_alternative<st::Type>(t->value))
            t = t->resolve(schema);
         else if (auto* custom = std::get_if<st::Custom>(&t->value))
            t = custom->type.get();
         else
            return t;
      }
      return nullptr;
   };
   const st::AnyType* result = &type;
   for (auto idx : path)
   {
      result = peel(result);
      if (!result)
      {
         msg = "Failed to resolve type";
         return nullptr;
      }
      auto member = [&](const auto& members) -> const st::AnyType*
      {
         if (idx >= members.size())
         {
            msg = "Field index out of range";
            return nullptr;
         }
         return members[idx].type.get();
      };
      if (auto* object = std::get_if<st::Object>(&result->value))
         result = member(object->members);
      else if (auto* record = std::get_if<st::Struct>(&result->value))
         result = member(record->members);
      else if (auto* tuple = std::get_if<st::Tuple>(&result->value))
      {
         if (idx >= tuple->members.size())
         {
            msg = "Field index out of range";
            return nullptr;
         }
         result = tuple->members[idx].get();
      }
      else
      {
         msg = "Can only extract fields of Tuple, Struct, or Object";
         return nullptr;
      }
      if (!result)
      {
         msg = "Failed to resolve type";
         return nullptr;
      }
   }
   return result;
}

namespace
{
   // A node outside `types.types` (an action's parameters, a row type) is
   // well-formed when its metadata is: auto_width checks exactly that.
   void checkType(const st::Schema& types, const st::AnyType& type, std::string_view what)
   {
      std::size_t width = 0;
      if (auto status = psio::pssz_ir::auto_width(types, type, width); !status.ok())
         psibase::abortMessage("Invalid schema: " + std::string(what) + ": " +
                               std::string(status.error().what));
   }

   void checkEvents(const st::Schema& types, const psibase::ServiceSchema::EventMap& events)
   {
      for (const auto& [name, type] : events)
      {
         checkType(types, type.type, "event " + name);
         if (type.access != "public" && type.access != "private")
         {
            psibase::abortMessage("Invalid access: " + type.access);
         }
      }
   }
}  // namespace

auto psibase::ServiceSchema::findAction(MethodNumber method) const -> const ActionMap::value_type*
{
   // The exact name first: the usual case, and the map is ordered by name.
   if (auto pos = actions.find(method.str());
       pos != actions.end() && MethodNumber{pos->first} == method)
      return &*pos;
   for (const auto& entry : actions)
      if (MethodNumber{entry.first} == method)
         return &entry;
   return nullptr;
}

auto psibase::ServiceSchema::findEvent(psibase::EventDb db,
                                       MethodNumber     event) const -> const EventMap::value_type*
{
   const EventMap* events = nullptr;
   switch (db)
   {
      case psibase::EventDb::merkleEvent:
         events = &merkle;
         break;
      case psibase::EventDb::historyEvent:
         events = &history;
         break;
      default:
         return nullptr;
   }
   if (auto pos = events->find(event.str());
       pos != events->end() && MethodNumber{pos->first} == event)
      return &*pos;
   for (const auto& entry : *events)
      if (MethodNumber{entry.first} == event)
         return &entry;
   return nullptr;
}

const st::AnyType* psibase::ServiceSchema::getType(bool             canReadPrivate,
                                                   psibase::EventDb db,
                                                   MethodNumber     event) const
{
   if (const auto* found = findEvent(db, event);
       found && (canReadPrivate || found->second.access == "public"))
      return &found->second.type;
   return nullptr;
}

std::vector<const st::AnyType*> psibase::ServiceSchema::eventTypes() const
{
   std::vector<const st::AnyType*> result;
   for (const auto* m : {&history, &merkle})
   {
      for (const auto& [_, type] : *m)
      {
         result.push_back(&type.type);
      }
   }
   return result;
}

void psibase::ServiceSchema::checkValid() const
{
   if (auto status = psio::pssz_ir::validate_schema(types); !status.ok())
      abortMessage("Invalid schema: " + std::string(status.error().what));
   for (const auto& [name, type] : actions)
   {
      checkType(types, *type.params, "action " + name);
      if (type.result)
         checkType(types, **type.result, "result of action " + name);
   }
   checkEvents(types, history);
   checkEvents(types, merkle);
   if (database)
   {
      for (const auto& [name, db] : *database)
      {
         for (const TableInfo& table : db)
         {
            checkType(types, table.type, "table " + name + "::" + table.str());
            for (const IndexInfo& index : table.indexes)
            {
               for (const FieldId& field : index)
               {
                  const char* msg = nullptr;
                  if (!getFieldType(types, table.type, field.path, msg))
                     abortMessage("In table " + name + "::" + table.str() + ": " + msg);
                  if (field.type)
                     checkType(types, *field.type, "key of table " + name + "::" + table.str());
               }
            }
         }
      }
   }
}
