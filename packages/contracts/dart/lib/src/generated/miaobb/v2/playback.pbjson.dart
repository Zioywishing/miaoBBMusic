// This is a generated file - do not edit.
//
// Generated from miaobb/v2/playback.proto.

// @dart = 3.3

// ignore_for_file: annotate_overrides, camel_case_types, comment_references
// ignore_for_file: constant_identifier_names
// ignore_for_file: curly_braces_in_flow_control_structures
// ignore_for_file: deprecated_member_use_from_same_package, library_prefixes
// ignore_for_file: non_constant_identifier_names, prefer_relative_imports
// ignore_for_file: unused_import

import 'dart:convert' as $convert;
import 'dart:core' as $core;
import 'dart:typed_data' as $typed_data;

@$core.Deprecated('Use sourceKeyDescriptor instead')
const SourceKey$json = {
  '1': 'SourceKey',
  '2': [
    {'1': 'provider', '3': 1, '4': 1, '5': 9, '10': 'provider'},
    {'1': 'video_id', '3': 2, '4': 1, '5': 9, '10': 'videoId'},
    {'1': 'part_id', '3': 3, '4': 1, '5': 9, '10': 'partId'},
    {'1': 'source_version', '3': 4, '4': 1, '5': 9, '10': 'sourceVersion'},
  ],
};

/// Descriptor for `SourceKey`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List sourceKeyDescriptor = $convert.base64Decode(
    'CglTb3VyY2VLZXkSGgoIcHJvdmlkZXIYASABKAlSCHByb3ZpZGVyEhkKCHZpZGVvX2lkGAIgAS'
    'gJUgd2aWRlb0lkEhcKB3BhcnRfaWQYAyABKAlSBnBhcnRJZBIlCg5zb3VyY2VfdmVyc2lvbhgE'
    'IAEoCVINc291cmNlVmVyc2lvbg==');

@$core.Deprecated('Use mediaResolveRequestDescriptor instead')
const MediaResolveRequest$json = {
  '1': 'MediaResolveRequest',
  '2': [
    {
      '1': 'source',
      '3': 1,
      '4': 1,
      '5': 11,
      '6': '.miaobb.v2.SourceKey',
      '10': 'source'
    },
    {'1': 'quality', '3': 2, '4': 1, '5': 13, '10': 'quality'},
  ],
};

/// Descriptor for `MediaResolveRequest`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List mediaResolveRequestDescriptor = $convert.base64Decode(
    'ChNNZWRpYVJlc29sdmVSZXF1ZXN0EiwKBnNvdXJjZRgBIAEoCzIULm1pYW9iYi52Mi5Tb3VyY2'
    'VLZXlSBnNvdXJjZRIYCgdxdWFsaXR5GAIgASgNUgdxdWFsaXR5');

@$core.Deprecated('Use resourceRequestDescriptor instead')
const ResourceRequest$json = {
  '1': 'ResourceRequest',
  '2': [
    {'1': 'resource_id', '3': 1, '4': 1, '5': 9, '10': 'resourceId'},
  ],
};

/// Descriptor for `ResourceRequest`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List resourceRequestDescriptor = $convert.base64Decode(
    'Cg9SZXNvdXJjZVJlcXVlc3QSHwoLcmVzb3VyY2VfaWQYASABKAlSCnJlc291cmNlSWQ=');

@$core.Deprecated('Use releasedDescriptor instead')
const Released$json = {
  '1': 'Released',
  '2': [
    {'1': 'released', '3': 1, '4': 1, '5': 8, '10': 'released'},
  ],
};

/// Descriptor for `Released`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List releasedDescriptor = $convert
    .base64Decode('CghSZWxlYXNlZBIaCghyZWxlYXNlZBgBIAEoCFIIcmVsZWFzZWQ=');

@$core.Deprecated('Use sourceTimelineDescriptor instead')
const SourceTimeline$json = {
  '1': 'SourceTimeline',
  '2': [
    {'1': 'origin_micros', '3': 1, '4': 1, '5': 3, '10': 'originMicros'},
    {
      '1': 'video_start_micros',
      '3': 2,
      '4': 1,
      '5': 3,
      '10': 'videoStartMicros'
    },
    {
      '1': 'audio_start_micros',
      '3': 3,
      '4': 1,
      '5': 3,
      '10': 'audioStartMicros'
    },
    {'1': 'duration_micros', '3': 4, '4': 1, '5': 3, '10': 'durationMicros'},
  ],
};

