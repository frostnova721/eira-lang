use crate::{
    Parser, Scanner, Token,
    compiler::{
        ast::decl::WovenDecl, compiler::CompileState, scroll_reader::ScrollReader,
        symbol_table::SymbolKind, types::Visibility, weaves::Weave,
    },
    project::config::Project,
    weave_analyser::{WeaveAnalyzer, WeaveError},
};

use std::{
    path::{MAIN_SEPARATOR_STR, PathBuf},
    str::FromStr,
};

impl WeaveAnalyzer<'_> {
    pub(crate) fn analyze_tether(
        &mut self,
        token: Token,
        path: Vec<Token>,
        bind_to: Option<Token>,
        is_path: bool,
    ) -> Result<WovenDecl, WeaveError> {
        if self.symbol_table.get_depth() != 0 {
            self.error("Tethering can only be done in the global scope!", token);
            return Ok(WovenDecl::Cursed { span: None });
        }

        // impossible, but just in case
        if path.len() == 0 {
            self.error("Tether path cannot be empty!", token);
            return Ok(WovenDecl::Cursed { span: None });
        }

        let module_name = path
            .iter()
            .map(|token| token.lexeme.as_str())
            .collect::<Vec<_>>()
            .join(".");

        let mut relic_source = None;
        let string_content = if is_path {
            // Handle path-based tethering
            let path_str = &format!(
                "{}{}{}",
                PathBuf::from(&self.context.source_path)
                    .parent()
                    .unwrap()
                    .to_str()
                    .unwrap(), // dont judge me by this line!
                MAIN_SEPARATOR_STR,
                path.first().unwrap().lexeme.as_str()
            );

            // unwrap cus error is infallibe (never gonna give you- I mean happen)
            let path_buf = PathBuf::from_str(path_str).unwrap();

            let reader = ScrollReader::new();

            let scroll_content = reader.read_scroll(&path_buf);

            match scroll_content {
                Ok(content) => content,
                Err(e) => {
                    self.error(
                        &format!("Failed to read scroll '{}': {}", path_buf.display(), e.msg),
                        token,
                    );
                    return Ok(WovenDecl::Cursed { span: None });
                }
            }
        } else {
            if path.len() == 1 {
                self.error(
                            "Tethering directly to a project directory is not how it works. Try changing your tether path to include the scroll you want to import from the project.",
                            token,
                        );
                return Ok(WovenDecl::Cursed { span: None });
            }

            if path[0].lexeme == "eira" {
                // core library/archive/project, whatever you wanna call it
                let Some(core_scroll) = self.get_core_scroll(&path[1].lexeme) else {
                    self.error(
                        &format!(
                            "The archive or scroll '{}' was not found inside '{}'",
                            path[1].lexeme, path[0].lexeme
                        ),
                        path[0].clone(),
                    );
                    return Ok(WovenDecl::Cursed { span: None });
                };

                core_scroll.to_owned()
            } else if let Some(source) = self.context.modules.get(&module_name) {
                source.clone()
            } else if let Some(directory) = self
                .context
                .project
                .as_ref()
                .and_then(|project| project.relic_path(&path[0].lexeme))
            {
                let mut scroll_path = match Project::relic_root(directory) {
                    Ok(root) => root,
                    Err(error) => {
                        self.error(&format!("Failed to tether '{module_name}': {error}"), token);
                        return Ok(WovenDecl::Cursed { span: None });
                    }
                };
                scroll_path.extend(path[1..].iter().map(|part| part.lexeme.as_str()));
                scroll_path.set_extension("eira");

                match ScrollReader::new().read_scroll(&scroll_path) {
                    Ok(source) => {
                        relic_source = Some(scroll_path.to_string_lossy().into_owned());
                        source
                    }
                    Err(error) => {
                        self.error(
                            &format!("Failed to tether '{module_name}': {}", error.msg),
                            token,
                        );
                        return Ok(WovenDecl::Cursed { span: None });
                    }
                }
            } else {
                self.error(
                    &format!(
                        "Cannot resolve tether '{module_name}'. Declare a relic named '{}' in essence.toml or provide the module through the host.",
                        path[0].lexeme
                    ),
                    path[0].clone(),
                );
                return Ok(WovenDecl::Cursed { span: None });
            }
        };

        let path = module_name;

        if let Some(state) = self.context.tethered_scrolls.get(&path) {
            match state {
                CompileState::Compiled => {
                    // already compiled
                    return Ok(WovenDecl::Tether {
                        statements: vec![],
                        bind_to,
                        path,
                    });
                }
                CompileState::Compiling => {
                    self.error(
                                "Circular tethering detected! The scroll you are trying to tether is already being tethered in the current tethering chain.",
                                token,
                            );
                    return Ok(WovenDecl::Cursed { span: None });
                }
                _ => {} // we will attempt to compile it
            }
        }

        let tokens = Scanner::init(&string_content).tokenize();
        let ast = match Parser::new(tokens, relic_source.clone().unwrap_or_else(|| path.clone()))
            .parse()
        {
            Ok(a) => a,
            Err(e) => {
                self.error(&format!("Failed to parse tethered content: {}", e.0), token);
                return Ok(WovenDecl::Cursed { span: None });
            }
        };

        self.context
            .tethered_scrolls
            .insert(path.clone(), CompileState::Compiling);
        let previous_import_mode = std::mem::replace(&mut self.context.import_mode, true);
        let previous_source =
            relic_source.map(|source| std::mem::replace(&mut self.context.source_path, source));
        let mut analyzer = WeaveAnalyzer::new(self.context, self.augury);
        analyzer.set_scroll_path(if is_path {
            // "sdk/network.eira" qualifies its names as "sdk.network.<name>"
            path.trim_end_matches(".eira").replace(['/', '\\'], ".")
        } else {
            path.clone()
        });

        let analyzed = analyzer.analyze(ast);
        let exports = analyzer.get_symbol_table().get_exports().clone();
        self.context.import_mode = previous_import_mode;
        if let Some(source) = previous_source {
            self.context.source_path = source;
        }
        let w_ast = match analyzed {
            Ok(w) => w,
            Err(e) => {
                self.error(
                    &format!("Failed to analyze tethered content: {}", e.msg),
                    token,
                );
                return Ok(WovenDecl::Cursed { span: None });
            }
        };

        if let Some(ident) = &bind_to {
            if let Some(_) = self.symbol_table.resolve_in_current_scope(&ident.lexeme) {
                self.error(
                    &format!(
                        "A mark '{}' already exists in the defined realm!",
                        ident.lexeme
                    ),
                    ident.clone(),
                );
                return Ok(WovenDecl::Cursed { span: None });
            }

            self.symbol_table.add_symbol(
                ident.lexeme.clone(),
                Weave::Module(ident.lexeme.clone()),
                SymbolKind::Module(exports),
                None,
                self.symbol_table.get_current_scope_size(),
                Visibility::Secret,
            );
        } else {
            for (name, sym) in exports.iter() {
                if self.symbol_table.resolve_in_current_scope(name).is_some() {
                    self.error(
                            &format!(
                                "Name collision for exported symbol '{}' from tethered module '{}'. Consider renaming the symbol or the module.",
                                name, path
                            ),
                            token,
                        );
                    return Ok(WovenDecl::Cursed { span: None });
                }

                self.symbol_table.import_symbol(
                    name.clone(),
                    sym.global_name.clone(),
                    sym.weave.clone(),
                    sym.kind.borrow().clone(),
                    None,
                    self.symbol_table.get_current_scope_size(),
                    sym.visibility.clone(), // preserve visibility but do not re-export
                );
            }
        }

        self.context
            .tethered_scrolls
            .insert(path.clone(), CompileState::Compiled);

        Ok(WovenDecl::Tether {
            statements: w_ast,
            path,
            bind_to,
        })
    }
}
