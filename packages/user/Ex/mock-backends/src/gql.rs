//! The little of GraphQL the mocks read: one operation, fields with
//! aliases, arguments (integers, strings, enum words, booleans, lists) and
//! selection sets. No variables, fragments or directives: a query that
//! uses one is refused, as a query the real service does not know is.

use serde_json::{Map, Value};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq)]
pub enum Arg {
    Int(i64),
    Str(String),
    Word(String),
    Bool(bool),
    List(Vec<Arg>),
    Null,
}

impl Arg {
    /// An unsigned number: written as a number, or as its decimal digits.
    pub fn number(&self) -> Option<u64> {
        match self {
            Arg::Int(n) => u64::try_from(*n).ok(),
            Arg::Str(s) => s.parse().ok(),
            _ => None,
        }
    }
    pub fn word(&self) -> Option<&str> {
        match self {
            Arg::Word(w) | Arg::Str(w) => Some(w),
            _ => None,
        }
    }
    pub fn list(&self) -> Option<&[Arg]> {
        match self {
            Arg::List(items) => Some(items),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    /// The key of the answer: the alias, or the name.
    pub key: String,
    pub name: String,
    pub args: BTreeMap<String, Arg>,
    pub fields: Vec<Field>,
}

impl Field {
    pub fn number(&self, name: &str) -> Option<u64> {
        self.args.get(name).and_then(Arg::number)
    }
    pub fn need(&self, name: &str) -> Result<u64, String> {
        self.number(name)
            .ok_or_else(|| format!("{}: argument {name} is missing", self.name))
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Name(String),
    Int(i64),
    Str(String),
    Punct(char),
}

fn tokens(text: &str) -> Result<Vec<Token>, String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            c if c.is_whitespace() || c == ',' => i += 1,
            '#' => {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
            }
            '{' | '}' | '(' | ')' | ':' | '[' | ']' => {
                out.push(Token::Punct(c));
                i += 1;
            }
            '"' => {
                let mut s = String::new();
                i += 1;
                loop {
                    match chars.get(i) {
                        None => return Err("a string does not end".into()),
                        Some('"') => break,
                        Some('\\') => {
                            i += 1;
                            s.push(*chars.get(i).ok_or("a string does not end")?);
                        }
                        Some(c) => s.push(*c),
                    }
                    i += 1;
                }
                i += 1;
                out.push(Token::Str(s));
            }
            c if c.is_ascii_digit() || c == '-' => {
                let start = i;
                i += 1;
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1;
                }
                let digits: String = chars[start..i].iter().collect();
                out.push(Token::Int(
                    digits
                        .parse()
                        .map_err(|_| format!("{digits} is no number"))?,
                ));
            }
            c if c.is_ascii_alphabetic() || c == '_' => {
                let start = i;
                while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                    i += 1;
                }
                out.push(Token::Name(chars[start..i].iter().collect()));
            }
            other => return Err(format!("{other} is not read by this service")),
        }
    }
    Ok(out)
}

struct Parser {
    tokens: Vec<Token>,
    at: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.at)
    }
    fn next(&mut self) -> Option<Token> {
        self.at += 1;
        self.tokens.get(self.at - 1).cloned()
    }
    fn take(&mut self, c: char) -> bool {
        if self.peek() == Some(&Token::Punct(c)) {
            self.at += 1;
            return true;
        }
        false
    }
    fn expect(&mut self, c: char) -> Result<(), String> {
        match self.take(c) {
            true => Ok(()),
            false => Err(format!("{c} expected")),
        }
    }
    fn name(&mut self) -> Result<String, String> {
        match self.next() {
            Some(Token::Name(n)) => Ok(n),
            other => Err(format!("a name expected, not {other:?}")),
        }
    }
    fn arg(&mut self) -> Result<Arg, String> {
        Ok(match self.next() {
            Some(Token::Int(n)) => Arg::Int(n),
            Some(Token::Str(s)) => Arg::Str(s),
            Some(Token::Name(n)) => match n.as_str() {
                "true" => Arg::Bool(true),
                "false" => Arg::Bool(false),
                "null" => Arg::Null,
                _ => Arg::Word(n),
            },
            Some(Token::Punct('[')) => {
                let mut items = Vec::new();
                while !self.take(']') {
                    items.push(self.arg()?);
                }
                Arg::List(items)
            }
            other => return Err(format!("a value expected, not {other:?}")),
        })
    }
    fn selection(&mut self) -> Result<Vec<Field>, String> {
        self.expect('{')?;
        let mut fields = Vec::new();
        while !self.take('}') {
            let first = self.name()?;
            let (key, name) = match self.take(':') {
                true => (first, self.name()?),
                false => (first.clone(), first),
            };
            let mut args = BTreeMap::new();
            if self.take('(') {
                while !self.take(')') {
                    let arg = self.name()?;
                    self.expect(':')?;
                    args.insert(arg, self.arg()?);
                }
            }
            let fields_of = match self.peek() {
                Some(Token::Punct('{')) => self.selection()?,
                _ => Vec::new(),
            };
            fields.push(Field {
                key,
                name,
                args,
                fields: fields_of,
            });
        }
        Ok(fields)
    }
}