/// Descriptor for `SourceTimeline`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List sourceTimelineDescriptor = $convert.base64Decode(
    'Cg5Tb3VyY2VUaW1lbGluZRIjCg1vcmlnaW5fbWljcm9zGAEgASgDUgxvcmlnaW5NaWNyb3MSLA'
    'oSdmlkZW9fc3RhcnRfbWljcm9zGAIgASgDUhB2aWRlb1N0YXJ0TWljcm9zEiwKEmF1ZGlvX3N0'
    'YXJ0X21pY3JvcxgDIAEoA1IQYXVkaW9TdGFydE1pY3JvcxInCg9kdXJhdGlvbl9taWNyb3MYBC'
    'ABKANSDmR1cmF0aW9uTWljcm9z');

@$core.Deprecated('Use coverageRangeDescriptor instead')
const CoverageRange$json = {
  '1': 'CoverageRange',
  '2': [
    {'1': 'start_ticks', '3': 1, '4': 1, '5': 4, '10': 'startTicks'},
    {'1': 'end_ticks', '3': 2, '4': 1, '5': 4, '10': 'endTicks'},
  ],
};

/// Descriptor for `CoverageRange`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List coverageRangeDescriptor = $convert.base64Decode(
    'Cg1Db3ZlcmFnZVJhbmdlEh8KC3N0YXJ0X3RpY2tzGAEgASgEUgpzdGFydFRpY2tzEhsKCWVuZF'
    '90aWNrcxgCIAEoBFIIZW5kVGlja3M=');

@$core.Deprecated('Use fragmentDescriptorDescriptor instead')
const FragmentDescriptor$json = {
  '1': 'FragmentDescriptor',
  '2': [
    {'1': 'sequence', '3': 1, '4': 1, '5': 13, '10': 'sequence'},
    {'1': 'start_ticks', '3': 2, '4': 1, '5': 3, '10': 'startTicks'},
    {'1': 'duration_ticks', '3': 3, '4': 1, '5': 4, '10': 'durationTicks'},
    {'1': 'byte_length', '3': 4, '4': 1, '5': 4, '10': 'byteLength'},
    {'1': 'sha256', '3': 5, '4': 1, '5': 9, '10': 'sha256'},
    {'1': 'url', '3': 6, '4': 1, '5': 9, '10': 'url'},
  ],
};

/// Descriptor for `FragmentDescriptor`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List fragmentDescriptorDescriptor = $convert.base64Decode(
    'ChJGcmFnbWVudERlc2NyaXB0b3ISGgoIc2VxdWVuY2UYASABKA1SCHNlcXVlbmNlEh8KC3N0YX'
    'J0X3RpY2tzGAIgASgDUgpzdGFydFRpY2tzEiUKDmR1cmF0aW9uX3RpY2tzGAMgASgEUg1kdXJh'
    'dGlvblRpY2tzEh8KC2J5dGVfbGVuZ3RoGAQgASgEUgpieXRlTGVuZ3RoEhYKBnNoYTI1NhgFIA'
    'EoCVIGc2hhMjU2EhAKA3VybBgGIAEoCVIDdXJs');

@$core.Deprecated('Use trackSnapshotDescriptor instead')
const TrackSnapshot$json = {
  '1': 'TrackSnapshot',
  '2': [
    {'1': 'lease_id', '3': 1, '4': 1, '5': 9, '10': 'leaseId'},
    {'1': 'generation', '3': 2, '4': 1, '5': 9, '10': 'generation'},
    {'1': 'revision', '3': 3, '4': 1, '5': 4, '10': 'revision'},
    {'1': 'timeline_ready', '3': 4, '4': 1, '5': 8, '10': 'timelineReady'},
    {'1': 'mime', '3': 5, '4': 1, '5': 9, '10': 'mime'},
    {'1': 'timescale', '3': 6, '4': 1, '5': 13, '10': 'timescale'},
    {
      '1': 'timestamp_offset_ticks',
      '3': 7,
      '4': 1,
      '5': 3,
      '10': 'timestampOffsetTicks'
    },
    {
      '1': 'valid_duration_ticks',
      '3': 8,
      '4': 1,
      '5': 4,
      '9': 0,
      '10': 'validDurationTicks',
      '17': true
    },
    {
      '1': 'init_url',
      '3': 9,
      '4': 1,
      '5': 9,
      '9': 1,
      '10': 'initUrl',
      '17': true
    },
    {
      '1': 'init_sha256',
      '3': 10,
      '4': 1,
      '5': 9,
      '9': 2,
      '10': 'initSha256',
      '17': true
    },
    {
      '1': 'fragments',
      '3': 11,
      '4': 3,
      '5': 11,
      '6': '.miaobb.v2.FragmentDescriptor',
      '10': 'fragments'
    },
    {
      '1': 'coverage',
      '3': 12,
      '4': 3,
      '5': 11,
      '6': '.miaobb.v2.CoverageRange',
      '10': 'coverage'
    },
    {'1': 'finalized', '3': 13, '4': 1, '5': 8, '10': 'finalized'},
    {'1': 'error', '3': 14, '4': 1, '5': 9, '9': 3, '10': 'error', '17': true},
  ],
  '8': [
    {'1': '_valid_duration_ticks'},
    {'1': '_init_url'},
    {'1': '_init_sha256'},
    {'1': '_error'},
  ],
};

