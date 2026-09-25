use miaobb_contracts::generated::{
    BootstrapSnapshotDto, FavoriteNodeDto, HybridErrorDto, HybridEventDto, HybridRequestEnvelope,
    HybridResponseEnvelope, InferenceRuntimeDto, SettingsDto, StorageUsageDto,
};

#[test]
fn generated_rust_dto_uses_the_same_camel_case_json_shape_as_hybrid() {
    let snapshot = BootstrapSnapshotDto {
        platform: "desktop".into(),
        auth: None,
        favorites: Some(FavoriteNodeDto {
            id: "root".into(),
            name: "本地收藏".into(),
            children: vec![],
            video_ids: vec![],
        }),
        models: vec![],
        settings: Some(SettingsDto {
            wifi_only: true,
            resume_playback: true,
            auto_profile: true,
            follow_system: true,
        }),
        tasks: vec![],
        player: None,
        revision: "1".into(),
        storage: Some(StorageUsageDto {
            media_cache_bytes: 1,
            separation_bytes: 2,
            model_bytes: 3,
            total_bytes: 6,
        }),
        favorite_videos: vec![],
        inference_runtime: Some(InferenceRuntimeDto {
            device_kind: "gpu".into(),
            provider: "WebGPU (Vulkan)".into(),
            accelerated: true,
            fallback_reason: None,
        }),
    };

    let json = serde_json::to_value(snapshot).unwrap();
    assert_eq!(json["platform"], "desktop");
    assert_eq!(json["favorites"]["videoIds"], serde_json::json!([]));
    assert_eq!(json["settings"]["wifiOnly"], true);
    assert_eq!(json["storage"]["totalBytes"], 6);
    assert_eq!(json["inferenceRuntime"]["deviceKind"], "gpu");
}

#[test]
fn generated_hybrid_envelopes_and_events_use_one_camel_case_wire_contract() {
    let request = HybridRequestEnvelope {
        request_id: "request-1".into(),
        method: "search.videos".into(),
        payload_json: r#"{"query":"晴天","cursor":""}"#.into(),
        protocol_version: 1,
    };
    let response = HybridResponseEnvelope {
        request_id: "request-1".into(),
        result_json: None,
        error: Some(HybridErrorDto {
            code: "source.failed".into(),
            category: "source".into(),
            retryable: true,
            user_action: Some("retry".into()),
            trace_id: "trace-1".into(),
        }),
        protocol_version: 1,
    };
    let event = HybridEventDto {
        event_id: "event-1".into(),
        sequence: "1".into(),
        topic: "task.changed".into(),
        payload_json: r#"{"status":"running"}"#.into(),
    };

    let request_json = serde_json::to_value(request).unwrap();
    let response_json = serde_json::to_value(response).unwrap();
    let event_json = serde_json::to_value(event).unwrap();
    assert_eq!(
        request_json["payloadJson"],
        r#"{"query":"晴天","cursor":""}"#
    );
    assert_eq!(request_json["protocolVersion"], 1);
    assert_eq!(response_json["error"]["userAction"], "retry");
    assert_eq!(event_json["payloadJson"], r#"{"status":"running"}"#);
    assert!(request_json.get("payload_json").is_none());
    assert!(event_json.get("payload").is_none());
}
