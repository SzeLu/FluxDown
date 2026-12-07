use fluxdown_protocol::GatewayPatchParams;
use serde_json::json;

#[test]
fn gateway_patch_is_partial_and_never_echoes_user_token() -> Result<(), serde_json::Error> {
    let patch = serde_json::from_value::<GatewayPatchParams>(json!({
        "corsEnabled": true,
        "userToken": "secret"
    }))?;
    assert_eq!(patch.cors_enabled, Some(true));
    assert_eq!(patch.api_enabled, None);
    let status = fluxdown_protocol::GatewayStatusDto {
        cors_enabled: true,
        user_token_configured: true,
        ..Default::default()
    };
    let wire = serde_json::to_string(&status)?;
    assert!(wire.contains("\"userTokenConfigured\":true"));
    assert!(!wire.contains("secret"));
    Ok(())
}