/// Descriptor for `TrackSnapshot`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List trackSnapshotDescriptor = $convert.base64Decode(
    'Cg1UcmFja1NuYXBzaG90EhkKCGxlYXNlX2lkGAEgASgJUgdsZWFzZUlkEh4KCmdlbmVyYXRpb2'
    '4YAiABKAlSCmdlbmVyYXRpb24SGgoIcmV2aXNpb24YAyABKARSCHJldmlzaW9uEiUKDnRpbWVs'
    'aW5lX3JlYWR5GAQgASgIUg10aW1lbGluZVJlYWR5EhIKBG1pbWUYBSABKAlSBG1pbWUSHAoJdG'
    'ltZXNjYWxlGAYgASgNUgl0aW1lc2NhbGUSNAoWdGltZXN0YW1wX29mZnNldF90aWNrcxgHIAEo'
    'A1IUdGltZXN0YW1wT2Zmc2V0VGlja3MSNQoUdmFsaWRfZHVyYXRpb25fdGlja3MYCCABKARIAF'
    'ISdmFsaWREdXJhdGlvblRpY2tziAEBEh4KCGluaXRfdXJsGAkgASgJSAFSB2luaXRVcmyIAQES'
    'JAoLaW5pdF9zaGEyNTYYCiABKAlIAlIKaW5pdFNoYTI1NogBARI7CglmcmFnbWVudHMYCyADKA'
    'syHS5taWFvYmIudjIuRnJhZ21lbnREZXNjcmlwdG9yUglmcmFnbWVudHMSNAoIY292ZXJhZ2UY'
    'DCADKAsyGC5taWFvYmIudjIuQ292ZXJhZ2VSYW5nZVIIY292ZXJhZ2USHAoJZmluYWxpemVkGA'
    '0gASgIUglmaW5hbGl6ZWQSGQoFZXJyb3IYDiABKAlIA1IFZXJyb3KIAQFCFwoVX3ZhbGlkX2R1'
    'cmF0aW9uX3RpY2tzQgsKCV9pbml0X3VybEIOCgxfaW5pdF9zaGEyNTZCCAoGX2Vycm9y');

@$core.Deprecated('Use mediaResourceSnapshotDescriptor instead')
const MediaResourceSnapshot$json = {
  '1': 'MediaResourceSnapshot',
  '2': [
    {'1': 'resource_id', '3': 1, '4': 1, '5': 9, '10': 'resourceId'},
    {
      '1': 'timeline',
      '3': 2,
      '4': 1,
      '5': 11,
      '6': '.miaobb.v2.SourceTimeline',
      '10': 'timeline'
    },
    {
      '1': 'video',
      '3': 3,
      '4': 1,
      '5': 11,
      '6': '.miaobb.v2.TrackSnapshot',
      '10': 'video'
    },
    {
      '1': 'original',
      '3': 4,
      '4': 1,
      '5': 11,
      '6': '.miaobb.v2.TrackSnapshot',
      '10': 'original'
    },
    {'1': 'error', '3': 5, '4': 1, '5': 9, '9': 0, '10': 'error', '17': true},
  ],
  '8': [
    {'1': '_error'},
  ],
};

