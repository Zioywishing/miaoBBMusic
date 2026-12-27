//! Split behavioral contract test suites for `lim-codecs`:
//! - [`verify_playback_controller_contract`]: anchored clock (24fps@120Hz), decoupled
//!   buffering/pause intent, `SeekMode::Exact` pre-roll drop, rate validation, 5-dim generation.
//! - [`verify_sync_video_output_contract`]: deterministic synchronous [`VideoOutput`] backends
//!   (such as [`crate::SyntheticCinemaOutput`]).
//! - [`verify_async_decoder_lifecycle_contract`]: asynchronous hardware [`crate::VideoDecoder`] backends
//!   (explicitly does NOT demand synthetic synchronous frames immediately after `Seek`/`reset`).

use crate::{
    CodecError, FrameAcceptOutcome, FrameInfo, GenerationDimension, GenerationStamp, MediaCommand,
    MediaTime, PlaybackController, PlaybackState, SeekMode, VideoColorInfo, VideoDecoder,
    VideoOutput,
};

/// Verifies the full anchored behavioral contract of [`PlaybackController`].
pub fn verify_playback_controller_contract() {
    let mut ctrl = PlaybackController::new();
    assert_eq!(ctrl.state(), PlaybackState::Idle);
    assert_eq!(ctrl.stream_epoch(), 1);

    let dur = MediaTime::new(10 * 24, 24).expect("valid 10s duration");
    let epoch_open = ctrl.open(Some(dur)).expect("open");
    assert_eq!(epoch_open, 2);
    assert_eq!(ctrl.state(), PlaybackState::Opening);

    ctrl.mark_ready(None).expect("mark_ready");
    assert_eq!(ctrl.state(), PlaybackState::Ready);

    // Parameter validation (including negative & uncertified rates).
    assert!(matches!(
        ctrl.apply_command(MediaCommand::SetRate(0.0)),
        Err(CodecError::InvalidRate(_))
    ));
    assert!(matches!(
        ctrl.apply_command(MediaCommand::SetRate(-1.0)),
        Err(CodecError::InvalidRate(_))
    ));
    assert!(matches!(
        ctrl.apply_command(MediaCommand::SetRate(2.0)),
        Err(CodecError::InvalidRate(_))
    ));
    assert!(matches!(
        ctrl.apply_command(MediaCommand::SetRate(f64::NAN)),
        Err(CodecError::InvalidRate(_))
    ));
    assert!(matches!(
        ctrl.apply_command(MediaCommand::SetVolume(-0.1)),
        Err(CodecError::InvalidVolume(_))
    ));
    assert!(matches!(
        ctrl.apply_command(MediaCommand::SetVolume(1.5)),
        Err(CodecError::InvalidVolume(_))
    ));
    assert!(matches!(
        ctrl.apply_command(MediaCommand::Seek {
            position: MediaTime {
                value: 0,
                timescale: 0
            },
            mode: SeekMode::Exact
        }),
        Err(CodecError::InvalidTime(_))
    ));

    ctrl.apply_command(MediaCommand::SetRate(1.0))
        .expect("valid certified 1.0x rate");
    ctrl.apply_command(MediaCommand::SetVolume(0.75))
        .expect("valid volume");
    ctrl.apply_command(MediaCommand::Play).expect("play");
    assert_eq!(ctrl.state(), PlaybackState::Playing);

    // P0 regression test: 24fps media ticked at 120Hz (dt = 1/120 = 0.00833s) MUST advance!
    for _ in 0..120 {
        ctrl.advance_clock(1.0 / 120.0).expect("120Hz tick");
    }
    assert!(
        (ctrl.position_secs() - 1.0).abs() < 1e-6,
        "24fps @ 120Hz must advance smoothly to 1.0s, got {}",
        ctrl.position_secs()
    );
    assert_eq!(ctrl.position(), MediaTime::new(24, 24).unwrap());

    // P0 regression test: pausing during Buffering MUST stay Paused when buffering ends!
    ctrl.set_buffering(true).expect("start buffering");
    assert_eq!(ctrl.state(), PlaybackState::Buffering);
    ctrl.apply_command(MediaCommand::Pause)
        .expect("pause during buffering");
    assert_eq!(ctrl.state(), PlaybackState::Paused);
    ctrl.set_buffering(false).expect("finish buffering");
    assert_eq!(
        ctrl.state(),
        PlaybackState::Paused,
        "ending buffering after user Pause must NOT force Playing"
    );
    ctrl.apply_command(MediaCommand::Play).expect("resume play");
    assert_eq!(ctrl.state(), PlaybackState::Playing);

    let frame1 = FrameInfo {
        stream_epoch: epoch_open,
        serial: 1,
        pts: MediaTime::new(24, 24).unwrap(),
        duration: Some(MediaTime::new(1, 24).unwrap()),
        coded_size: [1920, 1080],
        display_size: [1920, 1080],
        color: VideoColorInfo::bt709_limited(),
    };
    assert_eq!(
        ctrl.accept_frame(&frame1).expect("accept frame 1"),
        FrameAcceptOutcome::Accepted
    );
    assert_eq!(
        ctrl.accept_frame(&frame1).expect("skip duplicate"),
        FrameAcceptOutcome::DuplicateSkipped
    );

    // SeekMode::Exact increments epoch, rejects old epoch, and drops pre-target frames!
    ctrl.apply_command(MediaCommand::Seek {
        position: MediaTime::new(4 * 24, 24).unwrap(),
        mode: SeekMode::Exact,
    })
    .expect("seek exact");
    let epoch_seek = ctrl.stream_epoch();
    assert_eq!(epoch_seek, epoch_open + 1);
    assert_eq!(ctrl.state(), PlaybackState::Seeking);
    assert_eq!(
        ctrl.accept_frame(&frame1),
        Err(CodecError::StaleEpoch {
            expected: epoch_seek,
            actual: epoch_open
        })
    );

    // Pre-target frame decoded from keyframe at t=3.0s must be dropped without settling Exact seek!
    let pre_target = FrameInfo {
        stream_epoch: epoch_seek,
        serial: 72,
        pts: MediaTime::new(3 * 24, 24).unwrap(),
        ..frame1
    };
    assert_eq!(
        ctrl.accept_frame(&pre_target).expect("drop pre-seek"),
        FrameAcceptOutcome::DroppedPreSeek
    );
    assert_eq!(ctrl.state(), PlaybackState::Seeking);

    // Frame at target settles Seeking back to Playing.
    let frame_after_seek = FrameInfo {
        stream_epoch: epoch_seek,
        serial: 96,
        pts: MediaTime::new(4 * 24, 24).unwrap(),
        ..frame1
    };
    assert_eq!(
        ctrl.accept_frame(&frame_after_seek)
            .expect("accept target frame"),
        FrameAcceptOutcome::Accepted
    );
    assert_eq!(ctrl.state(), PlaybackState::Playing);

    // 5-dimension GenerationStamp validation.
    let live = GenerationStamp {
        session_gen: 1,
        stream_epoch: epoch_seek,
        track_config_gen: 2,
        gpu_ctx_gen: 3,
        slot_ticket: 4,
    };
    assert!(live.validate_against(live).is_ok());
    assert_eq!(
        GenerationStamp {
            gpu_ctx_gen: 2,
            ..live
        }
        .validate_against(live),
        Err(CodecError::StaleGeneration {
            dimension: GenerationDimension::GpuContext,
            expected: 3,
            actual: 2
        })
    );

    // Advance past duration -> Ended.
    ctrl.advance_clock(7.0).expect("advance to EOS");
    assert_eq!(ctrl.state(), PlaybackState::Ended);
    assert_eq!(ctrl.position(), dur);

    // Enable looping and restart from Ended.
    ctrl.set_looping(true);
    ctrl.apply_command(MediaCommand::Play)
        .expect("restart from Ended");
    assert_eq!(ctrl.state(), PlaybackState::Playing);
    let epoch_before_loop = ctrl.stream_epoch();
    ctrl.advance_clock(10.5).expect("loop wrap");
    assert_eq!(ctrl.state(), PlaybackState::Playing);
    assert!(ctrl.stream_epoch() > epoch_before_loop);

    // Close permanently retires controller.
    ctrl.apply_command(MediaCommand::Close).expect("close");
    assert_eq!(ctrl.state(), PlaybackState::Closed);
    assert_eq!(
        ctrl.apply_command(MediaCommand::Play),
        Err(CodecError::Closed)
    );
    assert_eq!(ctrl.advance_clock(0.016), Err(CodecError::Closed));
    assert_eq!(ctrl.accept_frame(&frame_after_seek), Err(CodecError::Closed));
}

