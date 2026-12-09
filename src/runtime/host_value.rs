use std::{cell::RefCell, collections::HashMap, rc::Rc};

use crate::{
    compiler::{qualified_name::QualifiedName, weaves::Weave},
    values::{
        Value,
        deck::DeckObject,
        sign::{SignInfo, SignObject, SignSchema},
        vault::VaultObject,
    },
};

/// A value as it crosses between Eira and a host. Plain data, safe to send between threads.
#[derive(Debug, Clone, PartialEq)]
pub enum HostValue {
    Empty,
    Num(f64),
    Text(String),
    Truth(bool),
    List(Vec<HostValue>),
    /// Ordered entries. Keys are Num, Text or Truth.
    Map(Vec<(HostValue, HostValue)>),
}

impl HostValue {
    pub fn kind(&self) -> &'static str {
        match self {
            HostValue::Empty => "Empty",
            HostValue::Num(_) => "Num",
            HostValue::Text(_) => "Text",
            HostValue::Truth(_) => "Truth",
            HostValue::List(_) => "List",
            HostValue::Map(_) => "Map",
        }
    }
}

/// An ethereal spell a program casts, which the host must provide.
#[derive(Debug, Clone, PartialEq)]
pub struct HostImport {
    /// Full name, like `provins.network.get`
    pub name: String,
    pub reagents: Vec<Weave>,
    /// A `Promise<T>` release makes the spell async.
    pub release: Weave,
}

/// What the runtime needs to build a sign from a host map.
#[derive(Debug, Clone)]
pub struct SignLayout {
    pub schema: Rc<SignSchema>,
    pub field_weaves: Vec<Weave>,
}

/// Sign layouts by the sign's full name, like `sdk.net.Response`.
pub type SignLayouts = HashMap<String, SignLayout>;

/// Layouts for every sign the ethereal spells can pass or release, and the signs inside those.
pub fn sign_layouts(imports: &[HostImport], signs: &HashMap<QualifiedName, SignInfo>) -> SignLayouts {
    let mut layouts = SignLayouts::new();
    for import in imports {
        for reagent in &import.reagents {
            add_sign_layouts(reagent, signs, &mut layouts);
        }
        add_sign_layouts(&import.release, signs, &mut layouts);
    }
    layouts
}

fn add_sign_layouts(weave: &Weave, signs: &HashMap<QualifiedName, SignInfo>, layouts: &mut SignLayouts) {
    match weave {
        Weave::Sign(id) => {
            // already added, which also stops signs that contain themselves
            if layouts.contains_key(&id.full()) {
                return;
            }
            let Some(info) = signs.get(id) else {
                return;
            };

            let mut field_weaves = vec![];
            for field in &info.schema.field_names {
                field_weaves.push(info.marks[field].clone());
            }

            let layout = SignLayout {
                schema: Rc::new(info.schema.clone()),
                field_weaves: field_weaves.clone(),
            };
            layouts.insert(id.full(), layout);

            for field_weave in &field_weaves {
                add_sign_layouts(field_weave, signs, layouts);
            }
        }
        Weave::Deck(inner, _) | Weave::Maybe(inner) | Weave::Promise(inner) => {
            add_sign_layouts(inner, signs, layouts);
        }
        Weave::Vault(key, value, _) => {
            add_sign_layouts(key, signs, layouts);
            add_sign_layouts(value, signs, layouts);
        }
        _ => {}
    }
}

/// Include sign parameters of plugin spells the host can invoke by name.
pub(crate) fn add_cast_layouts(constants: &[Value], signs: &HashMap<QualifiedName, SignInfo>, layouts: &mut SignLayouts) {
    for value in constants {
        if let Value::Closure(closure) = value {
            for weave in &closure.spell.reagent_weaves {
                add_sign_layouts(weave, signs, layouts);
            }
            add_cast_layouts(&closure.spell.constants, signs, layouts);
        }
    }
}

/// Converts an Eira value for the host.
pub fn to_host(value: &Value) -> Result<HostValue, String> {
    to_host_with_depth(value, usize::MAX)
}