/// Descriptor for `MediaResourceSnapshot`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List mediaResourceSnapshotDescriptor = $convert.base64Decode(
    'ChVNZWRpYVJlc291cmNlU25hcHNob3QSHwoLcmVzb3VyY2VfaWQYASABKAlSCnJlc291cmNlSW'
    'QSNQoIdGltZWxpbmUYAiABKAsyGS5taWFvYmIudjIuU291cmNlVGltZWxpbmVSCHRpbWVsaW5l'
    'Ei4KBXZpZGVvGAMgASgLMhgubWlhb2JiLnYyLlRyYWNrU25hcHNob3RSBXZpZGVvEjQKCG9yaW'
    'dpbmFsGAQgASgLMhgubWlhb2JiLnYyLlRyYWNrU25hcHNob3RSCG9yaWdpbmFsEhkKBWVycm9y'
    'GAUgASgJSABSBWVycm9yiAEBQggKBl9lcnJvcg==');

@$core.Deprecated('Use separationEnsureRequestDescriptor instead')
const SeparationEnsureRequest$json = {
  '1': 'SeparationEnsureRequest',
  '2': [
    {
      '1': 'source',
      '3': 1,
      '4': 1,
      '5': 11,
      '6': '.miaobb.v2.SourceKey',
      '10': 'source'
    },
    {'1': 'model_hash', '3': 2, '4': 1, '5': 9, '10': 'modelHash'},
    {
      '1': 'processing_version',
      '3': 3,
      '4': 1,
      '5': 9,
      '10': 'processingVersion'
    },
    {'1': 'request_id', '3': 4, '4': 1, '5': 9, '10': 'requestId'},
    {'1': 'priority', '3': 5, '4': 1, '5': 5, '10': 'priority'},
  ],
};

/// Descriptor for `SeparationEnsureRequest`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List separationEnsureRequestDescriptor = $convert.base64Decode(
    'ChdTZXBhcmF0aW9uRW5zdXJlUmVxdWVzdBIsCgZzb3VyY2UYASABKAsyFC5taWFvYmIudjIuU2'
    '91cmNlS2V5UgZzb3VyY2USHQoKbW9kZWxfaGFzaBgCIAEoCVIJbW9kZWxIYXNoEi0KEnByb2Nl'
    'c3NpbmdfdmVyc2lvbhgDIAEoCVIRcHJvY2Vzc2luZ1ZlcnNpb24SHQoKcmVxdWVzdF9pZBgEIA'
    'EoCVIJcmVxdWVzdElkEhoKCHByaW9yaXR5GAUgASgFUghwcmlvcml0eQ==');

@$core.Deprecated('Use separationCommandDescriptor instead')
const SeparationCommand$json = {
  '1': 'SeparationCommand',
  '2': [
    {'1': 'task_id', '3': 1, '4': 1, '5': 9, '10': 'taskId'},
    {
      '1': 'expected_revision',
      '3': 2,
      '4': 1,
      '5': 4,
      '10': 'expectedRevision'
    },
    {'1': 'request_id', '3': 3, '4': 1, '5': 9, '10': 'requestId'},
  ],
};

/// Descriptor for `SeparationCommand`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List separationCommandDescriptor = $convert.base64Decode(
    'ChFTZXBhcmF0aW9uQ29tbWFuZBIXCgd0YXNrX2lkGAEgASgJUgZ0YXNrSWQSKwoRZXhwZWN0ZW'
    'RfcmV2aXNpb24YAiABKARSEGV4cGVjdGVkUmV2aXNpb24SHQoKcmVxdWVzdF9pZBgDIAEoCVIJ'
    'cmVxdWVzdElk');

@$core.Deprecated('Use separationTaskRequestDescriptor instead')
const SeparationTaskRequest$json = {
  '1': 'SeparationTaskRequest',
  '2': [
    {'1': 'task_id', '3': 1, '4': 1, '5': 9, '10': 'taskId'},
  ],
};

/// Descriptor for `SeparationTaskRequest`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List separationTaskRequestDescriptor =
    $convert.base64Decode(
        'ChVTZXBhcmF0aW9uVGFza1JlcXVlc3QSFwoHdGFza19pZBgBIAEoCVIGdGFza0lk');

@$core.Deprecated('Use separationReleaseRequestDescriptor instead')
const SeparationReleaseRequest$json = {
  '1': 'SeparationReleaseRequest',
  '2': [
    {'1': 'request_id', '3': 1, '4': 1, '5': 9, '10': 'requestId'},
  ],
};

/// Descriptor for `SeparationReleaseRequest`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List separationReleaseRequestDescriptor =
    $convert.base64Decode(
        'ChhTZXBhcmF0aW9uUmVsZWFzZVJlcXVlc3QSHQoKcmVxdWVzdF9pZBgBIAEoCVIJcmVxdWVzdE'
        'lk');