/// Verifies the shared behavioral contract for synchronous deterministic [`VideoOutput`]
/// implementations (such as [`crate::SyntheticCinemaOutput`]).
pub fn verify_sync_video_output_contract<O>(
    output: &mut O,
    extract_info: impl Fn(&O::Frame) -> FrameInfo,
) where
    O: VideoOutput,
{
    assert!(matches!(
        output.acquire_frame(MediaTime {
            value: 0,
            timescale: 0
        }),
        Err(CodecError::InvalidTime(_))
    ));
    assert!(matches!(
        output.on_command(MediaCommand::SetRate(0.0)),
        Err(CodecError::InvalidRate(_))
    ));
    assert!(matches!(
        output.on_command(MediaCommand::SetVolume(2.0)),
        Err(CodecError::InvalidVolume(_))
    ));

    output.on_command(MediaCommand::Play).expect("play");
    let frame_a = output
        .acquire_frame(MediaTime::new(0, 24).unwrap())
        .expect("acquire frame 0")
        .expect("sync output should yield initial frame");
    let info_a = extract_info(&frame_a);
    assert!(info_a.coded_size[0] > 0 && info_a.coded_size[1] > 0);
    assert!(info_a.display_size[0] > 0 && info_a.display_size[1] > 0);
    info_a.pts.validate().expect("valid pts");

    output
        .on_command(MediaCommand::Seek {
            position: MediaTime::new(24, 24).unwrap(),
            mode: SeekMode::Exact,
        })
        .expect("seek");
    let frame_b = output
        .acquire_frame(MediaTime::new(24, 24).unwrap())
        .expect("acquire frame after seek")
        .expect("sync output should yield post-seek frame");
    let info_b = extract_info(&frame_b);
    assert!(info_b.stream_epoch > info_a.stream_epoch);

    output.on_gpu_context_lost();
    let frame_c = output
        .acquire_frame(MediaTime::new(25, 24).unwrap())
        .expect("acquire after gpu context lost")
        .expect("sync output should recover after gpu context loss");
    assert_eq!(extract_info(&frame_c).stream_epoch, info_b.stream_epoch);

    output.on_command(MediaCommand::Close).expect("close");
    assert_eq!(
        output.on_command(MediaCommand::Play),
        Err(CodecError::Closed)
    );
    assert!(matches!(
        output.acquire_frame(MediaTime::new(26, 24).unwrap()),
        Err(CodecError::Closed)
    ));
}

/// Verifies asynchronous hardware [`VideoDecoder`] lifecycle contracts (`reset` vs `drain`,
/// non-blocking `poll_frame` returning `Ok(None)` when empty, and permanent `Closed` rejection
/// after `close()`) without demanding synthetic frames immediately after `reset`.
pub fn verify_async_decoder_lifecycle_contract<D: VideoDecoder>(decoder: &mut D) {
    assert!(
        decoder.poll_frame().expect("empty poll").is_none(),
        "unfed async decoder must return Ok(None)"
    );
    decoder.reset(2).expect("reset to epoch 2");
    assert!(
        decoder.poll_frame().expect("post-reset poll").is_none(),
        "freshly reset async hardware decoder must NOT synthesize fake frames"
    );
    decoder.close();
    assert_eq!(decoder.drain(), Err(CodecError::Closed));
    assert_eq!(decoder.reset(3), Err(CodecError::Closed));
}
