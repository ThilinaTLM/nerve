//! `project.openEditor` and `project.openTerminal`.

use nerve_contracts::operations::*;
use nerve_protocol::ports::{OperationRegistry, Register, RegisterError};

use super::{failed, shaped};
use crate::projects::{ProjectEditors, ProjectTerminals};

#[derive(Clone)]
pub struct ProjectOpenHandlers {
    pub editors: ProjectEditors,
    pub terminals: ProjectTerminals,
}

impl ProjectOpenHandlers {
    pub fn register(&self, registry: &mut dyn OperationRegistry) -> Result<(), RegisterError> {
        let editors = self.editors.clone();
        registry.handle::<ProjectOpenEditor, _, _>(move |_ctx, params| {
            let editors = editors.clone();
            async move {
                let request = shaped(&params)?;
                let opened = editors.open_project(&params.project_id, request).await;
                shaped(opened.map_err(failed)?)
            }
        })?;
        let terminals = self.terminals.clone();
        registry.handle::<ProjectOpenTerminal, _, _>(move |_ctx, params| {
            let terminals = terminals.clone();
            async move {
                let request = shaped(&params)?;
                let opened = terminals.open_project(&params.project_id, request).await;
                shaped(opened.map_err(failed)?)
            }
        })
    }
}