@$core.Deprecated('Use separationTaskSnapshotDescriptor instead')
const SeparationTaskSnapshot$json = {
  '1': 'SeparationTaskSnapshot',
  '2': [
    {'1': 'task_id', '3': 1, '4': 1, '5': 9, '10': 'taskId'},
    {
      '1': 'source',
      '3': 2,
      '4': 1,
      '5': 11,
      '6': '.miaobb.v2.SourceKey',
      '10': 'source'
    },
    {
      '1': 'artifact_key',
      '3': 3,
      '4': 1,
      '5': 9,
      '9': 0,
      '10': 'artifactKey',
      '17': true
    },
    {'1': 'provisional_key', '3': 4, '4': 1, '5': 9, '10': 'provisionalKey'},
    {'1': 'model_hash', '3': 5, '4': 1, '5': 9, '10': 'modelHash'},
    {
      '1': 'processing_version',
      '3': 6,
      '4': 1,
      '5': 9,
      '10': 'processingVersion'
    },
    {'1': 'state', '3': 7, '4': 1, '5': 9, '10': 'state'},
    {'1': 'phase', '3': 8, '4': 1, '5': 9, '10': 'phase'},
    {'1': 'revision', '3': 9, '4': 1, '5': 4, '10': 'revision'},
    {'1': 'generation', '3': 10, '4': 1, '5': 4, '10': 'generation'},
    {'1': 'checkpoint', '3': 11, '4': 1, '5': 4, '10': 'checkpoint'},
    {'1': 'error', '3': 12, '4': 1, '5': 9, '9': 1, '10': 'error', '17': true},
  ],
  '8': [
    {'1': '_artifact_key'},
    {'1': '_error'},
  ],
};

/// Descriptor for `SeparationTaskSnapshot`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List separationTaskSnapshotDescriptor = $convert.base64Decode(
    'ChZTZXBhcmF0aW9uVGFza1NuYXBzaG90EhcKB3Rhc2tfaWQYASABKAlSBnRhc2tJZBIsCgZzb3'
    'VyY2UYAiABKAsyFC5taWFvYmIudjIuU291cmNlS2V5UgZzb3VyY2USJgoMYXJ0aWZhY3Rfa2V5'
    'GAMgASgJSABSC2FydGlmYWN0S2V5iAEBEicKD3Byb3Zpc2lvbmFsX2tleRgEIAEoCVIOcHJvdm'
    'lzaW9uYWxLZXkSHQoKbW9kZWxfaGFzaBgFIAEoCVIJbW9kZWxIYXNoEi0KEnByb2Nlc3Npbmdf'
    'dmVyc2lvbhgGIAEoCVIRcHJvY2Vzc2luZ1ZlcnNpb24SFAoFc3RhdGUYByABKAlSBXN0YXRlEh'
    'QKBXBoYXNlGAggASgJUgVwaGFzZRIaCghyZXZpc2lvbhgJIAEoBFIIcmV2aXNpb24SHgoKZ2Vu'
    'ZXJhdGlvbhgKIAEoBFIKZ2VuZXJhdGlvbhIeCgpjaGVja3BvaW50GAsgASgEUgpjaGVja3BvaW'
    '50EhkKBWVycm9yGAwgASgJSAFSBWVycm9yiAEBQg8KDV9hcnRpZmFjdF9rZXlCCAoGX2Vycm9y');

@$core.Deprecated('Use artifactRequestDescriptor instead')
const ArtifactRequest$json = {
  '1': 'ArtifactRequest',
  '2': [
    {'1': 'artifact_key', '3': 1, '4': 1, '5': 9, '10': 'artifactKey'},
    {
      '1': 'known_revision',
      '3': 2,
      '4': 1,
      '5': 4,
      '9': 0,
      '10': 'knownRevision',
      '17': true
    },
  ],
  '8': [
    {'1': '_known_revision'},
  ],
};

/// Descriptor for `ArtifactRequest`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List artifactRequestDescriptor = $convert.base64Decode(
    'Cg9BcnRpZmFjdFJlcXVlc3QSIQoMYXJ0aWZhY3Rfa2V5GAEgASgJUgthcnRpZmFjdEtleRIqCg'
    '5rbm93bl9yZXZpc2lvbhgCIAEoBEgAUg1rbm93blJldmlzaW9uiAEBQhEKD19rbm93bl9yZXZp'
    'c2lvbg==');

