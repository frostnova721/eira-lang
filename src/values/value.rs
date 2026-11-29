use std::{
    cell::RefCell,
    hash::{Hash, Hasher},
    rc::Rc,
};

use crate::values::{iterator::{IteratorObject, IteratorState}, sign::{SignObject, SignSchema}};
use crate::values::spell::{ClosureObject, SpellObject};
use crate::values::{deck::DeckObject, native_spell::NativeSpell};
use crate::values::promise::{PromiseRef, PromiseState};

/// The value's container for runtime
#[derive(Debug, Clone)]
pub enum Value {
    Number(f64),
    String(Rc<String>),
    Bool(bool),
    Closure(Rc<ClosureObject>),
    Spell(Rc<SpellObject>),
    Sign(Rc<RefCell<SignObject>>),
    SignSchema(Rc<SignSchema>),
    Deck(Rc<DeckObject>),
    Vault(Rc<crate::values::vault::VaultObject>),
    NativeSpell(NativeSpell),
    Range(f64, f64),
    Iterator(Rc<RefCell<IteratorObject>>),
    Promise(PromiseRef),
    Emptiness,
}

impl Value {
    pub fn get_type(&self) -> ValueType {
        match self {
            Self::Number(_) => ValueType::Number,
            Self::String(_) => ValueType::String,
            Self::Bool(_) => ValueType::Bool,
            Self::Closure(_) => ValueType::Closure,
            Self::Spell(_) => ValueType::Spell,
            Self::Emptiness => ValueType::Emptiness,
            Self::Sign(_) => ValueType::Sign,
            Self::SignSchema(_) => ValueType::Sign,
            Self::Deck(_) => ValueType::Deck,
            Self::Vault(_) => ValueType::Vault,
            Self::NativeSpell(_) => ValueType::NativeSpell,
            Self::Range(_, _) => ValueType::Range,
            Self::Iterator(_) => ValueType::Iterator,
            Self::Promise(_) => ValueType::Promise,
        }
    }

    #[inline(always)]
    pub fn is_number(&self) -> bool {
        matches!(self, Self::Number(_))
    }

    #[inline(always)]
    pub fn is_string(&self) -> bool {
        matches!(self, Self::String(_))
    }

    #[inline(always)]
    pub fn is_bool(&self) -> bool {
        matches!(self, Self::Bool(_))
    }

    #[inline(always)]
    pub fn is_emptiness(&self) -> bool {
        matches!(self, Self::Emptiness)
    }

    #[inline(always)]
    pub fn is_falsey(&self) -> bool {
        matches!(self, Self::Bool(false))
    }

    #[inline(always)]
    pub fn is_truthy(&self) -> bool {
        matches!(self, Self::Bool(true))
    }

    #[inline(always)]
    pub fn is_closure(&self) -> bool {
        matches!(self, Self::Closure(_))
    }

    #[inline(always)]
    pub fn is_spell(&self) -> bool {
        matches!(self, Self::Spell(_))
    }

    #[inline(always)]
    pub fn is_sign(&self) -> bool {
        matches!(self, Self::Sign(_))
    }

    #[inline(always)]
    pub fn is_sign_schema(&self) -> bool {
        matches!(self, Self::SignSchema(_))
    }

    #[inline(always)]
    pub fn is_deck(&self) -> bool {
        matches!(self, Self::Deck(_))
    }

    #[inline(always)]
    pub fn extract_number(&self) -> Option<f64> {
        if let Value::Number(n) = self {
            Some(*n)
        } else {
            None
        }
    }

    #[inline(always)]
    pub fn extract_string(&self) -> Option<String> {
        if let Value::String(s) = self {
            Some(s.to_string())
        } else {
            None
        }
    }

