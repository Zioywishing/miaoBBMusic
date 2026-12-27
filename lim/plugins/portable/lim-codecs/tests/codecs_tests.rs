#![forbid(unsafe_code)]

use std::cmp::Ordering;

use lim_codecs::analysis::{
    LogSpectrumAnalyzer, PcmBlock, compute_rgb_parade_counts_bounded, compute_rgb_parade_histogram,
    pack_spectrum_vec4, spectrum_32,
};
use lim_codecs::contract_tests::{
    verify_playback_controller_contract, verify_sync_video_output_contract,
};
use lim_codecs::demux::flv::FlvDemuxer;
use lim_codecs::demux::isobmff::IsobmffDemuxer;
use lim_codecs::demux::{DemuxEvent, DemuxInputOutcome, Demuxer};
use lim_codecs::{
    AudioCodec, CodecError, ExternalFrame, ExternalTextureId, FrameAvailable, FrameInfo,
    MediaCommand, MediaTime, PlaybackController, SeekMode, SyntheticCinemaConfig,
    SyntheticCinemaOutput, TrackDescriptor, VideoCodec, VideoOutput, publish_frame_to_slot,
    publish_in_place_frame_invalidation,
};
use lim_ui_core::skia_safe as sk;
use lim_ui_core::taffy::{Dimension, Size, Style};
use lim_ui_core::{
    Background, BoundsPolicy, DrawOp, ImageSource, RepaintRegion, ReplayRequest, UiEngine,
    ViewportId, VisualSpec,
};

fn mp4_box(fourcc: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let total = (8 + body.len()) as u32;
    let mut out = Vec::with_capacity(total as usize);
    out.extend_from_slice(&total.to_be_bytes());
    out.extend_from_slice(fourcc);
    out.extend_from_slice(body);
    out
}

fn mp4_fullbox(fourcc: &[u8; 4], version: u8, flags: u32, body: &[u8]) -> Vec<u8> {
    let mut fb = Vec::with_capacity(4 + body.len());
    fb.push(version);
    fb.push(((flags >> 16) & 0xff) as u8);
    fb.push(((flags >> 8) & 0xff) as u8);
    fb.push((flags & 0xff) as u8);
    fb.extend_from_slice(body);
    mp4_box(fourcc, &fb)
}