@$core.Deprecated('Use leaseRequestDescriptor instead')
const LeaseRequest$json = {
  '1': 'LeaseRequest',
  '2': [
    {'1': 'lease_id', '3': 1, '4': 1, '5': 9, '10': 'leaseId'},
  ],
};

/// Descriptor for `LeaseRequest`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List leaseRequestDescriptor = $convert
    .base64Decode('CgxMZWFzZVJlcXVlc3QSGQoIbGVhc2VfaWQYASABKAlSB2xlYXNlSWQ=');

@$core.Deprecated('Use schedulerPolicyDescriptor instead')
const SchedulerPolicy$json = {
  '1': 'SchedulerPolicy',
  '2': [
    {'1': 'revision', '3': 1, '4': 1, '5': 4, '10': 'revision'},
    {'1': 'enabled', '3': 2, '4': 1, '5': 8, '10': 'enabled'},
    {'1': 'charging_only', '3': 3, '4': 1, '5': 8, '10': 'chargingOnly'},
    {'1': 'wifi_only', '3': 4, '4': 1, '5': 8, '10': 'wifiOnly'},
    {'1': 'idle_only', '3': 5, '4': 1, '5': 8, '10': 'idleOnly'},
    {
      '1': 'daily_budget_seconds',
      '3': 6,
      '4': 1,
      '5': 13,
      '10': 'dailyBudgetSeconds'
    },
    {'1': 'disk_budget_bytes', '3': 7, '4': 1, '5': 4, '10': 'diskBudgetBytes'},
  ],
};

/// Descriptor for `SchedulerPolicy`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List schedulerPolicyDescriptor = $convert.base64Decode(
    'Cg9TY2hlZHVsZXJQb2xpY3kSGgoIcmV2aXNpb24YASABKARSCHJldmlzaW9uEhgKB2VuYWJsZW'
    'QYAiABKAhSB2VuYWJsZWQSIwoNY2hhcmdpbmdfb25seRgDIAEoCFIMY2hhcmdpbmdPbmx5EhsK'
    'CXdpZmlfb25seRgEIAEoCFIId2lmaU9ubHkSGwoJaWRsZV9vbmx5GAUgASgIUghpZGxlT25seR'
    'IwChRkYWlseV9idWRnZXRfc2Vjb25kcxgGIAEoDVISZGFpbHlCdWRnZXRTZWNvbmRzEioKEWRp'
    'c2tfYnVkZ2V0X2J5dGVzGAcgASgEUg9kaXNrQnVkZ2V0Qnl0ZXM=');

@$core.Deprecated('Use eventRequestDescriptor instead')
const EventRequest$json = {
  '1': 'EventRequest',
  '2': [
    {'1': 'topic', '3': 1, '4': 1, '5': 9, '10': 'topic'},
    {'1': 'epoch', '3': 2, '4': 1, '5': 9, '10': 'epoch'},
    {'1': 'cursor', '3': 3, '4': 1, '5': 4, '10': 'cursor'},
  ],
};

/// Descriptor for `EventRequest`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List eventRequestDescriptor = $convert.base64Decode(
    'CgxFdmVudFJlcXVlc3QSFAoFdG9waWMYASABKAlSBXRvcGljEhQKBWVwb2NoGAIgASgJUgVlcG'
    '9jaBIWCgZjdXJzb3IYAyABKARSBmN1cnNvcg==');

@$core.Deprecated('Use resourceEventDescriptor instead')
const ResourceEvent$json = {
  '1': 'ResourceEvent',
  '2': [
    {'1': 'sequence', '3': 1, '4': 1, '5': 4, '10': 'sequence'},
    {'1': 'topic', '3': 2, '4': 1, '5': 9, '10': 'topic'},
    {'1': 'object_id', '3': 3, '4': 1, '5': 9, '10': 'objectId'},
    {'1': 'revision', '3': 4, '4': 1, '5': 4, '10': 'revision'},
    {'1': 'generation', '3': 5, '4': 1, '5': 9, '10': 'generation'},
  ],
};

/// Descriptor for `ResourceEvent`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List resourceEventDescriptor = $convert.base64Decode(
    'Cg1SZXNvdXJjZUV2ZW50EhoKCHNlcXVlbmNlGAEgASgEUghzZXF1ZW5jZRIUCgV0b3BpYxgCIA'
    'EoCVIFdG9waWMSGwoJb2JqZWN0X2lkGAMgASgJUghvYmplY3RJZBIaCghyZXZpc2lvbhgEIAEo'
    'BFIIcmV2aXNpb24SHgoKZ2VuZXJhdGlvbhgFIAEoCVIKZ2VuZXJhdGlvbg==');

