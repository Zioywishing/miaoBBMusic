// This is a generated file - do not edit.
//
// Generated from miaobb/v1/hybrid.proto.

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

@$core.Deprecated('Use hostPlatformDescriptor instead')
const HostPlatform$json = {
  '1': 'HostPlatform',
  '2': [
    {'1': 'HOST_PLATFORM_UNSPECIFIED', '2': 0},
    {'1': 'HOST_PLATFORM_BROWSER', '2': 1},
    {'1': 'HOST_PLATFORM_DESKTOP', '2': 2},
    {'1': 'HOST_PLATFORM_MOBILE', '2': 3},
  ],
};

/// Descriptor for `HostPlatform`. Decode as a `google.protobuf.EnumDescriptorProto`.
final $typed_data.Uint8List hostPlatformDescriptor = $convert.base64Decode(
    'CgxIb3N0UGxhdGZvcm0SHQoZSE9TVF9QTEFURk9STV9VTlNQRUNJRklFRBAAEhkKFUhPU1RfUE'
    'xBVEZPUk1fQlJPV1NFUhABEhkKFUhPU1RfUExBVEZPUk1fREVTS1RPUBACEhgKFEhPU1RfUExB'
    'VEZPUk1fTU9CSUxFEAM=');

@$core.Deprecated('Use authStatusDescriptor instead')
const AuthStatus$json = {
  '1': 'AuthStatus',
  '2': [
    {'1': 'AUTH_STATUS_UNSPECIFIED', '2': 0},
    {'1': 'AUTH_STATUS_ANONYMOUS', '2': 1},
    {'1': 'AUTH_STATUS_WAITING', '2': 2},
    {'1': 'AUTH_STATUS_AUTHENTICATED', '2': 3},
    {'1': 'AUTH_STATUS_EXPIRED', '2': 4},
  ],
};

/// Descriptor for `AuthStatus`. Decode as a `google.protobuf.EnumDescriptorProto`.
final $typed_data.Uint8List authStatusDescriptor = $convert.base64Decode(
    'CgpBdXRoU3RhdHVzEhsKF0FVVEhfU1RBVFVTX1VOU1BFQ0lGSUVEEAASGQoVQVVUSF9TVEFUVV'
    'NfQU5PTllNT1VTEAESFwoTQVVUSF9TVEFUVVNfV0FJVElORxACEh0KGUFVVEhfU1RBVFVTX0FV'
    'VEhFTlRJQ0FURUQQAxIXChNBVVRIX1NUQVRVU19FWFBJUkVEEAQ=');

@$core.Deprecated('Use jobStatusDescriptor instead')
const JobStatus$json = {
  '1': 'JobStatus',
  '2': [
    {'1': 'JOB_STATUS_UNSPECIFIED', '2': 0},
    {'1': 'JOB_STATUS_QUEUED', '2': 1},
    {'1': 'JOB_STATUS_RUNNING', '2': 2},
    {'1': 'JOB_STATUS_COMPLETED', '2': 3},
    {'1': 'JOB_STATUS_CANCELLED', '2': 4},
    {'1': 'JOB_STATUS_FAILED', '2': 5},
  ],
};

/// Descriptor for `JobStatus`. Decode as a `google.protobuf.EnumDescriptorProto`.
final $typed_data.Uint8List jobStatusDescriptor = $convert.base64Decode(
    'CglKb2JTdGF0dXMSGgoWSk9CX1NUQVRVU19VTlNQRUNJRklFRBAAEhUKEUpPQl9TVEFUVVNfUV'
    'VFVUVEEAESFgoSSk9CX1NUQVRVU19SVU5OSU5HEAISGAoUSk9CX1NUQVRVU19DT01QTEVURUQQ'
    'AxIYChRKT0JfU1RBVFVTX0NBTkNFTExFRBAEEhUKEUpPQl9TVEFUVVNfRkFJTEVEEAU=');

@$core.Deprecated('Use audioModeDescriptor instead')
const AudioMode$json = {
  '1': 'AudioMode',
  '2': [
    {'1': 'AUDIO_MODE_UNSPECIFIED', '2': 0},
    {'1': 'AUDIO_MODE_ORIGINAL', '2': 1},
    {'1': 'AUDIO_MODE_INSTRUMENTAL', '2': 2},
    {'1': 'AUDIO_MODE_VOCAL', '2': 3},
  ],
};

/// Descriptor for `AudioMode`. Decode as a `google.protobuf.EnumDescriptorProto`.
final $typed_data.Uint8List audioModeDescriptor = $convert.base64Decode(
    'CglBdWRpb01vZGUSGgoWQVVESU9fTU9ERV9VTlNQRUNJRklFRBAAEhcKE0FVRElPX01PREVfT1'
    'JJR0lOQUwQARIbChdBVURJT19NT0RFX0lOU1RSVU1FTlRBTBACEhQKEEFVRElPX01PREVfVk9D'
    'QUwQAw==');

@$core.Deprecated('Use userDtoDescriptor instead')
const UserDto$json = {
  '1': 'UserDto',
  '2': [
    {'1': 'id', '3': 1, '4': 1, '5': 9, '10': 'id'},
    {'1': 'name', '3': 2, '4': 1, '5': 9, '10': 'name'},
    {
      '1': 'avatar_resource_id',
      '3': 3,
      '4': 1,
      '5': 9,
      '10': 'avatarResourceId'
    },
  ],
};

/// Descriptor for `UserDto`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List userDtoDescriptor = $convert.base64Decode(
    'CgdVc2VyRHRvEg4KAmlkGAEgASgJUgJpZBISCgRuYW1lGAIgASgJUgRuYW1lEiwKEmF2YXRhcl'
    '9yZXNvdXJjZV9pZBgDIAEoCVIQYXZhdGFyUmVzb3VyY2VJZA==');

@$core.Deprecated('Use authSnapshotDtoDescriptor instead')
const AuthSnapshotDto$json = {
  '1': 'AuthSnapshotDto',
  '2': [
    {'1': 'status', '3': 1, '4': 1, '5': 9, '10': 'status'},
    {
      '1': 'user',
      '3': 2,
      '4': 1,
      '5': 11,
      '6': '.miaobb.v1.UserDto',
      '9': 0,
      '10': 'user',
      '17': true
    },
  ],
  '8': [
    {'1': '_user'},
  ],
};

