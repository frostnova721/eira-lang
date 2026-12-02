use std::{thread, time::Duration};

use crate::compiler::{reagents::WovenReagent, weaves::Weave};
use crate::runtime::host_value::HostValue;
use crate::values::spell::SpellInfo;
use crate::{EiraVM, Value};

pub fn slumber_info() -> SpellInfo {
    SpellInfo {
        name: "slumber".to_string(),
        reagents: vec![WovenReagent { weave: Weave::Num }],
        release_weave: Weave::Promise(Box::new(Weave::Empty)),
        upvalues: vec![],
        is_long: false,
        host_name: None,
    }
}

/// Sleeps for the given milliseconds on a worker thread.
pub fn slumber_handler(vm: &mut EiraVM, arg_start_idx: usize, _argc: usize) -> Result<Value, String> {
    let arg_val = &vm.stack[arg_start_idx];
    let ms = arg_val
        .extract_number()
        .ok_or_else(|| format!("Expected a Num argument for slumber, got '{:?}'", arg_val))?;

    if !ms.is_finite() || ms < 0.0 {
        return Err(format!(
            "slumber expects a non-negative number of milliseconds, got {}",
            ms
        ));
    }

    let duration = Duration::from_secs_f64(ms / 1000.0);
    Ok(vm.reactor.spawn(Weave::Empty, move || {
        thread::sleep(duration);
        Ok(HostValue::Empty)
    }))
}