/// Bounds recursive conversion when serializing into a depth-limited host format.
pub fn to_host_with_depth(value: &Value, remaining: usize) -> Result<HostValue, String> {
    let child = |item: &Value| {
        let depth = remaining.checked_sub(1).ok_or("Host value exceeds maximum nesting depth.")?;
        to_host_with_depth(item, depth)
    };
    match value {
        Value::Emptiness => Ok(HostValue::Empty),
        Value::Number(n) => Ok(HostValue::Num(*n)),
        Value::String(s) => Ok(HostValue::Text(s.to_string())),
        Value::Bool(b) => Ok(HostValue::Truth(*b)),
        Value::Deck(deck) => {
            let mut items = Vec::new();
            for item in deck.items.borrow().iter() {
                items.push(child(item)?);
            }
            Ok(HostValue::List(items))
        }
        Value::Vault(vault) => {
            let mut entries = Vec::new();
            for (key, item) in vault.entries() {
                entries.push((child(&key)?, child(&item)?));
            }
            Ok(HostValue::Map(entries))
        }
        Value::Sign(sign) => {
            let sign = sign.borrow();
            let mut entries = Vec::new();
            for (name, mark) in sign.schema.field_names.iter().zip(sign.marks.iter()) {
                entries.push((HostValue::Text(name.clone()), child(mark)?));
            }
            Ok(HostValue::Map(entries))
        }
        Value::Closure(_) | Value::Spell(_) | Value::NativeSpell(_) => {
            Err("A spell cannot be passed to the host.".to_string())
        }
        Value::Promise(_) => Err("A promise cannot be passed to the host.".to_string()),
        Value::Range(_, _) => Err("A range cannot be passed to the host.".to_string()),
        Value::Iterator(_) => Err("An iterator cannot be passed to the host.".to_string()),
        Value::SignSchema(_) => Err("A sign schema cannot be passed to the host.".to_string()),
    }
}

/// Converts a host value into an Eira value of `weave`, checking that it fits.
/// `path` names the value in error messages, like `result` or `result.status`.
pub fn from_host(
    value: HostValue,
    weave: &Weave,
    signs: &SignLayouts,
    path: &str,
) -> Result<Value, String> {
    match (weave, value) {
        (Weave::Num, HostValue::Num(n)) => Ok(Value::Number(n)),
        (Weave::Text, HostValue::Text(s)) => Ok(Value::String(Rc::new(s))),
        (Weave::Truth, HostValue::Truth(b)) => Ok(Value::Bool(b)),
        (Weave::Empty, HostValue::Empty) => Ok(Value::Emptiness),
        (Weave::Maybe(_), HostValue::Empty) => Ok(Value::Emptiness),
        (Weave::Maybe(inner), value) => from_host(value, inner, signs, path),
        (Weave::Deck(inner, capacity), HostValue::List(items)) => {
            if let Some(capacity) = capacity {
                if items.len() > *capacity {
                    return Err(format!(
                        "{path}: {} items do not fit a deck with capacity {capacity}.",
                        items.len()
                    ));
                }
            }
            let mut values = Vec::with_capacity(items.len());
            for (i, item) in items.into_iter().enumerate() {
                values.push(from_host(item, inner, signs, &format!("{path}[{i}]"))?);
            }
            Ok(Value::Deck(Rc::new(DeckObject::new(values, *capacity))))
        }
        (Weave::Vault(key_weave, value_weave, limit), HostValue::Map(entries)) => {
            let vault = VaultObject::new(*limit, entries.len())?;
            for (key, item) in entries {
                let key = from_host(key, key_weave, signs, &format!("{path} key"))?;
                let item = from_host(item, value_weave, signs, &format!("{path} value"))?;
                vault
                    .insert(&key, item)
                    .map_err(|error| format!("{path}: {error}"))?;
            }
            Ok(Value::Vault(Rc::new(vault)))
        }
        (Weave::Sign(name), HostValue::Map(entries)) => sign_from_host(name, entries, signs, path),
        (weave, value) => Err(format!(
            "{path}: expected {}, got {}.",
            weave.get_name(),
            value.kind()
        )),
    }
}

