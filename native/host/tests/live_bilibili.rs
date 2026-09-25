use miaobb_native_core::infrastructure::media_gateway::permits_secure_media_url;
use miaobb_native_host::{BilibiliSource, SourceAdapter};

/// Live release gate. It is ignored during deterministic CI and can be run with:
/// `cargo test -p miaobb-native-host --test live_bilibili -- --ignored --nocapture`.
#[tokio::test]
#[ignore = "requires the live Bilibili service and network access"]
async fn resolves_live_search_detail_video_and_audio_streams() {
    let source = BilibiliSource::new(None).expect("create anonymous Bilibili source");
    let search = source
        .search("周杰伦", 1)
        .await
        .expect("search live Bilibili videos");
    let video = search
        .items
        .into_iter()
        .find(|item| !item.bvid.is_empty())
        .expect("search should return a playable BV item");
    let detail = source
        .detail(&video.bvid)
        .await
        .expect("load live video detail");
    let part = detail.parts.first().expect("video should have a part");
    let progressive = source
        .playable(&video.bvid, &part.cid.to_string(), 80)
        .await
        .expect("resolve a live progressive stream");
    assert!(progressive.url.starts_with("https://"));
    assert!(
        permits_secure_media_url(&reqwest::Url::parse(&progressive.url).unwrap()),
        "progressive URL must remain HTTPS: {}",
        progressive.url
    );

    let audio = source
        .download_audio(&video.bvid, &part.cid.to_string(), None)
        .await
        .expect("download a live DASH audio stream");
    assert!(audio.len() > 1_024);
    assert!(audio.windows(4).any(|window| window == b"ftyp"));
}