@$core.Deprecated('Use eventBatchDescriptor instead')
const EventBatch$json = {
  '1': 'EventBatch',
  '2': [
    {'1': 'epoch', '3': 1, '4': 1, '5': 9, '10': 'epoch'},
    {'1': 'cursor', '3': 2, '4': 1, '5': 4, '10': 'cursor'},
    {'1': 'resync_required', '3': 3, '4': 1, '5': 8, '10': 'resyncRequired'},
    {
      '1': 'events',
      '3': 4,
      '4': 3,
      '5': 11,
      '6': '.miaobb.v2.ResourceEvent',
      '10': 'events'
    },
  ],
};

/// Descriptor for `EventBatch`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List eventBatchDescriptor = $convert.base64Decode(
    'CgpFdmVudEJhdGNoEhQKBWVwb2NoGAEgASgJUgVlcG9jaBIWCgZjdXJzb3IYAiABKARSBmN1cn'
    'NvchInCg9yZXN5bmNfcmVxdWlyZWQYAyABKAhSDnJlc3luY1JlcXVpcmVkEjAKBmV2ZW50cxgE'
    'IAMoCzIYLm1pYW9iYi52Mi5SZXNvdXJjZUV2ZW50UgZldmVudHM=');

@$core.Deprecated('Use separationConfigurationDescriptor instead')
const SeparationConfiguration$json = {
  '1': 'SeparationConfiguration',
  '2': [
    {'1': 'model_id', '3': 1, '4': 1, '5': 9, '10': 'modelId'},
    {'1': 'model_hash', '3': 2, '4': 1, '5': 9, '10': 'modelHash'},
    {
      '1': 'processing_version',
      '3': 3,
      '4': 1,
      '5': 9,
      '10': 'processingVersion'
    },
  ],
};

/// Descriptor for `SeparationConfiguration`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List separationConfigurationDescriptor = $convert.base64Decode(
    'ChdTZXBhcmF0aW9uQ29uZmlndXJhdGlvbhIZCghtb2RlbF9pZBgBIAEoCVIHbW9kZWxJZBIdCg'
    'ptb2RlbF9oYXNoGAIgASgJUgltb2RlbEhhc2gSLQoScHJvY2Vzc2luZ192ZXJzaW9uGAMgASgJ'
    'UhFwcm9jZXNzaW5nVmVyc2lvbg==');

@$core.Deprecated('Use schedulerStatusDescriptor instead')
const SchedulerStatus$json = {
  '1': 'SchedulerStatus',
  '2': [
    {
      '1': 'policy',
      '3': 1,
      '4': 1,
      '5': 11,
      '6': '.miaobb.v2.SchedulerPolicy',
      '10': 'policy'
    },
    {
      '1': 'blocked_reason',
      '3': 2,
      '4': 1,
      '5': 9,
      '9': 0,
      '10': 'blockedReason',
      '17': true
    },
    {
      '1': 'spent_millis_today',
      '3': 3,
      '4': 1,
      '5': 4,
      '10': 'spentMillisToday'
    },
  ],
  '8': [
    {'1': '_blocked_reason'},
  ],
};

/// Descriptor for `SchedulerStatus`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List schedulerStatusDescriptor = $convert.base64Decode(
    'Cg9TY2hlZHVsZXJTdGF0dXMSMgoGcG9saWN5GAEgASgLMhoubWlhb2JiLnYyLlNjaGVkdWxlcl'
    'BvbGljeVIGcG9saWN5EioKDmJsb2NrZWRfcmVhc29uGAIgASgJSABSDWJsb2NrZWRSZWFzb26I'
    'AQESLAoSc3BlbnRfbWlsbGlzX3RvZGF5GAMgASgEUhBzcGVudE1pbGxpc1RvZGF5QhEKD19ibG'
    '9ja2VkX3JlYXNvbg==');

