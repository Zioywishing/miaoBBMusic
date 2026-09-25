// This is a generated file - do not edit.
//
// Generated from miaobb/v2/playback.proto.

// @dart = 3.3

// ignore_for_file: annotate_overrides, camel_case_types, comment_references
// ignore_for_file: constant_identifier_names
// ignore_for_file: curly_braces_in_flow_control_structures
// ignore_for_file: deprecated_member_use_from_same_package, library_prefixes
// ignore_for_file: non_constant_identifier_names, prefer_relative_imports

import 'dart:core' as $core;

import 'package:fixnum/fixnum.dart' as $fixnum;
import 'package:protobuf/protobuf.dart' as $pb;

export 'package:protobuf/protobuf.dart' show GeneratedMessageGenericExtensions;

/// Metadata only. Media bytes and provider credentials never cross this boundary.
class SourceKey extends $pb.GeneratedMessage {
  factory SourceKey({
    $core.String? provider,
    $core.String? videoId,
    $core.String? partId,
    $core.String? sourceVersion,
  }) {
    final result = create();
    if (provider != null) result.provider = provider;
    if (videoId != null) result.videoId = videoId;
    if (partId != null) result.partId = partId;
    if (sourceVersion != null) result.sourceVersion = sourceVersion;
    return result;
  }

  SourceKey._();

  factory SourceKey.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory SourceKey.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'SourceKey',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v2'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'provider')
    ..aOS(2, _omitFieldNames ? '' : 'videoId')
    ..aOS(3, _omitFieldNames ? '' : 'partId')
    ..aOS(4, _omitFieldNames ? '' : 'sourceVersion')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  SourceKey clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  SourceKey copyWith(void Function(SourceKey) updates) =>
      super.copyWith((message) => updates(message as SourceKey)) as SourceKey;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static SourceKey create() => SourceKey._();
  @$core.override
  SourceKey createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static SourceKey getDefault() =>
      _defaultInstance ??= $pb.GeneratedMessage.$_defaultFor<SourceKey>(create);
  static SourceKey? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get provider => $_getSZ(0);
  @$pb.TagNumber(1)
  set provider($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasProvider() => $_has(0);
  @$pb.TagNumber(1)
  void clearProvider() => $_clearField(1);

  @$pb.TagNumber(2)
  $core.String get videoId => $_getSZ(1);
  @$pb.TagNumber(2)
  set videoId($core.String value) => $_setString(1, value);
  @$pb.TagNumber(2)
  $core.bool hasVideoId() => $_has(1);
  @$pb.TagNumber(2)
  void clearVideoId() => $_clearField(2);

  @$pb.TagNumber(3)
  $core.String get partId => $_getSZ(2);
  @$pb.TagNumber(3)
  set partId($core.String value) => $_setString(2, value);
  @$pb.TagNumber(3)
  $core.bool hasPartId() => $_has(2);
  @$pb.TagNumber(3)
  void clearPartId() => $_clearField(3);

  @$pb.TagNumber(4)
  $core.String get sourceVersion => $_getSZ(3);
  @$pb.TagNumber(4)
  set sourceVersion($core.String value) => $_setString(3, value);
  @$pb.TagNumber(4)
  $core.bool hasSourceVersion() => $_has(3);
  @$pb.TagNumber(4)
  void clearSourceVersion() => $_clearField(4);
}

class MediaResolveRequest extends $pb.GeneratedMessage {
  factory MediaResolveRequest({
    SourceKey? source,
    $core.int? quality,
  }) {
    final result = create();
    if (source != null) result.source = source;
    if (quality != null) result.quality = quality;
    return result;
  }

  MediaResolveRequest._();

  factory MediaResolveRequest.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory MediaResolveRequest.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'MediaResolveRequest',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v2'),
      createEmptyInstance: create)
    ..aOM<SourceKey>(1, _omitFieldNames ? '' : 'source',
        subBuilder: SourceKey.create)
    ..aI(2, _omitFieldNames ? '' : 'quality', fieldType: $pb.PbFieldType.OU3)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  MediaResolveRequest clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  MediaResolveRequest copyWith(void Function(MediaResolveRequest) updates) =>
      super.copyWith((message) => updates(message as MediaResolveRequest))
          as MediaResolveRequest;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static MediaResolveRequest create() => MediaResolveRequest._();
  @$core.override
  MediaResolveRequest createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static MediaResolveRequest getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<MediaResolveRequest>(create);
  static MediaResolveRequest? _defaultInstance;

  @$pb.TagNumber(1)
  SourceKey get source => $_getN(0);
  @$pb.TagNumber(1)
  set source(SourceKey value) => $_setField(1, value);
  @$pb.TagNumber(1)
  $core.bool hasSource() => $_has(0);
  @$pb.TagNumber(1)
  void clearSource() => $_clearField(1);
  @$pb.TagNumber(1)
  SourceKey ensureSource() => $_ensure(0);

  @$pb.TagNumber(2)
  $core.int get quality => $_getIZ(1);
  @$pb.TagNumber(2)
  set quality($core.int value) => $_setUnsignedInt32(1, value);
  @$pb.TagNumber(2)
  $core.bool hasQuality() => $_has(1);
  @$pb.TagNumber(2)
  void clearQuality() => $_clearField(2);
}

class ResourceRequest extends $pb.GeneratedMessage {
  factory ResourceRequest({
    $core.String? resourceId,
  }) {
    final result = create();
    if (resourceId != null) result.resourceId = resourceId;
    return result;
  }

  ResourceRequest._();

  factory ResourceRequest.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory ResourceRequest.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'ResourceRequest',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v2'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'resourceId')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  ResourceRequest clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  ResourceRequest copyWith(void Function(ResourceRequest) updates) =>
      super.copyWith((message) => updates(message as ResourceRequest))
          as ResourceRequest;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static ResourceRequest create() => ResourceRequest._();
  @$core.override
  ResourceRequest createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static ResourceRequest getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<ResourceRequest>(create);
  static ResourceRequest? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get resourceId => $_getSZ(0);
  @$pb.TagNumber(1)
  set resourceId($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasResourceId() => $_has(0);
  @$pb.TagNumber(1)
  void clearResourceId() => $_clearField(1);
}

class Released extends $pb.GeneratedMessage {
  factory Released({
    $core.bool? released,
  }) {
    final result = create();
    if (released != null) result.released = released;
    return result;
  }

  Released._();

  factory Released.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory Released.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'Released',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v2'),
      createEmptyInstance: create)
    ..aOB(1, _omitFieldNames ? '' : 'released')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Released clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Released copyWith(void Function(Released) updates) =>
      super.copyWith((message) => updates(message as Released)) as Released;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static Released create() => Released._();
  @$core.override
  Released createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static Released getDefault() =>
      _defaultInstance ??= $pb.GeneratedMessage.$_defaultFor<Released>(create);
  static Released? _defaultInstance;

  @$pb.TagNumber(1)
  $core.bool get released => $_getBF(0);
  @$pb.TagNumber(1)
  set released($core.bool value) => $_setBool(0, value);
  @$pb.TagNumber(1)
  $core.bool hasReleased() => $_has(0);
  @$pb.TagNumber(1)
  void clearReleased() => $_clearField(1);
}

class SourceTimeline extends $pb.GeneratedMessage {
  factory SourceTimeline({
    $fixnum.Int64? originMicros,
    $fixnum.Int64? videoStartMicros,
    $fixnum.Int64? audioStartMicros,
    $fixnum.Int64? durationMicros,
  }) {
    final result = create();
    if (originMicros != null) result.originMicros = originMicros;
    if (videoStartMicros != null) result.videoStartMicros = videoStartMicros;
    if (audioStartMicros != null) result.audioStartMicros = audioStartMicros;
    if (durationMicros != null) result.durationMicros = durationMicros;
    return result;
  }

  SourceTimeline._();