/// Descriptor for `AuthSnapshotDto`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List authSnapshotDtoDescriptor = $convert.base64Decode(
    'Cg9BdXRoU25hcHNob3REdG8SFgoGc3RhdHVzGAEgASgJUgZzdGF0dXMSKwoEdXNlchgCIAEoCz'
    'ISLm1pYW9iYi52MS5Vc2VyRHRvSABSBHVzZXKIAQFCBwoFX3VzZXI=');

@$core.Deprecated('Use videoSummaryDtoDescriptor instead')
const VideoSummaryDto$json = {
  '1': 'VideoSummaryDto',
  '2': [
    {'1': 'id', '3': 1, '4': 1, '5': 9, '10': 'id'},
    {'1': 'bvid', '3': 2, '4': 1, '5': 9, '10': 'bvid'},
    {'1': 'title', '3': 3, '4': 1, '5': 9, '10': 'title'},
    {'1': 'creator', '3': 4, '4': 1, '5': 9, '10': 'creator'},
    {'1': 'duration_ms', '3': 5, '4': 1, '5': 4, '10': 'durationMs'},
    {'1': 'play_count', '3': 6, '4': 1, '5': 4, '10': 'playCount'},
    {'1': 'cover_resource_id', '3': 7, '4': 1, '5': 9, '10': 'coverResourceId'},
    {'1': 'tone', '3': 8, '4': 1, '5': 9, '10': 'tone'},
  ],
};

/// Descriptor for `VideoSummaryDto`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List videoSummaryDtoDescriptor = $convert.base64Decode(
    'Cg9WaWRlb1N1bW1hcnlEdG8SDgoCaWQYASABKAlSAmlkEhIKBGJ2aWQYAiABKAlSBGJ2aWQSFA'
    'oFdGl0bGUYAyABKAlSBXRpdGxlEhgKB2NyZWF0b3IYBCABKAlSB2NyZWF0b3ISHwoLZHVyYXRp'
    'b25fbXMYBSABKARSCmR1cmF0aW9uTXMSHQoKcGxheV9jb3VudBgGIAEoBFIJcGxheUNvdW50Ei'
    'oKEWNvdmVyX3Jlc291cmNlX2lkGAcgASgJUg9jb3ZlclJlc291cmNlSWQSEgoEdG9uZRgIIAEo'
    'CVIEdG9uZQ==');

@$core.Deprecated('Use videoPartDtoDescriptor instead')
const VideoPartDto$json = {
  '1': 'VideoPartDto',
  '2': [
    {'1': 'id', '3': 1, '4': 1, '5': 9, '10': 'id'},
    {'1': 'title', '3': 2, '4': 1, '5': 9, '10': 'title'},
    {'1': 'duration_ms', '3': 3, '4': 1, '5': 4, '10': 'durationMs'},
  ],
};

/// Descriptor for `VideoPartDto`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List videoPartDtoDescriptor = $convert.base64Decode(
    'CgxWaWRlb1BhcnREdG8SDgoCaWQYASABKAlSAmlkEhQKBXRpdGxlGAIgASgJUgV0aXRsZRIfCg'
    'tkdXJhdGlvbl9tcxgDIAEoBFIKZHVyYXRpb25Ncw==');

@$core.Deprecated('Use videoDetailDtoDescriptor instead')
const VideoDetailDto$json = {
  '1': 'VideoDetailDto',
  '2': [
    {'1': 'id', '3': 1, '4': 1, '5': 9, '10': 'id'},
    {'1': 'bvid', '3': 2, '4': 1, '5': 9, '10': 'bvid'},
    {'1': 'title', '3': 3, '4': 1, '5': 9, '10': 'title'},
    {'1': 'creator', '3': 4, '4': 1, '5': 9, '10': 'creator'},
    {'1': 'duration_ms', '3': 5, '4': 1, '5': 4, '10': 'durationMs'},
    {'1': 'play_count', '3': 6, '4': 1, '5': 4, '10': 'playCount'},
    {'1': 'cover_resource_id', '3': 7, '4': 1, '5': 9, '10': 'coverResourceId'},
    {'1': 'tone', '3': 8, '4': 1, '5': 9, '10': 'tone'},
    {'1': 'description', '3': 9, '4': 1, '5': 9, '10': 'description'},
    {
      '1': 'parts',
      '3': 10,
      '4': 3,
      '5': 11,
      '6': '.miaobb.v1.VideoPartDto',
      '10': 'parts'
    },
  ],
};

/// Descriptor for `VideoDetailDto`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List videoDetailDtoDescriptor = $convert.base64Decode(
    'Cg5WaWRlb0RldGFpbER0bxIOCgJpZBgBIAEoCVICaWQSEgoEYnZpZBgCIAEoCVIEYnZpZBIUCg'
    'V0aXRsZRgDIAEoCVIFdGl0bGUSGAoHY3JlYXRvchgEIAEoCVIHY3JlYXRvchIfCgtkdXJhdGlv'
    'bl9tcxgFIAEoBFIKZHVyYXRpb25NcxIdCgpwbGF5X2NvdW50GAYgASgEUglwbGF5Q291bnQSKg'
    'oRY292ZXJfcmVzb3VyY2VfaWQYByABKAlSD2NvdmVyUmVzb3VyY2VJZBISCgR0b25lGAggASgJ'
    'UgR0b25lEiAKC2Rlc2NyaXB0aW9uGAkgASgJUgtkZXNjcmlwdGlvbhItCgVwYXJ0cxgKIAMoCz'
    'IXLm1pYW9iYi52MS5WaWRlb1BhcnREdG9SBXBhcnRz');

@$core.Deprecated('Use searchPageDtoDescriptor instead')
const SearchPageDto$json = {
  '1': 'SearchPageDto',
  '2': [
    {
      '1': 'items',
      '3': 1,
      '4': 3,
      '5': 11,
      '6': '.miaobb.v1.VideoSummaryDto',
      '10': 'items'
    },
    {'1': 'next_cursor', '3': 2, '4': 1, '5': 9, '10': 'nextCursor'},
    {'1': 'total', '3': 3, '4': 1, '5': 4, '10': 'total'},
  ],
};

/// Descriptor for `SearchPageDto`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List searchPageDtoDescriptor = $convert.base64Decode(
    'Cg1TZWFyY2hQYWdlRHRvEjAKBWl0ZW1zGAEgAygLMhoubWlhb2JiLnYxLlZpZGVvU3VtbWFyeU'
    'R0b1IFaXRlbXMSHwoLbmV4dF9jdXJzb3IYAiABKAlSCm5leHRDdXJzb3ISFAoFdG90YWwYAyAB'
    'KARSBXRvdGFs');