/// Builds a sign from a map keyed by field names. Missing `Maybe` fields become empty.
fn sign_from_host(
    id: &QualifiedName,
    entries: Vec<(HostValue, HostValue)>,
    signs: &SignLayouts,
    path: &str,
) -> Result<Value, String> {
    let name = id.full();
    let Some(layout) = signs.get(&name) else {
        return Err(format!("{path}: the sign '{name}' is not known to the runtime."));
    };

    let mut sign = SignObject::new(Rc::clone(&layout.schema));
    let mut filled = vec![false; layout.schema.field_count()];

    for (key, item) in entries {
        let HostValue::Text(field) = key else {
            return Err(format!("{path}: fields of '{name}' must be named with Text keys."));
        };
        let Some(index) = layout.schema.get_field_index(field.clone()) else {
            return Err(format!("{path}: '{name}' has no field '{field}'."));
        };
        let Some(field_weave) = layout.field_weaves.get(index) else {
            return Err(format!("{path}: the layout of '{name}' is incomplete."));
        };
        let value = from_host(item, field_weave, signs, &format!("{path}.{field}"))?;
        sign.set_field(index, value)?;
        filled[index] = true;
    }

    for (index, was_filled) in filled.iter().enumerate() {
        let is_optional = matches!(layout.field_weaves.get(index), Some(Weave::Maybe(_)));
        if !was_filled && !is_optional {
            return Err(format!(
                "{path}: field '{}' of '{name}' is missing.",
                layout.schema.field_names[index]
            ));
        }
    }

    Ok(Value::Sign(Rc::new(RefCell::new(sign))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(s: &str) -> HostValue {
        HostValue::Text(s.to_string())
    }

    fn response_layouts() -> SignLayouts {
        let mut schema = SignSchema::new("Response".to_string());
        schema.add_field("status".to_string());
        schema.add_field("body".to_string());
        schema.add_field("error".to_string());

        let mut signs = SignLayouts::new();
        signs.insert(
            "Response".to_string(),
            SignLayout {
                schema: Rc::new(schema),
                field_weaves: vec![
                    Weave::Num,
                    Weave::Text,
                    Weave::Maybe(Box::new(Weave::Text)),
                ],
            },
        );
        signs
    }

    fn response(status: HostValue, body: HostValue) -> HostValue {
        HostValue::Map(vec![(text("status"), status), (text("body"), body)])
    }

    fn sign_weave() -> Weave {
        Weave::Sign(QualifiedName::new("", "Response"))
    }

    #[test]
    fn plain_values_round_trip() {
        let signs = SignLayouts::new();
        let cases = [
            (HostValue::Num(4.5), Weave::Num),
            (text("hi"), Weave::Text),
            (HostValue::Truth(true), Weave::Truth),
            (HostValue::Empty, Weave::Empty),
        ];
        for (host, weave) in cases {
            let value = from_host(host.clone(), &weave, &signs, "result").unwrap();
            assert_eq!(to_host(&value).unwrap(), host);
        }
    }

    #[test]
    fn maybe_accepts_empty_and_its_inner_weave() {
        let signs = SignLayouts::new();
        let weave = Weave::Maybe(Box::new(Weave::Num));
        assert_eq!(from_host(HostValue::Empty, &weave, &signs, "result").unwrap(), Value::Emptiness);
        assert_eq!(from_host(HostValue::Num(2.0), &weave, &signs, "result").unwrap(), Value::Number(2.0));
    }

    #[test]
    fn wrong_weave_names_the_path() {
        let error = from_host(text("x"), &Weave::Num, &SignLayouts::new(), "result").unwrap_err();
        assert_eq!(error, "result: expected Num, got Text.");
    }

    #[test]
    fn lists_become_decks_and_respect_capacity() {
        let signs = SignLayouts::new();
        let list = HostValue::List(vec![HostValue::Num(1.0), HostValue::Num(2.0)]);

        let value = from_host(list.clone(), &Weave::Deck(Box::new(Weave::Num), None), &signs, "result").unwrap();
        assert_eq!(to_host(&value).unwrap(), list);

        let error = from_host(list, &Weave::Deck(Box::new(Weave::Num), Some(1)), &signs, "result").unwrap_err();
        assert!(error.contains("2 items do not fit a deck with capacity 1"), "{error}");
    }

    #[test]
    fn deck_item_errors_name_the_index() {
        let list = HostValue::List(vec![HostValue::Num(1.0), text("two")]);
        let weave = Weave::Deck(Box::new(Weave::Num), None);
        let error = from_host(list, &weave, &SignLayouts::new(), "result").unwrap_err();
        assert_eq!(error, "result[1]: expected Num, got Text.");
    }

    #[test]
    fn maps_become_vaults() {
        let signs = SignLayouts::new();
        let weave = Weave::Vault(Box::new(Weave::Text), Box::new(Weave::Num), None);
        let map = HostValue::Map(vec![(text("a"), HostValue::Num(1.0))]);

        let value = from_host(map.clone(), &weave, &signs, "result").unwrap();
        assert_eq!(to_host(&value).unwrap(), map);
    }

    #[test]
    fn vault_limits_and_bad_keys_are_errors() {
        let signs = SignLayouts::new();
        let two = HostValue::Map(vec![
            (text("a"), HostValue::Num(1.0)),
            (text("b"), HostValue::Num(2.0)),
        ]);
        let limited = Weave::Vault(Box::new(Weave::Text), Box::new(Weave::Num), Some(1));
        assert!(from_host(two, &limited, &signs, "result").is_err());

        let nan_key = HostValue::Map(vec![(HostValue::Num(f64::NAN), HostValue::Num(1.0))]);
        let by_num = Weave::Vault(Box::new(Weave::Num), Box::new(Weave::Num), None);
        let error = from_host(nan_key, &by_num, &signs, "result").unwrap_err();
        assert!(error.contains("NaN"), "{error}");
    }

    #[test]
    fn maps_become_signs() {
        let signs = response_layouts();
        let value = from_host(response(HostValue::Num(200.0), text("ok")), &sign_weave(), &signs, "result").unwrap();

        let Value::Sign(sign) = &value else {
            panic!("expected a sign, got {value:?}");
        };
        let sign = sign.borrow();
        assert_eq!(sign.marks[0], Value::Number(200.0));
        assert_eq!(sign.marks[1], Value::String(Rc::new("ok".to_string())));
        // `error` is a Maybe and was left out, so it is empty
        assert_eq!(sign.marks[2], Value::Emptiness);
    }

    #[test]
    fn signs_go_to_the_host_as_maps_in_field_order() {
        let signs = response_layouts();
        let value = from_host(response(HostValue::Num(200.0), text("ok")), &sign_weave(), &signs, "result").unwrap();
        assert_eq!(
            to_host(&value).unwrap(),
            HostValue::Map(vec![
                (text("status"), HostValue::Num(200.0)),
                (text("body"), text("ok")),
                (text("error"), HostValue::Empty),
            ])
        );
    }

    #[test]
    fn sign_field_errors_name_the_field() {
        let signs = response_layouts();
        let error = from_host(response(text("200"), text("ok")), &sign_weave(), &signs, "result").unwrap_err();
        assert_eq!(error, "result.status: expected Num, got Text.");
    }

    #[test]
    fn missing_required_field_is_an_error() {
        let signs = response_layouts();
        let only_status = HostValue::Map(vec![(text("status"), HostValue::Num(200.0))]);
        let error = from_host(only_status, &sign_weave(), &signs, "result").unwrap_err();
        assert_eq!(error, "result: field 'body' of 'Response' is missing.");
    }

    #[test]
    fn unknown_field_is_an_error() {
        let signs = response_layouts();
        let mut entries = vec![(text("status"), HostValue::Num(200.0)), (text("body"), text("ok"))];
        entries.push((text("stauts"), HostValue::Num(1.0)));
        let error = from_host(HostValue::Map(entries), &sign_weave(), &signs, "result").unwrap_err();
        assert_eq!(error, "result: 'Response' has no field 'stauts'.");
    }

    #[test]
    fn unknown_sign_is_an_error() {
        let weave = Weave::Sign(QualifiedName::new("", "Mystery"));
        let error = from_host(HostValue::Map(vec![]), &weave, &SignLayouts::new(), "result").unwrap_err();
        assert_eq!(error, "result: the sign 'Mystery' is not known to the runtime.");
    }

    #[test]
    fn nested_paths_read_naturally() {
        let signs = response_layouts();
        let list = HostValue::List(vec![
            response(HostValue::Num(200.0), text("ok")),
            response(HostValue::Truth(true), text("ok")),
        ]);
        let weave = Weave::Deck(Box::new(sign_weave()), None);
        let error = from_host(list, &weave, &signs, "result").unwrap_err();
        assert_eq!(error, "result[1].status: expected Num, got Truth.");
    }

    #[test]
    fn values_that_cannot_cross_are_errors() {
        assert!(to_host(&Value::Range(1.0, 3.0)).is_err());
        let promise = crate::values::promise::new_promise();
        assert!(to_host(&Value::Promise(promise)).is_err());
    }
}