fn build_synthetic_fmp4_dash_stream() -> Vec<u8> {
    // ftyp
    let ftyp = mp4_box(b"ftyp", b"isom\0\0\x02\0isomiso6dash");

    // Video track (track_id = 1, timescale = 90000, H.264 avcC)
    let mut tkhd = vec![0u8; 80];
    tkhd[8..12].copy_from_slice(&1u32.to_be_bytes()); // track_id = 1
    tkhd[72..76].copy_from_slice(&(1280u32 << 16).to_be_bytes());
    tkhd[76..80].copy_from_slice(&(720u32 << 16).to_be_bytes());
    let tkhd_box = mp4_fullbox(b"tkhd", 0, 3, &tkhd);

    let mut mdhd = vec![0u8; 20];
    mdhd[8..12].copy_from_slice(&90_000u32.to_be_bytes());
    mdhd[12..16].copy_from_slice(&180_000u32.to_be_bytes());
    let mdhd_box = mp4_fullbox(b"mdhd", 0, 0, &mdhd);

    let mut hdlr = vec![0u8; 20];
    hdlr[4..8].copy_from_slice(b"vide");
    let hdlr_box = mp4_fullbox(b"hdlr", 0, 0, &hdlr);

    let avcc_payload = [0x01, 0x42, 0x00, 0x1e, 0xff, 0xe1, 0x00, 0x02, 0x67, 0x42, 0x01, 0x00, 0x02, 0x68, 0xce];
    let avcc_box = mp4_box(b"avcC", &avcc_payload);
    let mut avc1 = vec![0u8; 78];
    avc1[24..26].copy_from_slice(&1280u16.to_be_bytes());
    avc1[26..28].copy_from_slice(&720u16.to_be_bytes());
    avc1.extend_from_slice(&avcc_box);
    let avc1_box = mp4_box(b"avc1", &avc1);
    let mut stsd_body = Vec::new();
    stsd_body.extend_from_slice(&1u32.to_be_bytes());
    stsd_body.extend_from_slice(&avc1_box);
    let stsd_box = mp4_fullbox(b"stsd", 0, 0, &stsd_body);
    let stbl = mp4_box(b"stbl", &stsd_box);
    let minf = mp4_box(b"minf", &stbl);
    let mut mdia_body = Vec::new();
    mdia_body.extend_from_slice(&mdhd_box);
    mdia_body.extend_from_slice(&hdlr_box);
    mdia_body.extend_from_slice(&minf);
    let mdia = mp4_box(b"mdia", &mdia_body);
    let mut trak_body = Vec::new();
    trak_body.extend_from_slice(&tkhd_box);
    trak_body.extend_from_slice(&mdia);
    let trak_v = mp4_box(b"trak", &trak_body);

    // Audio track (track_id = 2, timescale = 48000, AAC-LC esds -> 48kHz stereo)
    let mut tkhd_a = vec![0u8; 80];
    tkhd_a[8..12].copy_from_slice(&2u32.to_be_bytes());
    let tkhd_a_box = mp4_fullbox(b"tkhd", 0, 3, &tkhd_a);
    let mut mdhd_a = vec![0u8; 20];
    mdhd_a[8..12].copy_from_slice(&48_000u32.to_be_bytes());
    let mdhd_a_box = mp4_fullbox(b"mdhd", 0, 0, &mdhd_a);
    let mut hdlr_a = vec![0u8; 20];
    hdlr_a[4..8].copy_from_slice(b"soun");
    let hdlr_a_box = mp4_fullbox(b"hdlr", 0, 0, &hdlr_a);
    // ASC = 0x11 0x90 -> AAC-LC (2), 48000 Hz (idx 3), 2 channels (2)
    let esds_payload = [
        0x03, 0x15, 0x00, 0x02, 0x00, // ES_DescrTag
        0x04, 0x11, 0x40, 0x15, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x05, 0x02, 0x11, 0x90, // DecSpecificInfoTag (AudioSpecificConfig)
    ];
    let esds_box = mp4_fullbox(b"esds", 0, 0, &esds_payload);
    let mut mp4a = vec![0u8; 28];
    mp4a[16..18].copy_from_slice(&2u16.to_be_bytes());
    mp4a[24..28].copy_from_slice(&(48_000u32 << 16).to_be_bytes());
    mp4a.extend_from_slice(&esds_box);
    let mp4a_box = mp4_box(b"mp4a", &mp4a);
    let mut stsd_a_body = Vec::new();
    stsd_a_body.extend_from_slice(&1u32.to_be_bytes());
    stsd_a_body.extend_from_slice(&mp4a_box);
    let stsd_a_box = mp4_fullbox(b"stsd", 0, 0, &stsd_a_body);
    let stbl_a = mp4_box(b"stbl", &stsd_a_box);
    let minf_a = mp4_box(b"minf", &stbl_a);
    let mut mdia_a_body = Vec::new();
    mdia_a_body.extend_from_slice(&mdhd_a_box);
    mdia_a_body.extend_from_slice(&hdlr_a_box);
    mdia_a_body.extend_from_slice(&minf_a);
    let mdia_a = mp4_box(b"mdia", &mdia_a_body);
    let mut trak_a_body = Vec::new();
    trak_a_body.extend_from_slice(&tkhd_a_box);
    trak_a_body.extend_from_slice(&mdia_a);
    let trak_a = mp4_box(b"trak", &trak_a_body);

    let mut trex_v = Vec::new();
    trex_v.extend_from_slice(&1u32.to_be_bytes());
    trex_v.extend_from_slice(&1u32.to_be_bytes());
    trex_v.extend_from_slice(&3000u32.to_be_bytes());
    trex_v.extend_from_slice(&0u32.to_be_bytes());
    trex_v.extend_from_slice(&0u32.to_be_bytes());
    let mvex = mp4_box(b"mvex", &mp4_fullbox(b"trex", 0, 0, &trex_v));

    let mut moov_body = Vec::new();
    moov_body.extend_from_slice(&trak_v);
    moov_body.extend_from_slice(&trak_a);
    moov_body.extend_from_slice(&mvex);
    let moov = mp4_box(b"moov", &moov_body);

    // Fragment (moof + mdat) with trun v1 signed NEGATIVE composition time offset (-3000)!
    let pkt1 = [0x00, 0x00, 0x00, 0x04, 0x65, 0x88, 0x80, 0x11];
    let pkt2 = [0x00, 0x00, 0x00, 0x03, 0x41, 0x9a, 0x22];

    let mfhd = mp4_fullbox(b"mfhd", 0, 0, &1u32.to_be_bytes());
    let tfhd = mp4_fullbox(b"tfhd", 0, 0x020000, &1u32.to_be_bytes()); // default_base_is_moof
    let tfdt = mp4_fullbox(b"tfdt", 1, 0, &9000u64.to_be_bytes()); // base_dts = 9000

    // trun v1 flags: data_offset(0x1) | sample_dur(0x100) | sample_size(0x200) | sample_flags(0x400) | cto(0x800)
    let build_moof = |data_offset: i32| {
        let mut trun_body = Vec::new();
        trun_body.extend_from_slice(&2u32.to_be_bytes()); // 2 samples
        trun_body.extend_from_slice(&data_offset.to_be_bytes());
        // Sample 0: keyframe (flags=0x02000000), dur=3000, size=8, cto=+3000 -> pts = 12000
        trun_body.extend_from_slice(&3000u32.to_be_bytes());
        trun_body.extend_from_slice(&(pkt1.len() as u32).to_be_bytes());
        trun_body.extend_from_slice(&0x0200_0000u32.to_be_bytes());
        trun_body.extend_from_slice(&3000i32.to_be_bytes());
        // Sample 1: B-frame non-sync (flags=0x01010000), dur=3000, size=7, cto=-3000 -> dts=12000, pts=9000!
        trun_body.extend_from_slice(&3000u32.to_be_bytes());
        trun_body.extend_from_slice(&(pkt2.len() as u32).to_be_bytes());
        trun_body.extend_from_slice(&0x0101_0000u32.to_be_bytes());
        trun_body.extend_from_slice(&(-3000i32).to_be_bytes());
        let trun = mp4_fullbox(b"trun", 1, 0x000f01, &trun_body);
        let mut traf_body = Vec::new();
        traf_body.extend_from_slice(&tfhd);
        traf_body.extend_from_slice(&tfdt);
        traf_body.extend_from_slice(&trun);
        let traf = mp4_box(b"traf", &traf_body);
        let mut moof_body = Vec::new();
        moof_body.extend_from_slice(&mfhd);
        moof_body.extend_from_slice(&traf);
        mp4_box(b"moof", &moof_body)
    };
    let probe_moof = build_moof(0);
    let moof = build_moof((probe_moof.len() + 8) as i32);

    let mut mdat_payload = Vec::new();
    mdat_payload.extend_from_slice(&pkt1);
    mdat_payload.extend_from_slice(&pkt2);
    let mdat = mp4_box(b"mdat", &mdat_payload);

    // sidx pointing to the moof+mdat fragment
    let frag_size = (moof.len() + mdat.len()) as u32;
    let mut sidx_body = Vec::new();
    sidx_body.extend_from_slice(&1u32.to_be_bytes()); // ref_id
    sidx_body.extend_from_slice(&90_000u32.to_be_bytes()); // timescale
    sidx_body.extend_from_slice(&9000u32.to_be_bytes()); // earliest_pts
    sidx_body.extend_from_slice(&0u32.to_be_bytes()); // first_offset
    sidx_body.extend_from_slice(&0u16.to_be_bytes()); // reserved
    sidx_body.extend_from_slice(&1u16.to_be_bytes()); // 1 ref
    sidx_body.extend_from_slice(&(frag_size & 0x7fff_ffff).to_be_bytes());
    sidx_body.extend_from_slice(&6000u32.to_be_bytes());
    sidx_body.extend_from_slice(&0x8000_0000u32.to_be_bytes()); // SAP
    let sidx = mp4_fullbox(b"sidx", 0, 0, &sidx_body);

    let mut stream = Vec::new();
    stream.extend_from_slice(&ftyp);
    stream.extend_from_slice(&moov);
    stream.extend_from_slice(&sidx);
    stream.extend_from_slice(&moof);
    stream.extend_from_slice(&mdat);
    stream
}