@$core.Deprecated('Use favoriteNodeDtoDescriptor instead')
const FavoriteNodeDto$json = {
  '1': 'FavoriteNodeDto',
  '2': [
    {'1': 'id', '3': 1, '4': 1, '5': 9, '10': 'id'},
    {'1': 'name', '3': 2, '4': 1, '5': 9, '10': 'name'},
    {
      '1': 'children',
      '3': 3,
      '4': 3,
      '5': 11,
      '6': '.miaobb.v1.FavoriteNodeDto',
      '10': 'children'
    },
    {'1': 'video_ids', '3': 4, '4': 3, '5': 9, '10': 'videoIds'},
  ],
};

/// Descriptor for `FavoriteNodeDto`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List favoriteNodeDtoDescriptor = $convert.base64Decode(
    'Cg9GYXZvcml0ZU5vZGVEdG8SDgoCaWQYASABKAlSAmlkEhIKBG5hbWUYAiABKAlSBG5hbWUSNg'
    'oIY2hpbGRyZW4YAyADKAsyGi5taWFvYmIudjEuRmF2b3JpdGVOb2RlRHRvUghjaGlsZHJlbhIb'
    'Cgl2aWRlb19pZHMYBCADKAlSCHZpZGVvSWRz');

@$core.Deprecated('Use favoriteVideoDtoDescriptor instead')
const FavoriteVideoDto$json = {
  '1': 'FavoriteVideoDto',
  '2': [
    {'1': 'id', '3': 1, '4': 1, '5': 9, '10': 'id'},
    {'1': 'bvid', '3': 2, '4': 1, '5': 9, '10': 'bvid'},
    {'1': 'title', '3': 3, '4': 1, '5': 9, '10': 'title'},
    {'1': 'creator', '3': 4, '4': 1, '5': 9, '10': 'creator'},
    {'1': 'duration_ms', '3': 5, '4': 1, '5': 4, '10': 'durationMs'},
    {'1': 'cover_resource_id', '3': 6, '4': 1, '5': 9, '10': 'coverResourceId'},
  ],
};

/// Descriptor for `FavoriteVideoDto`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List favoriteVideoDtoDescriptor = $convert.base64Decode(
    'ChBGYXZvcml0ZVZpZGVvRHRvEg4KAmlkGAEgASgJUgJpZBISCgRidmlkGAIgASgJUgRidmlkEh'
    'QKBXRpdGxlGAMgASgJUgV0aXRsZRIYCgdjcmVhdG9yGAQgASgJUgdjcmVhdG9yEh8KC2R1cmF0'
    'aW9uX21zGAUgASgEUgpkdXJhdGlvbk1zEioKEWNvdmVyX3Jlc291cmNlX2lkGAYgASgJUg9jb3'
    'ZlclJlc291cmNlSWQ=');

@$core.Deprecated('Use modelDtoDescriptor instead')
const ModelDto$json = {
  '1': 'ModelDto',
  '2': [
    {'1': 'id', '3': 1, '4': 1, '5': 9, '10': 'id'},
    {'1': 'name', '3': 2, '4': 1, '5': 9, '10': 'name'},
    {'1': 'version', '3': 3, '4': 1, '5': 9, '10': 'version'},
    {'1': 'size_bytes', '3': 4, '4': 1, '5': 4, '10': 'sizeBytes'},
    {'1': 'status', '3': 5, '4': 1, '5': 9, '10': 'status'},
    {
      '1': 'progress_permille',
      '3': 6,
      '4': 1,
      '5': 13,
      '10': 'progressPermille'
    },
    {'1': 'active', '3': 7, '4': 1, '5': 8, '10': 'active'},
  ],
};

/// Descriptor for `ModelDto`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List modelDtoDescriptor = $convert.base64Decode(
    'CghNb2RlbER0bxIOCgJpZBgBIAEoCVICaWQSEgoEbmFtZRgCIAEoCVIEbmFtZRIYCgd2ZXJzaW'
    '9uGAMgASgJUgd2ZXJzaW9uEh0KCnNpemVfYnl0ZXMYBCABKARSCXNpemVCeXRlcxIWCgZzdGF0'
    'dXMYBSABKAlSBnN0YXR1cxIrChFwcm9ncmVzc19wZXJtaWxsZRgGIAEoDVIQcHJvZ3Jlc3NQZX'
    'JtaWxsZRIWCgZhY3RpdmUYByABKAhSBmFjdGl2ZQ==');

@$core.Deprecated('Use settingsDtoDescriptor instead')
const SettingsDto$json = {
  '1': 'SettingsDto',
  '2': [
    {'1': 'wifi_only', '3': 1, '4': 1, '5': 8, '10': 'wifiOnly'},
    {'1': 'resume_playback', '3': 2, '4': 1, '5': 8, '10': 'resumePlayback'},
    {'1': 'auto_profile', '3': 3, '4': 1, '5': 8, '10': 'autoProfile'},
    {'1': 'follow_system', '3': 4, '4': 1, '5': 8, '10': 'followSystem'},
  ],
};

/// Descriptor for `SettingsDto`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List settingsDtoDescriptor = $convert.base64Decode(
    'CgtTZXR0aW5nc0R0bxIbCgl3aWZpX29ubHkYASABKAhSCHdpZmlPbmx5EicKD3Jlc3VtZV9wbG'
    'F5YmFjaxgCIAEoCFIOcmVzdW1lUGxheWJhY2sSIQoMYXV0b19wcm9maWxlGAMgASgIUgthdXRv'
    'UHJvZmlsZRIjCg1mb2xsb3dfc3lzdGVtGAQgASgIUgxmb2xsb3dTeXN0ZW0=');

@$core.Deprecated('Use settingsPatchDtoDescriptor instead')
const SettingsPatchDto$json = {
  '1': 'SettingsPatchDto',
  '2': [
    {
      '1': 'wifi_only',
      '3': 1,
      '4': 1,
      '5': 8,
      '9': 0,
      '10': 'wifiOnly',
      '17': true
    },
    {
      '1': 'resume_playback',
      '3': 2,
      '4': 1,
      '5': 8,
      '9': 1,
      '10': 'resumePlayback',
      '17': true
    },
    {
      '1': 'auto_profile',
      '3': 3,
      '4': 1,
      '5': 8,
      '9': 2,
      '10': 'autoProfile',
      '17': true
    },
    {
      '1': 'follow_system',
      '3': 4,
      '4': 1,
      '5': 8,
      '9': 3,
      '10': 'followSystem',
      '17': true
    },
  ],
  '8': [
    {'1': '_wifi_only'},
    {'1': '_resume_playback'},
    {'1': '_auto_profile'},
    {'1': '_follow_system'},
  ],
};

