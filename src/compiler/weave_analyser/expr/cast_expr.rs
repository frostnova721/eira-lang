use std::rc::Rc;

use crate::{
    Token,
    compiler::{Expr, WovenExpr, strand::CALLABLE_STRAND, symbol_table::SymbolKind, weaves::Weave},
    values::{native_spell::NativeSpell, spell::SpellInfo},
    weave_analyser::{WeaveAnalyzer, WeaveResult},
};

impl WeaveAnalyzer<'_> {
    pub(crate) fn analyze_cast_expr(
        &mut self,
        expected_weave: Option<&Weave>,
        reagents: Vec<Expr>,
        callee: Expr,
        token: Token,
    ) -> WeaveResult<WovenExpr> {
        if let Expr::Variable { name } = &callee {
            if let Ok(native_spell) = NativeSpell::resolve(&name.lexeme) {
                return self.analyze_native_cast(native_spell, reagents, expected_weave, name.clone());
            }
        }

        let w_callee = self.analyze_expression(callee, None);

        if let Ok(WovenExpr::BoundSpell {
            is_safe,
            material,
            spell_symbol,
            token,
            weave: _,
        }) = &w_callee
        {
            let method_symbol = spell_symbol;
            self.resolve_n_add_upvalue(&method_symbol)?;
            let spell_info = method_symbol.kind.borrow().get_spell_info().unwrap();

            if let Some(expected) = expected_weave {
                if !expected.accepts(&spell_info.cast_weave()) {
                    self.weave_mismatch(
                        &format!("The release weave of spell '{}'", method_symbol.name),
                        expected,
                        &spell_info.cast_weave(),
                        token.clone(),
                    );
                    return Ok(WovenExpr::Cursed { span: None });
                }
            }

            // the first reagent is ego
            if reagents.len() + 1 != spell_info.reagents.len() {
                self.error(
                    &format!(
                        "The spell '{}' expected {} reagent(s), but you provided {} of them!",
                        method_symbol.name,
                        spell_info.reagents.len() - 1,
                        reagents.len()
                    ),
                    token.clone(),
                );
                return Ok(WovenExpr::Cursed { span: None });
            }

            let mut final_reagents = vec![*material.clone()];
            for (i, r) in reagents.iter().enumerate() {
                let expected = &spell_info.reagents[i + 1].weave;
                let w_r = self.analyze_expression(r.clone(), Some(expected))?;
                if !expected.accepts(&w_r.weave()) {
                    self.weave_mismatch(
                        &format!("The reagent #{} of spell '{}'", i + 1, method_symbol.name),
                        expected,
                        &w_r.weave(),
                        token.clone(),
                    );
                    return Ok(WovenExpr::Cursed { span: None });
                }
                final_reagents.push(w_r);
            }

            if let Ok(native_spell) =
                NativeSpell::resolve_methods(&spell_symbol.name, material.weave())
            {
                return Ok(WovenExpr::NativeCast {
                    reagents: final_reagents,
                    callee: token.clone(),
                    weave: spell_info.cast_weave(),
                    native_spell,
                });
            }

            if *is_safe {
                return Ok(WovenExpr::SafeCast {
                    callee: token.clone(),
                    reagents: final_reagents,
                    spell_symbol: method_symbol.clone(),
                    weave: spell_info.cast_weave(),
                });
            }

            return Ok(WovenExpr::Cast {
                callee: token.clone(),
                reagents: final_reagents,
                spell_symbol: method_symbol.clone(),
                weave: spell_info.cast_weave(),
            });
        }

        let w_callee = match w_callee {
            Ok(w_callee) => w_callee,
            Err(error) => match NativeSpell::resolve(&token.lexeme) {
                Ok(native_spell) => {
                    return self.analyze_native_cast(native_spell, reagents, expected_weave, token);
                }
                Err(_) => return Err(error),
            },
        };

        // The callee already reported its error (e.g. an undefined name).
        if w_callee.is_cursed() {
            for reagent in reagents {
                self.analyze_expression(reagent, None)?;
            }
            return Ok(WovenExpr::Cursed { span: None });
        }

        if !w_callee.weave().get_tapestry().has_strand(CALLABLE_STRAND) {
            self.error(
                "Cannot perform cast on a compile-time unknown spell. Only direct sign method calls are allowed to be casted for now.",
                token,
            );
            return Ok(WovenExpr::Cursed { span: None });
        }

        // atp its usually a variable expr. If its not, well... good luck ig
        let (spell_info, spell_symbol) = match w_callee {
            WovenExpr::Variable { symbol, .. } => {
                if let SymbolKind::Spell(si) = &*symbol.kind.borrow() {
                    (si.clone(), symbol.clone())
                } else {
                    let mut spell_info: Option<SpellInfo> = None;
                    let mut s = symbol.clone();
                    while let Some(p) = s.parent {
                        if let SymbolKind::Spell(si) = &*p.kind.borrow() {
                            spell_info = Some(si.clone());
                            break;
                        }
                        s = Rc::unwrap_or_clone(p);
                    }

                    match spell_info {
                        Some(si) => (si, symbol),
                        None => {
                            self.error("Only spells can be casted!", token);
                            return Ok(WovenExpr::Cursed { span: None });
                        }
                    }
                }
            }
            _ => {
                // this should be unreachable.. if im not wrong
                self.error("Eira can only cast a spell from a variable!", token);
                return Ok(WovenExpr::Cursed { span: None });
            }
        };

        if reagents.len() != spell_info.reagents.len() {
            self.error(
                &format!(
                    "The spell '{}' expected {} reagent(s), but you provided {} of them!",
                    spell_info.name,
                    spell_info.reagents.len(),
                    reagents.len()
                ),
                token,
            );
            return Ok(WovenExpr::Cursed { span: None });
        }

        if let Some(expected) = expected_weave {
            if !expected.accepts(&spell_info.cast_weave()) {
                self.weave_mismatch(
                    &format!("The release weave of spell '{}'", spell_info.name),
                    expected,
                    &spell_info.cast_weave(),
                    token,
                );
                return Ok(WovenExpr::Cursed { span: None });
            }
        }

        let mut final_reagents: Vec<WovenExpr> = vec![];
        for (i, r) in reagents.into_iter().enumerate() {
            let expected = &spell_info.reagents[i].weave;
            let w_r = self.analyze_expression(r, Some(expected))?;
            if !expected.accepts(&w_r.weave()) {
                self.weave_mismatch(
                    &format!("The reagent #{} of spell '{}'", i + 1, spell_info.name),
                    expected,
                    &w_r.weave(),
                    token.clone(),
                );
                return Ok(WovenExpr::Cursed { span: None });
            }
            final_reagents.push(w_r);
        }

        Ok(WovenExpr::Cast {
            callee: token.clone(),
            reagents: final_reagents,
            spell_symbol: spell_symbol,
            weave: spell_info.cast_weave(),
        })
    }

    fn analyze_native_cast(
        &mut self,
        native_spell: NativeSpell,
        reagents: Vec<Expr>,
        expected_weave: Option<&Weave>,
        token: Token,
    ) -> WeaveResult<WovenExpr> {
        let native_info = NativeSpell::get_spell_info(native_spell.clone()).unwrap();

        if native_info.reagents.len() != reagents.len() {
            self.error(
                &format!(
                    "The spell '{}' expected {} reagents, but you provided {} of them!",
                    native_info.name,
                    native_info.reagents.len(),
                    reagents.len()
                ),
                token,
            );
            return Ok(WovenExpr::Cursed { span: None });
        }

        if let Some(expected) = expected_weave {
            if !expected.accepts(&native_info.release_weave) {
                self.weave_mismatch(
                    &format!("The release weave of spell '{}'", native_info.name),
                    expected,
                    &native_info.release_weave,
                    token,
                );
                return Ok(WovenExpr::Cursed { span: None });
            }
        }

        let mut w_reagents: Vec<WovenExpr> = vec![];
        for (i, reagent) in reagents.into_iter().enumerate() {
            let expected = &native_info.reagents[i].weave;
            let w_expr = self.analyze_expression(reagent, Some(expected))?;
            if !expected.accepts(&w_expr.weave()) {
                self.weave_mismatch(
                    &format!("The reagent #{} of spell '{}'", i + 1, native_info.name),
                    expected,
                    &w_expr.weave(),
                    token,
                );
                return Ok(WovenExpr::Cursed { span: None });
            }
            w_reagents.push(w_expr);
        }

        Ok(WovenExpr::NativeCast {
            reagents: w_reagents,
            callee: token,
            weave: native_info.release_weave,
            native_spell,
        })
    }
}
