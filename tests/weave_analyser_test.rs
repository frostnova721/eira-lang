#[cfg(test)]
mod weave_analyser_test {
    use eira::{
        Parser, Scanner,
        compiler::{
            WovenExpr, WovenStmt,
            ast::decl::WovenDecl,
            diagnostics::Augury,
            strand::{ADDITIVE_STRAND, CONDITIONAL_STRAND},
            weave_analyser::WeaveAnalyzerContext,
        },
        weave_analyser::WeaveAnalyzer,
    };

    fn analyze_helper(source: &str) -> Result<Vec<WovenDecl>, String> {
        let scanner = Scanner::init(source);
        let tokens = scanner.tokenize();
        let parser = Parser::new(tokens, "weave_test.eira".to_string());
        let ast = parser
            .parse()
            .map_err(|e| format!("Parse error: {:?}", e))?;
        let mut augury = Augury::new();
        let mut context = WeaveAnalyzerContext::new("weave_test.eira".to_string(), None, false);
        let mut wa = WeaveAnalyzer::new(&mut context, &mut augury);
        let woven = wa.analyze(ast).map_err(|e| e.msg)?;
        if augury.is_cursed() {
            Err(augury.list_curses().join("\n"))
        } else {
            Ok(woven)
        }
    }

    #[test]
    fn return_paths_reject_missing_conditional_return() {
        let err = analyze_helper(
            r#"
            spell magnitude(n: Num):: Num {
                fate n < 0 { release -n; }
            }
            "#,
        ).expect_err("the nonnegative path reaches the end");

        assert!(err.contains("spell 'magnitude'"), "{err}");
        assert!(err.contains("can reach its end without releasing"), "{err}");
    }

    #[test]
    fn return_paths_accept_return_after_conditional() {
        analyze_helper(
            r#"
            spell magnitude(n: Num):: Num {
                fate n < 0 { release -n; }
                release n;
            }
            "#,
        ).expect("the remaining path reaches the final return");
    }

    #[test]
    fn return_paths_accept_both_branches_returning() {
        analyze_helper(
            r#"
            spell magnitude(n: Num):: Num {
                fate n < 0 { release -n; }
                divert { release n; }
            }
            "#,
        ).expect("neither branch falls through");
    }

    #[test]
    fn return_paths_reject_return_only_inside_loop() {
        let err = analyze_helper(
            r#"
            spell example(n: Num):: Num {
                while n > 0 { release n; }
            }
            "#,
        ).expect_err("the loop may execute zero times");

        assert!(err.contains("can reach its end without releasing"), "{err}");
    }

    #[test]
    fn return_paths_do_not_count_nested_spell_returns() {
        let err = analyze_helper(
            r#"
            spell outer():: Num {
                spell inner():: Num { release 1; }
            }
            "#,
        ).expect_err("declaring inner does not return from outer");

        assert!(err.contains("spell 'outer'"), "{err}");
        assert!(err.contains("can reach its end without releasing"), "{err}");
        assert!(!err.contains("spell 'inner'"), "{err}");
    }

    #[test]
    fn return_paths_reject_empty_nonempty_result_spell() {
        let err = analyze_helper("spell missing():: Num {}")
            .expect_err("an empty body cannot return Num");

        assert!(err.contains("can reach its end without releasing"), "{err}");
    }

    #[test]
    fn return_paths_allow_empty_result_fallthrough() {
        analyze_helper("spell noop() {}")
            .expect("an empty-result spell can finish without release");
    }

    fn first_expr(stmts: &Vec<WovenDecl>) -> &WovenExpr {
        // Prefer the first Chant or ExprStmt found
        for stmt in stmts {
            match stmt {
                WovenDecl::Statement { stmt, token: _ } => match **stmt {
                    WovenStmt::ExprStmt { ref expr } => return expr,
                    WovenStmt::Chant { ref expression } => return expression,
                    _ => {}
                },
                _ => {}
            }
        }
        panic!("Expected an expression statement or chant in analyzed stmts");
    }