/// Descriptor for `SettingsPatchDto`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List settingsPatchDtoDescriptor = $convert.base64Decode(
    'ChBTZXR0aW5nc1BhdGNoRHRvEiAKCXdpZmlfb25seRgBIAEoCEgAUgh3aWZpT25seYgBARIsCg'
    '9yZXN1bWVfcGxheWJhY2sYAiABKAhIAVIOcmVzdW1lUGxheWJhY2uIAQESJgoMYXV0b19wcm9m'
    'aWxlGAMgASgISAJSC2F1dG9Qcm9maWxliAEBEigKDWZvbGxvd19zeXN0ZW0YBCABKAhIA1IMZm'
    '9sbG93U3lzdGVtiAEBQgwKCl93aWZpX29ubHlCEgoQX3Jlc3VtZV9wbGF5YmFja0IPCg1fYXV0'
    'b19wcm9maWxlQhAKDl9mb2xsb3dfc3lzdGVt');

@$core.Deprecated('Use taskDtoDescriptor instead')
const TaskDto$json = {
  '1': 'TaskDto',
  '2': [
    {'1': 'id', '3': 1, '4': 1, '5': 9, '10': 'id'},
    {'1': 'kind', '3': 2, '4': 1, '5': 9, '10': 'kind'},
    {'1': 'status', '3': 3, '4': 1, '5': 9, '10': 'status'},
    {
      '1': 'progress_permille',
      '3': 4,
      '4': 1,
      '5': 13,
      '10': 'progressPermille'
    },
    {'1': 'phase', '3': 5, '4': 1, '5': 9, '10': 'phase'},
    {'1': 'playable', '3': 6, '4': 1, '5': 8, '10': 'playable'},
    {
      '1': 'error_code',
      '3': 7,
      '4': 1,
      '5': 9,
      '9': 0,
      '10': 'errorCode',
      '17': true
    },
  ],
  '8': [
    {'1': '_error_code'},
  ],
};

/// Descriptor for `TaskDto`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List taskDtoDescriptor = $convert.base64Decode(
    'CgdUYXNrRHRvEg4KAmlkGAEgASgJUgJpZBISCgRraW5kGAIgASgJUgRraW5kEhYKBnN0YXR1cx'
    'gDIAEoCVIGc3RhdHVzEisKEXByb2dyZXNzX3Blcm1pbGxlGAQgASgNUhBwcm9ncmVzc1Blcm1p'
    'bGxlEhQKBXBoYXNlGAUgASgJUgVwaGFzZRIaCghwbGF5YWJsZRgGIAEoCFIIcGxheWFibGUSIg'
    'oKZXJyb3JfY29kZRgHIAEoCUgAUgllcnJvckNvZGWIAQFCDQoLX2Vycm9yX2NvZGU=');

@$core.Deprecated('Use storageUsageDtoDescriptor instead')
const StorageUsageDto$json = {
  '1': 'StorageUsageDto',
  '2': [
    {'1': 'media_cache_bytes', '3': 1, '4': 1, '5': 4, '10': 'mediaCacheBytes'},
    {'1': 'separation_bytes', '3': 2, '4': 1, '5': 4, '10': 'separationBytes'},
    {'1': 'model_bytes', '3': 3, '4': 1, '5': 4, '10': 'modelBytes'},
    {'1': 'total_bytes', '3': 4, '4': 1, '5': 4, '10': 'totalBytes'},
  ],
};

/// Descriptor for `StorageUsageDto`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List storageUsageDtoDescriptor = $convert.base64Decode(
    'Cg9TdG9yYWdlVXNhZ2VEdG8SKgoRbWVkaWFfY2FjaGVfYnl0ZXMYASABKARSD21lZGlhQ2FjaG'
    'VCeXRlcxIpChBzZXBhcmF0aW9uX2J5dGVzGAIgASgEUg9zZXBhcmF0aW9uQnl0ZXMSHwoLbW9k'
    'ZWxfYnl0ZXMYAyABKARSCm1vZGVsQnl0ZXMSHwoLdG90YWxfYnl0ZXMYBCABKARSCnRvdGFsQn'
    'l0ZXM=');

@$core.Deprecated('Use inferenceRuntimeDtoDescriptor instead')
const InferenceRuntimeDto$json = {
  '1': 'InferenceRuntimeDto',
  '2': [
    {'1': 'device_kind', '3': 1, '4': 1, '5': 9, '10': 'deviceKind'},
    {'1': 'provider', '3': 2, '4': 1, '5': 9, '10': 'provider'},
    {'1': 'accelerated', '3': 3, '4': 1, '5': 8, '10': 'accelerated'},
    {
      '1': 'fallback_reason',
      '3': 4,
      '4': 1,
      '5': 9,
      '9': 0,
      '10': 'fallbackReason',
      '17': true
    },
  ],
  '8': [
    {'1': '_fallback_reason'},
  ],
};

/// Descriptor for `InferenceRuntimeDto`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List inferenceRuntimeDtoDescriptor = $convert.base64Decode(
    'ChNJbmZlcmVuY2VSdW50aW1lRHRvEh8KC2RldmljZV9raW5kGAEgASgJUgpkZXZpY2VLaW5kEh'
    'oKCHByb3ZpZGVyGAIgASgJUghwcm92aWRlchIgCgthY2NlbGVyYXRlZBgDIAEoCFILYWNjZWxl'
    'cmF0ZWQSLAoPZmFsbGJhY2tfcmVhc29uGAQgASgJSABSDmZhbGxiYWNrUmVhc29uiAEBQhIKEF'
    '9mYWxsYmFja19yZWFzb24=');