#[test]
fn isobmff_fmp4_dash_demuxer_handles_negative_ctts_sidx_and_streaming_chunks() {
    let data = build_synthetic_fmp4_dash_stream();
    let mut demux = IsobmffDemuxer::new(7);

    // Feed in tiny 19-byte streaming chunks to test incremental reassembly!
    let mut tracks = Vec::new();
    let mut packets = Vec::new();
    for chunk in data.chunks(19) {
        assert_eq!(
            demux.push_bytes(chunk).unwrap(),
            DemuxInputOutcome::Consumed { bytes: chunk.len() }
        );
        loop {
            match demux.poll_event().unwrap() {
                Some(DemuxEvent::TrackDiscovered(t)) => tracks.push(t),
                Some(DemuxEvent::Packet(p)) => packets.push(p),
                Some(DemuxEvent::NeedMoreData) | None => break,
                other => panic!("unexpected event during streaming: {other:?}"),
            }
        }
    }
    demux.signal_eof();
    assert_eq!(demux.poll_event().unwrap(), Some(DemuxEvent::EndOfStream));

    assert_eq!(tracks.len(), 2);
    match &tracks[0] {
        TrackDescriptor::Video(v) => {
            assert_eq!(v.source_id, 7);
            assert_eq!(v.codec, VideoCodec::H264);
            assert_eq!(v.coded_size, [1280, 720]);
            assert!(!v.codec_config.is_empty());
        }
        other => panic!("expected video track, got {other:?}"),
    }
    match &tracks[1] {
        TrackDescriptor::Audio(a) => {
            assert_eq!(a.codec, AudioCodec::AacLc);
            assert_eq!(a.sample_rate, 48_000);
            assert_eq!(a.channels, 2);
            assert_eq!(&*a.codec_config, &[0x11, 0x90]);
        }
        other => panic!("expected audio track, got {other:?}"),
    }

    assert_eq!(packets.len(), 2);
    assert!(packets[0].is_keyframe);
    assert_eq!(packets[0].dts, MediaTime::new(9000, 90_000).unwrap());
    assert_eq!(packets[0].pts, MediaTime::new(12000, 90_000).unwrap());

    // B-frame with signed negative trun v1 CTO (-3000): pts < dts!
    assert!(!packets[1].is_keyframe);
    assert_eq!(packets[1].dts, MediaTime::new(12000, 90_000).unwrap());
    assert_eq!(packets[1].pts, MediaTime::new(9000, 90_000).unwrap());

    // sidx seek hint returns exact byte range for the fragment!
    let hint = demux
        .seek_hint(MediaTime::new(9000, 90_000).unwrap(), SeekMode::Exact)
        .unwrap();
    assert!(hint.is_some());
    let (_off, len) = hint.unwrap();
    assert!(len.unwrap() > 0);
}

