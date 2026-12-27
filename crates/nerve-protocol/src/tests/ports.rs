use nerve_contracts::operations::*;
use serde_json::json;

use super::*;

#[test]
fn params_are_read_as_their_schema_says() {
    let refused = Some;
    for params in [
        json!([]),
        json!({"projectId": null}),
        json!({"projectId": ""}),
    ] {
        assert!(read_params::<AccountsList>(refused(params)).is_err());
    }
    assert!(read_params::<AccountsList>(None).is_ok());
    assert!(read_params::<FilesystemLocationsGet>(None).is_ok());
    assert!(read_params::<FilesystemLocationsGet>(refused(json!({}))).is_err());
    assert!(read_params::<ProjectList>(refused(json!(null))).is_err());
    assert!(read_params::<ProjectList>(None).is_err());
    assert!(read_params::<ConversationTitlesTest>(refused(json!([]))).is_err());
    assert!(read_params::<ConversationTitlesTest>(refused(json!({"notAKey": 1}))).is_err());
    let empty = refused(json!({"conversationId": ""}));
    assert!(read_params::<ConversationPreviewSystemPrompt>(empty.clone()).is_err());
    assert!(read_params::<ConversationSelectHead>(empty).is_err());
    assert!(read_params::<ProviderCatalogCustomDelete>(refused(json!({"id": ""}))).is_err());
}