@$core.Deprecated('Use playerSessionDtoDescriptor instead')
const PlayerSessionDto$json = {
  '1': 'PlayerSessionDto',
  '2': [
    {'1': 'id', '3': 1, '4': 1, '5': 9, '10': 'id'},
    {'1': 'video_id', '3': 2, '4': 1, '5': 9, '10': 'videoId'},
    {'1': 'part_id', '3': 3, '4': 1, '5': 9, '10': 'partId'},
    {'1': 'title', '3': 4, '4': 1, '5': 9, '10': 'title'},
    {'1': 'creator', '3': 5, '4': 1, '5': 9, '10': 'creator'},
    {'1': 'duration_ms', '3': 6, '4': 1, '5': 4, '10': 'durationMs'},
    {'1': 'position_ms', '3': 7, '4': 1, '5': 4, '10': 'positionMs'},
    {'1': 'playing', '3': 8, '4': 1, '5': 8, '10': 'playing'},
    {'1': 'quality', '3': 9, '4': 1, '5': 13, '10': 'quality'},
    {'1': 'audio_mode', '3': 10, '4': 1, '5': 9, '10': 'audioMode'},
    {'1': 'media_url', '3': 11, '4': 1, '5': 9, '10': 'mediaUrl'},
    {'1': 'video_url', '3': 12, '4': 1, '5': 9, '10': 'videoUrl'},
    {'1': 'audio_url', '3': 13, '4': 1, '5': 9, '10': 'audioUrl'},
  ],
};

/// Descriptor for `PlayerSessionDto`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List playerSessionDtoDescriptor = $convert.base64Decode(
    'ChBQbGF5ZXJTZXNzaW9uRHRvEg4KAmlkGAEgASgJUgJpZBIZCgh2aWRlb19pZBgCIAEoCVIHdm'
    'lkZW9JZBIXCgdwYXJ0X2lkGAMgASgJUgZwYXJ0SWQSFAoFdGl0bGUYBCABKAlSBXRpdGxlEhgK'
    'B2NyZWF0b3IYBSABKAlSB2NyZWF0b3ISHwoLZHVyYXRpb25fbXMYBiABKARSCmR1cmF0aW9uTX'
    'MSHwoLcG9zaXRpb25fbXMYByABKARSCnBvc2l0aW9uTXMSGAoHcGxheWluZxgIIAEoCFIHcGxh'
    'eWluZxIYCgdxdWFsaXR5GAkgASgNUgdxdWFsaXR5Eh0KCmF1ZGlvX21vZGUYCiABKAlSCWF1ZG'
    'lvTW9kZRIbCgltZWRpYV91cmwYCyABKAlSCG1lZGlhVXJsEhsKCXZpZGVvX3VybBgMIAEoCVII'
    'dmlkZW9VcmwSGwoJYXVkaW9fdXJsGA0gASgJUghhdWRpb1VybA==');

@$core.Deprecated('Use bootstrapSnapshotDtoDescriptor instead')
const BootstrapSnapshotDto$json = {
  '1': 'BootstrapSnapshotDto',
  '2': [
    {'1': 'platform', '3': 1, '4': 1, '5': 9, '10': 'platform'},
    {
      '1': 'auth',
      '3': 2,
      '4': 1,
      '5': 11,
      '6': '.miaobb.v1.AuthSnapshotDto',
      '10': 'auth'
    },
    {
      '1': 'favorites',
      '3': 3,
      '4': 1,
      '5': 11,
      '6': '.miaobb.v1.FavoriteNodeDto',
      '10': 'favorites'
    },
    {
      '1': 'models',
      '3': 4,
      '4': 3,
      '5': 11,
      '6': '.miaobb.v1.ModelDto',
      '10': 'models'
    },
    {
      '1': 'settings',
      '3': 5,
      '4': 1,
      '5': 11,
      '6': '.miaobb.v1.SettingsDto',
      '10': 'settings'
    },
    {
      '1': 'tasks',
      '3': 6,
      '4': 3,
      '5': 11,
      '6': '.miaobb.v1.TaskDto',
      '10': 'tasks'
    },
    {
      '1': 'player',
      '3': 7,
      '4': 1,
      '5': 11,
      '6': '.miaobb.v1.PlayerSessionDto',
      '9': 0,
      '10': 'player',
      '17': true
    },
    {'1': 'revision', '3': 8, '4': 1, '5': 9, '10': 'revision'},
    {
      '1': 'storage',
      '3': 9,
      '4': 1,
      '5': 11,
      '6': '.miaobb.v1.StorageUsageDto',
      '10': 'storage'
    },
    {
      '1': 'favorite_videos',
      '3': 10,
      '4': 3,
      '5': 11,
      '6': '.miaobb.v1.FavoriteVideoDto',
      '10': 'favoriteVideos'
    },
    {
      '1': 'inference_runtime',
      '3': 11,
      '4': 1,
      '5': 11,
      '6': '.miaobb.v1.InferenceRuntimeDto',
      '10': 'inferenceRuntime'
    },
  ],
  '8': [
    {'1': '_player'},
  ],
};

/// Descriptor for `BootstrapSnapshotDto`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List bootstrapSnapshotDtoDescriptor = $convert.base64Decode(
    'ChRCb290c3RyYXBTbmFwc2hvdER0bxIaCghwbGF0Zm9ybRgBIAEoCVIIcGxhdGZvcm0SLgoEYX'
    'V0aBgCIAEoCzIaLm1pYW9iYi52MS5BdXRoU25hcHNob3REdG9SBGF1dGgSOAoJZmF2b3JpdGVz'
    'GAMgASgLMhoubWlhb2JiLnYxLkZhdm9yaXRlTm9kZUR0b1IJZmF2b3JpdGVzEisKBm1vZGVscx'
    'gEIAMoCzITLm1pYW9iYi52MS5Nb2RlbER0b1IGbW9kZWxzEjIKCHNldHRpbmdzGAUgASgLMhYu'
    'bWlhb2JiLnYxLlNldHRpbmdzRHRvUghzZXR0aW5ncxIoCgV0YXNrcxgGIAMoCzISLm1pYW9iYi'
    '52MS5UYXNrRHRvUgV0YXNrcxI4CgZwbGF5ZXIYByABKAsyGy5taWFvYmIudjEuUGxheWVyU2Vz'
    'c2lvbkR0b0gAUgZwbGF5ZXKIAQESGgoIcmV2aXNpb24YCCABKAlSCHJldmlzaW9uEjQKB3N0b3'
    'JhZ2UYCSABKAsyGi5taWFvYmIudjEuU3RvcmFnZVVzYWdlRHRvUgdzdG9yYWdlEkQKD2Zhdm9y'
    'aXRlX3ZpZGVvcxgKIAMoCzIbLm1pYW9iYi52MS5GYXZvcml0ZVZpZGVvRHRvUg5mYXZvcml0ZV'
    'ZpZGVvcxJLChFpbmZlcmVuY2VfcnVudGltZRgLIAEoCzIeLm1pYW9iYi52MS5JbmZlcmVuY2VS'
    'dW50aW1lRHRvUhBpbmZlcmVuY2VSdW50aW1lQgkKB19wbGF5ZXI=');