    #[test]
    fn binary_add_numbers_ok() {
        // A variable operand keeps constant folding from replacing the Binary node.
        let src = "mark a = 1; chant a + 2;";
        let stmts = analyze_helper(src).expect("weave analyze ok");
        let expr = first_expr(&stmts);
        if let WovenExpr::Binary { weave, .. } = expr {
            // result supports additive
            assert!(weave.get_tapestry().has_strand(ADDITIVE_STRAND));
        } else {
            panic!("Expected Binary expr");
        }
    }

    #[test]
    fn binary_add_mismatch_error() {
        let src = "chant 1 + \"s\";";
        let err = analyze_helper(src).err().expect("should error");
        assert!(err.contains("Cannot perform '+' operation"));
    }

    #[test]
    fn unary_minus_number_ok() {
        let src = "mark a = 1; chant -a;";
        let stmts = analyze_helper(src).expect("weave analyze ok");
        let expr = first_expr(&stmts);
        if let WovenExpr::Unary { weave, .. } = expr {
            assert_eq!(*weave, eira::compiler::weaves::Weave::Num);
        } else {
            panic!("Expected Unary expr");
        }
    }

    #[test]
    fn unary_bang_truth_ok_and_bang_number_error() {
        // OK
        let ok_src = "chant !true;";
        let _ = analyze_helper(ok_src).expect("bang true ok");
        // Error
        let err_src = "chant !1;";
        let err = analyze_helper(err_src).err().expect("should error for !1");
        assert!(err.contains("operand does not contain the 'CONDITIONAL'"));
    }

    #[test]
    fn var_decl_and_resolution_ok() {
        let src = "mark a = 1; chant a;";
        let stmts = analyze_helper(src).expect("analyze ok");
        // second stmt uses variable
        match &stmts[1] {
            WovenDecl::Statement { stmt, token: _ } => match **stmt {
                WovenStmt::Chant { ref expression } => match expression {
                    WovenExpr::Variable { weave, .. } => {
                        assert_eq!(*weave, eira::compiler::weaves::Weave::Num);
                    }
                    _ => panic!("Expected variable in chant"),
                },
                _ => panic!("Expected chant"),
            },
            _ => panic!("Expected statement"),
        }
    }

    #[test]
    fn bind_reassign_errors() {
        let src = "bind x = 1; x = 2;";
        let err = analyze_helper(src).err().expect("should error");
        assert!(err.contains("Binds cannot be reassigned"));
    }

    #[test]
    fn assignment_type_mismatch_errors() {
        let src = "mark x = 1; x = \"s\";";
        let err = analyze_helper(src).err().expect("should error");
        // The literal is checked against x's weave and reports the mismatch once.
        assert!(err.contains("expected weave 'Num'. Got 'Text'"), "{err}");
    }

    #[test]
    fn spell_cast_known_return_weave_ok() {
        let src = r#"
            spell f():: Num { release 2; }
            chant cast f;
        "#;
        let stmts = analyze_helper(src).expect("analyze ok");
        let expr = first_expr(&stmts);
        if let WovenExpr::Cast { weave, .. } = expr {
            assert_eq!(*weave, eira::compiler::weaves::Weave::Num);
        } else {
            panic!("Expected Cast in chant");
        }
    }

    #[test]
    fn spell_cast_arg_count_mismatch_error() {
        let src = r#"
            spell g(n: Num):: Num { release n; }
            chant cast g; // missing arg
        "#;
        let err = analyze_helper(src).err().expect("should error");
        assert!(err.contains("expected 1 reagent(s)"));
    }

    #[test]
    fn fate_condition_requires_conditional_strand() {
        let src = "fate 1 { chant 1; }";
        let err = analyze_helper(src).err().expect("should error");
        assert!(err.contains("does not contain the 'Conditional'"));
    }

    #[test]
    fn spell_with_reagents_validates_types() {
        let src = r#"
            spell add(a: Num, b: Num):: Num {
                release a + b;
            }
            chant cast add with 1, 2;
        "#;
        let _ = analyze_helper(src).expect("should succeed");
    }