#[test]
fn flv_and_enhanced_flv_demuxer_parses_hevc_and_aac_with_signed_cts() {
    let mut flv = Vec::new();
    // Header + PreviousTagSize0
    flv.extend_from_slice(b"FLV\x01\x05\x00\x00\x00\x09\x00\x00\x00\x00");

    let push_tag = |buf: &mut Vec<u8>, tag_type: u8, ts_ms: u32, body: &[u8]| {
        let sz = body.len() as u32;
        buf.push(tag_type);
        buf.push(((sz >> 16) & 0xff) as u8);
        buf.push(((sz >> 8) & 0xff) as u8);
        buf.push((sz & 0xff) as u8);
        buf.push(((ts_ms >> 16) & 0xff) as u8);
        buf.push(((ts_ms >> 8) & 0xff) as u8);
        buf.push((ts_ms & 0xff) as u8);
        buf.push(((ts_ms >> 24) & 0xff) as u8);
        buf.extend_from_slice(&[0, 0, 0]);
        buf.extend_from_slice(body);
        buf.extend_from_slice(&(11 + sz).to_be_bytes());
    };

    // Enhanced FLV HEVC SequenceStart: IsExHeader=1, Keyframe=1, PacketType=0 -> 0x90 + "hvc1"
    let mut hevc_seq = vec![0x90];
    hevc_seq.extend_from_slice(b"hvc1");
    hevc_seq.extend_from_slice(&[1u8; 23]);
    push_tag(&mut flv, 9, 0, &hevc_seq);

    // Enhanced FLV HEVC CodedFrames with negative CTS (-40ms = 0xFFFFD8): 0x91 + "hvc1"
    let mut hevc_pkt = vec![0x91];
    hevc_pkt.extend_from_slice(b"hvc1");
    hevc_pkt.extend_from_slice(&[0xff, 0xff, 0xd8]); // -40ms
    hevc_pkt.extend_from_slice(&[0xaa, 0xbb, 0xcc]);
    push_tag(&mut flv, 9, 100, &hevc_pkt);

    // Classic AAC SequenceHeader (0xAF, 0x00, ASC=0x11 0x90) + raw AAC frame
    push_tag(&mut flv, 8, 0, &[0xaf, 0x00, 0x11, 0x90]);
    push_tag(&mut flv, 8, 21, &[0xaf, 0x01, 0xde, 0xad]);

    let mut demux = FlvDemuxer::new(1);
    assert_eq!(
        demux.push_bytes(&flv).unwrap(),
        DemuxInputOutcome::Consumed { bytes: flv.len() }
    );
    demux.signal_eof();

    let mut tracks = Vec::new();
    let mut packets = Vec::new();
    while let Some(ev) = demux.poll_event().unwrap() {
        match ev {
            DemuxEvent::TrackDiscovered(t) => tracks.push(t),
            DemuxEvent::Packet(p) => packets.push(p),
            DemuxEvent::EndOfStream => break,
            _ => {}
        }
    }
    assert_eq!(tracks.len(), 2);
    assert!(matches!(
        &tracks[0],
        TrackDescriptor::Video(v) if v.codec == VideoCodec::Hevc
    ));
    assert!(matches!(
        &tracks[1],
        TrackDescriptor::Audio(a) if a.codec == AudioCodec::AacLc && a.sample_rate == 48_000
    ));
    assert_eq!(packets.len(), 2);
    assert_eq!(packets[0].dts, MediaTime::new(100, 1000).unwrap());
    assert_eq!(packets[0].pts, MediaTime::new(60, 1000).unwrap()); // 100 + (-40)
    assert_eq!(&*packets[1].data, &[0xde, 0xad]);
}