@$core.Deprecated('Use hybridErrorDtoDescriptor instead')
const HybridErrorDto$json = {
  '1': 'HybridErrorDto',
  '2': [
    {'1': 'code', '3': 1, '4': 1, '5': 9, '10': 'code'},
    {'1': 'category', '3': 2, '4': 1, '5': 9, '10': 'category'},
    {'1': 'retryable', '3': 3, '4': 1, '5': 8, '10': 'retryable'},
    {
      '1': 'user_action',
      '3': 4,
      '4': 1,
      '5': 9,
      '9': 0,
      '10': 'userAction',
      '17': true
    },
    {'1': 'trace_id', '3': 5, '4': 1, '5': 9, '10': 'traceId'},
  ],
  '8': [
    {'1': '_user_action'},
  ],
};

/// Descriptor for `HybridErrorDto`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List hybridErrorDtoDescriptor = $convert.base64Decode(
    'Cg5IeWJyaWRFcnJvckR0bxISCgRjb2RlGAEgASgJUgRjb2RlEhoKCGNhdGVnb3J5GAIgASgJUg'
    'hjYXRlZ29yeRIcCglyZXRyeWFibGUYAyABKAhSCXJldHJ5YWJsZRIkCgt1c2VyX2FjdGlvbhgE'
    'IAEoCUgAUgp1c2VyQWN0aW9uiAEBEhkKCHRyYWNlX2lkGAUgASgJUgd0cmFjZUlkQg4KDF91c2'
    'VyX2FjdGlvbg==');

@$core.Deprecated('Use hybridEventDtoDescriptor instead')
const HybridEventDto$json = {
  '1': 'HybridEventDto',
  '2': [
    {'1': 'event_id', '3': 1, '4': 1, '5': 9, '10': 'eventId'},
    {'1': 'sequence', '3': 2, '4': 1, '5': 9, '10': 'sequence'},
    {'1': 'topic', '3': 3, '4': 1, '5': 9, '10': 'topic'},
    {'1': 'payload_json', '3': 4, '4': 1, '5': 9, '10': 'payloadJson'},
  ],
};

/// Descriptor for `HybridEventDto`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List hybridEventDtoDescriptor = $convert.base64Decode(
    'Cg5IeWJyaWRFdmVudER0bxIZCghldmVudF9pZBgBIAEoCVIHZXZlbnRJZBIaCghzZXF1ZW5jZR'
    'gCIAEoCVIIc2VxdWVuY2USFAoFdG9waWMYAyABKAlSBXRvcGljEiEKDHBheWxvYWRfanNvbhgE'
    'IAEoCVILcGF5bG9hZEpzb24=');

@$core.Deprecated('Use emptyRequestDescriptor instead')
const EmptyRequest$json = {
  '1': 'EmptyRequest',
};

/// Descriptor for `EmptyRequest`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List emptyRequestDescriptor =
    $convert.base64Decode('CgxFbXB0eVJlcXVlc3Q=');

@$core.Deprecated('Use revisionResponseDescriptor instead')
const RevisionResponse$json = {
  '1': 'RevisionResponse',
  '2': [
    {'1': 'revision', '3': 1, '4': 1, '5': 9, '10': 'revision'},
  ],
};

/// Descriptor for `RevisionResponse`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List revisionResponseDescriptor = $convert.base64Decode(
    'ChBSZXZpc2lvblJlc3BvbnNlEhoKCHJldmlzaW9uGAEgASgJUghyZXZpc2lvbg==');

@$core.Deprecated('Use booleanResponseDescriptor instead')
const BooleanResponse$json = {
  '1': 'BooleanResponse',
  '2': [
    {'1': 'value', '3': 1, '4': 1, '5': 8, '10': 'value'},
  ],
};

/// Descriptor for `BooleanResponse`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List booleanResponseDescriptor = $convert
    .base64Decode('Cg9Cb29sZWFuUmVzcG9uc2USFAoFdmFsdWUYASABKAhSBXZhbHVl');

@$core.Deprecated('Use taskStartedResponseDescriptor instead')
const TaskStartedResponse$json = {
  '1': 'TaskStartedResponse',
  '2': [
    {'1': 'task_id', '3': 1, '4': 1, '5': 9, '10': 'taskId'},
  ],
};

/// Descriptor for `TaskStartedResponse`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List taskStartedResponseDescriptor =
    $convert.base64Decode(
        'ChNUYXNrU3RhcnRlZFJlc3BvbnNlEhcKB3Rhc2tfaWQYASABKAlSBnRhc2tJZA==');

@$core.Deprecated('Use handshakeRequestDescriptor instead')
const HandshakeRequest$json = {
  '1': 'HandshakeRequest',
  '2': [
    {'1': 'web_build_version', '3': 1, '4': 1, '5': 9, '10': 'webBuildVersion'},
    {
      '1': 'protocol_min_version',
      '3': 2,
      '4': 1,
      '5': 13,
      '10': 'protocolMinVersion'
    },
    {
      '1': 'protocol_max_version',
      '3': 3,
      '4': 1,
      '5': 13,
      '10': 'protocolMaxVersion'
    },
  ],
};

/// Descriptor for `HandshakeRequest`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List handshakeRequestDescriptor = $convert.base64Decode(
    'ChBIYW5kc2hha2VSZXF1ZXN0EioKEXdlYl9idWlsZF92ZXJzaW9uGAEgASgJUg93ZWJCdWlsZF'
    'ZlcnNpb24SMAoUcHJvdG9jb2xfbWluX3ZlcnNpb24YAiABKA1SEnByb3RvY29sTWluVmVyc2lv'
    'bhIwChRwcm90b2NvbF9tYXhfdmVyc2lvbhgDIAEoDVIScHJvdG9jb2xNYXhWZXJzaW9u');

@$core.Deprecated('Use handshakeResponseDescriptor instead')
const HandshakeResponse$json = {
  '1': 'HandshakeResponse',
  '2': [
    {
      '1': 'selected_protocol_version',
      '3': 1,
      '4': 1,
      '5': 13,
      '10': 'selectedProtocolVersion'
    },
    {'1': 'platform', '3': 2, '4': 1, '5': 9, '10': 'platform'},
    {'1': 'capabilities', '3': 3, '4': 3, '5': 9, '10': 'capabilities'},
  ],
};