    pub fn equals(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Number(a), Self::Number(b)) => a == b,
            (Self::Bool(a), Self::Bool(b)) => a == b,
            (Self::Vault(a), Self::Vault(b)) => Rc::ptr_eq(a, b),
            (Self::String(a), Self::String(b)) => a == b,
            (Self::SignSchema(a), Self::SignSchema(b)) => a == b,
            (Self::Deck(a), Self::Deck(b)) => a == b,
            (Self::Iterator(a), Self::Iterator(b)) => a == b,
            (Self::Promise(a), Self::Promise(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }
}

impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            // Compare numbers by their bits to handle all cases consistently
            (Self::Number(a), Self::Number(b)) => a.to_bits() == b.to_bits(),
            (Self::String(a), Self::String(b)) => a == b,
            (Self::Bool(a), Self::Bool(b)) => a == b,
            (Self::Vault(a), Self::Vault(b)) => Rc::ptr_eq(a, b),
            (Self::Emptiness, Self::Emptiness) => true,
            // Closures are unique runtime objects and should not be considered equal
            (Self::Iterator(a), Self::Iterator(b)) => a == b,
            (Self::Promise(a), Self::Promise(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }
}

impl Eq for Value {}

impl Hash for Value {
    fn hash<H: Hasher>(&self, state: &mut H) {
        std::mem::discriminant(self).hash(state);
        match self {
            // For numbers, hash their raw bit representation
            Self::Number(n) => n.to_bits().hash(state),
            Self::String(s) => s.hash(state),
            Self::Bool(b) => b.hash(state),
            Self::Emptiness => {}  //hmm
            Self::Closure(_) => {} // not a compile time const
            Self::Spell(_) => {}   // not a compile time const
            Self::Sign(_) => {}    // not a compile time const
            Self::SignSchema(s) => s.hash(state),
            Self::Deck(d) => d.items.borrow().hash(state),
            Self::Vault(v) => Rc::as_ptr(v).hash(state),
            Self::NativeSpell(_) => {}
            Self::Range(a, b) => {
                a.to_bits().hash(state);
                b.to_bits().hash(state)
            }
            Self::Iterator(_) => {} // not a compile time const
            Self::Promise(p) => Rc::as_ptr(p).hash(state),
        }
    }
}

impl From<bool> for Value {
    fn from(val: bool) -> Value {
        Value::Bool(val)
    }
}

impl From<f64> for Value {
    fn from(val: f64) -> Value {
        Value::Number(val)
    }
}

impl From<String> for Value {
    fn from(val: String) -> Value {
        Value::String(Rc::new(val))
    }
}

// responsible for converting the value to a identifiable string (like toString())
pub fn print_value(value: Value) {
    match value {
        Value::Bool(value) => println!("{}", value),
        Value::Emptiness => println!("Emptiness"),
        Value::Number(value) => println!("{}", value),
        Value::String(value) => println!("{}", value),
        Value::Closure(closure) => println!(
            "Spell '{}'",
            closure.spell.name.as_deref().unwrap_or("<anonymous>")
        ),
        Value::Spell(spell) => println!(
            "Spell '{}'",
            spell.name.as_deref().unwrap_or("<anonymous>")
        ),
        Value::Sign(sign) => {
            let sign = sign.borrow();
            println!("Sign '{}' {:?}", sign.schema.name.clone(), sign.marks)
        }
        Value::SignSchema(schema) => println!("SignSchema '{}'", schema.name.clone()),
        Value::Deck(deck) => println!("Deck '{:?}'", deck.items.borrow()),
        Value::Vault(v) => println!("Vault ({} entries)", v.len()),
        Value::NativeSpell(ns) => println!("NativeSpell '{:?}'", ns),
        Value::Range(a, b) => println!("{}->{}", a, b),
        Value::Iterator(iter) => {
            let iter = iter.borrow();
            match &iter.state {
               IteratorState::Range { current, end } => {
                    println!("Iterator: {} -> {}", current, end)
                }
               IteratorState::Deck { deck, index } => {
                    println!("Iterator: {:?} at index {}", deck.items.borrow(), index)
                }
            }
        }
        Value::Promise(promise) => match &*promise.borrow() {
            PromiseState::Pending { .. } => println!("Promise <pending>"),
            PromiseState::Fulfilled(_) => println!("Promise <fulfilled>"),
            PromiseState::Broken(_) => println!("Promise <broken>"),
        },
    }
}

impl Default for Value {
    fn default() -> Self {
        Value::Emptiness
    }
}

pub enum ValueType {
    String,
    Number,
    Bool,
    Closure,
    Spell,
    Sign,
    SignSchema,
    Deck,
    Vault,
    NativeSpell,
    Range,
    Iterator,
    Promise,
    Emptiness,
}