#[test]
fn media_time_exact_rational_arithmetic_and_validation() {
    assert!(matches!(
        MediaTime::new(0, 0),
        Err(CodecError::InvalidTime(_))
    ));
    assert!(matches!(
        MediaTime::from_secs_f64(f64::NAN, 90_000),
        Err(CodecError::InvalidTime(_))
    ));

    let a = MediaTime::new(1, 24).unwrap();
    let b = MediaTime::new(1, 60).unwrap();
    assert_eq!(a.checked_cmp(b).unwrap(), Ordering::Greater);

    let sum = a.checked_add(b).unwrap();
    assert_eq!(
        sum,
        MediaTime {
            value: 7,
            timescale: 120
        }
    );

    let diff = sum.checked_sub(b).unwrap();
    assert_eq!(diff.checked_cmp(a).unwrap(), Ordering::Equal);

    let rescaled = a.rescale(90_000).unwrap();
    assert_eq!(
        rescaled,
        MediaTime {
            value: 3750,
            timescale: 90_000
        }
    );
    assert!((rescaled.to_secs_f64().unwrap() - (1.0 / 24.0)).abs() < 1e-12);
}

#[test]
fn shared_playback_and_output_contracts_pass() {
    verify_playback_controller_contract();

    let mut output = SyntheticCinemaOutput::new(SyntheticCinemaConfig::default()).unwrap();
    verify_sync_video_output_contract(&mut output, |(info, _img)| *info);
    assert_eq!(output.gpu_loss_count(), 1);
}