/// Descriptor for `HandshakeResponse`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List handshakeResponseDescriptor = $convert.base64Decode(
    'ChFIYW5kc2hha2VSZXNwb25zZRI6ChlzZWxlY3RlZF9wcm90b2NvbF92ZXJzaW9uGAEgASgNUh'
    'dzZWxlY3RlZFByb3RvY29sVmVyc2lvbhIaCghwbGF0Zm9ybRgCIAEoCVIIcGxhdGZvcm0SIgoM'
    'Y2FwYWJpbGl0aWVzGAMgAygJUgxjYXBhYmlsaXRpZXM=');

@$core.Deprecated('Use qrLoginResponseDescriptor instead')
const QrLoginResponse$json = {
  '1': 'QrLoginResponse',
  '2': [
    {'1': 'qr_resource_id', '3': 1, '4': 1, '5': 9, '10': 'qrResourceId'},
    {'1': 'expires_at_ms', '3': 2, '4': 1, '5': 4, '10': 'expiresAtMs'},
  ],
};

/// Descriptor for `QrLoginResponse`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List qrLoginResponseDescriptor = $convert.base64Decode(
    'Cg9RckxvZ2luUmVzcG9uc2USJAoOcXJfcmVzb3VyY2VfaWQYASABKAlSDHFyUmVzb3VyY2VJZB'
    'IiCg1leHBpcmVzX2F0X21zGAIgASgEUgtleHBpcmVzQXRNcw==');

@$core.Deprecated('Use searchVideosRequestDescriptor instead')
const SearchVideosRequest$json = {
  '1': 'SearchVideosRequest',
  '2': [
    {'1': 'query', '3': 1, '4': 1, '5': 9, '10': 'query'},
    {'1': 'cursor', '3': 2, '4': 1, '5': 9, '10': 'cursor'},
  ],
};

/// Descriptor for `SearchVideosRequest`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List searchVideosRequestDescriptor = $convert.base64Decode(
    'ChNTZWFyY2hWaWRlb3NSZXF1ZXN0EhQKBXF1ZXJ5GAEgASgJUgVxdWVyeRIWCgZjdXJzb3IYAi'
    'ABKAlSBmN1cnNvcg==');

@$core.Deprecated('Use videoByIdRequestDescriptor instead')
const VideoByIdRequest$json = {
  '1': 'VideoByIdRequest',
  '2': [
    {'1': 'video_id', '3': 1, '4': 1, '5': 9, '10': 'videoId'},
  ],
};

/// Descriptor for `VideoByIdRequest`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List videoByIdRequestDescriptor = $convert.base64Decode(
    'ChBWaWRlb0J5SWRSZXF1ZXN0EhkKCHZpZGVvX2lkGAEgASgJUgd2aWRlb0lk');

@$core.Deprecated('Use createFolderRequestDescriptor instead')
const CreateFolderRequest$json = {
  '1': 'CreateFolderRequest',
  '2': [
    {'1': 'name', '3': 1, '4': 1, '5': 9, '10': 'name'},
    {'1': 'parent_id', '3': 2, '4': 1, '5': 9, '10': 'parentId'},
  ],
};

/// Descriptor for `CreateFolderRequest`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List createFolderRequestDescriptor = $convert.base64Decode(
    'ChNDcmVhdGVGb2xkZXJSZXF1ZXN0EhIKBG5hbWUYASABKAlSBG5hbWUSGwoJcGFyZW50X2lkGA'
    'IgASgJUghwYXJlbnRJZA==');

@$core.Deprecated('Use nodeIdRequestDescriptor instead')
const NodeIdRequest$json = {
  '1': 'NodeIdRequest',
  '2': [
    {'1': 'node_id', '3': 1, '4': 1, '5': 9, '10': 'nodeId'},
  ],
};

/// Descriptor for `NodeIdRequest`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List nodeIdRequestDescriptor = $convert
    .base64Decode('Cg1Ob2RlSWRSZXF1ZXN0EhcKB25vZGVfaWQYASABKAlSBm5vZGVJZA==');

@$core.Deprecated('Use folderVideoRequestDescriptor instead')
const FolderVideoRequest$json = {
  '1': 'FolderVideoRequest',
  '2': [
    {'1': 'folder_id', '3': 1, '4': 1, '5': 9, '10': 'folderId'},
    {'1': 'video_id', '3': 2, '4': 1, '5': 9, '10': 'videoId'},
  ],
};

/// Descriptor for `FolderVideoRequest`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List folderVideoRequestDescriptor = $convert.base64Decode(
    'ChJGb2xkZXJWaWRlb1JlcXVlc3QSGwoJZm9sZGVyX2lkGAEgASgJUghmb2xkZXJJZBIZCgh2aW'
    'Rlb19pZBgCIAEoCVIHdmlkZW9JZA==');

@$core.Deprecated('Use renameNodeRequestDescriptor instead')
const RenameNodeRequest$json = {
  '1': 'RenameNodeRequest',
  '2': [
    {'1': 'node_id', '3': 1, '4': 1, '5': 9, '10': 'nodeId'},
    {'1': 'name', '3': 2, '4': 1, '5': 9, '10': 'name'},
  ],
};

/// Descriptor for `RenameNodeRequest`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List renameNodeRequestDescriptor = $convert.base64Decode(
    'ChFSZW5hbWVOb2RlUmVxdWVzdBIXCgdub2RlX2lkGAEgASgJUgZub2RlSWQSEgoEbmFtZRgCIA'
    'EoCVIEbmFtZQ==');

@$core.Deprecated('Use createPlayerRequestDescriptor instead')
const CreatePlayerRequest$json = {
  '1': 'CreatePlayerRequest',
  '2': [
    {'1': 'video_id', '3': 1, '4': 1, '5': 9, '10': 'videoId'},
    {'1': 'part_id', '3': 2, '4': 1, '5': 9, '10': 'partId'},
  ],
};

/// Descriptor for `CreatePlayerRequest`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List createPlayerRequestDescriptor = $convert.base64Decode(
    'ChNDcmVhdGVQbGF5ZXJSZXF1ZXN0EhkKCHZpZGVvX2lkGAEgASgJUgd2aWRlb0lkEhcKB3Bhcn'
    'RfaWQYAiABKAlSBnBhcnRJZA==');

@$core.Deprecated('Use updatePlaybackRequestDescriptor instead')
const UpdatePlaybackRequest$json = {
  '1': 'UpdatePlaybackRequest',
  '2': [
    {'1': 'position_ms', '3': 1, '4': 1, '5': 4, '10': 'positionMs'},
    {'1': 'playing', '3': 2, '4': 1, '5': 8, '10': 'playing'},
  ],
};

