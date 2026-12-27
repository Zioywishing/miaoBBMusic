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

/// Live smoke test for Wave 1 public Bilibili endpoints. Run with:
/// `cargo test -p miaobb-native-host --test live_bilibili live_wave1_public_endpoints -- --ignored --nocapture`.
#[tokio::test]
#[ignore = "requires the live Bilibili service and network access"]
async fn live_wave1_public_endpoints_deserialize_cleanly() {
    let source = BilibiliSource::new(None).expect("create anonymous Bilibili source");

    for category in ["rcmd", "popular", "music", "cover", "performance", "live"] {
        let feed = source
            .recommended_feed(category, 1, 1)
            .await
            .unwrap_or_else(|err| panic!("fetch live feed {category}: {err}"));
        assert!(!feed.items.is_empty(), "feed.{category} should not be empty");
        println!(
            "[live] feed.{category}: {} items, has_more={}, first={} ({})",
            feed.items.len(),
            feed.has_more,
            feed.items[0].bvid,
            feed.items[0].title
        );
    }

    let music = source
        .recommended_feed("music", 1, 1)
        .await
        .expect("fetch live music feed");
    let target_bvid = music.items[0].bvid.clone();
    let detail = source
        .detail(&target_bvid)
        .await
        .expect("fetch live video detail");
    let aid = detail.aid.expect("video detail should include aid");
    let cid = detail
        .parts
        .first()
        .expect("video should have at least 1 part")
        .cid;
    println!(
        "[live] detail: bvid={} aid={} cid={} stats={:?}",
        detail.summary.bvid, aid, cid, detail.stats
    );

    let related = source
        .related_videos(&target_bvid)
        .await
        .expect("fetch live related videos");
    assert!(!related.is_empty(), "related videos should not be empty");
    println!("[live] related: {} items", related.len());

    let comments = source
        .comments_main(aid, "hot", 0, None)
        .await
        .expect("fetch live comments");
    println!(
        "[live] comments: total={} items={} pinned={}",
        comments.total,
        comments.items.len(),
        comments.pinned.is_some()
    );
    if let Some(root_comment) = comments.items.iter().find(|c| c.reply_count > 0) {
        let replies = source
            .comments_replies(aid, root_comment.rpid, 1, 5)
            .await
            .expect("fetch live comment replies");
        println!(
            "[live] comments.replies: root={} total={} items={}",
            root_comment.rpid,
            replies.total,
            replies.items.len()
        );
    }

    let danmaku = source
        .danmaku_list(cid)
        .await
        .expect("fetch live danmaku");
    println!("[live] danmaku: {} items", danmaku.len());

    let hot = source
        .search_hot()
        .await
        .expect("fetch live hot search");
    assert!(!hot.is_empty(), "hot search should not be empty");
    println!("[live] search.hot: {} items, first={}", hot.len(), hot[0].keyword);

    let suggest = source
        .search_suggest("周杰伦")
        .await
        .expect("fetch live search suggest");
    println!(
        "[live] search.suggest: {} items {:?}",
        suggest.len(),
        suggest.first()
    );

    if let Some(mid) = detail.author_id.as_deref() {
        let profile = source
            .space_profile(mid)
            .await
            .expect("fetch live space profile");
        println!(
            "[live] space.profile: mid={} name={} fans={}",
            profile.mid, profile.name, profile.fans
        );
        match source.space_videos(mid, 1, 5, "pubdate", None).await {
            Ok(videos) => println!(
                "[live] space.videos: mid={} total={} items={}",
                videos.mid,
                videos.total,
                videos.items.len()
            ),
            Err(err) => println!("[live] space.videos anonymous note: {err}"),
        }
    }
}