#[test]
fn unified_slot_publishing_cases_a_b_and_c() {
    let mut engine = UiEngine::new();
    let vp = ViewportId(1);
    let root_style = Style {
        size: Size {
            width: Dimension::length(128.0),
            height: Dimension::length(72.0),
        },
        ..Default::default()
    };
    let root = engine
        .create_viewport(vp, sk::Size::new(128.0, 72.0), 1.0, root_style)
        .unwrap();

    let video_slot = engine.create_slot::<Option<sk::Image>>(None);
    let video_node = engine
        .create_node(
            vp,
            Style {
                size: Size {
                    width: Dimension::length(128.0),
                    height: Dimension::length(72.0),
                },
                ..Default::default()
            },
            VisualSpec {
                content: vec![DrawOp::Image {
                    image: ImageSource::Slot(video_slot),
                    src: None,
                    dst: None,
                    sampling: sk::SamplingOptions::default(),
                    paint: None,
                    bounds: BoundsPolicy::Auto,
                }],
                ..Default::default()
            },
        )
        .unwrap();
    engine.append_child(root, video_node).unwrap();

    let mut output = SyntheticCinemaOutput::new(SyntheticCinemaConfig::default()).unwrap();
    let mut ctrl = PlaybackController::new();
    ctrl.mark_ready(Some(output.duration().unwrap())).unwrap();
    ctrl.apply_command(MediaCommand::Play).unwrap();

    let (info0, img0) = output
        .acquire_frame(ctrl.position())
        .unwrap()
        .expect("frame 0");
    assert!(
        publish_frame_to_slot(&mut ctrl, &mut engine, video_slot, &info0, img0.clone()).unwrap()
    );

    let mut surface = sk::surfaces::raster_n32_premul((128, 72)).unwrap();
    let prepared = engine.prepare_frame(vp).unwrap();
    prepared
        .replay_frame(
            surface.canvas(),
            ReplayRequest {
                repaint: RepaintRegion::Full,
                background: Background::Clear(sk::Color4f::new(0.0, 0.0, 0.0, 1.0)),
            },
        )
        .unwrap();
    prepared.commit_frame();

    // 120Hz tick stays on same 24fps frame -> Case A skip!
    ctrl.advance_clock(1.0 / 120.0).unwrap();
    let (info0_dup, img0_dup) = output
        .acquire_frame(ctrl.position())
        .unwrap()
        .expect("same frame 0");
    assert_eq!(info0_dup.serial, info0.serial);
    assert!(
        !publish_frame_to_slot(&mut ctrl, &mut engine, video_slot, &info0_dup, img0_dup).unwrap()
    );

    // Case B violation: new serial reusing identical SkImage unique_id errors explicitly!
    let bogus_new_serial = FrameInfo {
        serial: info0.serial + 1,
        ..info0
    };
    assert_eq!(
        publish_frame_to_slot(&mut ctrl, &mut engine, video_slot, &bogus_new_serial, img0),
        Err(CodecError::UnexpectedImageIdentity)
    );
    assert_eq!(
        ctrl.last_published(),
        Some((info0.stream_epoch, info0.serial))
    );

    ctrl.advance_clock(1.0 / 24.0).unwrap();
    let (info1, img1) = output
        .acquire_frame(ctrl.position())
        .unwrap()
        .expect("frame 1");
    assert_ne!(info1.serial, info0.serial);
    assert!(publish_frame_to_slot(&mut ctrl, &mut engine, video_slot, &info1, img1).unwrap());

    let info2 = FrameInfo {
        serial: info1.serial + 1,
        ..info1
    };
    assert!(
        publish_in_place_frame_invalidation(&mut ctrl, &mut engine, &[video_node], &info2, false)
            .unwrap()
    );
    assert!(
        !publish_in_place_frame_invalidation(&mut ctrl, &mut engine, &[video_node], &info2, false)
            .unwrap()
    );

    let seek_cmd = MediaCommand::Seek {
        position: MediaTime::new(48, 24).unwrap(),
        mode: SeekMode::Exact,
    };
    ctrl.apply_command(seek_cmd).unwrap();
    output.on_command(seek_cmd).unwrap();
    assert_eq!(
        publish_in_place_frame_invalidation(&mut ctrl, &mut engine, &[video_node], &info2, false),
        Err(CodecError::StaleEpoch {
            expected: ctrl.stream_epoch(),
            actual: info2.stream_epoch
        })
    );
}

