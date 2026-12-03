use std::cell::RefCell;

use crate::{
    Token,
    compiler::{
        Expr, WovenExpr,
        symbol_table::{Symbol, SymbolKind},
        token_type::TokenType,
        types::Visibility,
        weaves::Weave,
    },
    values::native_spell::NativeSpell,
    weave_analyser::{WeaveAnalyzer, WeaveResult},
};

impl WeaveAnalyzer<'_> {
    pub(crate) fn analyze_access_expr(
        &mut self,
        _expected_weave: Option<&Weave>,
        expr: Expr,
    ) -> WeaveResult<WovenExpr> {
        let (is_safe_access, material, property) = match expr {
            Expr::Access { material, property } => (false, material, property),
            Expr::SafeAccess { material, property } => (true, material, property),
            _ => unreachable!(),
        };

        let w_material = self.analyze_expression(*material, None)?;
        // The material already reported an error, so its fields can't be known.
        if w_material.is_cursed() {
            return Ok(WovenExpr::Cursed { span: None });
        }
        if let Weave::Module(module_name) = w_material.weave() {
            if is_safe_access {
                self.error(
                    "You don't have to use '?.' for accessing tethered scrolls.",
                    property,
                );
                return Ok(WovenExpr::Cursed { span: None });
            }

            let symbol = match w_material {
                WovenExpr::Variable { ref symbol, .. } => symbol.clone(),
                _ => {
                    self.error(&format!("{} is not a mark or a bind", property), property);
                    return Ok(WovenExpr::Cursed { span: None });
                }
            };

            let mod_info = symbol.kind.borrow();

            let Some(module) = mod_info.get_module_info() else {
                // this shouldnt be thrown (if im not wrong)
                self.error(
                    &format!("The scroll tethered to '{}' doesn't exist.", module_name),
                    property,
                );
                return Ok(WovenExpr::Cursed { span: None });
            };

            let Some(sym) = module.get(&property.lexeme) else {
                self.error(
                    &format!(
                        "The symbol '{}' cannot be found in the scroll '{}'",
                        property.lexeme, module_name
                    ),
                    property,
                );
                return Ok(WovenExpr::Cursed { span: None });
            };

            if sym.visibility == Visibility::Secret {
                self.error(
                    &format!(
                        "The '{}' is currently a secret inside the scroll!",
                        property.lexeme
                    ),
                    property,
                );
                return Ok(WovenExpr::Cursed { span: None });
            }

            // return match sym.kind.borrow().clone() {
            // SymbolKind::Variable { mutable } =>
            return Ok(WovenExpr::Variable {
                name: property.clone(),
                weave: sym.weave.clone(),
                symbol: sym.clone(),
            });
            // SymbolKind::Spell(spell_info) => Ok(WovenExpr::BoundSpell {
            //     is_safe: false,
            //     material: Box::new(w_material),
            //     spell_symbol: sym.clone(),
            //     token: property.clone(),
            //     weave: spell_info.release_weave,
            // }),
            // _ => {
            // return self.error("h,", property);
            // }
            // };
        }

        let accessed = match (is_safe_access, w_material.weave()) {
            (false, weave) => weave,
            (true, Weave::Maybe(inner)) => *inner,
            (true, _) => {
                self.error(
                    "Safe access operation (?.) is only possible for Maybe<W>.",
                    property,
                );
                return Ok(WovenExpr::Cursed { span: None });
            }
        };

        let Weave::Sign(id) = accessed else {
            let weave_name = accessed.get_base_name();
            return self.analyze_primitive_access(is_safe_access, w_material, weave_name, property);
        };

        // `Box.show()` names the sign itself instead of a value of it
        let is_declared_symbol = id.name == w_material.token().lexeme;

        let Some(sign_info) = self.sign_by_id(&id) else {
            self.error(
                &format!(
                    "The sign '{}' was not found across the eira realms!",
                    id.full()
                ),
                property,
            );
            return Ok(WovenExpr::Cursed { span: None });
        };

        if let Some(mark) = sign_info.schema.get_field_index(property.lexeme.clone()) {
            let Some(property_weave) = sign_info.marks.get(&property.lexeme) else {
                self.error(
                    &format!(
                        "Eira couldn't find the weave for property '{}'",
                        property.lexeme
                    ),
                    property,
                );
                return Ok(WovenExpr::Cursed { span: None });
            };

            if is_safe_access {
                return Ok(WovenExpr::SafeAccess {
                    material: Box::new(w_material),
                    property,
                    field_name_idx: mark as u16,
                    weave: Weave::Maybe(Box::new(property_weave.clone())),
                });
            }

            return Ok(WovenExpr::Access {
                material: Box::new(w_material),
                property,
                field_name_idx: mark as u16,
                weave: property_weave.clone(),
            });
        }

        let attuned = match self.context.attunements.get(&id) {
            Some(spells) => spells.get(&property.lexeme).cloned(),
            None => None,
        };

        if let Some(spell_symbol) = attuned {
            if is_declared_symbol {
                self.error(
                    "Attunements cannot be invoked directly from the sign!",
                    property,
                );
                return Ok(WovenExpr::Cursed { span: None });
            }

            if spell_symbol.visibility == Visibility::Secret
                && w_material.token().token_type != TokenType::Ego
            {
                self.error(
                    &format!(
                        "The spell '{}' attuned to sign '{}' is a secret and cannot be casted here!",
                        property.lexeme, id.name,
                    ),
                    property,
                );
                return Ok(WovenExpr::Cursed { span: None });
            }

            return Ok(WovenExpr::BoundSpell {
                is_safe: is_safe_access,
                material: Box::new(w_material),
                weave: spell_symbol.weave.clone(),
                spell_symbol,
                token: property.clone(),
            });
        }

        self.error(
            &format!(
                "The mark or spell '{}' is not defined for '{}'",
                property.lexeme, id.name
            ),
            property,
        );
        return Ok(WovenExpr::Cursed { span: None });
    }

    /// `.len()` and the like, on weaves that aren't signs.
    fn analyze_primitive_access(
        &mut self,
        is_safe_access: bool,
        w_material: WovenExpr,
        weave_name: String,
        property: Token,
    ) -> WeaveResult<WovenExpr> {
        let global_name = format!("core:{}:{}", weave_name, property.lexeme);

        let Ok(spell) = NativeSpell::resolve_methods(&global_name, w_material.weave()) else {
            self.error(
                &format!(
                    "The seal or spell '{}' is not defined for '{}' weave!",
                    property.lexeme, weave_name
                ),
                property,
            );
            return Ok(WovenExpr::Cursed { span: None });
        };

        let Ok(spell_info) = NativeSpell::get_spell_info(spell) else {
            self.error(
                &format!(
                    "The seal or spell '{}' is not defined for '{}' weave!",
                    property.lexeme, weave_name
                ),
                property,
            );
            return Ok(WovenExpr::Cursed { span: None });
        };

        let spell_sym = Symbol {
            name: global_name.clone(),
            global_name: global_name,
            weave: Weave::Spell {
                release: Box::new(spell_info.release_weave.clone()),
            },
            depth: 0,
            kind: RefCell::new(SymbolKind::Spell(spell_info)),
            slot_idx: 0,
            parent: None,
            visibility: Visibility::Public,
        };

        Ok(WovenExpr::BoundSpell {
            is_safe: is_safe_access,
            material: Box::new(w_material),
            weave: spell_sym.weave.clone(),
            spell_symbol: spell_sym,
            token: property,
        })
    }
}
