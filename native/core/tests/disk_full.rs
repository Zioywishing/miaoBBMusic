//! Run only on a dedicated small tmpfs in a private mount namespace.
use miaobb_native_core::infrastructure::{
    cache::{CacheKind, NativeFileCache},
    fragmented_media::atomic_write,
};
#[test]
#[ignore = "requires MIAOBB_ENOSPC_DIRECTORY on an isolated 4 MiB tmpfs"]
fn real_enospc_keeps_committed_files_and_removes_partial_writes() {
    let root = std::path::PathBuf::from(
        std::env::var_os("MIAOBB_ENOSPC_DIRECTORY").expect("isolated tmpfs required"),
    );
    assert!(root.is_dir());
    let path = root.join("manifest.json");
    atomic_write(&path, b"committed-manifest").unwrap();
    let error = atomic_write(&path, &vec![7; 8 * 1024 * 1024]).unwrap_err();
    assert_eq!(error.raw_os_error(), Some(28), "must be real ENOSPC");
    assert_eq!(std::fs::read(&path).unwrap(), b"committed-manifest");
    assert_eq!(
        std::fs::read_dir(&root).unwrap().count(),
        1,
        "no orphan partial file"
    );
    atomic_write(&path, b"recovered-manifest").unwrap();
    let cache = NativeFileCache::new(&root.join("cache")).unwrap();
    let retained = cache
        .put(CacheKind::OriginalAudio, b"retained-source")
        .unwrap();
    assert!(
        cache
            .put(CacheKind::OriginalAudio, &vec![3; 8 * 1024 * 1024])
            .is_err()
    );
    assert_eq!(std::fs::read(retained.path).unwrap(), b"retained-source");
    assert_eq!(std::fs::read_dir(root.join("cache")).unwrap().count(), 1);
    cache
        .put(CacheKind::OriginalAudio, b"recovered-source")
        .unwrap();
}
