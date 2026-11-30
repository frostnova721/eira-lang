use crate::compiler::{
    strand::{
        ADDITIVE_STRAND, CALLABLE_STRAND, CONCATINABLE_STRAND, CONDITIONAL_STRAND, DIVISIVE_STRAND,
        EQUATABLE_STRAND, INDEXIVE_STRAND, ITERABLE_STRAND, MAYBE_STRAND, MULTIPLICATIVE_STRAND,
        NO_STRAND, ORDINAL_STRAND, SUBTRACTIVE_STRAND,
    },
    tapestry::Tapestry,
};

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub enum Weave {
    Vault(Box<Weave>, Box<Weave>, Option<usize>),
    Num,
    Text,
    Truth,
    Spell {
        release: Box<Weave>,
    },
    Sign(String /* name */),
    Deck(Box<Weave>, Option<usize>),
    Maybe(Box<Weave>),
    Promise(Box<Weave>),
    Module(String),
    Range,
    Empty,
    /// The weave of an expression that already failed analysis. It is compatible with
    /// every weave and has every strand, so one mistake is reported once instead of
    /// cascading into errors about the expressions that use it.
    Cursed,
}

impl Weave {
    pub fn is_cursed(&self) -> bool {
        matches!(self, Weave::Cursed)
    }

    /// Whether a value of weave `provided` satisfies `self` exactly, treating
    /// an already-reported failure as satisfying anything.
    pub fn accepts(&self, provided: &Weave) -> bool {
        if self == provided || self.is_cursed() || provided.is_cursed() {
            return true;
        }

        match self {
            Self::Maybe(inner) => **inner == *provided || *provided == Weave::Empty,
            _ => false,
        }
    }

    pub fn can_sub_weave(&self) -> bool {
        return matches!(
            self,
            Weave::Spell { .. } | Weave::Deck(_, _) | Weave::Maybe(_) | Weave::Promise(_)
        );
    }

    pub fn get_tapestry(&self) -> Tapestry {
        match self {
            Weave::Vault(..) => Tapestry::new(INDEXIVE_STRAND),
            Weave::Num => Tapestry::new(
                ADDITIVE_STRAND
                    | SUBTRACTIVE_STRAND
                    | ORDINAL_STRAND
                    | MULTIPLICATIVE_STRAND
                    | DIVISIVE_STRAND
                    | EQUATABLE_STRAND,
            ),
            Weave::Text => Tapestry::new(CONCATINABLE_STRAND | INDEXIVE_STRAND | EQUATABLE_STRAND),
            Weave::Truth => Tapestry::new(CONDITIONAL_STRAND | EQUATABLE_STRAND),
            Weave::Empty => Tapestry::new(NO_STRAND),
            Weave::Spell { .. } => Tapestry::new(CALLABLE_STRAND),
            Weave::Sign(_) => Tapestry::new(NO_STRAND),
            Weave::Deck(_, _) => Tapestry::new(INDEXIVE_STRAND | ITERABLE_STRAND),
            Weave::Maybe(_) => Tapestry::new(MAYBE_STRAND | EQUATABLE_STRAND),
            Weave::Promise(_) => Tapestry::new(NO_STRAND),
            Weave::Module(_) => Tapestry::new(NO_STRAND),
            Weave::Range => Tapestry::new(ITERABLE_STRAND | ORDINAL_STRAND),
            Weave::Cursed => Tapestry::new(u64::MAX),
        }
    }

    pub fn get_name(&self) -> String {
        match self {
            Weave::Vault(key, value, limit) => format!(
                "Vault<{}, {}{}>",
                key.get_name(),
                value.get_name(),
                limit.map(|n| format!(", {n}")).unwrap_or_default()
            ),
            Weave::Num => "Num".to_string(),
            Weave::Text => "Text".to_string(),
            Weave::Truth => "Truth".to_string(),
            Weave::Empty => "Empty".to_string(),
            Weave::Spell { .. } => "Spell".to_string(),
            Weave::Sign(name) => format!("Sign<{}>", name),
            Weave::Deck(inner, length) => {
                let str = if length.is_some() {
                    &format!(", {}", length.unwrap())
                } else {
                    ""
                };
                return format!("Deck<{}{}>", inner.get_name(), str);
            }
            Weave::Maybe(base) => format!("Maybe<{}>", base.get_name()),
            Weave::Promise(inner) => format!("Promise<{}>", inner.get_name()),
            Weave::Module(name) => format!("Module<{}>", name),
            Weave::Range => "Range".to_string(),
            Weave::Cursed => "Cursed".to_string(),
        }
    }

    pub fn get_base_name(&self) -> String {
        match self {
            Weave::Vault(..) => "Vault".to_string(),
            Weave::Num => "Num".to_string(),
            Weave::Text => "Text".to_string(),
            Weave::Truth => "Truth".to_string(),
            Weave::Empty => "Empty".to_string(),
            Weave::Spell { .. } => "Spell".to_string(),
            Weave::Sign(_) => "Sign".to_string(),
            Weave::Deck(_, _) => "Deck".to_string(),
            Weave::Maybe(_) => "Maybe".to_string(),
            Weave::Promise(_) => "Promise".to_string(),
            Weave::Module(_) => "Module".to_string(),
            Weave::Range => "Range".to_string(),
            Weave::Cursed => "Cursed".to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct WeaverError(pub String);

type WeaverResult<T> = Result<T, WeaverError>;

pub struct Weaver();
impl Weaver {
    pub fn weave_spell(base: Weave, inner: Weave) -> WeaverResult<Weave> {
        match base {
            Weave::Spell { .. } => {
                // let mut new_reagents = reagents.clone();
                // new_reagents.push(inner);
                Ok(Weave::Spell {
                    // reagents: new_reagents,
                    release: Box::new(inner),
                })
            }
            _ => Err(WeaverError(format!(
                "The weave '{}' cannot contain any sub weaves!",
                base.get_name()
            ))),
        }
    }

    pub fn weave_deck(base: Weave, inner: Weave, capacity: Option<usize>) -> WeaverResult<Weave> {
        match base {
            Weave::Deck(_, _) => Ok(Weave::Deck(Box::new(inner), capacity)),
            _ => Err(WeaverError(format!(
                "The weave '{}' cannot contain any sub weaves!",
                base.get_name()
            ))),
        }
    }

    pub fn weave_promise(base: Weave, inner: Weave) -> WeaverResult<Weave> {
        match base {
            Weave::Promise(_) => Ok(Weave::Promise(Box::new(inner))),
            _ => Err(WeaverError(format!(
                "The weave '{}' cannot contain any sub weaves!",
                base.get_name()
            ))),
        }
    }

    pub fn weave_maybe(base: Weave, inner: Weave) -> WeaverResult<Weave> {
        match base {
            Weave::Maybe(_) => Ok(Weave::Maybe(Box::new(inner))),
            _ => Err(WeaverError(format!(
                "The weave '{}' cannot contain any sub weaves!",
                base.get_name()
            ))),
        }
    }
}