@$core.Deprecated('Use automaticSeparationRuleDescriptor instead')
const AutomaticSeparationRule$json = {
  '1': 'AutomaticSeparationRule',
  '2': [
    {'1': 'id', '3': 1, '4': 1, '5': 9, '10': 'id'},
    {'1': 'revision', '3': 2, '4': 1, '5': 4, '10': 'revision'},
    {'1': 'enabled', '3': 3, '4': 1, '5': 8, '10': 'enabled'},
    {
      '1': 'source',
      '3': 4,
      '4': 1,
      '5': 11,
      '6': '.miaobb.v2.SourceKey',
      '10': 'source'
    },
    {'1': 'model_hash', '3': 5, '4': 1, '5': 9, '10': 'modelHash'},
    {
      '1': 'processing_version',
      '3': 6,
      '4': 1,
      '5': 9,
      '10': 'processingVersion'
    },
    {'1': 'priority', '3': 7, '4': 1, '5': 5, '10': 'priority'},
  ],
};

/// Descriptor for `AutomaticSeparationRule`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List automaticSeparationRuleDescriptor = $convert.base64Decode(
    'ChdBdXRvbWF0aWNTZXBhcmF0aW9uUnVsZRIOCgJpZBgBIAEoCVICaWQSGgoIcmV2aXNpb24YAi'
    'ABKARSCHJldmlzaW9uEhgKB2VuYWJsZWQYAyABKAhSB2VuYWJsZWQSLAoGc291cmNlGAQgASgL'
    'MhQubWlhb2JiLnYyLlNvdXJjZUtleVIGc291cmNlEh0KCm1vZGVsX2hhc2gYBSABKAlSCW1vZG'
    'VsSGFzaBItChJwcm9jZXNzaW5nX3ZlcnNpb24YBiABKAlSEXByb2Nlc3NpbmdWZXJzaW9uEhoK'
    'CHByaW9yaXR5GAcgASgFUghwcmlvcml0eQ==');

@$core.Deprecated('Use automaticSeparationRulesDescriptor instead')
const AutomaticSeparationRules$json = {
  '1': 'AutomaticSeparationRules',
  '2': [
    {
      '1': 'rules',
      '3': 1,
      '4': 3,
      '5': 11,
      '6': '.miaobb.v2.AutomaticSeparationRule',
      '10': 'rules'
    },
  ],
};

/// Descriptor for `AutomaticSeparationRules`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List automaticSeparationRulesDescriptor =
    $convert.base64Decode(
        'ChhBdXRvbWF0aWNTZXBhcmF0aW9uUnVsZXMSOAoFcnVsZXMYASADKAsyIi5taWFvYmIudjIuQX'
        'V0b21hdGljU2VwYXJhdGlvblJ1bGVSBXJ1bGVz');

@$core.Deprecated('Use separationListRequestDescriptor instead')
const SeparationListRequest$json = {
  '1': 'SeparationListRequest',
  '2': [
    {'1': 'after_id', '3': 1, '4': 1, '5': 9, '10': 'afterId'},
    {'1': 'limit', '3': 2, '4': 1, '5': 13, '10': 'limit'},
  ],
};

/// Descriptor for `SeparationListRequest`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List separationListRequestDescriptor = $convert.base64Decode(
    'ChVTZXBhcmF0aW9uTGlzdFJlcXVlc3QSGQoIYWZ0ZXJfaWQYASABKAlSB2FmdGVySWQSFAoFbG'
    'ltaXQYAiABKA1SBWxpbWl0');

@$core.Deprecated('Use separationTaskListDescriptor instead')
const SeparationTaskList$json = {
  '1': 'SeparationTaskList',
  '2': [
    {
      '1': 'tasks',
      '3': 1,
      '4': 3,
      '5': 11,
      '6': '.miaobb.v2.SeparationTaskSnapshot',
      '10': 'tasks'
    },
    {
      '1': 'next_after_id',
      '3': 2,
      '4': 1,
      '5': 9,
      '9': 0,
      '10': 'nextAfterId',
      '17': true
    },
  ],
  '8': [
    {'1': '_next_after_id'},
  ],
};

/// Descriptor for `SeparationTaskList`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List separationTaskListDescriptor = $convert.base64Decode(
    'ChJTZXBhcmF0aW9uVGFza0xpc3QSNwoFdGFza3MYASADKAsyIS5taWFvYmIudjIuU2VwYXJhdG'
    'lvblRhc2tTbmFwc2hvdFIFdGFza3MSJwoNbmV4dF9hZnRlcl9pZBgCIAEoCUgAUgtuZXh0QWZ0'
    'ZXJJZIgBAUIQCg5fbmV4dF9hZnRlcl9pZA==');