  factory SourceTimeline.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory SourceTimeline.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'SourceTimeline',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v2'),
      createEmptyInstance: create)
    ..aInt64(1, _omitFieldNames ? '' : 'originMicros')
    ..aInt64(2, _omitFieldNames ? '' : 'videoStartMicros')
    ..aInt64(3, _omitFieldNames ? '' : 'audioStartMicros')
    ..aInt64(4, _omitFieldNames ? '' : 'durationMicros')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  SourceTimeline clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  SourceTimeline copyWith(void Function(SourceTimeline) updates) =>
      super.copyWith((message) => updates(message as SourceTimeline))
          as SourceTimeline;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static SourceTimeline create() => SourceTimeline._();
  @$core.override
  SourceTimeline createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static SourceTimeline getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<SourceTimeline>(create);
  static SourceTimeline? _defaultInstance;

  @$pb.TagNumber(1)
  $fixnum.Int64 get originMicros => $_getI64(0);
  @$pb.TagNumber(1)
  set originMicros($fixnum.Int64 value) => $_setInt64(0, value);
  @$pb.TagNumber(1)
  $core.bool hasOriginMicros() => $_has(0);
  @$pb.TagNumber(1)
  void clearOriginMicros() => $_clearField(1);

  @$pb.TagNumber(2)
  $fixnum.Int64 get videoStartMicros => $_getI64(1);
  @$pb.TagNumber(2)
  set videoStartMicros($fixnum.Int64 value) => $_setInt64(1, value);
  @$pb.TagNumber(2)
  $core.bool hasVideoStartMicros() => $_has(1);
  @$pb.TagNumber(2)
  void clearVideoStartMicros() => $_clearField(2);

  @$pb.TagNumber(3)
  $fixnum.Int64 get audioStartMicros => $_getI64(2);
  @$pb.TagNumber(3)
  set audioStartMicros($fixnum.Int64 value) => $_setInt64(2, value);
  @$pb.TagNumber(3)
  $core.bool hasAudioStartMicros() => $_has(2);
  @$pb.TagNumber(3)
  void clearAudioStartMicros() => $_clearField(3);

  @$pb.TagNumber(4)
  $fixnum.Int64 get durationMicros => $_getI64(3);
  @$pb.TagNumber(4)
  set durationMicros($fixnum.Int64 value) => $_setInt64(3, value);
  @$pb.TagNumber(4)
  $core.bool hasDurationMicros() => $_has(3);
  @$pb.TagNumber(4)
  void clearDurationMicros() => $_clearField(4);
}

class CoverageRange extends $pb.GeneratedMessage {
  factory CoverageRange({
    $fixnum.Int64? startTicks,
    $fixnum.Int64? endTicks,
  }) {
    final result = create();
    if (startTicks != null) result.startTicks = startTicks;
    if (endTicks != null) result.endTicks = endTicks;
    return result;
  }

  CoverageRange._();

