use miaobb_native_core::infrastructure::cache::{CacheKind, NativeFileCache};

#[test]
fn stores_music_artifacts_under_native_owned_content_addresses() {
    let temp = tempfile::tempdir().unwrap();
    let cache = NativeFileCache::new(temp.path()).unwrap();

    let original = cache
        .put(CacheKind::OriginalAudio, b"source-audio")
        .unwrap();
    let instrumental = cache
        .put(CacheKind::Instrumental, b"separated-audio")
        .unwrap();

    assert_ne!(original.resource_id, instrumental.resource_id);
    assert_eq!(cache.read(&original.resource_id).unwrap(), b"source-audio");
    assert!(original.path.starts_with(temp.path()));
    assert!(!original.path.to_string_lossy().contains(".."));
}

#[test]
fn rejects_unknown_resources_and_clears_only_its_own_root() {
    let temp = tempfile::tempdir().unwrap();
    let sibling = temp.path().join("keep.txt");
    std::fs::write(&sibling, b"keep").unwrap();
    let root = temp.path().join("cache");
    let cache = NativeFileCache::new(&root).unwrap();
    let entry = cache.put(CacheKind::Video, b"video").unwrap();

    assert!(cache.read("../../keep.txt").is_err());
    assert_eq!(cache.clear().unwrap(), entry.size_bytes);
    assert_eq!(std::fs::read(&sibling).unwrap(), b"keep");
}

#[test]
fn concurrent_streams_publish_identical_content_without_temporary_name_collisions() {
    use std::sync::Arc;
    let root = tempfile::tempdir().unwrap();
    let cache = Arc::new(NativeFileCache::new(root.path()).unwrap());
    let bytes = Arc::new(vec![37_u8; 1024 * 1024]);
    let handles: Vec<_> = (0..8)
        .map(|_| {
            let cache = cache.clone();
            let bytes = bytes.clone();
            std::thread::spawn(move || {
                cache
                    .put_reader(
                        CacheKind::OriginalAudio,
                        &mut std::io::Cursor::new(bytes.as_slice()),
                    )
                    .unwrap()
            })
        })
        .collect();
    let entries: Vec<_> = handles
        .into_iter()
        .map(|thread| thread.join().unwrap())
        .collect();
    assert!(entries.iter().all(|entry| entry == &entries[0]));
    assert_eq!(
        cache.read(&entries[0].resource_id).unwrap(),
        bytes.as_slice()
    );
    assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 1);
}

#[test]
fn failed_stream_never_publishes_partial_content_and_removes_staging_file() {
    struct Broken;
    impl std::io::Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("injected source failure"))
        }
    }
    let root = tempfile::tempdir().unwrap();
    let cache = NativeFileCache::new(root.path()).unwrap();
    assert!(
        cache
            .put_reader(CacheKind::OriginalAudio, &mut Broken)
            .is_err()
    );
    assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 0);
}