/// The operation's selection.
pub fn parse(text: &str) -> Result<Vec<Field>, String> {
    let mut p = Parser {
        tokens: tokens(text)?,
        at: 0,
    };
    if p.peek() == Some(&Token::Name("query".into())) {
        p.at += 1;
        if matches!(p.peek(), Some(Token::Name(_))) {
            p.at += 1;
        }
    }
    let fields = p.selection()?;
    match p.peek() {
        None => Ok(fields),
        Some(more) => Err(format!("{more:?} after the operation")),
    }
}

/// What `fields` select of a whole value: an object keeps the fields named
/// (under their keys), a list is selected item by item. A field the value
/// has not is refused: the schema has no such field.
pub fn select(whole: &Value, fields: &[Field]) -> Result<Value, String> {
    match whole {
        Value::Array(items) => Ok(Value::Array(
            items
                .iter()
                .map(|item| select(item, fields))
                .collect::<Result<_, _>>()?,
        )),
        Value::Object(members) => {
            if fields.is_empty() {
                return Err("an object needs a selection".into());
            }
            let mut out = Map::new();
            for field in fields {
                let value = members
                    .get(&field.name)
                    .ok_or_else(|| format!("no field {}", field.name))?;
                let value = match value {
                    Value::Object(_) | Value::Array(_) if !field.fields.is_empty() => {
                        select(value, &field.fields)?
                    }
                    Value::Object(_) => return Err(format!("{} needs a selection", field.name)),
                    Value::Array(items) if items.iter().any(Value::is_object) => {
                        return Err(format!("{} needs a selection", field.name))
                    }
                    other => other.clone(),
                };
                out.insert(field.key.clone(), value);
            }
            Ok(Value::Object(out))
        }
        other => Ok(other.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_alias_an_enum_word_a_list_and_a_nested_selection_are_read() {
        let fields = parse("query { public { bids: book(market: 3, side: BUY, after: \"17\") { edges { node { remaining } } } spot(tokens: [1, 2]) } }").unwrap();
        let public = &fields[0];
        assert_eq!(
            (
                public.fields[0].key.as_str(),
                public.fields[0].name.as_str()
            ),
            ("bids", "book")
        );
        assert_eq!(public.fields[0].args["side"], Arg::Word("BUY".into()));
        assert_eq!(public.fields[0].number("after"), Some(17));
        assert_eq!(
            public.fields[1].args["tokens"],
            Arg::List(vec![Arg::Int(1), Arg::Int(2)])
        );
        assert_eq!(
            public.fields[0].fields[0].fields[0].fields[0].name,
            "remaining"
        );
    }

    #[test]
    fn a_field_the_value_has_not_is_refused_and_only_what_is_selected_is_given() {
        let whole = json!({ "a": 1, "b": { "c": 2, "d": 3 }, "l": [{ "c": 1, "d": 2 }] });
        let got = select(&whole, &parse("{ a b { d } l { c } }").unwrap()).unwrap();
        assert_eq!(got, json!({ "a": 1, "b": { "d": 3 }, "l": [{ "c": 1 }] }));
        assert!(select(&whole, &parse("{ nothing }").unwrap()).is_err());
        assert!(select(&whole, &parse("{ b }").unwrap()).is_err());
    }
}