  factory CoverageRange.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory CoverageRange.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'CoverageRange',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v2'),
      createEmptyInstance: create)
    ..a<$fixnum.Int64>(
        1, _omitFieldNames ? '' : 'startTicks', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..a<$fixnum.Int64>(
        2, _omitFieldNames ? '' : 'endTicks', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  CoverageRange clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  CoverageRange copyWith(void Function(CoverageRange) updates) =>
      super.copyWith((message) => updates(message as CoverageRange))
          as CoverageRange;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static CoverageRange create() => CoverageRange._();
  @$core.override
  CoverageRange createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static CoverageRange getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<CoverageRange>(create);
  static CoverageRange? _defaultInstance;

  @$pb.TagNumber(1)
  $fixnum.Int64 get startTicks => $_getI64(0);
  @$pb.TagNumber(1)
  set startTicks($fixnum.Int64 value) => $_setInt64(0, value);
  @$pb.TagNumber(1)
  $core.bool hasStartTicks() => $_has(0);
  @$pb.TagNumber(1)
  void clearStartTicks() => $_clearField(1);

  @$pb.TagNumber(2)
  $fixnum.Int64 get endTicks => $_getI64(1);
  @$pb.TagNumber(2)
  set endTicks($fixnum.Int64 value) => $_setInt64(1, value);
  @$pb.TagNumber(2)
  $core.bool hasEndTicks() => $_has(1);
  @$pb.TagNumber(2)
  void clearEndTicks() => $_clearField(2);
}

class FragmentDescriptor extends $pb.GeneratedMessage {
  factory FragmentDescriptor({
    $core.int? sequence,
    $fixnum.Int64? startTicks,
    $fixnum.Int64? durationTicks,
    $fixnum.Int64? byteLength,
    $core.String? sha256,
    $core.String? url,
  }) {
    final result = create();
    if (sequence != null) result.sequence = sequence;
    if (startTicks != null) result.startTicks = startTicks;
    if (durationTicks != null) result.durationTicks = durationTicks;
    if (byteLength != null) result.byteLength = byteLength;
    if (sha256 != null) result.sha256 = sha256;
    if (url != null) result.url = url;
    return result;
  }

  FragmentDescriptor._();

  factory FragmentDescriptor.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory FragmentDescriptor.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'FragmentDescriptor',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v2'),
      createEmptyInstance: create)
    ..aI(1, _omitFieldNames ? '' : 'sequence', fieldType: $pb.PbFieldType.OU3)
    ..aInt64(2, _omitFieldNames ? '' : 'startTicks')
    ..a<$fixnum.Int64>(
        3, _omitFieldNames ? '' : 'durationTicks', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..a<$fixnum.Int64>(
        4, _omitFieldNames ? '' : 'byteLength', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..aOS(5, _omitFieldNames ? '' : 'sha256')
    ..aOS(6, _omitFieldNames ? '' : 'url')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  FragmentDescriptor clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  FragmentDescriptor copyWith(void Function(FragmentDescriptor) updates) =>
      super.copyWith((message) => updates(message as FragmentDescriptor))
          as FragmentDescriptor;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static FragmentDescriptor create() => FragmentDescriptor._();
  @$core.override
  FragmentDescriptor createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static FragmentDescriptor getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<FragmentDescriptor>(create);
  static FragmentDescriptor? _defaultInstance;

  @$pb.TagNumber(1)
  $core.int get sequence => $_getIZ(0);
  @$pb.TagNumber(1)
  set sequence($core.int value) => $_setUnsignedInt32(0, value);
  @$pb.TagNumber(1)
  $core.bool hasSequence() => $_has(0);
  @$pb.TagNumber(1)
  void clearSequence() => $_clearField(1);

  @$pb.TagNumber(2)
  $fixnum.Int64 get startTicks => $_getI64(1);
  @$pb.TagNumber(2)
  set startTicks($fixnum.Int64 value) => $_setInt64(1, value);
  @$pb.TagNumber(2)
  $core.bool hasStartTicks() => $_has(1);
  @$pb.TagNumber(2)
  void clearStartTicks() => $_clearField(2);

  @$pb.TagNumber(3)
  $fixnum.Int64 get durationTicks => $_getI64(2);
  @$pb.TagNumber(3)
  set durationTicks($fixnum.Int64 value) => $_setInt64(2, value);
  @$pb.TagNumber(3)
  $core.bool hasDurationTicks() => $_has(2);
  @$pb.TagNumber(3)
  void clearDurationTicks() => $_clearField(3);

  @$pb.TagNumber(4)
  $fixnum.Int64 get byteLength => $_getI64(3);
  @$pb.TagNumber(4)
  set byteLength($fixnum.Int64 value) => $_setInt64(3, value);
  @$pb.TagNumber(4)
  $core.bool hasByteLength() => $_has(3);
  @$pb.TagNumber(4)
  void clearByteLength() => $_clearField(4);

  @$pb.TagNumber(5)
  $core.String get sha256 => $_getSZ(4);
  @$pb.TagNumber(5)
  set sha256($core.String value) => $_setString(4, value);
  @$pb.TagNumber(5)
  $core.bool hasSha256() => $_has(4);
  @$pb.TagNumber(5)
  void clearSha256() => $_clearField(5);

  @$pb.TagNumber(6)
  $core.String get url => $_getSZ(5);
  @$pb.TagNumber(6)
  set url($core.String value) => $_setString(5, value);
  @$pb.TagNumber(6)
  $core.bool hasUrl() => $_has(5);
  @$pb.TagNumber(6)
  void clearUrl() => $_clearField(6);
}

class TrackSnapshot extends $pb.GeneratedMessage {
  factory TrackSnapshot({
    $core.String? leaseId,
    $core.String? generation,
    $fixnum.Int64? revision,
    $core.bool? timelineReady,
    $core.String? mime,
    $core.int? timescale,
    $fixnum.Int64? timestampOffsetTicks,
    $fixnum.Int64? validDurationTicks,
    $core.String? initUrl,
    $core.String? initSha256,
    $core.Iterable<FragmentDescriptor>? fragments,
    $core.Iterable<CoverageRange>? coverage,
    $core.bool? finalized,
    $core.String? error,
  }) {
    final result = create();
    if (leaseId != null) result.leaseId = leaseId;
    if (generation != null) result.generation = generation;
    if (revision != null) result.revision = revision;
    if (timelineReady != null) result.timelineReady = timelineReady;
    if (mime != null) result.mime = mime;
    if (timescale != null) result.timescale = timescale;
    if (timestampOffsetTicks != null)
      result.timestampOffsetTicks = timestampOffsetTicks;
    if (validDurationTicks != null)
      result.validDurationTicks = validDurationTicks;
    if (initUrl != null) result.initUrl = initUrl;
    if (initSha256 != null) result.initSha256 = initSha256;
    if (fragments != null) result.fragments.addAll(fragments);
    if (coverage != null) result.coverage.addAll(coverage);
    if (finalized != null) result.finalized = finalized;
    if (error != null) result.error = error;
    return result;
  }

  TrackSnapshot._();

  factory TrackSnapshot.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory TrackSnapshot.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'TrackSnapshot',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v2'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'leaseId')
    ..aOS(2, _omitFieldNames ? '' : 'generation')
    ..a<$fixnum.Int64>(
        3, _omitFieldNames ? '' : 'revision', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..aOB(4, _omitFieldNames ? '' : 'timelineReady')
    ..aOS(5, _omitFieldNames ? '' : 'mime')
    ..aI(6, _omitFieldNames ? '' : 'timescale', fieldType: $pb.PbFieldType.OU3)
    ..aInt64(7, _omitFieldNames ? '' : 'timestampOffsetTicks')
    ..a<$fixnum.Int64>(
        8, _omitFieldNames ? '' : 'validDurationTicks', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..aOS(9, _omitFieldNames ? '' : 'initUrl')
    ..aOS(10, _omitFieldNames ? '' : 'initSha256')
    ..pPM<FragmentDescriptor>(11, _omitFieldNames ? '' : 'fragments',
        subBuilder: FragmentDescriptor.create)
    ..pPM<CoverageRange>(12, _omitFieldNames ? '' : 'coverage',
        subBuilder: CoverageRange.create)
    ..aOB(13, _omitFieldNames ? '' : 'finalized')
    ..aOS(14, _omitFieldNames ? '' : 'error')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  TrackSnapshot clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  TrackSnapshot copyWith(void Function(TrackSnapshot) updates) =>
      super.copyWith((message) => updates(message as TrackSnapshot))
          as TrackSnapshot;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static TrackSnapshot create() => TrackSnapshot._();
  @$core.override
  TrackSnapshot createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static TrackSnapshot getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<TrackSnapshot>(create);
  static TrackSnapshot? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get leaseId => $_getSZ(0);
  @$pb.TagNumber(1)
  set leaseId($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasLeaseId() => $_has(0);
  @$pb.TagNumber(1)
  void clearLeaseId() => $_clearField(1);

  @$pb.TagNumber(2)
  $core.String get generation => $_getSZ(1);
  @$pb.TagNumber(2)
  set generation($core.String value) => $_setString(1, value);
  @$pb.TagNumber(2)
  $core.bool hasGeneration() => $_has(1);
  @$pb.TagNumber(2)
  void clearGeneration() => $_clearField(2);

  @$pb.TagNumber(3)
  $fixnum.Int64 get revision => $_getI64(2);
  @$pb.TagNumber(3)
  set revision($fixnum.Int64 value) => $_setInt64(2, value);
  @$pb.TagNumber(3)
  $core.bool hasRevision() => $_has(2);
  @$pb.TagNumber(3)
  void clearRevision() => $_clearField(3);

  @$pb.TagNumber(4)
  $core.bool get timelineReady => $_getBF(3);
  @$pb.TagNumber(4)
  set timelineReady($core.bool value) => $_setBool(3, value);
  @$pb.TagNumber(4)
  $core.bool hasTimelineReady() => $_has(3);
  @$pb.TagNumber(4)
  void clearTimelineReady() => $_clearField(4);

  @$pb.TagNumber(5)
  $core.String get mime => $_getSZ(4);
  @$pb.TagNumber(5)
  set mime($core.String value) => $_setString(4, value);
  @$pb.TagNumber(5)
  $core.bool hasMime() => $_has(4);
  @$pb.TagNumber(5)
  void clearMime() => $_clearField(5);

  @$pb.TagNumber(6)
  $core.int get timescale => $_getIZ(5);
  @$pb.TagNumber(6)
  set timescale($core.int value) => $_setUnsignedInt32(5, value);
  @$pb.TagNumber(6)
  $core.bool hasTimescale() => $_has(5);
  @$pb.TagNumber(6)
  void clearTimescale() => $_clearField(6);

  @$pb.TagNumber(7)
  $fixnum.Int64 get timestampOffsetTicks => $_getI64(6);
  @$pb.TagNumber(7)
  set timestampOffsetTicks($fixnum.Int64 value) => $_setInt64(6, value);
  @$pb.TagNumber(7)
  $core.bool hasTimestampOffsetTicks() => $_has(6);
  @$pb.TagNumber(7)
  void clearTimestampOffsetTicks() => $_clearField(7);

  @$pb.TagNumber(8)
  $fixnum.Int64 get validDurationTicks => $_getI64(7);
  @$pb.TagNumber(8)
  set validDurationTicks($fixnum.Int64 value) => $_setInt64(7, value);
  @$pb.TagNumber(8)
  $core.bool hasValidDurationTicks() => $_has(7);
  @$pb.TagNumber(8)
  void clearValidDurationTicks() => $_clearField(8);

  @$pb.TagNumber(9)
  $core.String get initUrl => $_getSZ(8);
  @$pb.TagNumber(9)
  set initUrl($core.String value) => $_setString(8, value);
  @$pb.TagNumber(9)
  $core.bool hasInitUrl() => $_has(8);
  @$pb.TagNumber(9)
  void clearInitUrl() => $_clearField(9);

  @$pb.TagNumber(10)
  $core.String get initSha256 => $_getSZ(9);
  @$pb.TagNumber(10)
  set initSha256($core.String value) => $_setString(9, value);
  @$pb.TagNumber(10)
  $core.bool hasInitSha256() => $_has(9);
  @$pb.TagNumber(10)
  void clearInitSha256() => $_clearField(10);

  @$pb.TagNumber(11)
  $pb.PbList<FragmentDescriptor> get fragments => $_getList(10);

  @$pb.TagNumber(12)
  $pb.PbList<CoverageRange> get coverage => $_getList(11);

  @$pb.TagNumber(13)
  $core.bool get finalized => $_getBF(12);
  @$pb.TagNumber(13)
  set finalized($core.bool value) => $_setBool(12, value);
  @$pb.TagNumber(13)
  $core.bool hasFinalized() => $_has(12);
  @$pb.TagNumber(13)
  void clearFinalized() => $_clearField(13);

  @$pb.TagNumber(14)
  $core.String get error => $_getSZ(13);
  @$pb.TagNumber(14)
  set error($core.String value) => $_setString(13, value);
  @$pb.TagNumber(14)
  $core.bool hasError() => $_has(13);
  @$pb.TagNumber(14)
  void clearError() => $_clearField(14);
}

class MediaResourceSnapshot extends $pb.GeneratedMessage {
  factory MediaResourceSnapshot({
    $core.String? resourceId,
    SourceTimeline? timeline,
    TrackSnapshot? video,
    TrackSnapshot? original,
    $core.String? error,
  }) {
    final result = create();
    if (resourceId != null) result.resourceId = resourceId;
    if (timeline != null) result.timeline = timeline;
    if (video != null) result.video = video;
    if (original != null) result.original = original;
    if (error != null) result.error = error;
    return result;
  }

  MediaResourceSnapshot._();

  factory MediaResourceSnapshot.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory MediaResourceSnapshot.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'MediaResourceSnapshot',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v2'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'resourceId')
    ..aOM<SourceTimeline>(2, _omitFieldNames ? '' : 'timeline',
        subBuilder: SourceTimeline.create)
    ..aOM<TrackSnapshot>(3, _omitFieldNames ? '' : 'video',
        subBuilder: TrackSnapshot.create)
    ..aOM<TrackSnapshot>(4, _omitFieldNames ? '' : 'original',
        subBuilder: TrackSnapshot.create)
    ..aOS(5, _omitFieldNames ? '' : 'error')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  MediaResourceSnapshot clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  MediaResourceSnapshot copyWith(
          void Function(MediaResourceSnapshot) updates) =>
      super.copyWith((message) => updates(message as MediaResourceSnapshot))
          as MediaResourceSnapshot;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static MediaResourceSnapshot create() => MediaResourceSnapshot._();
  @$core.override
  MediaResourceSnapshot createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static MediaResourceSnapshot getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<MediaResourceSnapshot>(create);
  static MediaResourceSnapshot? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get resourceId => $_getSZ(0);
  @$pb.TagNumber(1)
  set resourceId($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasResourceId() => $_has(0);
  @$pb.TagNumber(1)
  void clearResourceId() => $_clearField(1);

  @$pb.TagNumber(2)
  SourceTimeline get timeline => $_getN(1);
  @$pb.TagNumber(2)
  set timeline(SourceTimeline value) => $_setField(2, value);
  @$pb.TagNumber(2)
  $core.bool hasTimeline() => $_has(1);
  @$pb.TagNumber(2)
  void clearTimeline() => $_clearField(2);
  @$pb.TagNumber(2)
  SourceTimeline ensureTimeline() => $_ensure(1);

  @$pb.TagNumber(3)
  TrackSnapshot get video => $_getN(2);
  @$pb.TagNumber(3)
  set video(TrackSnapshot value) => $_setField(3, value);
  @$pb.TagNumber(3)
  $core.bool hasVideo() => $_has(2);
  @$pb.TagNumber(3)
  void clearVideo() => $_clearField(3);
  @$pb.TagNumber(3)
  TrackSnapshot ensureVideo() => $_ensure(2);

  @$pb.TagNumber(4)
  TrackSnapshot get original => $_getN(3);
  @$pb.TagNumber(4)
  set original(TrackSnapshot value) => $_setField(4, value);
  @$pb.TagNumber(4)
  $core.bool hasOriginal() => $_has(3);
  @$pb.TagNumber(4)
  void clearOriginal() => $_clearField(4);
  @$pb.TagNumber(4)
  TrackSnapshot ensureOriginal() => $_ensure(3);

  @$pb.TagNumber(5)
  $core.String get error => $_getSZ(4);
  @$pb.TagNumber(5)
  set error($core.String value) => $_setString(4, value);
  @$pb.TagNumber(5)
  $core.bool hasError() => $_has(4);
  @$pb.TagNumber(5)
  void clearError() => $_clearField(5);
}

class SeparationEnsureRequest extends $pb.GeneratedMessage {
  factory SeparationEnsureRequest({
    SourceKey? source,
    $core.String? modelHash,
    $core.String? processingVersion,
    $core.String? requestId,
    $core.int? priority,
  }) {
    final result = create();
    if (source != null) result.source = source;
    if (modelHash != null) result.modelHash = modelHash;
    if (processingVersion != null) result.processingVersion = processingVersion;
    if (requestId != null) result.requestId = requestId;
    if (priority != null) result.priority = priority;
    return result;
  }

  SeparationEnsureRequest._();

  factory SeparationEnsureRequest.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory SeparationEnsureRequest.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'SeparationEnsureRequest',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v2'),
      createEmptyInstance: create)
    ..aOM<SourceKey>(1, _omitFieldNames ? '' : 'source',
        subBuilder: SourceKey.create)
    ..aOS(2, _omitFieldNames ? '' : 'modelHash')
    ..aOS(3, _omitFieldNames ? '' : 'processingVersion')
    ..aOS(4, _omitFieldNames ? '' : 'requestId')
    ..aI(5, _omitFieldNames ? '' : 'priority')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  SeparationEnsureRequest clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  SeparationEnsureRequest copyWith(
          void Function(SeparationEnsureRequest) updates) =>
      super.copyWith((message) => updates(message as SeparationEnsureRequest))
          as SeparationEnsureRequest;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static SeparationEnsureRequest create() => SeparationEnsureRequest._();
  @$core.override
  SeparationEnsureRequest createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static SeparationEnsureRequest getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<SeparationEnsureRequest>(create);
  static SeparationEnsureRequest? _defaultInstance;

  @$pb.TagNumber(1)
  SourceKey get source => $_getN(0);
  @$pb.TagNumber(1)
  set source(SourceKey value) => $_setField(1, value);
  @$pb.TagNumber(1)
  $core.bool hasSource() => $_has(0);
  @$pb.TagNumber(1)
  void clearSource() => $_clearField(1);
  @$pb.TagNumber(1)
  SourceKey ensureSource() => $_ensure(0);

  @$pb.TagNumber(2)
  $core.String get modelHash => $_getSZ(1);
  @$pb.TagNumber(2)
  set modelHash($core.String value) => $_setString(1, value);
  @$pb.TagNumber(2)
  $core.bool hasModelHash() => $_has(1);
  @$pb.TagNumber(2)
  void clearModelHash() => $_clearField(2);

  @$pb.TagNumber(3)
  $core.String get processingVersion => $_getSZ(2);
  @$pb.TagNumber(3)
  set processingVersion($core.String value) => $_setString(2, value);
  @$pb.TagNumber(3)
  $core.bool hasProcessingVersion() => $_has(2);
  @$pb.TagNumber(3)
  void clearProcessingVersion() => $_clearField(3);

  @$pb.TagNumber(4)
  $core.String get requestId => $_getSZ(3);
  @$pb.TagNumber(4)
  set requestId($core.String value) => $_setString(3, value);
  @$pb.TagNumber(4)
  $core.bool hasRequestId() => $_has(3);
  @$pb.TagNumber(4)
  void clearRequestId() => $_clearField(4);

  @$pb.TagNumber(5)
  $core.int get priority => $_getIZ(4);
  @$pb.TagNumber(5)
  set priority($core.int value) => $_setSignedInt32(4, value);
  @$pb.TagNumber(5)
  $core.bool hasPriority() => $_has(4);
  @$pb.TagNumber(5)
  void clearPriority() => $_clearField(5);
}

class SeparationCommand extends $pb.GeneratedMessage {
  factory SeparationCommand({
    $core.String? taskId,
    $fixnum.Int64? expectedRevision,
    $core.String? requestId,
  }) {
    final result = create();
    if (taskId != null) result.taskId = taskId;
    if (expectedRevision != null) result.expectedRevision = expectedRevision;
    if (requestId != null) result.requestId = requestId;
    return result;
  }

  SeparationCommand._();

  factory SeparationCommand.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory SeparationCommand.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'SeparationCommand',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v2'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'taskId')
    ..a<$fixnum.Int64>(
        2, _omitFieldNames ? '' : 'expectedRevision', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..aOS(3, _omitFieldNames ? '' : 'requestId')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  SeparationCommand clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  SeparationCommand copyWith(void Function(SeparationCommand) updates) =>
      super.copyWith((message) => updates(message as SeparationCommand))
          as SeparationCommand;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static SeparationCommand create() => SeparationCommand._();
  @$core.override
  SeparationCommand createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static SeparationCommand getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<SeparationCommand>(create);
  static SeparationCommand? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get taskId => $_getSZ(0);
  @$pb.TagNumber(1)
  set taskId($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasTaskId() => $_has(0);
  @$pb.TagNumber(1)
  void clearTaskId() => $_clearField(1);

  @$pb.TagNumber(2)
  $fixnum.Int64 get expectedRevision => $_getI64(1);
  @$pb.TagNumber(2)
  set expectedRevision($fixnum.Int64 value) => $_setInt64(1, value);
  @$pb.TagNumber(2)
  $core.bool hasExpectedRevision() => $_has(1);
  @$pb.TagNumber(2)
  void clearExpectedRevision() => $_clearField(2);

  @$pb.TagNumber(3)
  $core.String get requestId => $_getSZ(2);
  @$pb.TagNumber(3)
  set requestId($core.String value) => $_setString(2, value);
  @$pb.TagNumber(3)
  $core.bool hasRequestId() => $_has(2);
  @$pb.TagNumber(3)
  void clearRequestId() => $_clearField(3);
}

class SeparationTaskRequest extends $pb.GeneratedMessage {
  factory SeparationTaskRequest({
    $core.String? taskId,
  }) {
    final result = create();
    if (taskId != null) result.taskId = taskId;
    return result;
  }

  SeparationTaskRequest._();

  factory SeparationTaskRequest.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory SeparationTaskRequest.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'SeparationTaskRequest',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v2'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'taskId')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  SeparationTaskRequest clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  SeparationTaskRequest copyWith(
          void Function(SeparationTaskRequest) updates) =>
      super.copyWith((message) => updates(message as SeparationTaskRequest))
          as SeparationTaskRequest;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static SeparationTaskRequest create() => SeparationTaskRequest._();
  @$core.override
  SeparationTaskRequest createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static SeparationTaskRequest getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<SeparationTaskRequest>(create);
  static SeparationTaskRequest? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get taskId => $_getSZ(0);
  @$pb.TagNumber(1)
  set taskId($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasTaskId() => $_has(0);
  @$pb.TagNumber(1)
  void clearTaskId() => $_clearField(1);
}

class SeparationReleaseRequest extends $pb.GeneratedMessage {
  factory SeparationReleaseRequest({
    $core.String? requestId,
  }) {
    final result = create();
    if (requestId != null) result.requestId = requestId;
    return result;
  }

  SeparationReleaseRequest._();

  factory SeparationReleaseRequest.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory SeparationReleaseRequest.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'SeparationReleaseRequest',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v2'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'requestId')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  SeparationReleaseRequest clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  SeparationReleaseRequest copyWith(
          void Function(SeparationReleaseRequest) updates) =>
      super.copyWith((message) => updates(message as SeparationReleaseRequest))
          as SeparationReleaseRequest;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static SeparationReleaseRequest create() => SeparationReleaseRequest._();
  @$core.override
  SeparationReleaseRequest createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static SeparationReleaseRequest getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<SeparationReleaseRequest>(create);
  static SeparationReleaseRequest? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get requestId => $_getSZ(0);
  @$pb.TagNumber(1)
  set requestId($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasRequestId() => $_has(0);
  @$pb.TagNumber(1)
  void clearRequestId() => $_clearField(1);
}

class SeparationTaskSnapshot extends $pb.GeneratedMessage {
  factory SeparationTaskSnapshot({
    $core.String? taskId,
    SourceKey? source,
    $core.String? artifactKey,
    $core.String? provisionalKey,
    $core.String? modelHash,
    $core.String? processingVersion,
    $core.String? state,
    $core.String? phase,
    $fixnum.Int64? revision,
    $fixnum.Int64? generation,
    $fixnum.Int64? checkpoint,
    $core.String? error,
  }) {
    final result = create();
    if (taskId != null) result.taskId = taskId;
    if (source != null) result.source = source;
    if (artifactKey != null) result.artifactKey = artifactKey;
    if (provisionalKey != null) result.provisionalKey = provisionalKey;
    if (modelHash != null) result.modelHash = modelHash;
    if (processingVersion != null) result.processingVersion = processingVersion;
    if (state != null) result.state = state;
    if (phase != null) result.phase = phase;
    if (revision != null) result.revision = revision;
    if (generation != null) result.generation = generation;
    if (checkpoint != null) result.checkpoint = checkpoint;
    if (error != null) result.error = error;
    return result;
  }

  SeparationTaskSnapshot._();

  factory SeparationTaskSnapshot.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory SeparationTaskSnapshot.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'SeparationTaskSnapshot',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v2'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'taskId')
    ..aOM<SourceKey>(2, _omitFieldNames ? '' : 'source',
        subBuilder: SourceKey.create)
    ..aOS(3, _omitFieldNames ? '' : 'artifactKey')
    ..aOS(4, _omitFieldNames ? '' : 'provisionalKey')
    ..aOS(5, _omitFieldNames ? '' : 'modelHash')
    ..aOS(6, _omitFieldNames ? '' : 'processingVersion')
    ..aOS(7, _omitFieldNames ? '' : 'state')
    ..aOS(8, _omitFieldNames ? '' : 'phase')
    ..a<$fixnum.Int64>(
        9, _omitFieldNames ? '' : 'revision', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..a<$fixnum.Int64>(
        10, _omitFieldNames ? '' : 'generation', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..a<$fixnum.Int64>(
        11, _omitFieldNames ? '' : 'checkpoint', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..aOS(12, _omitFieldNames ? '' : 'error')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  SeparationTaskSnapshot clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  SeparationTaskSnapshot copyWith(
          void Function(SeparationTaskSnapshot) updates) =>
      super.copyWith((message) => updates(message as SeparationTaskSnapshot))
          as SeparationTaskSnapshot;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static SeparationTaskSnapshot create() => SeparationTaskSnapshot._();
  @$core.override
  SeparationTaskSnapshot createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static SeparationTaskSnapshot getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<SeparationTaskSnapshot>(create);
  static SeparationTaskSnapshot? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get taskId => $_getSZ(0);
  @$pb.TagNumber(1)
  set taskId($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasTaskId() => $_has(0);
  @$pb.TagNumber(1)
  void clearTaskId() => $_clearField(1);

  @$pb.TagNumber(2)
  SourceKey get source => $_getN(1);
  @$pb.TagNumber(2)
  set source(SourceKey value) => $_setField(2, value);
  @$pb.TagNumber(2)
  $core.bool hasSource() => $_has(1);
  @$pb.TagNumber(2)
  void clearSource() => $_clearField(2);
  @$pb.TagNumber(2)
  SourceKey ensureSource() => $_ensure(1);

  @$pb.TagNumber(3)
  $core.String get artifactKey => $_getSZ(2);
  @$pb.TagNumber(3)
  set artifactKey($core.String value) => $_setString(2, value);
  @$pb.TagNumber(3)
  $core.bool hasArtifactKey() => $_has(2);
  @$pb.TagNumber(3)
  void clearArtifactKey() => $_clearField(3);

  @$pb.TagNumber(4)
  $core.String get provisionalKey => $_getSZ(3);
  @$pb.TagNumber(4)
  set provisionalKey($core.String value) => $_setString(3, value);
  @$pb.TagNumber(4)
  $core.bool hasProvisionalKey() => $_has(3);
  @$pb.TagNumber(4)
  void clearProvisionalKey() => $_clearField(4);

  @$pb.TagNumber(5)
  $core.String get modelHash => $_getSZ(4);
  @$pb.TagNumber(5)
  set modelHash($core.String value) => $_setString(4, value);
  @$pb.TagNumber(5)
  $core.bool hasModelHash() => $_has(4);
  @$pb.TagNumber(5)
  void clearModelHash() => $_clearField(5);

  @$pb.TagNumber(6)
  $core.String get processingVersion => $_getSZ(5);
  @$pb.TagNumber(6)
  set processingVersion($core.String value) => $_setString(5, value);
  @$pb.TagNumber(6)
  $core.bool hasProcessingVersion() => $_has(5);
  @$pb.TagNumber(6)
  void clearProcessingVersion() => $_clearField(6);

  @$pb.TagNumber(7)
  $core.String get state => $_getSZ(6);
  @$pb.TagNumber(7)
  set state($core.String value) => $_setString(6, value);
  @$pb.TagNumber(7)
  $core.bool hasState() => $_has(6);
  @$pb.TagNumber(7)
  void clearState() => $_clearField(7);

  @$pb.TagNumber(8)
  $core.String get phase => $_getSZ(7);
  @$pb.TagNumber(8)
  set phase($core.String value) => $_setString(7, value);
  @$pb.TagNumber(8)
  $core.bool hasPhase() => $_has(7);
  @$pb.TagNumber(8)
  void clearPhase() => $_clearField(8);

  @$pb.TagNumber(9)
  $fixnum.Int64 get revision => $_getI64(8);
  @$pb.TagNumber(9)
  set revision($fixnum.Int64 value) => $_setInt64(8, value);
  @$pb.TagNumber(9)
  $core.bool hasRevision() => $_has(8);
  @$pb.TagNumber(9)
  void clearRevision() => $_clearField(9);

  @$pb.TagNumber(10)
  $fixnum.Int64 get generation => $_getI64(9);
  @$pb.TagNumber(10)
  set generation($fixnum.Int64 value) => $_setInt64(9, value);
  @$pb.TagNumber(10)
  $core.bool hasGeneration() => $_has(9);
  @$pb.TagNumber(10)
  void clearGeneration() => $_clearField(10);

  @$pb.TagNumber(11)
  $fixnum.Int64 get checkpoint => $_getI64(10);
  @$pb.TagNumber(11)
  set checkpoint($fixnum.Int64 value) => $_setInt64(10, value);
  @$pb.TagNumber(11)
  $core.bool hasCheckpoint() => $_has(10);
  @$pb.TagNumber(11)
  void clearCheckpoint() => $_clearField(11);

  @$pb.TagNumber(12)
  $core.String get error => $_getSZ(11);
  @$pb.TagNumber(12)
  set error($core.String value) => $_setString(11, value);
  @$pb.TagNumber(12)
  $core.bool hasError() => $_has(11);
  @$pb.TagNumber(12)
  void clearError() => $_clearField(12);
}

class ArtifactRequest extends $pb.GeneratedMessage {
  factory ArtifactRequest({
    $core.String? artifactKey,
    $fixnum.Int64? knownRevision,
  }) {
    final result = create();
    if (artifactKey != null) result.artifactKey = artifactKey;
    if (knownRevision != null) result.knownRevision = knownRevision;
    return result;
  }

  ArtifactRequest._();

  factory ArtifactRequest.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory ArtifactRequest.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'ArtifactRequest',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v2'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'artifactKey')
    ..a<$fixnum.Int64>(
        2, _omitFieldNames ? '' : 'knownRevision', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  ArtifactRequest clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  ArtifactRequest copyWith(void Function(ArtifactRequest) updates) =>
      super.copyWith((message) => updates(message as ArtifactRequest))
          as ArtifactRequest;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static ArtifactRequest create() => ArtifactRequest._();
  @$core.override
  ArtifactRequest createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static ArtifactRequest getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<ArtifactRequest>(create);
  static ArtifactRequest? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get artifactKey => $_getSZ(0);
  @$pb.TagNumber(1)
  set artifactKey($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasArtifactKey() => $_has(0);
  @$pb.TagNumber(1)
  void clearArtifactKey() => $_clearField(1);

  @$pb.TagNumber(2)
  $fixnum.Int64 get knownRevision => $_getI64(1);
  @$pb.TagNumber(2)
  set knownRevision($fixnum.Int64 value) => $_setInt64(1, value);
  @$pb.TagNumber(2)
  $core.bool hasKnownRevision() => $_has(1);
  @$pb.TagNumber(2)
  void clearKnownRevision() => $_clearField(2);
}

class LeaseRequest extends $pb.GeneratedMessage {
  factory LeaseRequest({
    $core.String? leaseId,
  }) {
    final result = create();
    if (leaseId != null) result.leaseId = leaseId;
    return result;
  }

  LeaseRequest._();

  factory LeaseRequest.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory LeaseRequest.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'LeaseRequest',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v2'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'leaseId')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  LeaseRequest clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  LeaseRequest copyWith(void Function(LeaseRequest) updates) =>
      super.copyWith((message) => updates(message as LeaseRequest))
          as LeaseRequest;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static LeaseRequest create() => LeaseRequest._();
  @$core.override
  LeaseRequest createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static LeaseRequest getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<LeaseRequest>(create);
  static LeaseRequest? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get leaseId => $_getSZ(0);
  @$pb.TagNumber(1)
  set leaseId($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasLeaseId() => $_has(0);
  @$pb.TagNumber(1)
  void clearLeaseId() => $_clearField(1);
}

class SchedulerPolicy extends $pb.GeneratedMessage {
  factory SchedulerPolicy({
    $fixnum.Int64? revision,
    $core.bool? enabled,
    $core.bool? chargingOnly,
    $core.bool? wifiOnly,
    $core.bool? idleOnly,
    $core.int? dailyBudgetSeconds,
    $fixnum.Int64? diskBudgetBytes,
  }) {
    final result = create();
    if (revision != null) result.revision = revision;
    if (enabled != null) result.enabled = enabled;
    if (chargingOnly != null) result.chargingOnly = chargingOnly;
    if (wifiOnly != null) result.wifiOnly = wifiOnly;
    if (idleOnly != null) result.idleOnly = idleOnly;
    if (dailyBudgetSeconds != null)
      result.dailyBudgetSeconds = dailyBudgetSeconds;
    if (diskBudgetBytes != null) result.diskBudgetBytes = diskBudgetBytes;
    return result;
  }

  SchedulerPolicy._();

  factory SchedulerPolicy.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory SchedulerPolicy.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'SchedulerPolicy',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v2'),
      createEmptyInstance: create)
    ..a<$fixnum.Int64>(
        1, _omitFieldNames ? '' : 'revision', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..aOB(2, _omitFieldNames ? '' : 'enabled')
    ..aOB(3, _omitFieldNames ? '' : 'chargingOnly')
    ..aOB(4, _omitFieldNames ? '' : 'wifiOnly')
    ..aOB(5, _omitFieldNames ? '' : 'idleOnly')
    ..aI(6, _omitFieldNames ? '' : 'dailyBudgetSeconds',
        fieldType: $pb.PbFieldType.OU3)
    ..a<$fixnum.Int64>(
        7, _omitFieldNames ? '' : 'diskBudgetBytes', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  SchedulerPolicy clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  SchedulerPolicy copyWith(void Function(SchedulerPolicy) updates) =>
      super.copyWith((message) => updates(message as SchedulerPolicy))
          as SchedulerPolicy;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static SchedulerPolicy create() => SchedulerPolicy._();
  @$core.override
  SchedulerPolicy createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static SchedulerPolicy getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<SchedulerPolicy>(create);
  static SchedulerPolicy? _defaultInstance;

  @$pb.TagNumber(1)
  $fixnum.Int64 get revision => $_getI64(0);
  @$pb.TagNumber(1)
  set revision($fixnum.Int64 value) => $_setInt64(0, value);
  @$pb.TagNumber(1)
  $core.bool hasRevision() => $_has(0);
  @$pb.TagNumber(1)
  void clearRevision() => $_clearField(1);

  @$pb.TagNumber(2)
  $core.bool get enabled => $_getBF(1);
  @$pb.TagNumber(2)
  set enabled($core.bool value) => $_setBool(1, value);
  @$pb.TagNumber(2)
  $core.bool hasEnabled() => $_has(1);
  @$pb.TagNumber(2)
  void clearEnabled() => $_clearField(2);

  @$pb.TagNumber(3)
  $core.bool get chargingOnly => $_getBF(2);
  @$pb.TagNumber(3)
  set chargingOnly($core.bool value) => $_setBool(2, value);
  @$pb.TagNumber(3)
  $core.bool hasChargingOnly() => $_has(2);
  @$pb.TagNumber(3)
  void clearChargingOnly() => $_clearField(3);

  @$pb.TagNumber(4)
  $core.bool get wifiOnly => $_getBF(3);
  @$pb.TagNumber(4)
  set wifiOnly($core.bool value) => $_setBool(3, value);
  @$pb.TagNumber(4)
  $core.bool hasWifiOnly() => $_has(3);
  @$pb.TagNumber(4)
  void clearWifiOnly() => $_clearField(4);

  @$pb.TagNumber(5)
  $core.bool get idleOnly => $_getBF(4);
  @$pb.TagNumber(5)
  set idleOnly($core.bool value) => $_setBool(4, value);
  @$pb.TagNumber(5)
  $core.bool hasIdleOnly() => $_has(4);
  @$pb.TagNumber(5)
  void clearIdleOnly() => $_clearField(5);

  @$pb.TagNumber(6)
  $core.int get dailyBudgetSeconds => $_getIZ(5);
  @$pb.TagNumber(6)
  set dailyBudgetSeconds($core.int value) => $_setUnsignedInt32(5, value);
  @$pb.TagNumber(6)
  $core.bool hasDailyBudgetSeconds() => $_has(5);
  @$pb.TagNumber(6)
  void clearDailyBudgetSeconds() => $_clearField(6);

  @$pb.TagNumber(7)
  $fixnum.Int64 get diskBudgetBytes => $_getI64(6);
  @$pb.TagNumber(7)
  set diskBudgetBytes($fixnum.Int64 value) => $_setInt64(6, value);
  @$pb.TagNumber(7)
  $core.bool hasDiskBudgetBytes() => $_has(6);
  @$pb.TagNumber(7)
  void clearDiskBudgetBytes() => $_clearField(7);
}

class EventRequest extends $pb.GeneratedMessage {
  factory EventRequest({
    $core.String? topic,
    $core.String? epoch,
    $fixnum.Int64? cursor,
  }) {
    final result = create();
    if (topic != null) result.topic = topic;
    if (epoch != null) result.epoch = epoch;
    if (cursor != null) result.cursor = cursor;
    return result;
  }

  EventRequest._();

  factory EventRequest.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory EventRequest.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'EventRequest',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v2'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'topic')
    ..aOS(2, _omitFieldNames ? '' : 'epoch')
    ..a<$fixnum.Int64>(3, _omitFieldNames ? '' : 'cursor', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  EventRequest clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  EventRequest copyWith(void Function(EventRequest) updates) =>
      super.copyWith((message) => updates(message as EventRequest))
          as EventRequest;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static EventRequest create() => EventRequest._();
  @$core.override
  EventRequest createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static EventRequest getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<EventRequest>(create);
  static EventRequest? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get topic => $_getSZ(0);
  @$pb.TagNumber(1)
  set topic($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasTopic() => $_has(0);
  @$pb.TagNumber(1)
  void clearTopic() => $_clearField(1);

  @$pb.TagNumber(2)
  $core.String get epoch => $_getSZ(1);
  @$pb.TagNumber(2)
  set epoch($core.String value) => $_setString(1, value);
  @$pb.TagNumber(2)
  $core.bool hasEpoch() => $_has(1);
  @$pb.TagNumber(2)
  void clearEpoch() => $_clearField(2);

  @$pb.TagNumber(3)
  $fixnum.Int64 get cursor => $_getI64(2);
  @$pb.TagNumber(3)
  set cursor($fixnum.Int64 value) => $_setInt64(2, value);
  @$pb.TagNumber(3)
  $core.bool hasCursor() => $_has(2);
  @$pb.TagNumber(3)
  void clearCursor() => $_clearField(3);
}

class ResourceEvent extends $pb.GeneratedMessage {
  factory ResourceEvent({
    $fixnum.Int64? sequence,
    $core.String? topic,
    $core.String? objectId,
    $fixnum.Int64? revision,
    $core.String? generation,
  }) {
    final result = create();
    if (sequence != null) result.sequence = sequence;
    if (topic != null) result.topic = topic;
    if (objectId != null) result.objectId = objectId;
    if (revision != null) result.revision = revision;
    if (generation != null) result.generation = generation;
    return result;
  }

  ResourceEvent._();

  factory ResourceEvent.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory ResourceEvent.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'ResourceEvent',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v2'),
      createEmptyInstance: create)
    ..a<$fixnum.Int64>(
        1, _omitFieldNames ? '' : 'sequence', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..aOS(2, _omitFieldNames ? '' : 'topic')
    ..aOS(3, _omitFieldNames ? '' : 'objectId')
    ..a<$fixnum.Int64>(
        4, _omitFieldNames ? '' : 'revision', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..aOS(5, _omitFieldNames ? '' : 'generation')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  ResourceEvent clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  ResourceEvent copyWith(void Function(ResourceEvent) updates) =>
      super.copyWith((message) => updates(message as ResourceEvent))
          as ResourceEvent;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static ResourceEvent create() => ResourceEvent._();
  @$core.override
  ResourceEvent createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static ResourceEvent getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<ResourceEvent>(create);
  static ResourceEvent? _defaultInstance;

  @$pb.TagNumber(1)
  $fixnum.Int64 get sequence => $_getI64(0);
  @$pb.TagNumber(1)
  set sequence($fixnum.Int64 value) => $_setInt64(0, value);
  @$pb.TagNumber(1)
  $core.bool hasSequence() => $_has(0);
  @$pb.TagNumber(1)
  void clearSequence() => $_clearField(1);

  @$pb.TagNumber(2)
  $core.String get topic => $_getSZ(1);
  @$pb.TagNumber(2)
  set topic($core.String value) => $_setString(1, value);
  @$pb.TagNumber(2)
  $core.bool hasTopic() => $_has(1);
  @$pb.TagNumber(2)
  void clearTopic() => $_clearField(2);

  @$pb.TagNumber(3)
  $core.String get objectId => $_getSZ(2);
  @$pb.TagNumber(3)
  set objectId($core.String value) => $_setString(2, value);
  @$pb.TagNumber(3)
  $core.bool hasObjectId() => $_has(2);
  @$pb.TagNumber(3)
  void clearObjectId() => $_clearField(3);

  @$pb.TagNumber(4)
  $fixnum.Int64 get revision => $_getI64(3);
  @$pb.TagNumber(4)
  set revision($fixnum.Int64 value) => $_setInt64(3, value);
  @$pb.TagNumber(4)
  $core.bool hasRevision() => $_has(3);
  @$pb.TagNumber(4)
  void clearRevision() => $_clearField(4);

  @$pb.TagNumber(5)
  $core.String get generation => $_getSZ(4);
  @$pb.TagNumber(5)
  set generation($core.String value) => $_setString(4, value);
  @$pb.TagNumber(5)
  $core.bool hasGeneration() => $_has(4);
  @$pb.TagNumber(5)
  void clearGeneration() => $_clearField(5);
}

class EventBatch extends $pb.GeneratedMessage {
  factory EventBatch({
    $core.String? epoch,
    $fixnum.Int64? cursor,
    $core.bool? resyncRequired,
    $core.Iterable<ResourceEvent>? events,
  }) {
    final result = create();
    if (epoch != null) result.epoch = epoch;
    if (cursor != null) result.cursor = cursor;
    if (resyncRequired != null) result.resyncRequired = resyncRequired;
    if (events != null) result.events.addAll(events);
    return result;
  }

  EventBatch._();

  factory EventBatch.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory EventBatch.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'EventBatch',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v2'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'epoch')
    ..a<$fixnum.Int64>(2, _omitFieldNames ? '' : 'cursor', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..aOB(3, _omitFieldNames ? '' : 'resyncRequired')
    ..pPM<ResourceEvent>(4, _omitFieldNames ? '' : 'events',
        subBuilder: ResourceEvent.create)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  EventBatch clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  EventBatch copyWith(void Function(EventBatch) updates) =>
      super.copyWith((message) => updates(message as EventBatch)) as EventBatch;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static EventBatch create() => EventBatch._();
  @$core.override
  EventBatch createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static EventBatch getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<EventBatch>(create);
  static EventBatch? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get epoch => $_getSZ(0);
  @$pb.TagNumber(1)
  set epoch($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasEpoch() => $_has(0);
  @$pb.TagNumber(1)
  void clearEpoch() => $_clearField(1);

  @$pb.TagNumber(2)
  $fixnum.Int64 get cursor => $_getI64(1);
  @$pb.TagNumber(2)
  set cursor($fixnum.Int64 value) => $_setInt64(1, value);
  @$pb.TagNumber(2)
  $core.bool hasCursor() => $_has(1);
  @$pb.TagNumber(2)
  void clearCursor() => $_clearField(2);

  @$pb.TagNumber(3)
  $core.bool get resyncRequired => $_getBF(2);
  @$pb.TagNumber(3)
  set resyncRequired($core.bool value) => $_setBool(2, value);
  @$pb.TagNumber(3)
  $core.bool hasResyncRequired() => $_has(2);
  @$pb.TagNumber(3)
  void clearResyncRequired() => $_clearField(3);

  @$pb.TagNumber(4)
  $pb.PbList<ResourceEvent> get events => $_getList(3);
}

/// Native-selected installed model and exact worker format; no frontend model paths.
class SeparationConfiguration extends $pb.GeneratedMessage {
  factory SeparationConfiguration({
    $core.String? modelId,
    $core.String? modelHash,
    $core.String? processingVersion,
  }) {
    final result = create();
    if (modelId != null) result.modelId = modelId;
    if (modelHash != null) result.modelHash = modelHash;
    if (processingVersion != null) result.processingVersion = processingVersion;
    return result;
  }

  SeparationConfiguration._();

  factory SeparationConfiguration.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory SeparationConfiguration.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'SeparationConfiguration',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v2'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'modelId')
    ..aOS(2, _omitFieldNames ? '' : 'modelHash')
    ..aOS(3, _omitFieldNames ? '' : 'processingVersion')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  SeparationConfiguration clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  SeparationConfiguration copyWith(
          void Function(SeparationConfiguration) updates) =>
      super.copyWith((message) => updates(message as SeparationConfiguration))
          as SeparationConfiguration;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static SeparationConfiguration create() => SeparationConfiguration._();
  @$core.override
  SeparationConfiguration createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static SeparationConfiguration getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<SeparationConfiguration>(create);
  static SeparationConfiguration? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get modelId => $_getSZ(0);
  @$pb.TagNumber(1)
  set modelId($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasModelId() => $_has(0);
  @$pb.TagNumber(1)
  void clearModelId() => $_clearField(1);

  @$pb.TagNumber(2)
  $core.String get modelHash => $_getSZ(1);
  @$pb.TagNumber(2)
  set modelHash($core.String value) => $_setString(1, value);
  @$pb.TagNumber(2)
  $core.bool hasModelHash() => $_has(1);
  @$pb.TagNumber(2)
  void clearModelHash() => $_clearField(2);

  @$pb.TagNumber(3)
  $core.String get processingVersion => $_getSZ(2);
  @$pb.TagNumber(3)
  set processingVersion($core.String value) => $_setString(2, value);
  @$pb.TagNumber(3)
  $core.bool hasProcessingVersion() => $_has(2);
  @$pb.TagNumber(3)
  void clearProcessingVersion() => $_clearField(3);
}

class SchedulerStatus extends $pb.GeneratedMessage {
  factory SchedulerStatus({
    SchedulerPolicy? policy,
    $core.String? blockedReason,
    $fixnum.Int64? spentMillisToday,
  }) {
    final result = create();
    if (policy != null) result.policy = policy;
    if (blockedReason != null) result.blockedReason = blockedReason;
    if (spentMillisToday != null) result.spentMillisToday = spentMillisToday;
    return result;
  }

  SchedulerStatus._();

  factory SchedulerStatus.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory SchedulerStatus.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'SchedulerStatus',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v2'),
      createEmptyInstance: create)
    ..aOM<SchedulerPolicy>(1, _omitFieldNames ? '' : 'policy',
        subBuilder: SchedulerPolicy.create)
    ..aOS(2, _omitFieldNames ? '' : 'blockedReason')
    ..a<$fixnum.Int64>(
        3, _omitFieldNames ? '' : 'spentMillisToday', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  SchedulerStatus clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  SchedulerStatus copyWith(void Function(SchedulerStatus) updates) =>
      super.copyWith((message) => updates(message as SchedulerStatus))
          as SchedulerStatus;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static SchedulerStatus create() => SchedulerStatus._();
  @$core.override
  SchedulerStatus createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static SchedulerStatus getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<SchedulerStatus>(create);
  static SchedulerStatus? _defaultInstance;

  @$pb.TagNumber(1)
  SchedulerPolicy get policy => $_getN(0);
  @$pb.TagNumber(1)
  set policy(SchedulerPolicy value) => $_setField(1, value);
  @$pb.TagNumber(1)
  $core.bool hasPolicy() => $_has(0);
  @$pb.TagNumber(1)
  void clearPolicy() => $_clearField(1);
  @$pb.TagNumber(1)
  SchedulerPolicy ensurePolicy() => $_ensure(0);

  @$pb.TagNumber(2)
  $core.String get blockedReason => $_getSZ(1);
  @$pb.TagNumber(2)
  set blockedReason($core.String value) => $_setString(1, value);
  @$pb.TagNumber(2)
  $core.bool hasBlockedReason() => $_has(1);
  @$pb.TagNumber(2)
  void clearBlockedReason() => $_clearField(2);

  @$pb.TagNumber(3)
  $fixnum.Int64 get spentMillisToday => $_getI64(2);
  @$pb.TagNumber(3)
  set spentMillisToday($fixnum.Int64 value) => $_setInt64(2, value);
  @$pb.TagNumber(3)
  $core.bool hasSpentMillisToday() => $_has(2);
  @$pb.TagNumber(3)
  void clearSpentMillisToday() => $_clearField(3);
}

class AutomaticSeparationRule extends $pb.GeneratedMessage {
  factory AutomaticSeparationRule({
    $core.String? id,
    $fixnum.Int64? revision,
    $core.bool? enabled,
    SourceKey? source,
    $core.String? modelHash,
    $core.String? processingVersion,
    $core.int? priority,
  }) {
    final result = create();
    if (id != null) result.id = id;
    if (revision != null) result.revision = revision;
    if (enabled != null) result.enabled = enabled;
    if (source != null) result.source = source;
    if (modelHash != null) result.modelHash = modelHash;
    if (processingVersion != null) result.processingVersion = processingVersion;
    if (priority != null) result.priority = priority;
    return result;
  }

  AutomaticSeparationRule._();

  factory AutomaticSeparationRule.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory AutomaticSeparationRule.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'AutomaticSeparationRule',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v2'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'id')
    ..a<$fixnum.Int64>(
        2, _omitFieldNames ? '' : 'revision', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..aOB(3, _omitFieldNames ? '' : 'enabled')
    ..aOM<SourceKey>(4, _omitFieldNames ? '' : 'source',
        subBuilder: SourceKey.create)
    ..aOS(5, _omitFieldNames ? '' : 'modelHash')
    ..aOS(6, _omitFieldNames ? '' : 'processingVersion')
    ..aI(7, _omitFieldNames ? '' : 'priority')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  AutomaticSeparationRule clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  AutomaticSeparationRule copyWith(
          void Function(AutomaticSeparationRule) updates) =>
      super.copyWith((message) => updates(message as AutomaticSeparationRule))
          as AutomaticSeparationRule;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static AutomaticSeparationRule create() => AutomaticSeparationRule._();
  @$core.override
  AutomaticSeparationRule createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static AutomaticSeparationRule getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<AutomaticSeparationRule>(create);
  static AutomaticSeparationRule? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get id => $_getSZ(0);
  @$pb.TagNumber(1)
  set id($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasId() => $_has(0);
  @$pb.TagNumber(1)
  void clearId() => $_clearField(1);

  @$pb.TagNumber(2)
  $fixnum.Int64 get revision => $_getI64(1);
  @$pb.TagNumber(2)
  set revision($fixnum.Int64 value) => $_setInt64(1, value);
  @$pb.TagNumber(2)
  $core.bool hasRevision() => $_has(1);
  @$pb.TagNumber(2)
  void clearRevision() => $_clearField(2);

  @$pb.TagNumber(3)
  $core.bool get enabled => $_getBF(2);
  @$pb.TagNumber(3)
  set enabled($core.bool value) => $_setBool(2, value);
  @$pb.TagNumber(3)
  $core.bool hasEnabled() => $_has(2);
  @$pb.TagNumber(3)
  void clearEnabled() => $_clearField(3);

  @$pb.TagNumber(4)
  SourceKey get source => $_getN(3);
  @$pb.TagNumber(4)
  set source(SourceKey value) => $_setField(4, value);
  @$pb.TagNumber(4)
  $core.bool hasSource() => $_has(3);
  @$pb.TagNumber(4)
  void clearSource() => $_clearField(4);
  @$pb.TagNumber(4)
  SourceKey ensureSource() => $_ensure(3);

  @$pb.TagNumber(5)
  $core.String get modelHash => $_getSZ(4);
  @$pb.TagNumber(5)
  set modelHash($core.String value) => $_setString(4, value);
  @$pb.TagNumber(5)
  $core.bool hasModelHash() => $_has(4);
  @$pb.TagNumber(5)
  void clearModelHash() => $_clearField(5);

  @$pb.TagNumber(6)
  $core.String get processingVersion => $_getSZ(5);
  @$pb.TagNumber(6)
  set processingVersion($core.String value) => $_setString(5, value);
  @$pb.TagNumber(6)
  $core.bool hasProcessingVersion() => $_has(5);
  @$pb.TagNumber(6)
  void clearProcessingVersion() => $_clearField(6);

  @$pb.TagNumber(7)
  $core.int get priority => $_getIZ(6);
  @$pb.TagNumber(7)
  set priority($core.int value) => $_setSignedInt32(6, value);
  @$pb.TagNumber(7)
  $core.bool hasPriority() => $_has(6);
  @$pb.TagNumber(7)
  void clearPriority() => $_clearField(7);
}

class AutomaticSeparationRules extends $pb.GeneratedMessage {
  factory AutomaticSeparationRules({
    $core.Iterable<AutomaticSeparationRule>? rules,
  }) {
    final result = create();
    if (rules != null) result.rules.addAll(rules);
    return result;
  }

  AutomaticSeparationRules._();

  factory AutomaticSeparationRules.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory AutomaticSeparationRules.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'AutomaticSeparationRules',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v2'),
      createEmptyInstance: create)
    ..pPM<AutomaticSeparationRule>(1, _omitFieldNames ? '' : 'rules',
        subBuilder: AutomaticSeparationRule.create)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  AutomaticSeparationRules clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  AutomaticSeparationRules copyWith(
          void Function(AutomaticSeparationRules) updates) =>
      super.copyWith((message) => updates(message as AutomaticSeparationRules))
          as AutomaticSeparationRules;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static AutomaticSeparationRules create() => AutomaticSeparationRules._();
  @$core.override
  AutomaticSeparationRules createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static AutomaticSeparationRules getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<AutomaticSeparationRules>(create);
  static AutomaticSeparationRules? _defaultInstance;

  @$pb.TagNumber(1)
  $pb.PbList<AutomaticSeparationRule> get rules => $_getList(0);
}

class SeparationListRequest extends $pb.GeneratedMessage {
  factory SeparationListRequest({
    $core.String? afterId,
    $core.int? limit,
  }) {
    final result = create();
    if (afterId != null) result.afterId = afterId;
    if (limit != null) result.limit = limit;
    return result;
  }

  SeparationListRequest._();

  factory SeparationListRequest.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory SeparationListRequest.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'SeparationListRequest',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v2'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'afterId')
    ..aI(2, _omitFieldNames ? '' : 'limit', fieldType: $pb.PbFieldType.OU3)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  SeparationListRequest clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  SeparationListRequest copyWith(
          void Function(SeparationListRequest) updates) =>
      super.copyWith((message) => updates(message as SeparationListRequest))
          as SeparationListRequest;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static SeparationListRequest create() => SeparationListRequest._();
  @$core.override
  SeparationListRequest createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static SeparationListRequest getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<SeparationListRequest>(create);
  static SeparationListRequest? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get afterId => $_getSZ(0);
  @$pb.TagNumber(1)
  set afterId($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasAfterId() => $_has(0);
  @$pb.TagNumber(1)
  void clearAfterId() => $_clearField(1);

  @$pb.TagNumber(2)
  $core.int get limit => $_getIZ(1);
  @$pb.TagNumber(2)
  set limit($core.int value) => $_setUnsignedInt32(1, value);
  @$pb.TagNumber(2)
  $core.bool hasLimit() => $_has(1);
  @$pb.TagNumber(2)
  void clearLimit() => $_clearField(2);
}

class SeparationTaskList extends $pb.GeneratedMessage {
  factory SeparationTaskList({
    $core.Iterable<SeparationTaskSnapshot>? tasks,
    $core.String? nextAfterId,
  }) {
    final result = create();
    if (tasks != null) result.tasks.addAll(tasks);
    if (nextAfterId != null) result.nextAfterId = nextAfterId;
    return result;
  }

  SeparationTaskList._();

  factory SeparationTaskList.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory SeparationTaskList.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'SeparationTaskList',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v2'),
      createEmptyInstance: create)
    ..pPM<SeparationTaskSnapshot>(1, _omitFieldNames ? '' : 'tasks',
        subBuilder: SeparationTaskSnapshot.create)
    ..aOS(2, _omitFieldNames ? '' : 'nextAfterId')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  SeparationTaskList clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  SeparationTaskList copyWith(void Function(SeparationTaskList) updates) =>
      super.copyWith((message) => updates(message as SeparationTaskList))
          as SeparationTaskList;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static SeparationTaskList create() => SeparationTaskList._();
  @$core.override
  SeparationTaskList createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static SeparationTaskList getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<SeparationTaskList>(create);
  static SeparationTaskList? _defaultInstance;

  @$pb.TagNumber(1)
  $pb.PbList<SeparationTaskSnapshot> get tasks => $_getList(0);

  @$pb.TagNumber(2)
  $core.String get nextAfterId => $_getSZ(1);
  @$pb.TagNumber(2)
  set nextAfterId($core.String value) => $_setString(1, value);
  @$pb.TagNumber(2)
  $core.bool hasNextAfterId() => $_has(1);
  @$pb.TagNumber(2)
  void clearNextAfterId() => $_clearField(2);
}

const $core.bool _omitFieldNames =
    $core.bool.fromEnvironment('protobuf.omit_field_names');
const $core.bool _omitMessageNames =
    $core.bool.fromEnvironment('protobuf.omit_message_names');
