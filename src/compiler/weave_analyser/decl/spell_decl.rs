use std::cell::RefCell;

use crate::{
    Token,
    compiler::{
        Stmt,
        ast::decl::WovenDecl,
        parser::types::ParsedWeave,
        reagents::{Reagent, WovenReagent},
        symbol_table::SymbolKind,
        types::Visibility,
        weave_analyser::control_flow::exits,
        weaves::Weave,
    },
    values::{sign::AttunedSpell, spell::SpellInfo},
    weave_analyser::{Realm, WeaveAnalyzer, WeaveResult},
};

impl WeaveAnalyzer<'_> {
    pub(crate) fn analyze_spell(
        &mut self,
        name: Token,
        reagents: Vec<Reagent>,
        visibility: Option<Visibility>,
        return_weave: Option<ParsedWeave>,
        attuned_to: Option<Token>,
        body: Box<Stmt>,
        is_long: bool,
        is_ethereal: bool,
    ) -> WeaveResult<WovenDecl> {
        if is_ethereal && self.symbol_table.get_depth() != 0 {
            self.error(
                "Ethereal spells can only be declared at the top level of a scroll.",
                name,
            );
            return Ok(WovenDecl::Cursed { span: None });
        }

        let host_name = if is_ethereal {
            Some(self.qualified_name(&name.lexeme))
        } else {
            None
        };

        // allow spell shadowing from outer scopes
        let existing = self.symbol_table.resolve_in_current_scope(&name.lexeme);
        if existing.is_some() {
            self.error(
                &format!(
                    "The spell '{}' already exists in the current scope!",
                    name.lexeme
                ),
                name,
            );
            return Ok(WovenDecl::Cursed { span: None });
        }

        // set public visibility by default
        let visibility = visibility.unwrap_or(Visibility::default());

        let mut w_reagents: Vec<WovenReagent> = vec![];
        let slot = self.symbol_table.get_current_scope_size();

        // get the ret type (weave ofcourse)
        let ret_token = return_weave.as_ref().map(|rw| rw.base.clone());
        let ret_weave = match return_weave {
            Some(rw) => self.analyze_parsed_weave(rw)?,
            None => Weave::Empty,
        };

        if is_ethereal {
            // A Promise is allowed only as the outermost release weave: it makes the spell async.
            let crossing = match &ret_weave {
                Weave::Promise(inner) => inner.as_ref(),
                other => other,
            };
            if !crosses_to_host(crossing) {
                self.error(
                    &format!(
                        "The weave '{}' cannot be released by an ethereal spell.",
                        ret_weave.get_name()
                    ),
                    ret_token.unwrap_or(name.clone()),
                );
                return Ok(WovenDecl::Cursed { span: None });
            }
        }

        // define the spell
        // Create SpellWeave<ReturnWeave> for the spell's symbol
        let spell_weave = Weave::Spell {
            // reagents: Vec::new(),
            release: Box::new(ret_weave.clone()),
        };

        // A method's sign, found by the name written after `attune`.
        let attuned_sign = match attuned_to.as_ref() {
            Some(sign) => {
                let sign_info = self
                    .symbol_table
                    .resolve(&sign.lexeme)
                    .and_then(|symbol| symbol.kind.borrow().get_sign_info());
                let Some(sign_info) = sign_info else {
                    self.error(
                        &format!(
                            "'{}' is not a sign. Attunement can only be done on signs.",
                            sign.lexeme
                        ),
                        sign.clone(),
                    );
                    return Ok(WovenDecl::Cursed { span: None });
                };
                Some(sign_info)
            }
            None => None,
        };

        // Methods are named after their sign's id, so two scrolls can each attune `Box:show`.
        let spell_name = match &attuned_sign {
            Some(sign_info) => format!("{}:{}", sign_info.id, name.lexeme),
            None => name.lexeme.clone(),
        };

        // mark the symbol definition
        let mut stub_symbol = self
            .symbol_table
            .define_spell(
                spell_name.clone(),
                spell_weave.clone(),
                SpellInfo {
                    name: spell_name.clone(),
                    reagents: w_reagents.clone(),
                    release_weave: ret_weave.clone(),
                    upvalues: vec![],
                    is_long,
                    host_name: host_name.clone(),
                },
                slot,
                None,
                visibility.clone(),
            )
            .unwrap(); // this shouldmt be failing

        self.symbol_table.new_scope();

        // spell_base_depth should be equal to depth where spell is defined;
        // so the base_depth should be incremented after savin it
        // Variables from this depth or shallower can be upvalues
        let saved_spell_base_depth = self.spell_base_depth;
        self.spell_base_depth = self.symbol_table.get_depth() - 1;

        // Reset spell slot counter for parameters
        self.spell_slot_counter = 0;

        let upvals_saved = std::mem::take(&mut self.current_upvalues);

        if let (Some(sign), Some(sign_info)) = (&attuned_to, &attuned_sign) {
            let already_attuned = match self.context.signs.get(&sign_info.id) {
                Some(entry) => entry.attunements.contains_key(&name.lexeme),
                None => false,
            };
            if already_attuned {
                self.error(
                    &format!(
                        "The sign '{}' is already attuned to a spell named '{}', Try renaming the spell.",
                        sign.lexeme, name.lexeme
                    ),
                    sign.clone(),
                );
                return Ok(WovenDecl::Cursed { span: None });
            }

            // The program-wide sign table is what field and method lookups read.
            if let Some(entry) = self.context.signs.get_mut(&sign_info.id) {
                entry.attunements.insert(
                    name.lexeme.clone(),
                    AttunedSpell {
                        method_name: spell_name.clone(),
                        visibility: visibility.clone(),
                        is_static: false,
                    },
                );
            }

            let ego_weave = Weave::Sign(sign_info.id.clone());

            self.symbol_table.define_variable(
                "ego".to_string(),
                ego_weave.clone(),
                false,
                self.spell_slot_counter,
                None,
                None,
                Visibility::Secret,
            );
            self.spell_slot_counter += 1;

            w_reagents.push(WovenReagent {
                weave: ego_weave,
            });
        }

        for r in reagents {
            let weave_token = r.weave.base.clone();
            let weave = self.analyze_parsed_weave(r.weave)?;
            if is_ethereal && !crosses_to_host(&weave) {
                self.error(
                    &format!(
                        "The weave '{}' cannot be passed to an ethereal spell.",
                        weave.get_name()
                    ),
                    weave_token,
                );
                return Ok(WovenDecl::Cursed { span: None });
            }
            self.symbol_table.define_variable(
                r.name.lexeme.clone(),
                weave.clone(),
                false,
                self.spell_slot_counter, // Use continuous slot counter, (lexical scoping doesnt work right here!)
                None,
                None,
                Visibility::Secret,
            );
            self.spell_slot_counter += 1; // Increment for next parameter
            w_reagents.push(WovenReagent {
                // name: r.name.clone(),
                weave: weave,
            });
        }

        stub_symbol.kind = RefCell::new(SymbolKind::Spell(SpellInfo {
            name: stub_symbol.name.clone(),
            reagents: w_reagents.clone(),
            release_weave: ret_weave.clone(),
            upvalues: vec![],
            is_long,
            host_name: host_name.clone(),
        }));

        // Registered before the body, so a method can call itself.
        if attuned_sign.is_some() {
            self.context.methods.insert(spell_name.clone(), stub_symbol.clone());
        }
        self.symbol_table.modify_symbol(stub_symbol);

        let prev_realm = self.current_realm.clone();
        let prev_slot_counter = self.spell_slot_counter;

        self.spell_slot_counter = 0;

        self.current_realm = Realm::Spell;
        self.spell_stack.push(spell_name.clone());
        let prev_in_long_spell = self.in_long_spell;
        self.in_long_spell = is_long;

        // analyze the body of the spell
        let woven_body = self.analyze_statement(*body)?;

        self.in_long_spell = prev_in_long_spell;
        self.spell_stack.pop();

        // Reset spell slot counter when exiting spell
        // self.spell_slot_counter = 0;

        self.spell_slot_counter = prev_slot_counter;

        self.current_realm = prev_realm;

        let captured_vals = std::mem::replace(&mut self.current_upvalues, upvals_saved);
        let Some(s) = self.symbol_table.resolve(&spell_name) else {
            self.error(
                &format!("Could not find '{}' across the realms of eira!", spell_name),
                name,
            );
            return Ok(WovenDecl::Cursed { span: None });
        };
        let symbol_name = s.name.clone();
        let is_spell = {
            let mut kind = s.kind.borrow_mut();
            match &mut *kind {
                SymbolKind::Spell(i) => {
                    i.upvalues = captured_vals.clone();
                    true
                }
                _ => false,
            }
        };

        if !is_spell {
            self.error(
                &format!("The symbol '{}' is not a spell", symbol_name),
                name,
            );
            return Ok(WovenDecl::Cursed { span: None });
        }

        self.symbol_table.end_scope();

        // Restore base_depth
        self.spell_base_depth = saved_spell_base_depth;

        // An ethereal spell has no body to check: the host releases its value.
        if !is_ethereal && ret_weave != Weave::Empty && exits(&woven_body).fallthrough {
            self.error(
                &format!(
                    "The spell '{}' can reach its end without releasing a '{}' weave.",
                    name.lexeme,
                    ret_weave.get_name(),
                ),
                name.clone(),
            );
        }

        // overwrite the spell with updated information
        let symbol = self
            .symbol_table
            .define_spell(
                spell_name.clone(),
                spell_weave.clone(),
                SpellInfo {
                    name: spell_name.clone(),
                    reagents: w_reagents.clone(),
                    release_weave: ret_weave,
                    upvalues: captured_vals,
                    is_long,
                    host_name,
                },
                slot,
                None,
                visibility,
            )
            .unwrap();

        if attuned_sign.is_some() {
            self.context.methods.insert(spell_name.clone(), symbol.clone());
        }

        Ok(WovenDecl::Spell {
            name: name,
            reagents: w_reagents,
            body: Box::new(woven_body),
            spell_symbol: symbol,
        })
    }

    /// A name qualified by the scroll it is declared in: `sdk.net.Response`, `provins.network.get`.
    /// Names in the main scroll stay bare. Used for sign ids and ethereal spells' host names.
    pub(crate) fn qualified_name(&self, spell: &str) -> String {
        if self.scroll_path.is_empty() {
            spell.to_string()
        } else {
            format!("{}.{}", self.scroll_path, spell)
        }
    }
}

/// Whether values of `weave` can be passed between Eira and a host.
fn crosses_to_host(weave: &Weave) -> bool {
    match weave {
        Weave::Num | Weave::Text | Weave::Truth | Weave::Empty | Weave::Sign(_) | Weave::Cursed => {
            true
        }
        Weave::Deck(inner, _) | Weave::Maybe(inner) => crosses_to_host(inner),
        Weave::Vault(key, value, _) => crosses_to_host(key) && crosses_to_host(value),
        Weave::Spell { .. } | Weave::Promise(_) | Weave::Module(_) | Weave::Range => false,
    }
}
