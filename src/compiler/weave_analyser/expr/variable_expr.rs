use crate::{
    Token,
    compiler::{WovenExpr, symbol_table::SymbolKind, weaves::Weave},
    weave_analyser::{WeaveAnalyzer, WeaveResult},
};

impl WeaveAnalyzer<'_> {
    pub(crate) fn analyze_variable_expr(
        &mut self,
        expected_weave: Option<&Weave>,
        name: Token,
    ) -> WeaveResult<WovenExpr> {
        if let Some(symbol) = self.symbol_table.resolve(&name.lexeme).cloned() {
            let weave = &symbol.weave;

            if let Some(expected) = expected_weave {
                if !expected.accepts(weave) {
                    let (expected_name, got_name) = expected.names_against(weave);
                    self.error(
                        &format!(
                            "The weave of the variable '{}' does not match the expected weave '{}', got '{}'",
                            name.lexeme, expected_name, got_name
                        ),
                        name,
                    );
                    return Ok(WovenExpr::Cursed { span: None });
                }
            }

            // Propogate and Fold if its a constant
            if let SymbolKind::Variable {
                mutable: _,
                constant: Some(value),
            } = &*symbol.kind.borrow()
            {
                return Ok(WovenExpr::Literal {
                    value: value.clone(),
                    token: name,
                    weave: weave.clone(),
                });
            }

            //The symbol(variable) has been found
            // Add the symbol directly if unfoldable
            self.resolve_n_add_upvalue(&symbol)?;

            let woven = WovenExpr::Variable {
                name: name,
                weave: weave.clone(),
                symbol: symbol,
            };

            Ok(woven)
        } else {
            self.error(
                &format!("'{}' was undefined in the eira-verse!", name.lexeme),
                name,
            );
            return Ok(WovenExpr::Cursed { span: None });
        }
    }
}