    #[test]
    fn spell_reagent_type_mismatch_error() {
        let src = r#"
            spell add(a: Num, b: Num):: Num {
                release a + b;
            }
            chant cast add with 1, "string";
        "#;
        let err = analyze_helper(src).err().expect("should error");
        assert!(err.contains("expected weave 'Num'. Got 'Text'"), "{err}");
    }

    #[test]
    fn runtime_spell_via_variable_ok() {
        let src = r#"
            spell f():: Num { release 42; }
            mark a = f;
            chant cast a;
        "#;
        let _ = analyze_helper(src).expect("runtime spell via variable ok");
    }

    #[test]
    fn native_spell_cast_is_analyzed_ok() {
        let src = r#"
            chant cast floor with 2.7;
        "#;
        let stmts = analyze_helper(src).expect("native spell cast ok");
        let expr = first_expr(&stmts);
        match expr {
            WovenExpr::NativeCast { .. } => {}
            other => panic!("Expected NativeCast, got {:?}", other),
        }
    }

    #[test]
    fn runtime_spell_from_cast_result_ok() {
        let src = r#"
            spell outer():: Spell<Num> {
                spell inner():: Num {
                    release 99;
                }
                release inner;
            }
            mark a = outer;
            mark b = cast a;
            chant cast b;
        "#;
        let _ = analyze_helper(src).expect("runtime spell from cast ok");
    }

    #[test]
    fn variable_undefined_error() {
        let src = "chant nonexistent;";
        let err = analyze_helper(src).err().expect("should error");
        assert!(err.contains("was undefined"));
    }

    #[test]
    fn release_type_mismatch_error() {
        let src = r#"
            spell f():: Num {
                release "string";
            }
        "#;
        let err = analyze_helper(src).err().expect("should error");
        assert!(err.contains("expected weave 'Num'. Got 'Text'"), "{err}");
    }

    #[test]
    fn while_condition_requires_conditional_strand() {
        let src = "while 5 { chant 1; }";
        let err = analyze_helper(src).err().expect("should error");
        assert!(err.contains("does not contain the 'Conditional'"));
    }

    #[test]
    fn binary_multiply_and_divide_ok() {
        let ok1 = "chant 10 * 2;";
        let ok2 = "chant 10 / 2;";
        let _ = analyze_helper(ok1).expect("multiply ok");
        let _ = analyze_helper(ok2).expect("divide ok");
    }

    #[test]
    fn comparison_operators_return_truth_weave() {
        let src = "mark n = 5; mark result = n > 3;";
        let stmts = analyze_helper(src).expect("comparison ok");
        if let WovenDecl::VarDeclaration { initializer, .. } = &stmts[1] {
            if let Some(WovenExpr::Binary { weave, .. }) = initializer {
                // truth weave has conditional strand
                assert!(weave.get_tapestry().has_strand(CONDITIONAL_STRAND));
            } else {
                panic!("Expected binary in initializer");
            }
        } else {
            panic!("Expected var decl");
        }
    }

    #[test]
    fn nested_scopes_ok() {
        let src = r#"
            mark outer = 1;
            {
                mark inner = 2;
                chant inner;
            }
            chant outer;
        "#;
        let _ = analyze_helper(src).expect("nested scopes ok");
    }

    #[test]
    fn spell_without_release_ok() {
        let src = r#"
            spell doNothing() {
                chant "hi";
            }
            cast doNothing;
        "#;
        let _ = analyze_helper(src).expect("spell without release ok");
    }

    #[test]
    fn nested_spell_can_resolve_captured_variable() {
        // Execution of captured variables is covered in runtime_test.rs.
        let src = r#"
            spell outer() {
                mark x = 10;
                spell inner() {
                    chant x;
                }
                cast inner;
            }
            cast outer;
        "#;
        let _ = analyze_helper(src).expect("upvalue capture ok");
    }
}
