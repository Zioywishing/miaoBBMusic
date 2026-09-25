#[cfg(unix)]
mod unix_tests {
    use std::os::unix::fs::PermissionsExt;

    use miaobb_native_core::application::ports::{AudioSeparator, SeparationRequest};
    use miaobb_native_core::infrastructure::uvr::UvrProcessSeparator;

    #[tokio::test]
    async fn runs_uvr_as_a_native_child_process_without_a_shell() {
        let temp = tempfile::tempdir().unwrap();
        let executable = temp.path().join("fake-uvr");
        std::fs::write(
            &executable,
            "#!/bin/sh\nwhile [ $# -gt 0 ]; do\n  if [ \"$1\" = \"--output\" ]; then shift; output=$1; fi\n  shift\ndone\nprintf instrumental > \"$output/instrumental.wav\"\nprintf vocal > \"$output/vocals.wav\"\n",
        )
        .unwrap();
        let mut permissions = std::fs::metadata(&executable).unwrap().permissions();
        permissions.set_mode(0o700);
        std::fs::set_permissions(&executable, permissions).unwrap();
        let input = temp.path().join("source audio.wav");
        let model = temp.path().join("model.onnx");
        let output = temp.path().join("result folder");
        std::fs::write(&input, b"audio").unwrap();
        std::fs::write(&model, b"model").unwrap();
        let separator = UvrProcessSeparator::new(&executable);

        let result = separator
            .separate(
                SeparationRequest {
                    checkpoint: None,
                    input_audio: input,
                    model_path: model,
                    output_dir: output,
                },
                None,
            )
            .await
            .unwrap();

        assert_eq!(
            std::fs::read(result.instrumental_path).unwrap(),
            b"instrumental"
        );
        assert_eq!(std::fs::read(result.vocal_path).unwrap(), b"vocal");
    }

    #[tokio::test]
    async fn rejects_relative_or_missing_inputs_before_spawning() {
        let separator = UvrProcessSeparator::new("/does/not/exist".as_ref());
        let result = separator
            .separate(
                SeparationRequest {
                    checkpoint: None,
                    input_audio: "relative.wav".into(),
                    model_path: "relative.onnx".into(),
                    output_dir: "relative-output".into(),
                },
                None,
            )
            .await;
        assert!(result.is_err());
    }
}
