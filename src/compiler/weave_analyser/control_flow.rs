use crate::{
    Token, Value,
    compiler::{
        WovenExpr, WovenStmt,
        ast::decl::WovenDecl,
    },
};

/// Defines the possible exits from a statement or block of code, such as return, break, continue, or throw.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(super) struct Exits {
    pub fallthrough: bool,
    pub returns: bool,
    pub breaks: bool,
    pub continues: bool,
    pub throws: bool,
}

impl Exits {
    fn next() -> Self {
        Exits {
            fallthrough: true,
            ..Self::default()
        }
    }

    // path where any branch can execute
    fn union(&self, other: Self) -> Self {
        Exits {
            fallthrough: self.fallthrough || other.fallthrough,
            returns: self.returns || other.returns,
            breaks: self.breaks || other.breaks,
            continues: self.continues || other.continues,
            throws: self.throws || other.throws,
        }
    }

    /// Sequential statements where only fallthrough reaches next statement
    fn then(&self, next: Self) -> Self {
        if !self.fallthrough {
            return *self;
        }

        Self {
            fallthrough: next.fallthrough,
            returns: self.returns || next.returns,
            breaks: self.breaks || next.breaks,
            continues: self.continues || next.continues,
            throws: self.throws || next.throws,
        }
    }
}

pub(super) fn exits(stmt: &WovenStmt) -> Exits {
    match stmt {
        WovenStmt::Release { .. } => Exits {
            returns: true,
            ..Exits::default()
        },
        WovenStmt::Flow { .. } => Exits {
            continues: true,
            ..Exits::default()
        },
        WovenStmt::Sever { .. } => Exits {
            breaks: true,
            ..Exits::default()
        },
        WovenStmt::Block { statements } => {
            let mut result = Exits::next();

            for s in statements {
                if !result.fallthrough {
                    break;
                }
                result = result.then(exits(s));
            }
            result
        }
        WovenStmt::Fate {
            then_branch,
            else_branch,
            ..
        } => {
            let then_exits = exits(then_branch);
            let else_exits = if let Some(else_branch) = else_branch {
                exits(else_branch)
            } else {
                Exits::next()
            };
            then_exits.union(else_exits)
        }
        WovenStmt::While { condition, body } => {
            let body_exits = exits(body);
            let runs_forever = matches!(
                condition,
                WovenExpr::Literal {
                    value: Value::Bool(true),
                    ..
                }
            );

            // `while true` only ends through a sever
            Exits {
                fallthrough: !runs_forever || body_exits.breaks,
                returns: body_exits.returns,
                breaks: false,
                continues: false,
                throws: false,
            }
        }
        WovenStmt::Cycle { body, .. } => {
            let body_exits = exits(body);

            Exits {
                fallthrough: true,
                returns: body_exits.returns,
                breaks: false,
                continues: false,
                throws: false,
            }
        }

        WovenStmt::Declaration(decl) => declaration_exits(decl),

        WovenStmt::ExprStmt { .. } | WovenStmt::Chant { .. } | WovenStmt::Cursed { .. } => {
            Exits::next()
        }
    }
}

pub(super) fn declaration_exits(decl: &WovenDecl) -> Exits {
    match decl {
        WovenDecl::Statement { stmt, .. } => exits(stmt),
        WovenDecl::Spell { .. }
        | WovenDecl::Attune { .. }
        | WovenDecl::Tether { .. }
        | WovenDecl::Sign { .. }
        | WovenDecl::VarDeclaration { .. }
        | WovenDecl::Cursed { .. } => Exits::next(),
    }
}

pub(super) fn stmt_token(stmt: &WovenStmt) -> Option<Token> {
    let token: Token = match stmt {
        WovenStmt::ExprStmt { expr } => expr.token(),
        WovenStmt::Fate { condition, .. } => condition.token(),
        WovenStmt::While { condition, .. } => condition.token(),
        WovenStmt::Chant { expression } => expression.token(),
        WovenStmt::Block { statements } => return statements.first().and_then(stmt_token),
        WovenStmt::Sever { token }
        | WovenStmt::Flow { token }
        | WovenStmt::Release { token, .. } => token.clone(),
        WovenStmt::Declaration(decl) => return decl_token(decl),
        WovenStmt::Cursed { .. } => return None,
        WovenStmt::Cycle { iterable, .. } => iterable.token(),
    };

    if token.line == 0 && token.column == 0 {
        None
    } else {
        Some(token)
    }
}

/// Statements in a block arrive wrapped as declarations, so look inside them too.
pub(super) fn decl_token(decl: &WovenDecl) -> Option<Token> {
    match decl {
        WovenDecl::Statement { stmt, .. } => stmt_token(stmt),
        WovenDecl::VarDeclaration { name, .. }
        | WovenDecl::Spell { name, .. }
        | WovenDecl::Sign { name, .. } => Some(name.clone()),
        WovenDecl::Attune { sign, .. } => Some(sign.clone()),
        WovenDecl::Tether { .. } | WovenDecl::Cursed { .. } => None,
    }
}

pub(super) fn unreachable_reason(stopper: Exits) -> &'static str {
    if stopper.returns {
        "release"
    } else if stopper.breaks {
        "sever"
    } else if stopper.continues {
        "flow"
    } else if stopper.throws {
        "throw"
    } else {
        "a never ending loop"
    }
}