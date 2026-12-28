//! The ES modules a persistent runtime can import: sources the caller already read, by
//! path relative to their folder. Nothing is read from disk while code runs.

use rquickjs::loader::{ImportAttributes, Loader, Resolver};
use rquickjs::{Ctx, Error, Module, Result};
use std::collections::BTreeMap;
use std::sync::Arc;

/// JavaScript by `/`-separated path (`lib/text.ts`), types already stripped.
pub type ModuleSources = Arc<BTreeMap<String, String>>;

/// What `import "./x"` in `base` may mean, in order.
fn candidates(base: &str, name: &str) -> Option<Vec<String>> {
    if !name.starts_with("./") && !name.starts_with("../") {
        return None;
    }
    let mut parts: Vec<&str> = base.split('/').collect();
    parts.pop();
    for part in name.split('/') {
        match part {
            "." | "" => {}
            ".." => drop(parts.pop()?),
            part => parts.push(part),
        }
    }
    let path = parts.join("/");
    Some(
        vec![format!("{path}.ts"), format!("{path}.js"), path]
            .into_iter()
            .rev()
            .collect(),
    )
}

pub(crate) struct Modules(pub ModuleSources);

impl Resolver for Modules {
    fn resolve<'js>(
        &mut self,
        _: &Ctx<'js>,
        base: &str,
        name: &str,
        _: Option<ImportAttributes<'js>>,
    ) -> Result<String> {
        let Some(candidates) = candidates(base, name) else {
            return Err(Error::new_resolving_message(
                base,
                name,
                "packages cannot be imported; copy a plain JavaScript library into the folder and import it as './name.js'",
            ));
        };
        candidates
            .into_iter()
            .find(|path| self.0.contains_key(path))
            .ok_or_else(|| Error::new_resolving_message(base, name, "there is no such file"))
    }
}

impl Loader for Modules {
    fn load<'js>(
        &mut self,
        ctx: &Ctx<'js>,
        name: &str,
        _: Option<ImportAttributes<'js>>,
    ) -> Result<Module<'js>> {
        let source = self.0.get(name).ok_or_else(|| Error::new_loading(name))?;
        Module::declare(ctx.clone(), name, source.as_str())
    }
}

#[cfg(test)]
#[path = "tests/modules.rs"]
mod tests;
