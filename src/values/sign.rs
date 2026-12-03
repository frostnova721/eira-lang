use std::{collections::HashMap, hash::Hash, rc::Rc};

use crate::{
    Value,
    compiler::{types::Visibility, weaves::Weave},
};

/// Represents a Sign (or struct in general terms) in Eira
/// Marks -> fields/properties of the Sign, Since the magical signs consists of different marks
/// Attunements -> spells that are attuned to this sign
#[derive(Debug, Clone)]
pub struct SignObject {
    pub schema: Rc<SignSchema>,
    pub marks: Vec<Value>,
}

impl SignObject {
    /// Creates a new SignObject with the given schema
    pub fn new(schema: Rc<SignSchema>) -> Self {
        let field_count = schema.field_count();
        Self {
            schema: schema,
            marks: vec![Value::Emptiness; field_count],
        }
    }

    pub fn set_field(&mut self, index: usize, value: Value) -> Result<(), String> {
        if index >= self.marks.len() {
            return Err(format!("Field index {} out of bounds.", index));
        }

        self.marks[index] = value;
        // self.schema.field_names;
        Ok(())
    }

    pub fn get_field(&self, index: usize) -> Option<Value> {
        self.marks.get(index).cloned()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignSchema {
    pub name: String,
    pub field_names: Vec<String>,
    field_indices: HashMap<String, usize>,
    // pub field_weaves: Vec<Weave>,
}

impl SignSchema {
    pub fn new(name: String) -> SignSchema {
        SignSchema {
            name,
            field_indices: HashMap::new(),
            field_names: vec![],
            // field_weaves: vec![],
        }
    }

    pub fn add_field(&mut self, name: String) {
        let idx = self.field_names.len();
        self.field_indices.insert(name.clone(), idx);
        self.field_names.push(name);
        // self.field_weaves.push(weave);
    }

    pub fn get_field_index(&self, name: String) -> Option<usize> {
        self.field_indices.get(&name).copied()
        // self.field_names.iter().position(|n| *n == name)
    }

    pub fn field_count(&self) -> usize {
        self.field_names.len()
    }
}

impl Hash for SignSchema {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.name.hash(state);
        self.field_names.hash(state);
        // self.field_indices.len().hash(state);
        self.field_indices.keys().for_each(|k| k.hash(state));
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttunedSpell {
    pub method_name: String,
    pub visibility: Visibility,
    pub is_static: bool,
}

/// Represents the compile time information of a Sign, which is used for type checking and other compile time analyses
#[derive(Debug, Clone, PartialEq)]
pub struct SignInfo {
    pub id: String, // like "eira.math.Coordinate"
    pub schema: SignSchema,
    pub marks: HashMap<String, Weave>,
    pub attunements: HashMap<String, AttunedSpell>, // maps to method name -> global name
}