/// Descriptor for `UpdatePlaybackRequest`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List updatePlaybackRequestDescriptor = $convert.base64Decode(
    'ChVVcGRhdGVQbGF5YmFja1JlcXVlc3QSHwoLcG9zaXRpb25fbXMYASABKARSCnBvc2l0aW9uTX'
    'MSGAoHcGxheWluZxgCIAEoCFIHcGxheWluZw==');

@$core.Deprecated('Use changeQualityRequestDescriptor instead')
const ChangeQualityRequest$json = {
  '1': 'ChangeQualityRequest',
  '2': [
    {'1': 'quality', '3': 1, '4': 1, '5': 13, '10': 'quality'},
  ],
};

/// Descriptor for `ChangeQualityRequest`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List changeQualityRequestDescriptor =
    $convert.base64Decode(
        'ChRDaGFuZ2VRdWFsaXR5UmVxdWVzdBIYCgdxdWFsaXR5GAEgASgNUgdxdWFsaXR5');

@$core.Deprecated('Use setAudioModeRequestDescriptor instead')
const SetAudioModeRequest$json = {
  '1': 'SetAudioModeRequest',
  '2': [
    {'1': 'audio_mode', '3': 1, '4': 1, '5': 9, '10': 'audioMode'},
  ],
};

/// Descriptor for `SetAudioModeRequest`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List setAudioModeRequestDescriptor = $convert.base64Decode(
    'ChNTZXRBdWRpb01vZGVSZXF1ZXN0Eh0KCmF1ZGlvX21vZGUYASABKAlSCWF1ZGlvTW9kZQ==');

@$core.Deprecated('Use modelIdRequestDescriptor instead')
const ModelIdRequest$json = {
  '1': 'ModelIdRequest',
  '2': [
    {'1': 'model_id', '3': 1, '4': 1, '5': 9, '10': 'modelId'},
  ],
};

/// Descriptor for `ModelIdRequest`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List modelIdRequestDescriptor = $convert.base64Decode(
    'Cg5Nb2RlbElkUmVxdWVzdBIZCghtb2RlbF9pZBgBIAEoCVIHbW9kZWxJZA==');

@$core.Deprecated('Use taskIdRequestDescriptor instead')
const TaskIdRequest$json = {
  '1': 'TaskIdRequest',
  '2': [
    {'1': 'task_id', '3': 1, '4': 1, '5': 9, '10': 'taskId'},
  ],
};

/// Descriptor for `TaskIdRequest`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List taskIdRequestDescriptor = $convert
    .base64Decode('Cg1UYXNrSWRSZXF1ZXN0EhcKB3Rhc2tfaWQYASABKAlSBnRhc2tJZA==');

@$core.Deprecated('Use clearCacheResponseDescriptor instead')
const ClearCacheResponse$json = {
  '1': 'ClearCacheResponse',
  '2': [
    {'1': 'cleared_bytes', '3': 1, '4': 1, '5': 4, '10': 'clearedBytes'},
  ],
};

/// Descriptor for `ClearCacheResponse`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List clearCacheResponseDescriptor = $convert.base64Decode(
    'ChJDbGVhckNhY2hlUmVzcG9uc2USIwoNY2xlYXJlZF9ieXRlcxgBIAEoBFIMY2xlYXJlZEJ5dG'
    'Vz');

@$core.Deprecated('Use hybridRequestEnvelopeDescriptor instead')
const HybridRequestEnvelope$json = {
  '1': 'HybridRequestEnvelope',
  '2': [
    {'1': 'request_id', '3': 1, '4': 1, '5': 9, '10': 'requestId'},
    {'1': 'method', '3': 2, '4': 1, '5': 9, '10': 'method'},
    {'1': 'payload_json', '3': 3, '4': 1, '5': 9, '10': 'payloadJson'},
    {'1': 'protocol_version', '3': 4, '4': 1, '5': 13, '10': 'protocolVersion'},
  ],
};

/// Descriptor for `HybridRequestEnvelope`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List hybridRequestEnvelopeDescriptor = $convert.base64Decode(
    'ChVIeWJyaWRSZXF1ZXN0RW52ZWxvcGUSHQoKcmVxdWVzdF9pZBgBIAEoCVIJcmVxdWVzdElkEh'
    'YKBm1ldGhvZBgCIAEoCVIGbWV0aG9kEiEKDHBheWxvYWRfanNvbhgDIAEoCVILcGF5bG9hZEpz'
    'b24SKQoQcHJvdG9jb2xfdmVyc2lvbhgEIAEoDVIPcHJvdG9jb2xWZXJzaW9u');

@$core.Deprecated('Use hybridResponseEnvelopeDescriptor instead')
const HybridResponseEnvelope$json = {
  '1': 'HybridResponseEnvelope',
  '2': [
    {'1': 'request_id', '3': 1, '4': 1, '5': 9, '10': 'requestId'},
    {
      '1': 'result_json',
      '3': 2,
      '4': 1,
      '5': 9,
      '9': 0,
      '10': 'resultJson',
      '17': true
    },
    {
      '1': 'error',
      '3': 3,
      '4': 1,
      '5': 11,
      '6': '.miaobb.v1.HybridErrorDto',
      '9': 1,
      '10': 'error',
      '17': true
    },
    {'1': 'protocol_version', '3': 4, '4': 1, '5': 13, '10': 'protocolVersion'},
  ],
  '8': [
    {'1': '_result_json'},
    {'1': '_error'},
  ],
};

/// Descriptor for `HybridResponseEnvelope`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List hybridResponseEnvelopeDescriptor = $convert.base64Decode(
    'ChZIeWJyaWRSZXNwb25zZUVudmVsb3BlEh0KCnJlcXVlc3RfaWQYASABKAlSCXJlcXVlc3RJZB'
    'IkCgtyZXN1bHRfanNvbhgCIAEoCUgAUgpyZXN1bHRKc29uiAEBEjQKBWVycm9yGAMgASgLMhku'
    'bWlhb2JiLnYxLkh5YnJpZEVycm9yRHRvSAFSBWVycm9yiAEBEikKEHByb3RvY29sX3ZlcnNpb2'
    '4YBCABKA1SD3Byb3RvY29sVmVyc2lvbkIOCgxfcmVzdWx0X2pzb25CCAoGX2Vycm9y');
