use crate::{
    Token,
    compiler::{Expr, WovenExpr, weaves::Weave},
    weave_analyser::{Realm, WeaveAnalyzer, WeaveResult},
};

impl WeaveAnalyzer<'_> {
    pub(crate) fn analyze_bide_expr(&mut self, promise: Expr, token: Token) -> WeaveResult<WovenExpr> {
        if self.current_realm == Realm::Spell && !self.in_long_spell {
            self.error(
                "'bide' can only be used inside a long spell or at the top level.",
                token,
            );
            return Ok(WovenExpr::Cursed { span: None });
        }

        let w_promise = self.analyze_expression(promise, None)?;

        let weave = match w_promise.weave() {
            Weave::Promise(inner) => *inner,
            Weave::Cursed => Weave::Cursed,
            other => {
                self.error(
                    &format!("'bide' expects a Promise, but got '{}'.", other.get_name()),
                    token,
                );
                return Ok(WovenExpr::Cursed { span: None });
            }
        };

        Ok(WovenExpr::Bide {
            promise: Box::new(w_promise),
            token,
            weave,
        })
    }
}
