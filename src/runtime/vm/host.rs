use std::sync::Arc;

use crate::{
    EiraVM, Value,
    compiler::weaves::Weave,
    runtime::host_value::{HostValue, from_host, to_host},
};

pub type HostResult = Result<HostValue, String>;
pub type SyncSpell = Box<dyn Fn(Vec<HostValue>) -> HostResult>;

pub type AsyncSpell = Arc<dyn Fn(Vec<HostValue>) -> HostResult + Send + Sync>;

pub type DeferredSpell = Box<dyn Fn(u64, Vec<HostValue>)>;

pub enum HostSpell {
    Sync(SyncSpell),
    Async(AsyncSpell),
    Deferred(DeferredSpell),
}

impl EiraVM {
    pub fn register_sync(
        &mut self,
        name: &str,
        spell: impl Fn(Vec<HostValue>) -> HostResult + 'static,
    ) {
        self.host_spells
            .insert(name.to_string(), HostSpell::Sync(Box::new(spell)));
    }

    pub fn register_deferred(
        &mut self,
        name: &str,
        spell: impl Fn(u64, Vec<HostValue>) + 'static,
    ) {
        self.host_spells
            .insert(name.to_string(), HostSpell::Deferred(Box::new(spell)));
    }

    pub fn register_async(
        &mut self,
        name: &str,
        spell: impl Fn(Vec<HostValue>) -> HostResult + Send + Sync + 'static,
    ) {
        self.host_spells
            .insert(name.to_string(), HostSpell::Async(Arc::new(spell)));
    }

    pub fn verify_host_spells(&self) -> Result<(), String> {
        let mut problems: Vec<String> = Vec::new();

        for import in &self.host_imports {
            if let Some(spell) = self.host_spells.get(&import.name) {
                let is_async = matches!(import.release, Weave::Promise(_));
                match (is_async, spell) {
                    (true, HostSpell::Async(_)) => {}
                    (true, HostSpell::Sync(_)) => problems.push(format!(
                        "ethereal spell '{}' is synchronous but was imported as a promise",
                        import.name
                    )),

                    (false, HostSpell::Async(_)) => problems.push(format!(
                        "ethereal spell '{}' is asynchronous but was imported as synchronous",
                        import.name
                    )),

                    (false, HostSpell::Sync(_)) => {}
                    (false, HostSpell::Deferred(_)) => problems.push(format!(
                        "ethereal spell '{}' is deferred but was imported as a synchronous spell",
                        import.name
                    )),
                    (true, HostSpell::Deferred(_)) => {}
                }
            } else {
                problems.push(format!(
                    "ethereal spell '{}' is not registered",
                    import.name
                ));
            };
        }

        if !problems.is_empty() {
            return Err(problems.join("\n"));
        }

        Ok(())
    }

    pub fn cast_host_spell(
        &mut self,
        import: usize,
        start_idx: usize,
        args_count: u8,
    ) -> Result<Value, String> {
        let import = self.host_imports[import].clone();
        let spell = &self.host_spells[&import.name];
        let mut args: Vec<HostValue> = vec![];

        for idx in 0..args_count {
            let stack_idx = start_idx + idx as usize;
            args.push(to_host(&self.stack[stack_idx])?);
        }

        match spell {
            HostSpell::Sync(f) => {
                let res = f(args)?;
                from_host(res, &import.release, &self.host_signs, &import.name)
            }
            HostSpell::Async(f) => {
                let release_weave = match import.release {
                    Weave::Promise(ref t) => *t.clone(),
                    _ => {
                        return Err(format!(
                            "Host spell '{}' is asynchronous but was imported as synchronous",
                            import.name
                        ));
                    }
                };
                let fun = f.clone();
                Ok(self.reactor.spawn(release_weave, move || fun(args)))
            }
            HostSpell::Deferred(f) => {
                let release_weave = match import.release {
                    Weave::Promise(ref t) => *t.clone(),
                    _ => {
                        return Err(format!(
                            "Host spell '{}' is deferred but was imported as synchronous",
                            import.name
                        ));
                    }
                };
                let (ticket_id, promise) = self.reactor.defer(release_weave);
                f(ticket_id, args);
                Ok(promise)
            }
        }
    }

    pub fn complete(&mut self, ticket_id: u64, result: Result<HostValue, String>) {
        self.reactor.complete(ticket_id, result);
    }
}