#[test]
fn analysis_log_spectrum_and_bounded_rgb_parade() {
    let mut output = SyntheticCinemaOutput::new(SyntheticCinemaConfig::default()).unwrap();
    let pts = MediaTime::new(0, 24).unwrap();
    let pcm = output.generate_pcm_block(pts, 512).unwrap();
    assert_eq!(pcm.frames, 512);

    let mut analyzer = LogSpectrumAnalyzer::new();
    let mut bands = [0.0f32; 32];
    analyzer.compute_32(PcmBlock::from(&pcm), &mut bands).unwrap();
    let mut bands2 = [0.0f32; 32];
    spectrum_32(PcmBlock::from(&pcm), &mut bands2).unwrap();
    assert_eq!(bands, bands2);

    assert!(bands.iter().all(|v| v.is_finite() && (0.0..=1.0).contains(v)));
    let max_energy = bands.iter().copied().fold(0.0f32, f32::max);
    assert!(max_energy > 0.1);
    let packed = pack_spectrum_vec4(&bands);
    assert_eq!(packed[7][3], bands[31]);

    let (info, frame_img) = output.acquire_frame(pts).unwrap().expect("frame");
    let parade = compute_rgb_parade_histogram(&frame_img, 64, 64).expect("parade 64x64");
    assert_eq!(parade.width(), 64);

    // Enforces max_readback_pixels guard against accidental 4K CPU readbacks!
    assert!(matches!(
        compute_rgb_parade_counts_bounded(&frame_img, 64, 64, 100),
        Err(CodecError::Unsupported(_))
    ));

    let tex = ExternalTextureId {
        index: 3,
        generation: 7,
    };
    let avail = FrameAvailable {
        texture: tex,
        stream_epoch: info.stream_epoch,
        serial: info.serial,
    };
    let ext = ExternalFrame {
        info,
        resource: 0xDEAD_BEEFu64,
        acquire_sync: 42u64,
    };
    assert_eq!(avail.serial, ext.info.serial);
}
