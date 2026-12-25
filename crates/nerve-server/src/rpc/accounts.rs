//! The model and account operations of `nerve-pi`, registered one by one so that
//! their parameters are checked against the contracts first.

use std::sync::Arc;

use futures::FutureExt;
use nerve_contracts::operations::*;
use nerve_contracts::{ApiError, Operation};
use nerve_pi::operations::{OperationError, Operations};
use nerve_protocol::ports::{InvalidParams, OperationRegistry, RegisterError};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::json;

use crate::adapters::models::Catalogue;

pub fn failed(error: OperationError) -> ApiError {
    ApiError::new(error.status, error.code, error.message)
}

fn forward<O>(
    registry: &mut dyn OperationRegistry,
    operations: &Arc<Operations>,
    catalogue: &Catalogue,
) -> Result<(), RegisterError>
where
    O: Operation,
    O::Params: DeserializeOwned + Serialize,
{
    let (operations, catalogue) = (operations.clone(), catalogue.clone());
    registry.add(
        O::METHOD,
        Arc::new(move |_, params| {
            let params = params.unwrap_or_else(|| json!({}));
            // What the schema makes of them: defaults filled in, unknown members dropped.
            let checked: O::Params = serde_json::from_value(params).map_err(|_| InvalidParams)?;
            let params = serde_json::to_value(&checked).map_err(|_| InvalidParams)?;
            let (operations, catalogue) = (operations.clone(), catalogue.clone());
            Ok(async move {
                catalogue.ready().await.map_err(ApiError::internal)?;
                operations.call(O::METHOD, &params).await.map_err(failed)
            }
            .boxed())
        }),
    )
}

pub fn register(
    registry: &mut dyn OperationRegistry,
    operations: &Arc<Operations>,
    catalogue: &Catalogue,
) -> Result<(), RegisterError> {
    macro_rules! forward {
        ($($operation:ty),+) => {
            $(forward::<$operation>(registry, operations, catalogue)?;)+
        };
    }
    forward!(
        ModelList,
        AuthProvidersList,
        AccountsList,
        AccountsSave,
        AccountsMove,
        AccountsDuplicate,
        AccountsClearCredentials,
        AccountsSignIn,
        AccountsDelete,
        AccountsHealthList,
        AccountsTest,
        ProviderCatalogGet,
        ProviderCatalogCustomUpsert,
        ProviderCatalogCustomDelete,
        ProviderCatalogModelUpsert,
        ProviderCatalogModelDelete,
        UsageSubscriptionGet
    );
    Ok(())
}
