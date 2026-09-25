// This is a generated file - do not edit.
//
// Generated from miaobb/v1/hybrid.proto.

// @dart = 3.3

// ignore_for_file: annotate_overrides, camel_case_types, comment_references
// ignore_for_file: constant_identifier_names
// ignore_for_file: curly_braces_in_flow_control_structures
// ignore_for_file: deprecated_member_use_from_same_package, library_prefixes
// ignore_for_file: non_constant_identifier_names, prefer_relative_imports

import 'dart:core' as $core;

import 'package:protobuf/protobuf.dart' as $pb;

class HostPlatform extends $pb.ProtobufEnum {
  static const HostPlatform HOST_PLATFORM_UNSPECIFIED =
      HostPlatform._(0, _omitEnumNames ? '' : 'HOST_PLATFORM_UNSPECIFIED');
  static const HostPlatform HOST_PLATFORM_BROWSER =
      HostPlatform._(1, _omitEnumNames ? '' : 'HOST_PLATFORM_BROWSER');
  static const HostPlatform HOST_PLATFORM_DESKTOP =
      HostPlatform._(2, _omitEnumNames ? '' : 'HOST_PLATFORM_DESKTOP');
  static const HostPlatform HOST_PLATFORM_MOBILE =
      HostPlatform._(3, _omitEnumNames ? '' : 'HOST_PLATFORM_MOBILE');

  static const $core.List<HostPlatform> values = <HostPlatform>[
    HOST_PLATFORM_UNSPECIFIED,
    HOST_PLATFORM_BROWSER,
    HOST_PLATFORM_DESKTOP,
    HOST_PLATFORM_MOBILE,
  ];

  static final $core.List<HostPlatform?> _byValue =
      $pb.ProtobufEnum.$_initByValueList(values, 3);
  static HostPlatform? valueOf($core.int value) =>
      value < 0 || value >= _byValue.length ? null : _byValue[value];

  const HostPlatform._(super.value, super.name);
}

class AuthStatus extends $pb.ProtobufEnum {
  static const AuthStatus AUTH_STATUS_UNSPECIFIED =
      AuthStatus._(0, _omitEnumNames ? '' : 'AUTH_STATUS_UNSPECIFIED');
  static const AuthStatus AUTH_STATUS_ANONYMOUS =
      AuthStatus._(1, _omitEnumNames ? '' : 'AUTH_STATUS_ANONYMOUS');
  static const AuthStatus AUTH_STATUS_WAITING =
      AuthStatus._(2, _omitEnumNames ? '' : 'AUTH_STATUS_WAITING');
  static const AuthStatus AUTH_STATUS_AUTHENTICATED =
      AuthStatus._(3, _omitEnumNames ? '' : 'AUTH_STATUS_AUTHENTICATED');
  static const AuthStatus AUTH_STATUS_EXPIRED =
      AuthStatus._(4, _omitEnumNames ? '' : 'AUTH_STATUS_EXPIRED');

  static const $core.List<AuthStatus> values = <AuthStatus>[
    AUTH_STATUS_UNSPECIFIED,
    AUTH_STATUS_ANONYMOUS,
    AUTH_STATUS_WAITING,
    AUTH_STATUS_AUTHENTICATED,
    AUTH_STATUS_EXPIRED,
  ];

  static final $core.List<AuthStatus?> _byValue =
      $pb.ProtobufEnum.$_initByValueList(values, 4);
  static AuthStatus? valueOf($core.int value) =>
      value < 0 || value >= _byValue.length ? null : _byValue[value];

  const AuthStatus._(super.value, super.name);
}

class JobStatus extends $pb.ProtobufEnum {
  static const JobStatus JOB_STATUS_UNSPECIFIED =
      JobStatus._(0, _omitEnumNames ? '' : 'JOB_STATUS_UNSPECIFIED');
  static const JobStatus JOB_STATUS_QUEUED =
      JobStatus._(1, _omitEnumNames ? '' : 'JOB_STATUS_QUEUED');
  static const JobStatus JOB_STATUS_RUNNING =
      JobStatus._(2, _omitEnumNames ? '' : 'JOB_STATUS_RUNNING');
  static const JobStatus JOB_STATUS_COMPLETED =
      JobStatus._(3, _omitEnumNames ? '' : 'JOB_STATUS_COMPLETED');
  static const JobStatus JOB_STATUS_CANCELLED =
      JobStatus._(4, _omitEnumNames ? '' : 'JOB_STATUS_CANCELLED');
  static const JobStatus JOB_STATUS_FAILED =
      JobStatus._(5, _omitEnumNames ? '' : 'JOB_STATUS_FAILED');

  static const $core.List<JobStatus> values = <JobStatus>[
    JOB_STATUS_UNSPECIFIED,
    JOB_STATUS_QUEUED,
    JOB_STATUS_RUNNING,
    JOB_STATUS_COMPLETED,
    JOB_STATUS_CANCELLED,
    JOB_STATUS_FAILED,
  ];

  static final $core.List<JobStatus?> _byValue =
      $pb.ProtobufEnum.$_initByValueList(values, 5);
  static JobStatus? valueOf($core.int value) =>
      value < 0 || value >= _byValue.length ? null : _byValue[value];

  const JobStatus._(super.value, super.name);
}

class AudioMode extends $pb.ProtobufEnum {
  static const AudioMode AUDIO_MODE_UNSPECIFIED =
      AudioMode._(0, _omitEnumNames ? '' : 'AUDIO_MODE_UNSPECIFIED');
  static const AudioMode AUDIO_MODE_ORIGINAL =
      AudioMode._(1, _omitEnumNames ? '' : 'AUDIO_MODE_ORIGINAL');
  static const AudioMode AUDIO_MODE_INSTRUMENTAL =
      AudioMode._(2, _omitEnumNames ? '' : 'AUDIO_MODE_INSTRUMENTAL');
  static const AudioMode AUDIO_MODE_VOCAL =
      AudioMode._(3, _omitEnumNames ? '' : 'AUDIO_MODE_VOCAL');

  static const $core.List<AudioMode> values = <AudioMode>[
    AUDIO_MODE_UNSPECIFIED,
    AUDIO_MODE_ORIGINAL,
    AUDIO_MODE_INSTRUMENTAL,
    AUDIO_MODE_VOCAL,
  ];

  static final $core.List<AudioMode?> _byValue =
      $pb.ProtobufEnum.$_initByValueList(values, 3);
  static AudioMode? valueOf($core.int value) =>
      value < 0 || value >= _byValue.length ? null : _byValue[value];

  const AudioMode._(super.value, super.name);
}

const $core.bool _omitEnumNames =
    $core.bool.fromEnvironment('protobuf.omit_enum_names');
