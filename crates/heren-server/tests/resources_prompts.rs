//! Resources/prompts expuestos por el server heren (Fase 6).
//! Sin transporte: FlojoTester los lista/lee en proceso. (o(###o))

use flojo_mcp::prelude::*;
use heren_server::Heren;

#[tokio::test]
async fn resources_and_prompts_are_exposed() {
    let t = FlojoTester::with_context(Heren::new(), Context::default());

    let resources = t.list_resources().await.expect("list_resources");
    let uris: Vec<String> = resources.iter().map(|r| r.uri.to_string()).collect();
    assert!(
        uris.iter().any(|u| u == "heren://guidelines"),
        "falta guidelines: {uris:?}"
    );
    assert!(
        uris.iter().any(|u| u == "heren://status"),
        "falta status: {uris:?}"
    );

    let guidelines = t
        .read_resource("heren://guidelines")
        .await
        .expect("read guidelines");
    assert!(
        guidelines.contains("capture"),
        "guidelines debe documentar capture"
    );
    assert!(
        guidelines.contains("press_action"),
        "guidelines debe documentar runtime"
    );
    assert!(
        guidelines.len() > 1500,
        "guidelines truncado: {} chars",
        guidelines.len()
    );

    let status = t
        .read_resource("heren://status")
        .await
        .expect("read status");
    let parsed: serde_json::Value = serde_json::from_str(&status).expect("status JSON");
    assert!(
        parsed.get("connected").is_some(),
        "status sin connected: {status}"
    );

    let prompts = t.list_prompts().await.expect("list_prompts");
    let names: Vec<String> = prompts.iter().map(|p| p.name.to_string()).collect();
    assert!(
        names.iter().any(|n| n == "inspect_scene"),
        "falta prompt inspect_scene: {names:?}"
    );
    assert!(
        names.iter().any(|n| n == "verify_change"),
        "falta prompt verify_change: {names:?}"
    );

    let msgs = t
        .get_prompt_text(
            "inspect_scene",
            serde_json::json!({"scene_path": "res://main.tscn"}),
        )
        .await
        .expect("get_prompt inspect_scene");
    assert!(
        msgs.iter()
            .any(|(_, text)| text.contains("res://main.tscn")),
        "prompt sin el path: {msgs:?}"
    );
}
