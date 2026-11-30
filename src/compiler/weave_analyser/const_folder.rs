use std::rc::Rc;

use crate::{
    Value,
    compiler::{WovenExpr, token_type::TokenType},
};

pub fn fold_binary(left: &WovenExpr, right: &WovenExpr, op: TokenType) -> Option<Value> {
    let (WovenExpr::Literal { value: a, .. }, WovenExpr::Literal { value: b, .. }) = (left, right)
    else {
        return None;
    };

    match (a, b) {
        (Value::Number(x), Value::Number(y)) => match op {
            TokenType::Plus => Some(Value::Number(x + y)),
            TokenType::Minus => Some(Value::Number(x - y)),
            TokenType::Star => Some(Value::Number(x * y)),
            TokenType::Slash => Some(Value::Number(x / y)),
            TokenType::Percent => Some(Value::Number(x % y)),
            TokenType::Greater => Some(Value::Bool(x > y)),
            TokenType::Less => Some(Value::Bool(x < y)),
            TokenType::GreaterEqual => Some(Value::Bool(x >= y)),
            TokenType::LessEqual => Some(Value::Bool(x <= y)),
            TokenType::EqualEqual => Some(Value::Bool(a.equals(&b))),
            TokenType::BangEqual => Some(Value::Bool(!a.equals(&b))),
            _ => None,
        },
        (Value::String(x), Value::String(y)) => match op {
            TokenType::Plus => Some(Value::String(Rc::new(format!("{x}{y}")))),
            TokenType::EqualEqual => Some(Value::Bool(a.equals(&b))),
            TokenType::BangEqual => Some(Value::Bool(!a.equals(&b))),
            _ => None,
        },
        (Value::Bool(_), Value::Bool(_)) => match op {
            TokenType::EqualEqual => Some(Value::Bool(a.equals(&b))),
            TokenType::BangEqual => Some(Value::Bool(!a.equals(&b))),
            _ => None,
        },
        _ => None,
    }
}

pub fn fold_unary(expr: &WovenExpr, op: TokenType) -> Option<Value> {
    let WovenExpr::Literal { value, .. } = expr else {
        return None;
    };

    match (value, op) {
        (Value::Number(x), TokenType::Minus) => Some(Value::Number(-x)),
        (Value::Bool(b), TokenType::Bang) => Some(Value::Bool(!b)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Token, compiler::weaves::Weave};

    fn lit(value: Value) -> WovenExpr {
        let weave = match &value {
            Value::Number(_) => Weave::Num,
            Value::String(_) => Weave::Text,
            Value::Bool(_) => Weave::Truth,
            _ => Weave::Empty,
        };
        WovenExpr::Literal {
            value,
            token: Token::dummy(),
            weave,
        }
    }

    fn num(n: f64) -> WovenExpr {
        lit(Value::Number(n))
    }

    fn text(s: &str) -> WovenExpr {
        lit(Value::String(Rc::new(s.to_string())))
    }

    fn truth(b: bool) -> WovenExpr {
        lit(Value::Bool(b))
    }

    fn not_a_literal() -> WovenExpr {
        WovenExpr::Cursed { span: None }
    }

    #[test]
    fn folds_number_arithmetic() {
        assert_eq!(fold_binary(&num(2.0), &num(3.0), TokenType::Plus), Some(Value::Number(5.0)));
        assert_eq!(fold_binary(&num(2.0), &num(3.0), TokenType::Minus), Some(Value::Number(-1.0)));
        assert_eq!(fold_binary(&num(2.0), &num(3.0), TokenType::Star), Some(Value::Number(6.0)));
        assert_eq!(fold_binary(&num(9.0), &num(2.0), TokenType::Slash), Some(Value::Number(4.5)));
        assert_eq!(fold_binary(&num(7.0), &num(3.0), TokenType::Percent), Some(Value::Number(1.0)));
    }

    #[test]
    fn division_by_zero_folds_like_the_vm() {
        assert_eq!(
            fold_binary(&num(1.0), &num(0.0), TokenType::Slash),
            Some(Value::Number(f64::INFINITY))
        );
        let Some(Value::Number(n)) = fold_binary(&num(0.0), &num(0.0), TokenType::Percent) else {
            panic!("expected a number");
        };
        assert!(n.is_nan());
    }

    #[test]
    fn folds_number_comparisons() {
        let cases = [
            (TokenType::Greater, false),
            (TokenType::Less, true),
            (TokenType::GreaterEqual, false),
            (TokenType::LessEqual, true),
            (TokenType::EqualEqual, false),
            (TokenType::BangEqual, true),
        ];
        for (op, expected) in cases {
            assert_eq!(fold_binary(&num(2.0), &num(3.0), op), Some(Value::Bool(expected)), "{op:?}");
        }
        assert_eq!(fold_binary(&num(3.0), &num(3.0), TokenType::LessEqual), Some(Value::Bool(true)));
        assert_eq!(fold_binary(&num(3.0), &num(3.0), TokenType::EqualEqual), Some(Value::Bool(true)));
    }

    #[test]
    fn folds_text() {
        assert_eq!(
            fold_binary(&text("ab"), &text("cd"), TokenType::Plus),
            Some(Value::String(Rc::new("abcd".to_string())))
        );
        assert_eq!(fold_binary(&text("a"), &text("a"), TokenType::EqualEqual), Some(Value::Bool(true)));
        assert_eq!(fold_binary(&text("a"), &text("b"), TokenType::BangEqual), Some(Value::Bool(true)));
    }

    #[test]
    fn folds_truth_equality() {
        assert_eq!(fold_binary(&truth(true), &truth(true), TokenType::EqualEqual), Some(Value::Bool(true)));
        assert_eq!(fold_binary(&truth(true), &truth(false), TokenType::BangEqual), Some(Value::Bool(true)));
    }

    #[test]
    fn folds_unary() {
        assert_eq!(fold_unary(&num(4.0), TokenType::Minus), Some(Value::Number(-4.0)));
        assert_eq!(fold_unary(&truth(true), TokenType::Bang), Some(Value::Bool(false)));
    }

    #[test]
    fn leaves_non_literals_alone() {
        assert_eq!(fold_binary(&num(1.0), &not_a_literal(), TokenType::Plus), None);
        assert_eq!(fold_binary(&not_a_literal(), &num(1.0), TokenType::Plus), None);
        assert_eq!(fold_unary(&not_a_literal(), TokenType::Minus), None);
    }

    #[test]
    fn leaves_unsupported_combinations_alone() {
        assert_eq!(fold_binary(&num(1.0), &text("a"), TokenType::Plus), None);
        assert_eq!(fold_binary(&text("a"), &text("b"), TokenType::Less), None);
        assert_eq!(fold_binary(&truth(true), &truth(false), TokenType::Plus), None);
        assert_eq!(fold_unary(&truth(true), TokenType::Minus), None);
        assert_eq!(fold_unary(&num(1.0), TokenType::Bang), None);
    }
}