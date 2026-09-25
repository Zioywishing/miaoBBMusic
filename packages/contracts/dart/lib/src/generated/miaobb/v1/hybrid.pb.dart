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

import 'package:fixnum/fixnum.dart' as $fixnum;
import 'package:protobuf/protobuf.dart' as $pb;

export 'package:protobuf/protobuf.dart' show GeneratedMessageGenericExtensions;

export 'hybrid.pbenum.dart';

class UserDto extends $pb.GeneratedMessage {
  factory UserDto({
    $core.String? id,
    $core.String? name,
    $core.String? avatarResourceId,
  }) {
    final result = create();
    if (id != null) result.id = id;
    if (name != null) result.name = name;
    if (avatarResourceId != null) result.avatarResourceId = avatarResourceId;
    return result;
  }

  UserDto._();

  factory UserDto.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory UserDto.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'UserDto',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v1'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'id')
    ..aOS(2, _omitFieldNames ? '' : 'name')
    ..aOS(3, _omitFieldNames ? '' : 'avatarResourceId')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  UserDto clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  UserDto copyWith(void Function(UserDto) updates) =>
      super.copyWith((message) => updates(message as UserDto)) as UserDto;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static UserDto create() => UserDto._();
  @$core.override
  UserDto createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static UserDto getDefault() =>
      _defaultInstance ??= $pb.GeneratedMessage.$_defaultFor<UserDto>(create);
  static UserDto? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get id => $_getSZ(0);
  @$pb.TagNumber(1)
  set id($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasId() => $_has(0);
  @$pb.TagNumber(1)
  void clearId() => $_clearField(1);

  @$pb.TagNumber(2)
  $core.String get name => $_getSZ(1);
  @$pb.TagNumber(2)
  set name($core.String value) => $_setString(1, value);
  @$pb.TagNumber(2)
  $core.bool hasName() => $_has(1);
  @$pb.TagNumber(2)
  void clearName() => $_clearField(2);

  @$pb.TagNumber(3)
  $core.String get avatarResourceId => $_getSZ(2);
  @$pb.TagNumber(3)
  set avatarResourceId($core.String value) => $_setString(2, value);
  @$pb.TagNumber(3)
  $core.bool hasAvatarResourceId() => $_has(2);
  @$pb.TagNumber(3)
  void clearAvatarResourceId() => $_clearField(3);
}

class AuthSnapshotDto extends $pb.GeneratedMessage {
  factory AuthSnapshotDto({
    $core.String? status,
    UserDto? user,
  }) {
    final result = create();
    if (status != null) result.status = status;
    if (user != null) result.user = user;
    return result;
  }

  AuthSnapshotDto._();

  factory AuthSnapshotDto.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory AuthSnapshotDto.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'AuthSnapshotDto',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v1'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'status')
    ..aOM<UserDto>(2, _omitFieldNames ? '' : 'user', subBuilder: UserDto.create)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  AuthSnapshotDto clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  AuthSnapshotDto copyWith(void Function(AuthSnapshotDto) updates) =>
      super.copyWith((message) => updates(message as AuthSnapshotDto))
          as AuthSnapshotDto;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static AuthSnapshotDto create() => AuthSnapshotDto._();
  @$core.override
  AuthSnapshotDto createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static AuthSnapshotDto getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<AuthSnapshotDto>(create);
  static AuthSnapshotDto? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get status => $_getSZ(0);
  @$pb.TagNumber(1)
  set status($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasStatus() => $_has(0);
  @$pb.TagNumber(1)
  void clearStatus() => $_clearField(1);

  @$pb.TagNumber(2)
  UserDto get user => $_getN(1);
  @$pb.TagNumber(2)
  set user(UserDto value) => $_setField(2, value);
  @$pb.TagNumber(2)
  $core.bool hasUser() => $_has(1);
  @$pb.TagNumber(2)
  void clearUser() => $_clearField(2);
  @$pb.TagNumber(2)
  UserDto ensureUser() => $_ensure(1);
}

class VideoSummaryDto extends $pb.GeneratedMessage {
  factory VideoSummaryDto({
    $core.String? id,
    $core.String? bvid,
    $core.String? title,
    $core.String? creator,
    $fixnum.Int64? durationMs,
    $fixnum.Int64? playCount,
    $core.String? coverResourceId,
    $core.String? tone,
  }) {
    final result = create();
    if (id != null) result.id = id;
    if (bvid != null) result.bvid = bvid;
    if (title != null) result.title = title;
    if (creator != null) result.creator = creator;
    if (durationMs != null) result.durationMs = durationMs;
    if (playCount != null) result.playCount = playCount;
    if (coverResourceId != null) result.coverResourceId = coverResourceId;
    if (tone != null) result.tone = tone;
    return result;
  }

  VideoSummaryDto._();

  factory VideoSummaryDto.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory VideoSummaryDto.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'VideoSummaryDto',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v1'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'id')
    ..aOS(2, _omitFieldNames ? '' : 'bvid')
    ..aOS(3, _omitFieldNames ? '' : 'title')
    ..aOS(4, _omitFieldNames ? '' : 'creator')
    ..a<$fixnum.Int64>(
        5, _omitFieldNames ? '' : 'durationMs', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..a<$fixnum.Int64>(
        6, _omitFieldNames ? '' : 'playCount', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..aOS(7, _omitFieldNames ? '' : 'coverResourceId')
    ..aOS(8, _omitFieldNames ? '' : 'tone')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  VideoSummaryDto clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  VideoSummaryDto copyWith(void Function(VideoSummaryDto) updates) =>
      super.copyWith((message) => updates(message as VideoSummaryDto))
          as VideoSummaryDto;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static VideoSummaryDto create() => VideoSummaryDto._();
  @$core.override
  VideoSummaryDto createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static VideoSummaryDto getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<VideoSummaryDto>(create);
  static VideoSummaryDto? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get id => $_getSZ(0);
  @$pb.TagNumber(1)
  set id($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasId() => $_has(0);
  @$pb.TagNumber(1)
  void clearId() => $_clearField(1);

  @$pb.TagNumber(2)
  $core.String get bvid => $_getSZ(1);
  @$pb.TagNumber(2)
  set bvid($core.String value) => $_setString(1, value);
  @$pb.TagNumber(2)
  $core.bool hasBvid() => $_has(1);
  @$pb.TagNumber(2)
  void clearBvid() => $_clearField(2);

  @$pb.TagNumber(3)
  $core.String get title => $_getSZ(2);
  @$pb.TagNumber(3)
  set title($core.String value) => $_setString(2, value);
  @$pb.TagNumber(3)
  $core.bool hasTitle() => $_has(2);
  @$pb.TagNumber(3)
  void clearTitle() => $_clearField(3);

  @$pb.TagNumber(4)
  $core.String get creator => $_getSZ(3);
  @$pb.TagNumber(4)
  set creator($core.String value) => $_setString(3, value);
  @$pb.TagNumber(4)
  $core.bool hasCreator() => $_has(3);
  @$pb.TagNumber(4)
  void clearCreator() => $_clearField(4);

  @$pb.TagNumber(5)
  $fixnum.Int64 get durationMs => $_getI64(4);
  @$pb.TagNumber(5)
  set durationMs($fixnum.Int64 value) => $_setInt64(4, value);
  @$pb.TagNumber(5)
  $core.bool hasDurationMs() => $_has(4);
  @$pb.TagNumber(5)
  void clearDurationMs() => $_clearField(5);

  @$pb.TagNumber(6)
  $fixnum.Int64 get playCount => $_getI64(5);
  @$pb.TagNumber(6)
  set playCount($fixnum.Int64 value) => $_setInt64(5, value);
  @$pb.TagNumber(6)
  $core.bool hasPlayCount() => $_has(5);
  @$pb.TagNumber(6)
  void clearPlayCount() => $_clearField(6);

  @$pb.TagNumber(7)
  $core.String get coverResourceId => $_getSZ(6);
  @$pb.TagNumber(7)
  set coverResourceId($core.String value) => $_setString(6, value);
  @$pb.TagNumber(7)
  $core.bool hasCoverResourceId() => $_has(6);
  @$pb.TagNumber(7)
  void clearCoverResourceId() => $_clearField(7);

  @$pb.TagNumber(8)
  $core.String get tone => $_getSZ(7);
  @$pb.TagNumber(8)
  set tone($core.String value) => $_setString(7, value);
  @$pb.TagNumber(8)
  $core.bool hasTone() => $_has(7);
  @$pb.TagNumber(8)
  void clearTone() => $_clearField(8);
}

class VideoPartDto extends $pb.GeneratedMessage {
  factory VideoPartDto({
    $core.String? id,
    $core.String? title,
    $fixnum.Int64? durationMs,
  }) {
    final result = create();
    if (id != null) result.id = id;
    if (title != null) result.title = title;
    if (durationMs != null) result.durationMs = durationMs;
    return result;
  }

  VideoPartDto._();

  factory VideoPartDto.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory VideoPartDto.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'VideoPartDto',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v1'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'id')
    ..aOS(2, _omitFieldNames ? '' : 'title')
    ..a<$fixnum.Int64>(
        3, _omitFieldNames ? '' : 'durationMs', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  VideoPartDto clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  VideoPartDto copyWith(void Function(VideoPartDto) updates) =>
      super.copyWith((message) => updates(message as VideoPartDto))
          as VideoPartDto;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static VideoPartDto create() => VideoPartDto._();
  @$core.override
  VideoPartDto createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static VideoPartDto getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<VideoPartDto>(create);
  static VideoPartDto? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get id => $_getSZ(0);
  @$pb.TagNumber(1)
  set id($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasId() => $_has(0);
  @$pb.TagNumber(1)
  void clearId() => $_clearField(1);

  @$pb.TagNumber(2)
  $core.String get title => $_getSZ(1);
  @$pb.TagNumber(2)
  set title($core.String value) => $_setString(1, value);
  @$pb.TagNumber(2)
  $core.bool hasTitle() => $_has(1);
  @$pb.TagNumber(2)
  void clearTitle() => $_clearField(2);

  @$pb.TagNumber(3)
  $fixnum.Int64 get durationMs => $_getI64(2);
  @$pb.TagNumber(3)
  set durationMs($fixnum.Int64 value) => $_setInt64(2, value);
  @$pb.TagNumber(3)
  $core.bool hasDurationMs() => $_has(2);
  @$pb.TagNumber(3)
  void clearDurationMs() => $_clearField(3);
}

class VideoDetailDto extends $pb.GeneratedMessage {
  factory VideoDetailDto({
    $core.String? id,
    $core.String? bvid,
    $core.String? title,
    $core.String? creator,
    $fixnum.Int64? durationMs,
    $fixnum.Int64? playCount,
    $core.String? coverResourceId,
    $core.String? tone,
    $core.String? description,
    $core.Iterable<VideoPartDto>? parts,
  }) {
    final result = create();
    if (id != null) result.id = id;
    if (bvid != null) result.bvid = bvid;
    if (title != null) result.title = title;
    if (creator != null) result.creator = creator;
    if (durationMs != null) result.durationMs = durationMs;
    if (playCount != null) result.playCount = playCount;
    if (coverResourceId != null) result.coverResourceId = coverResourceId;
    if (tone != null) result.tone = tone;
    if (description != null) result.description = description;
    if (parts != null) result.parts.addAll(parts);
    return result;
  }

  VideoDetailDto._();

  factory VideoDetailDto.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory VideoDetailDto.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'VideoDetailDto',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v1'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'id')
    ..aOS(2, _omitFieldNames ? '' : 'bvid')
    ..aOS(3, _omitFieldNames ? '' : 'title')
    ..aOS(4, _omitFieldNames ? '' : 'creator')
    ..a<$fixnum.Int64>(
        5, _omitFieldNames ? '' : 'durationMs', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..a<$fixnum.Int64>(
        6, _omitFieldNames ? '' : 'playCount', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..aOS(7, _omitFieldNames ? '' : 'coverResourceId')
    ..aOS(8, _omitFieldNames ? '' : 'tone')
    ..aOS(9, _omitFieldNames ? '' : 'description')
    ..pPM<VideoPartDto>(10, _omitFieldNames ? '' : 'parts',
        subBuilder: VideoPartDto.create)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  VideoDetailDto clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  VideoDetailDto copyWith(void Function(VideoDetailDto) updates) =>
      super.copyWith((message) => updates(message as VideoDetailDto))
          as VideoDetailDto;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static VideoDetailDto create() => VideoDetailDto._();
  @$core.override
  VideoDetailDto createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static VideoDetailDto getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<VideoDetailDto>(create);
  static VideoDetailDto? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get id => $_getSZ(0);
  @$pb.TagNumber(1)
  set id($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasId() => $_has(0);
  @$pb.TagNumber(1)
  void clearId() => $_clearField(1);

  @$pb.TagNumber(2)
  $core.String get bvid => $_getSZ(1);
  @$pb.TagNumber(2)
  set bvid($core.String value) => $_setString(1, value);
  @$pb.TagNumber(2)
  $core.bool hasBvid() => $_has(1);
  @$pb.TagNumber(2)
  void clearBvid() => $_clearField(2);

  @$pb.TagNumber(3)
  $core.String get title => $_getSZ(2);
  @$pb.TagNumber(3)
  set title($core.String value) => $_setString(2, value);
  @$pb.TagNumber(3)
  $core.bool hasTitle() => $_has(2);
  @$pb.TagNumber(3)
  void clearTitle() => $_clearField(3);

  @$pb.TagNumber(4)
  $core.String get creator => $_getSZ(3);
  @$pb.TagNumber(4)
  set creator($core.String value) => $_setString(3, value);
  @$pb.TagNumber(4)
  $core.bool hasCreator() => $_has(3);
  @$pb.TagNumber(4)
  void clearCreator() => $_clearField(4);

  @$pb.TagNumber(5)
  $fixnum.Int64 get durationMs => $_getI64(4);
  @$pb.TagNumber(5)
  set durationMs($fixnum.Int64 value) => $_setInt64(4, value);
  @$pb.TagNumber(5)
  $core.bool hasDurationMs() => $_has(4);
  @$pb.TagNumber(5)
  void clearDurationMs() => $_clearField(5);

  @$pb.TagNumber(6)
  $fixnum.Int64 get playCount => $_getI64(5);
  @$pb.TagNumber(6)
  set playCount($fixnum.Int64 value) => $_setInt64(5, value);
  @$pb.TagNumber(6)
  $core.bool hasPlayCount() => $_has(5);
  @$pb.TagNumber(6)
  void clearPlayCount() => $_clearField(6);

  @$pb.TagNumber(7)
  $core.String get coverResourceId => $_getSZ(6);
  @$pb.TagNumber(7)
  set coverResourceId($core.String value) => $_setString(6, value);
  @$pb.TagNumber(7)
  $core.bool hasCoverResourceId() => $_has(6);
  @$pb.TagNumber(7)
  void clearCoverResourceId() => $_clearField(7);

  @$pb.TagNumber(8)
  $core.String get tone => $_getSZ(7);
  @$pb.TagNumber(8)
  set tone($core.String value) => $_setString(7, value);
  @$pb.TagNumber(8)
  $core.bool hasTone() => $_has(7);
  @$pb.TagNumber(8)
  void clearTone() => $_clearField(8);

  @$pb.TagNumber(9)
  $core.String get description => $_getSZ(8);
  @$pb.TagNumber(9)
  set description($core.String value) => $_setString(8, value);
  @$pb.TagNumber(9)
  $core.bool hasDescription() => $_has(8);
  @$pb.TagNumber(9)
  void clearDescription() => $_clearField(9);

  @$pb.TagNumber(10)
  $pb.PbList<VideoPartDto> get parts => $_getList(9);
}

class SearchPageDto extends $pb.GeneratedMessage {
  factory SearchPageDto({
    $core.Iterable<VideoSummaryDto>? items,
    $core.String? nextCursor,
    $fixnum.Int64? total,
  }) {
    final result = create();
    if (items != null) result.items.addAll(items);
    if (nextCursor != null) result.nextCursor = nextCursor;
    if (total != null) result.total = total;
    return result;
  }

  SearchPageDto._();

  factory SearchPageDto.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory SearchPageDto.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'SearchPageDto',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v1'),
      createEmptyInstance: create)
    ..pPM<VideoSummaryDto>(1, _omitFieldNames ? '' : 'items',
        subBuilder: VideoSummaryDto.create)
    ..aOS(2, _omitFieldNames ? '' : 'nextCursor')
    ..a<$fixnum.Int64>(3, _omitFieldNames ? '' : 'total', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  SearchPageDto clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  SearchPageDto copyWith(void Function(SearchPageDto) updates) =>
      super.copyWith((message) => updates(message as SearchPageDto))
          as SearchPageDto;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static SearchPageDto create() => SearchPageDto._();
  @$core.override
  SearchPageDto createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static SearchPageDto getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<SearchPageDto>(create);
  static SearchPageDto? _defaultInstance;

  @$pb.TagNumber(1)
  $pb.PbList<VideoSummaryDto> get items => $_getList(0);

  @$pb.TagNumber(2)
  $core.String get nextCursor => $_getSZ(1);
  @$pb.TagNumber(2)
  set nextCursor($core.String value) => $_setString(1, value);
  @$pb.TagNumber(2)
  $core.bool hasNextCursor() => $_has(1);
  @$pb.TagNumber(2)
  void clearNextCursor() => $_clearField(2);

  @$pb.TagNumber(3)
  $fixnum.Int64 get total => $_getI64(2);
  @$pb.TagNumber(3)
  set total($fixnum.Int64 value) => $_setInt64(2, value);
  @$pb.TagNumber(3)
  $core.bool hasTotal() => $_has(2);
  @$pb.TagNumber(3)
  void clearTotal() => $_clearField(3);
}

class FavoriteNodeDto extends $pb.GeneratedMessage {
  factory FavoriteNodeDto({
    $core.String? id,
    $core.String? name,
    $core.Iterable<FavoriteNodeDto>? children,
    $core.Iterable<$core.String>? videoIds,
  }) {
    final result = create();
    if (id != null) result.id = id;
    if (name != null) result.name = name;
    if (children != null) result.children.addAll(children);
    if (videoIds != null) result.videoIds.addAll(videoIds);
    return result;
  }

  FavoriteNodeDto._();

  factory FavoriteNodeDto.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory FavoriteNodeDto.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'FavoriteNodeDto',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v1'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'id')
    ..aOS(2, _omitFieldNames ? '' : 'name')
    ..pPM<FavoriteNodeDto>(3, _omitFieldNames ? '' : 'children',
        subBuilder: FavoriteNodeDto.create)
    ..pPS(4, _omitFieldNames ? '' : 'videoIds')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  FavoriteNodeDto clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  FavoriteNodeDto copyWith(void Function(FavoriteNodeDto) updates) =>
      super.copyWith((message) => updates(message as FavoriteNodeDto))
          as FavoriteNodeDto;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static FavoriteNodeDto create() => FavoriteNodeDto._();
  @$core.override
  FavoriteNodeDto createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static FavoriteNodeDto getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<FavoriteNodeDto>(create);
  static FavoriteNodeDto? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get id => $_getSZ(0);
  @$pb.TagNumber(1)
  set id($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasId() => $_has(0);
  @$pb.TagNumber(1)
  void clearId() => $_clearField(1);

  @$pb.TagNumber(2)
  $core.String get name => $_getSZ(1);
  @$pb.TagNumber(2)
  set name($core.String value) => $_setString(1, value);
  @$pb.TagNumber(2)
  $core.bool hasName() => $_has(1);
  @$pb.TagNumber(2)
  void clearName() => $_clearField(2);

  @$pb.TagNumber(3)
  $pb.PbList<FavoriteNodeDto> get children => $_getList(2);

  @$pb.TagNumber(4)
  $pb.PbList<$core.String> get videoIds => $_getList(3);
}

class FavoriteVideoDto extends $pb.GeneratedMessage {
  factory FavoriteVideoDto({
    $core.String? id,
    $core.String? bvid,
    $core.String? title,
    $core.String? creator,
    $fixnum.Int64? durationMs,
    $core.String? coverResourceId,
  }) {
    final result = create();
    if (id != null) result.id = id;
    if (bvid != null) result.bvid = bvid;
    if (title != null) result.title = title;
    if (creator != null) result.creator = creator;
    if (durationMs != null) result.durationMs = durationMs;
    if (coverResourceId != null) result.coverResourceId = coverResourceId;
    return result;
  }

  FavoriteVideoDto._();

  factory FavoriteVideoDto.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory FavoriteVideoDto.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'FavoriteVideoDto',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v1'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'id')
    ..aOS(2, _omitFieldNames ? '' : 'bvid')
    ..aOS(3, _omitFieldNames ? '' : 'title')
    ..aOS(4, _omitFieldNames ? '' : 'creator')
    ..a<$fixnum.Int64>(
        5, _omitFieldNames ? '' : 'durationMs', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..aOS(6, _omitFieldNames ? '' : 'coverResourceId')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  FavoriteVideoDto clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  FavoriteVideoDto copyWith(void Function(FavoriteVideoDto) updates) =>
      super.copyWith((message) => updates(message as FavoriteVideoDto))
          as FavoriteVideoDto;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static FavoriteVideoDto create() => FavoriteVideoDto._();
  @$core.override
  FavoriteVideoDto createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static FavoriteVideoDto getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<FavoriteVideoDto>(create);
  static FavoriteVideoDto? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get id => $_getSZ(0);
  @$pb.TagNumber(1)
  set id($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasId() => $_has(0);
  @$pb.TagNumber(1)
  void clearId() => $_clearField(1);

  @$pb.TagNumber(2)
  $core.String get bvid => $_getSZ(1);
  @$pb.TagNumber(2)
  set bvid($core.String value) => $_setString(1, value);
  @$pb.TagNumber(2)
  $core.bool hasBvid() => $_has(1);
  @$pb.TagNumber(2)
  void clearBvid() => $_clearField(2);

  @$pb.TagNumber(3)
  $core.String get title => $_getSZ(2);
  @$pb.TagNumber(3)
  set title($core.String value) => $_setString(2, value);
  @$pb.TagNumber(3)
  $core.bool hasTitle() => $_has(2);
  @$pb.TagNumber(3)
  void clearTitle() => $_clearField(3);

  @$pb.TagNumber(4)
  $core.String get creator => $_getSZ(3);
  @$pb.TagNumber(4)
  set creator($core.String value) => $_setString(3, value);
  @$pb.TagNumber(4)
  $core.bool hasCreator() => $_has(3);
  @$pb.TagNumber(4)
  void clearCreator() => $_clearField(4);

  @$pb.TagNumber(5)
  $fixnum.Int64 get durationMs => $_getI64(4);
  @$pb.TagNumber(5)
  set durationMs($fixnum.Int64 value) => $_setInt64(4, value);
  @$pb.TagNumber(5)
  $core.bool hasDurationMs() => $_has(4);
  @$pb.TagNumber(5)
  void clearDurationMs() => $_clearField(5);

  @$pb.TagNumber(6)
  $core.String get coverResourceId => $_getSZ(5);
  @$pb.TagNumber(6)
  set coverResourceId($core.String value) => $_setString(5, value);
  @$pb.TagNumber(6)
  $core.bool hasCoverResourceId() => $_has(5);
  @$pb.TagNumber(6)
  void clearCoverResourceId() => $_clearField(6);
}

class ModelDto extends $pb.GeneratedMessage {
  factory ModelDto({
    $core.String? id,
    $core.String? name,
    $core.String? version,
    $fixnum.Int64? sizeBytes,
    $core.String? status,
    $core.int? progressPermille,
    $core.bool? active,
  }) {
    final result = create();
    if (id != null) result.id = id;
    if (name != null) result.name = name;
    if (version != null) result.version = version;
    if (sizeBytes != null) result.sizeBytes = sizeBytes;
    if (status != null) result.status = status;
    if (progressPermille != null) result.progressPermille = progressPermille;
    if (active != null) result.active = active;
    return result;
  }

  ModelDto._();

  factory ModelDto.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory ModelDto.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'ModelDto',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v1'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'id')
    ..aOS(2, _omitFieldNames ? '' : 'name')
    ..aOS(3, _omitFieldNames ? '' : 'version')
    ..a<$fixnum.Int64>(
        4, _omitFieldNames ? '' : 'sizeBytes', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..aOS(5, _omitFieldNames ? '' : 'status')
    ..aI(6, _omitFieldNames ? '' : 'progressPermille',
        fieldType: $pb.PbFieldType.OU3)
    ..aOB(7, _omitFieldNames ? '' : 'active')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  ModelDto clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  ModelDto copyWith(void Function(ModelDto) updates) =>
      super.copyWith((message) => updates(message as ModelDto)) as ModelDto;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static ModelDto create() => ModelDto._();
  @$core.override
  ModelDto createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static ModelDto getDefault() =>
      _defaultInstance ??= $pb.GeneratedMessage.$_defaultFor<ModelDto>(create);
  static ModelDto? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get id => $_getSZ(0);
  @$pb.TagNumber(1)
  set id($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasId() => $_has(0);
  @$pb.TagNumber(1)
  void clearId() => $_clearField(1);

  @$pb.TagNumber(2)
  $core.String get name => $_getSZ(1);
  @$pb.TagNumber(2)
  set name($core.String value) => $_setString(1, value);
  @$pb.TagNumber(2)
  $core.bool hasName() => $_has(1);
  @$pb.TagNumber(2)
  void clearName() => $_clearField(2);

  @$pb.TagNumber(3)
  $core.String get version => $_getSZ(2);
  @$pb.TagNumber(3)
  set version($core.String value) => $_setString(2, value);
  @$pb.TagNumber(3)
  $core.bool hasVersion() => $_has(2);
  @$pb.TagNumber(3)
  void clearVersion() => $_clearField(3);

  @$pb.TagNumber(4)
  $fixnum.Int64 get sizeBytes => $_getI64(3);
  @$pb.TagNumber(4)
  set sizeBytes($fixnum.Int64 value) => $_setInt64(3, value);
  @$pb.TagNumber(4)
  $core.bool hasSizeBytes() => $_has(3);
  @$pb.TagNumber(4)
  void clearSizeBytes() => $_clearField(4);

  @$pb.TagNumber(5)
  $core.String get status => $_getSZ(4);
  @$pb.TagNumber(5)
  set status($core.String value) => $_setString(4, value);
  @$pb.TagNumber(5)
  $core.bool hasStatus() => $_has(4);
  @$pb.TagNumber(5)
  void clearStatus() => $_clearField(5);

  @$pb.TagNumber(6)
  $core.int get progressPermille => $_getIZ(5);
  @$pb.TagNumber(6)
  set progressPermille($core.int value) => $_setUnsignedInt32(5, value);
  @$pb.TagNumber(6)
  $core.bool hasProgressPermille() => $_has(5);
  @$pb.TagNumber(6)
  void clearProgressPermille() => $_clearField(6);

  @$pb.TagNumber(7)
  $core.bool get active => $_getBF(6);
  @$pb.TagNumber(7)
  set active($core.bool value) => $_setBool(6, value);
  @$pb.TagNumber(7)
  $core.bool hasActive() => $_has(6);
  @$pb.TagNumber(7)
  void clearActive() => $_clearField(7);
}

class SettingsDto extends $pb.GeneratedMessage {
  factory SettingsDto({
    $core.bool? wifiOnly,
    $core.bool? resumePlayback,
    $core.bool? autoProfile,
    $core.bool? followSystem,
  }) {
    final result = create();
    if (wifiOnly != null) result.wifiOnly = wifiOnly;
    if (resumePlayback != null) result.resumePlayback = resumePlayback;
    if (autoProfile != null) result.autoProfile = autoProfile;
    if (followSystem != null) result.followSystem = followSystem;
    return result;
  }

  SettingsDto._();

  factory SettingsDto.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory SettingsDto.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'SettingsDto',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v1'),
      createEmptyInstance: create)
    ..aOB(1, _omitFieldNames ? '' : 'wifiOnly')
    ..aOB(2, _omitFieldNames ? '' : 'resumePlayback')
    ..aOB(3, _omitFieldNames ? '' : 'autoProfile')
    ..aOB(4, _omitFieldNames ? '' : 'followSystem')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  SettingsDto clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  SettingsDto copyWith(void Function(SettingsDto) updates) =>
      super.copyWith((message) => updates(message as SettingsDto))
          as SettingsDto;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static SettingsDto create() => SettingsDto._();
  @$core.override
  SettingsDto createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static SettingsDto getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<SettingsDto>(create);
  static SettingsDto? _defaultInstance;

  @$pb.TagNumber(1)
  $core.bool get wifiOnly => $_getBF(0);
  @$pb.TagNumber(1)
  set wifiOnly($core.bool value) => $_setBool(0, value);
  @$pb.TagNumber(1)
  $core.bool hasWifiOnly() => $_has(0);
  @$pb.TagNumber(1)
  void clearWifiOnly() => $_clearField(1);

  @$pb.TagNumber(2)
  $core.bool get resumePlayback => $_getBF(1);
  @$pb.TagNumber(2)
  set resumePlayback($core.bool value) => $_setBool(1, value);
  @$pb.TagNumber(2)
  $core.bool hasResumePlayback() => $_has(1);
  @$pb.TagNumber(2)
  void clearResumePlayback() => $_clearField(2);

  @$pb.TagNumber(3)
  $core.bool get autoProfile => $_getBF(2);
  @$pb.TagNumber(3)
  set autoProfile($core.bool value) => $_setBool(2, value);
  @$pb.TagNumber(3)
  $core.bool hasAutoProfile() => $_has(2);
  @$pb.TagNumber(3)
  void clearAutoProfile() => $_clearField(3);

  @$pb.TagNumber(4)
  $core.bool get followSystem => $_getBF(3);
  @$pb.TagNumber(4)
  set followSystem($core.bool value) => $_setBool(3, value);
  @$pb.TagNumber(4)
  $core.bool hasFollowSystem() => $_has(3);
  @$pb.TagNumber(4)
  void clearFollowSystem() => $_clearField(4);
}

class SettingsPatchDto extends $pb.GeneratedMessage {
  factory SettingsPatchDto({
    $core.bool? wifiOnly,
    $core.bool? resumePlayback,
    $core.bool? autoProfile,
    $core.bool? followSystem,
  }) {
    final result = create();
    if (wifiOnly != null) result.wifiOnly = wifiOnly;
    if (resumePlayback != null) result.resumePlayback = resumePlayback;
    if (autoProfile != null) result.autoProfile = autoProfile;
    if (followSystem != null) result.followSystem = followSystem;
    return result;
  }

  SettingsPatchDto._();

  factory SettingsPatchDto.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory SettingsPatchDto.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'SettingsPatchDto',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v1'),
      createEmptyInstance: create)
    ..aOB(1, _omitFieldNames ? '' : 'wifiOnly')
    ..aOB(2, _omitFieldNames ? '' : 'resumePlayback')
    ..aOB(3, _omitFieldNames ? '' : 'autoProfile')
    ..aOB(4, _omitFieldNames ? '' : 'followSystem')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  SettingsPatchDto clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  SettingsPatchDto copyWith(void Function(SettingsPatchDto) updates) =>
      super.copyWith((message) => updates(message as SettingsPatchDto))
          as SettingsPatchDto;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static SettingsPatchDto create() => SettingsPatchDto._();
  @$core.override
  SettingsPatchDto createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static SettingsPatchDto getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<SettingsPatchDto>(create);
  static SettingsPatchDto? _defaultInstance;

  @$pb.TagNumber(1)
  $core.bool get wifiOnly => $_getBF(0);
  @$pb.TagNumber(1)
  set wifiOnly($core.bool value) => $_setBool(0, value);
  @$pb.TagNumber(1)
  $core.bool hasWifiOnly() => $_has(0);
  @$pb.TagNumber(1)
  void clearWifiOnly() => $_clearField(1);

  @$pb.TagNumber(2)
  $core.bool get resumePlayback => $_getBF(1);
  @$pb.TagNumber(2)
  set resumePlayback($core.bool value) => $_setBool(1, value);
  @$pb.TagNumber(2)
  $core.bool hasResumePlayback() => $_has(1);
  @$pb.TagNumber(2)
  void clearResumePlayback() => $_clearField(2);

  @$pb.TagNumber(3)
  $core.bool get autoProfile => $_getBF(2);
  @$pb.TagNumber(3)
  set autoProfile($core.bool value) => $_setBool(2, value);
  @$pb.TagNumber(3)
  $core.bool hasAutoProfile() => $_has(2);
  @$pb.TagNumber(3)
  void clearAutoProfile() => $_clearField(3);

  @$pb.TagNumber(4)
  $core.bool get followSystem => $_getBF(3);
  @$pb.TagNumber(4)
  set followSystem($core.bool value) => $_setBool(3, value);
  @$pb.TagNumber(4)
  $core.bool hasFollowSystem() => $_has(3);
  @$pb.TagNumber(4)
  void clearFollowSystem() => $_clearField(4);
}

class TaskDto extends $pb.GeneratedMessage {
  factory TaskDto({
    $core.String? id,
    $core.String? kind,
    $core.String? status,
    $core.int? progressPermille,
    $core.String? phase,
    $core.bool? playable,
    $core.String? errorCode,
  }) {
    final result = create();
    if (id != null) result.id = id;
    if (kind != null) result.kind = kind;
    if (status != null) result.status = status;
    if (progressPermille != null) result.progressPermille = progressPermille;
    if (phase != null) result.phase = phase;
    if (playable != null) result.playable = playable;
    if (errorCode != null) result.errorCode = errorCode;
    return result;
  }

  TaskDto._();

  factory TaskDto.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory TaskDto.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'TaskDto',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v1'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'id')
    ..aOS(2, _omitFieldNames ? '' : 'kind')
    ..aOS(3, _omitFieldNames ? '' : 'status')
    ..aI(4, _omitFieldNames ? '' : 'progressPermille',
        fieldType: $pb.PbFieldType.OU3)
    ..aOS(5, _omitFieldNames ? '' : 'phase')
    ..aOB(6, _omitFieldNames ? '' : 'playable')
    ..aOS(7, _omitFieldNames ? '' : 'errorCode')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  TaskDto clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  TaskDto copyWith(void Function(TaskDto) updates) =>
      super.copyWith((message) => updates(message as TaskDto)) as TaskDto;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static TaskDto create() => TaskDto._();
  @$core.override
  TaskDto createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static TaskDto getDefault() =>
      _defaultInstance ??= $pb.GeneratedMessage.$_defaultFor<TaskDto>(create);
  static TaskDto? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get id => $_getSZ(0);
  @$pb.TagNumber(1)
  set id($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasId() => $_has(0);
  @$pb.TagNumber(1)
  void clearId() => $_clearField(1);

  @$pb.TagNumber(2)
  $core.String get kind => $_getSZ(1);
  @$pb.TagNumber(2)
  set kind($core.String value) => $_setString(1, value);
  @$pb.TagNumber(2)
  $core.bool hasKind() => $_has(1);
  @$pb.TagNumber(2)
  void clearKind() => $_clearField(2);

  @$pb.TagNumber(3)
  $core.String get status => $_getSZ(2);
  @$pb.TagNumber(3)
  set status($core.String value) => $_setString(2, value);
  @$pb.TagNumber(3)
  $core.bool hasStatus() => $_has(2);
  @$pb.TagNumber(3)
  void clearStatus() => $_clearField(3);

  @$pb.TagNumber(4)
  $core.int get progressPermille => $_getIZ(3);
  @$pb.TagNumber(4)
  set progressPermille($core.int value) => $_setUnsignedInt32(3, value);
  @$pb.TagNumber(4)
  $core.bool hasProgressPermille() => $_has(3);
  @$pb.TagNumber(4)
  void clearProgressPermille() => $_clearField(4);

  @$pb.TagNumber(5)
  $core.String get phase => $_getSZ(4);
  @$pb.TagNumber(5)
  set phase($core.String value) => $_setString(4, value);
  @$pb.TagNumber(5)
  $core.bool hasPhase() => $_has(4);
  @$pb.TagNumber(5)
  void clearPhase() => $_clearField(5);

  @$pb.TagNumber(6)
  $core.bool get playable => $_getBF(5);
  @$pb.TagNumber(6)
  set playable($core.bool value) => $_setBool(5, value);
  @$pb.TagNumber(6)
  $core.bool hasPlayable() => $_has(5);
  @$pb.TagNumber(6)
  void clearPlayable() => $_clearField(6);

  @$pb.TagNumber(7)
  $core.String get errorCode => $_getSZ(6);
  @$pb.TagNumber(7)
  set errorCode($core.String value) => $_setString(6, value);
  @$pb.TagNumber(7)
  $core.bool hasErrorCode() => $_has(6);
  @$pb.TagNumber(7)
  void clearErrorCode() => $_clearField(7);
}

class StorageUsageDto extends $pb.GeneratedMessage {
  factory StorageUsageDto({
    $fixnum.Int64? mediaCacheBytes,
    $fixnum.Int64? separationBytes,
    $fixnum.Int64? modelBytes,
    $fixnum.Int64? totalBytes,
  }) {
    final result = create();
    if (mediaCacheBytes != null) result.mediaCacheBytes = mediaCacheBytes;
    if (separationBytes != null) result.separationBytes = separationBytes;
    if (modelBytes != null) result.modelBytes = modelBytes;
    if (totalBytes != null) result.totalBytes = totalBytes;
    return result;
  }

  StorageUsageDto._();

  factory StorageUsageDto.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory StorageUsageDto.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'StorageUsageDto',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v1'),
      createEmptyInstance: create)
    ..a<$fixnum.Int64>(
        1, _omitFieldNames ? '' : 'mediaCacheBytes', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..a<$fixnum.Int64>(
        2, _omitFieldNames ? '' : 'separationBytes', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..a<$fixnum.Int64>(
        3, _omitFieldNames ? '' : 'modelBytes', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..a<$fixnum.Int64>(
        4, _omitFieldNames ? '' : 'totalBytes', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  StorageUsageDto clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  StorageUsageDto copyWith(void Function(StorageUsageDto) updates) =>
      super.copyWith((message) => updates(message as StorageUsageDto))
          as StorageUsageDto;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static StorageUsageDto create() => StorageUsageDto._();
  @$core.override
  StorageUsageDto createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static StorageUsageDto getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<StorageUsageDto>(create);
  static StorageUsageDto? _defaultInstance;

  @$pb.TagNumber(1)
  $fixnum.Int64 get mediaCacheBytes => $_getI64(0);
  @$pb.TagNumber(1)
  set mediaCacheBytes($fixnum.Int64 value) => $_setInt64(0, value);
  @$pb.TagNumber(1)
  $core.bool hasMediaCacheBytes() => $_has(0);
  @$pb.TagNumber(1)
  void clearMediaCacheBytes() => $_clearField(1);

  @$pb.TagNumber(2)
  $fixnum.Int64 get separationBytes => $_getI64(1);
  @$pb.TagNumber(2)
  set separationBytes($fixnum.Int64 value) => $_setInt64(1, value);
  @$pb.TagNumber(2)
  $core.bool hasSeparationBytes() => $_has(1);
  @$pb.TagNumber(2)
  void clearSeparationBytes() => $_clearField(2);

  @$pb.TagNumber(3)
  $fixnum.Int64 get modelBytes => $_getI64(2);
  @$pb.TagNumber(3)
  set modelBytes($fixnum.Int64 value) => $_setInt64(2, value);
  @$pb.TagNumber(3)
  $core.bool hasModelBytes() => $_has(2);
  @$pb.TagNumber(3)
  void clearModelBytes() => $_clearField(3);

  @$pb.TagNumber(4)
  $fixnum.Int64 get totalBytes => $_getI64(3);
  @$pb.TagNumber(4)
  set totalBytes($fixnum.Int64 value) => $_setInt64(3, value);
  @$pb.TagNumber(4)
  $core.bool hasTotalBytes() => $_has(3);
  @$pb.TagNumber(4)
  void clearTotalBytes() => $_clearField(4);
}

class InferenceRuntimeDto extends $pb.GeneratedMessage {
  factory InferenceRuntimeDto({
    $core.String? deviceKind,
    $core.String? provider,
    $core.bool? accelerated,
    $core.String? fallbackReason,
  }) {
    final result = create();
    if (deviceKind != null) result.deviceKind = deviceKind;
    if (provider != null) result.provider = provider;
    if (accelerated != null) result.accelerated = accelerated;
    if (fallbackReason != null) result.fallbackReason = fallbackReason;
    return result;
  }

  InferenceRuntimeDto._();

  factory InferenceRuntimeDto.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory InferenceRuntimeDto.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'InferenceRuntimeDto',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v1'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'deviceKind')
    ..aOS(2, _omitFieldNames ? '' : 'provider')
    ..aOB(3, _omitFieldNames ? '' : 'accelerated')
    ..aOS(4, _omitFieldNames ? '' : 'fallbackReason')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  InferenceRuntimeDto clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  InferenceRuntimeDto copyWith(void Function(InferenceRuntimeDto) updates) =>
      super.copyWith((message) => updates(message as InferenceRuntimeDto))
          as InferenceRuntimeDto;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static InferenceRuntimeDto create() => InferenceRuntimeDto._();
  @$core.override
  InferenceRuntimeDto createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static InferenceRuntimeDto getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<InferenceRuntimeDto>(create);
  static InferenceRuntimeDto? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get deviceKind => $_getSZ(0);
  @$pb.TagNumber(1)
  set deviceKind($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasDeviceKind() => $_has(0);
  @$pb.TagNumber(1)
  void clearDeviceKind() => $_clearField(1);

  @$pb.TagNumber(2)
  $core.String get provider => $_getSZ(1);
  @$pb.TagNumber(2)
  set provider($core.String value) => $_setString(1, value);
  @$pb.TagNumber(2)
  $core.bool hasProvider() => $_has(1);
  @$pb.TagNumber(2)
  void clearProvider() => $_clearField(2);

  @$pb.TagNumber(3)
  $core.bool get accelerated => $_getBF(2);
  @$pb.TagNumber(3)
  set accelerated($core.bool value) => $_setBool(2, value);
  @$pb.TagNumber(3)
  $core.bool hasAccelerated() => $_has(2);
  @$pb.TagNumber(3)
  void clearAccelerated() => $_clearField(3);

  @$pb.TagNumber(4)
  $core.String get fallbackReason => $_getSZ(3);
  @$pb.TagNumber(4)
  set fallbackReason($core.String value) => $_setString(3, value);
  @$pb.TagNumber(4)
  $core.bool hasFallbackReason() => $_has(3);
  @$pb.TagNumber(4)
  void clearFallbackReason() => $_clearField(4);
}

class PlayerSessionDto extends $pb.GeneratedMessage {
  factory PlayerSessionDto({
    $core.String? id,
    $core.String? videoId,
    $core.String? partId,
    $core.String? title,
    $core.String? creator,
    $fixnum.Int64? durationMs,
    $fixnum.Int64? positionMs,
    $core.bool? playing,
    $core.int? quality,
    $core.String? audioMode,
    $core.String? mediaUrl,
    $core.String? videoUrl,
    $core.String? audioUrl,
  }) {
    final result = create();
    if (id != null) result.id = id;
    if (videoId != null) result.videoId = videoId;
    if (partId != null) result.partId = partId;
    if (title != null) result.title = title;
    if (creator != null) result.creator = creator;
    if (durationMs != null) result.durationMs = durationMs;
    if (positionMs != null) result.positionMs = positionMs;
    if (playing != null) result.playing = playing;
    if (quality != null) result.quality = quality;
    if (audioMode != null) result.audioMode = audioMode;
    if (mediaUrl != null) result.mediaUrl = mediaUrl;
    if (videoUrl != null) result.videoUrl = videoUrl;
    if (audioUrl != null) result.audioUrl = audioUrl;
    return result;
  }

  PlayerSessionDto._();

  factory PlayerSessionDto.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory PlayerSessionDto.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'PlayerSessionDto',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v1'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'id')
    ..aOS(2, _omitFieldNames ? '' : 'videoId')
    ..aOS(3, _omitFieldNames ? '' : 'partId')
    ..aOS(4, _omitFieldNames ? '' : 'title')
    ..aOS(5, _omitFieldNames ? '' : 'creator')
    ..a<$fixnum.Int64>(
        6, _omitFieldNames ? '' : 'durationMs', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..a<$fixnum.Int64>(
        7, _omitFieldNames ? '' : 'positionMs', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..aOB(8, _omitFieldNames ? '' : 'playing')
    ..aI(9, _omitFieldNames ? '' : 'quality', fieldType: $pb.PbFieldType.OU3)
    ..aOS(10, _omitFieldNames ? '' : 'audioMode')
    ..aOS(11, _omitFieldNames ? '' : 'mediaUrl')
    ..aOS(12, _omitFieldNames ? '' : 'videoUrl')
    ..aOS(13, _omitFieldNames ? '' : 'audioUrl')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  PlayerSessionDto clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  PlayerSessionDto copyWith(void Function(PlayerSessionDto) updates) =>
      super.copyWith((message) => updates(message as PlayerSessionDto))
          as PlayerSessionDto;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static PlayerSessionDto create() => PlayerSessionDto._();
  @$core.override
  PlayerSessionDto createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static PlayerSessionDto getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<PlayerSessionDto>(create);
  static PlayerSessionDto? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get id => $_getSZ(0);
  @$pb.TagNumber(1)
  set id($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasId() => $_has(0);
  @$pb.TagNumber(1)
  void clearId() => $_clearField(1);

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
  $core.String get title => $_getSZ(3);
  @$pb.TagNumber(4)
  set title($core.String value) => $_setString(3, value);
  @$pb.TagNumber(4)
  $core.bool hasTitle() => $_has(3);
  @$pb.TagNumber(4)
  void clearTitle() => $_clearField(4);

  @$pb.TagNumber(5)
  $core.String get creator => $_getSZ(4);
  @$pb.TagNumber(5)
  set creator($core.String value) => $_setString(4, value);
  @$pb.TagNumber(5)
  $core.bool hasCreator() => $_has(4);
  @$pb.TagNumber(5)
  void clearCreator() => $_clearField(5);

  @$pb.TagNumber(6)
  $fixnum.Int64 get durationMs => $_getI64(5);
  @$pb.TagNumber(6)
  set durationMs($fixnum.Int64 value) => $_setInt64(5, value);
  @$pb.TagNumber(6)
  $core.bool hasDurationMs() => $_has(5);
  @$pb.TagNumber(6)
  void clearDurationMs() => $_clearField(6);

  @$pb.TagNumber(7)
  $fixnum.Int64 get positionMs => $_getI64(6);
  @$pb.TagNumber(7)
  set positionMs($fixnum.Int64 value) => $_setInt64(6, value);
  @$pb.TagNumber(7)
  $core.bool hasPositionMs() => $_has(6);
  @$pb.TagNumber(7)
  void clearPositionMs() => $_clearField(7);

  @$pb.TagNumber(8)
  $core.bool get playing => $_getBF(7);
  @$pb.TagNumber(8)
  set playing($core.bool value) => $_setBool(7, value);
  @$pb.TagNumber(8)
  $core.bool hasPlaying() => $_has(7);
  @$pb.TagNumber(8)
  void clearPlaying() => $_clearField(8);

  @$pb.TagNumber(9)
  $core.int get quality => $_getIZ(8);
  @$pb.TagNumber(9)
  set quality($core.int value) => $_setUnsignedInt32(8, value);
  @$pb.TagNumber(9)
  $core.bool hasQuality() => $_has(8);
  @$pb.TagNumber(9)
  void clearQuality() => $_clearField(9);

  @$pb.TagNumber(10)
  $core.String get audioMode => $_getSZ(9);
  @$pb.TagNumber(10)
  set audioMode($core.String value) => $_setString(9, value);
  @$pb.TagNumber(10)
  $core.bool hasAudioMode() => $_has(9);
  @$pb.TagNumber(10)
  void clearAudioMode() => $_clearField(10);

  @$pb.TagNumber(11)
  $core.String get mediaUrl => $_getSZ(10);
  @$pb.TagNumber(11)
  set mediaUrl($core.String value) => $_setString(10, value);
  @$pb.TagNumber(11)
  $core.bool hasMediaUrl() => $_has(10);
  @$pb.TagNumber(11)
  void clearMediaUrl() => $_clearField(11);

  @$pb.TagNumber(12)
  $core.String get videoUrl => $_getSZ(11);
  @$pb.TagNumber(12)
  set videoUrl($core.String value) => $_setString(11, value);
  @$pb.TagNumber(12)
  $core.bool hasVideoUrl() => $_has(11);
  @$pb.TagNumber(12)
  void clearVideoUrl() => $_clearField(12);

  @$pb.TagNumber(13)
  $core.String get audioUrl => $_getSZ(12);
  @$pb.TagNumber(13)
  set audioUrl($core.String value) => $_setString(12, value);
  @$pb.TagNumber(13)
  $core.bool hasAudioUrl() => $_has(12);
  @$pb.TagNumber(13)
  void clearAudioUrl() => $_clearField(13);
}

class BootstrapSnapshotDto extends $pb.GeneratedMessage {
  factory BootstrapSnapshotDto({
    $core.String? platform,
    AuthSnapshotDto? auth,
    FavoriteNodeDto? favorites,
    $core.Iterable<ModelDto>? models,
    SettingsDto? settings,
    $core.Iterable<TaskDto>? tasks,
    PlayerSessionDto? player,
    $core.String? revision,
    StorageUsageDto? storage,
    $core.Iterable<FavoriteVideoDto>? favoriteVideos,
    InferenceRuntimeDto? inferenceRuntime,
  }) {
    final result = create();
    if (platform != null) result.platform = platform;
    if (auth != null) result.auth = auth;
    if (favorites != null) result.favorites = favorites;
    if (models != null) result.models.addAll(models);
    if (settings != null) result.settings = settings;
    if (tasks != null) result.tasks.addAll(tasks);
    if (player != null) result.player = player;
    if (revision != null) result.revision = revision;
    if (storage != null) result.storage = storage;
    if (favoriteVideos != null) result.favoriteVideos.addAll(favoriteVideos);
    if (inferenceRuntime != null) result.inferenceRuntime = inferenceRuntime;
    return result;
  }

  BootstrapSnapshotDto._();

  factory BootstrapSnapshotDto.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory BootstrapSnapshotDto.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'BootstrapSnapshotDto',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v1'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'platform')
    ..aOM<AuthSnapshotDto>(2, _omitFieldNames ? '' : 'auth',
        subBuilder: AuthSnapshotDto.create)
    ..aOM<FavoriteNodeDto>(3, _omitFieldNames ? '' : 'favorites',
        subBuilder: FavoriteNodeDto.create)
    ..pPM<ModelDto>(4, _omitFieldNames ? '' : 'models',
        subBuilder: ModelDto.create)
    ..aOM<SettingsDto>(5, _omitFieldNames ? '' : 'settings',
        subBuilder: SettingsDto.create)
    ..pPM<TaskDto>(6, _omitFieldNames ? '' : 'tasks',
        subBuilder: TaskDto.create)
    ..aOM<PlayerSessionDto>(7, _omitFieldNames ? '' : 'player',
        subBuilder: PlayerSessionDto.create)
    ..aOS(8, _omitFieldNames ? '' : 'revision')
    ..aOM<StorageUsageDto>(9, _omitFieldNames ? '' : 'storage',
        subBuilder: StorageUsageDto.create)
    ..pPM<FavoriteVideoDto>(10, _omitFieldNames ? '' : 'favoriteVideos',
        subBuilder: FavoriteVideoDto.create)
    ..aOM<InferenceRuntimeDto>(11, _omitFieldNames ? '' : 'inferenceRuntime',
        subBuilder: InferenceRuntimeDto.create)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  BootstrapSnapshotDto clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  BootstrapSnapshotDto copyWith(void Function(BootstrapSnapshotDto) updates) =>
      super.copyWith((message) => updates(message as BootstrapSnapshotDto))
          as BootstrapSnapshotDto;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static BootstrapSnapshotDto create() => BootstrapSnapshotDto._();
  @$core.override
  BootstrapSnapshotDto createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static BootstrapSnapshotDto getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<BootstrapSnapshotDto>(create);
  static BootstrapSnapshotDto? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get platform => $_getSZ(0);
  @$pb.TagNumber(1)
  set platform($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasPlatform() => $_has(0);
  @$pb.TagNumber(1)
  void clearPlatform() => $_clearField(1);

  @$pb.TagNumber(2)
  AuthSnapshotDto get auth => $_getN(1);
  @$pb.TagNumber(2)
  set auth(AuthSnapshotDto value) => $_setField(2, value);
  @$pb.TagNumber(2)
  $core.bool hasAuth() => $_has(1);
  @$pb.TagNumber(2)
  void clearAuth() => $_clearField(2);
  @$pb.TagNumber(2)
  AuthSnapshotDto ensureAuth() => $_ensure(1);

  @$pb.TagNumber(3)
  FavoriteNodeDto get favorites => $_getN(2);
  @$pb.TagNumber(3)
  set favorites(FavoriteNodeDto value) => $_setField(3, value);
  @$pb.TagNumber(3)
  $core.bool hasFavorites() => $_has(2);
  @$pb.TagNumber(3)
  void clearFavorites() => $_clearField(3);
  @$pb.TagNumber(3)
  FavoriteNodeDto ensureFavorites() => $_ensure(2);

  @$pb.TagNumber(4)
  $pb.PbList<ModelDto> get models => $_getList(3);

  @$pb.TagNumber(5)
  SettingsDto get settings => $_getN(4);
  @$pb.TagNumber(5)
  set settings(SettingsDto value) => $_setField(5, value);
  @$pb.TagNumber(5)
  $core.bool hasSettings() => $_has(4);
  @$pb.TagNumber(5)
  void clearSettings() => $_clearField(5);
  @$pb.TagNumber(5)
  SettingsDto ensureSettings() => $_ensure(4);

  @$pb.TagNumber(6)
  $pb.PbList<TaskDto> get tasks => $_getList(5);

  @$pb.TagNumber(7)
  PlayerSessionDto get player => $_getN(6);
  @$pb.TagNumber(7)
  set player(PlayerSessionDto value) => $_setField(7, value);
  @$pb.TagNumber(7)
  $core.bool hasPlayer() => $_has(6);
  @$pb.TagNumber(7)
  void clearPlayer() => $_clearField(7);
  @$pb.TagNumber(7)
  PlayerSessionDto ensurePlayer() => $_ensure(6);

  @$pb.TagNumber(8)
  $core.String get revision => $_getSZ(7);
  @$pb.TagNumber(8)
  set revision($core.String value) => $_setString(7, value);
  @$pb.TagNumber(8)
  $core.bool hasRevision() => $_has(7);
  @$pb.TagNumber(8)
  void clearRevision() => $_clearField(8);

  @$pb.TagNumber(9)
  StorageUsageDto get storage => $_getN(8);
  @$pb.TagNumber(9)
  set storage(StorageUsageDto value) => $_setField(9, value);
  @$pb.TagNumber(9)
  $core.bool hasStorage() => $_has(8);
  @$pb.TagNumber(9)
  void clearStorage() => $_clearField(9);
  @$pb.TagNumber(9)
  StorageUsageDto ensureStorage() => $_ensure(8);

  @$pb.TagNumber(10)
  $pb.PbList<FavoriteVideoDto> get favoriteVideos => $_getList(9);

  @$pb.TagNumber(11)
  InferenceRuntimeDto get inferenceRuntime => $_getN(10);
  @$pb.TagNumber(11)
  set inferenceRuntime(InferenceRuntimeDto value) => $_setField(11, value);
  @$pb.TagNumber(11)
  $core.bool hasInferenceRuntime() => $_has(10);
  @$pb.TagNumber(11)
  void clearInferenceRuntime() => $_clearField(11);
  @$pb.TagNumber(11)
  InferenceRuntimeDto ensureInferenceRuntime() => $_ensure(10);
}

class HybridErrorDto extends $pb.GeneratedMessage {
  factory HybridErrorDto({
    $core.String? code,
    $core.String? category,
    $core.bool? retryable,
    $core.String? userAction,
    $core.String? traceId,
  }) {
    final result = create();
    if (code != null) result.code = code;
    if (category != null) result.category = category;
    if (retryable != null) result.retryable = retryable;
    if (userAction != null) result.userAction = userAction;
    if (traceId != null) result.traceId = traceId;
    return result;
  }

  HybridErrorDto._();

  factory HybridErrorDto.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory HybridErrorDto.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'HybridErrorDto',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v1'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'code')
    ..aOS(2, _omitFieldNames ? '' : 'category')
    ..aOB(3, _omitFieldNames ? '' : 'retryable')
    ..aOS(4, _omitFieldNames ? '' : 'userAction')
    ..aOS(5, _omitFieldNames ? '' : 'traceId')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  HybridErrorDto clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  HybridErrorDto copyWith(void Function(HybridErrorDto) updates) =>
      super.copyWith((message) => updates(message as HybridErrorDto))
          as HybridErrorDto;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static HybridErrorDto create() => HybridErrorDto._();
  @$core.override
  HybridErrorDto createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static HybridErrorDto getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<HybridErrorDto>(create);
  static HybridErrorDto? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get code => $_getSZ(0);
  @$pb.TagNumber(1)
  set code($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasCode() => $_has(0);
  @$pb.TagNumber(1)
  void clearCode() => $_clearField(1);

  @$pb.TagNumber(2)
  $core.String get category => $_getSZ(1);
  @$pb.TagNumber(2)
  set category($core.String value) => $_setString(1, value);
  @$pb.TagNumber(2)
  $core.bool hasCategory() => $_has(1);
  @$pb.TagNumber(2)
  void clearCategory() => $_clearField(2);

  @$pb.TagNumber(3)
  $core.bool get retryable => $_getBF(2);
  @$pb.TagNumber(3)
  set retryable($core.bool value) => $_setBool(2, value);
  @$pb.TagNumber(3)
  $core.bool hasRetryable() => $_has(2);
  @$pb.TagNumber(3)
  void clearRetryable() => $_clearField(3);

  @$pb.TagNumber(4)
  $core.String get userAction => $_getSZ(3);
  @$pb.TagNumber(4)
  set userAction($core.String value) => $_setString(3, value);
  @$pb.TagNumber(4)
  $core.bool hasUserAction() => $_has(3);
  @$pb.TagNumber(4)
  void clearUserAction() => $_clearField(4);

  @$pb.TagNumber(5)
  $core.String get traceId => $_getSZ(4);
  @$pb.TagNumber(5)
  set traceId($core.String value) => $_setString(4, value);
  @$pb.TagNumber(5)
  $core.bool hasTraceId() => $_has(4);
  @$pb.TagNumber(5)
  void clearTraceId() => $_clearField(5);
}

class HybridEventDto extends $pb.GeneratedMessage {
  factory HybridEventDto({
    $core.String? eventId,
    $core.String? sequence,
    $core.String? topic,
    $core.String? payloadJson,
  }) {
    final result = create();
    if (eventId != null) result.eventId = eventId;
    if (sequence != null) result.sequence = sequence;
    if (topic != null) result.topic = topic;
    if (payloadJson != null) result.payloadJson = payloadJson;
    return result;
  }

  HybridEventDto._();

  factory HybridEventDto.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory HybridEventDto.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'HybridEventDto',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v1'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'eventId')
    ..aOS(2, _omitFieldNames ? '' : 'sequence')
    ..aOS(3, _omitFieldNames ? '' : 'topic')
    ..aOS(4, _omitFieldNames ? '' : 'payloadJson')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  HybridEventDto clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  HybridEventDto copyWith(void Function(HybridEventDto) updates) =>
      super.copyWith((message) => updates(message as HybridEventDto))
          as HybridEventDto;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static HybridEventDto create() => HybridEventDto._();
  @$core.override
  HybridEventDto createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static HybridEventDto getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<HybridEventDto>(create);
  static HybridEventDto? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get eventId => $_getSZ(0);
  @$pb.TagNumber(1)
  set eventId($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasEventId() => $_has(0);
  @$pb.TagNumber(1)
  void clearEventId() => $_clearField(1);

  @$pb.TagNumber(2)
  $core.String get sequence => $_getSZ(1);
  @$pb.TagNumber(2)
  set sequence($core.String value) => $_setString(1, value);
  @$pb.TagNumber(2)
  $core.bool hasSequence() => $_has(1);
  @$pb.TagNumber(2)
  void clearSequence() => $_clearField(2);

  @$pb.TagNumber(3)
  $core.String get topic => $_getSZ(2);
  @$pb.TagNumber(3)
  set topic($core.String value) => $_setString(2, value);
  @$pb.TagNumber(3)
  $core.bool hasTopic() => $_has(2);
  @$pb.TagNumber(3)
  void clearTopic() => $_clearField(3);

  @$pb.TagNumber(4)
  $core.String get payloadJson => $_getSZ(3);
  @$pb.TagNumber(4)
  set payloadJson($core.String value) => $_setString(3, value);
  @$pb.TagNumber(4)
  $core.bool hasPayloadJson() => $_has(3);
  @$pb.TagNumber(4)
  void clearPayloadJson() => $_clearField(4);
}

class EmptyRequest extends $pb.GeneratedMessage {
  factory EmptyRequest() => create();

  EmptyRequest._();

  factory EmptyRequest.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory EmptyRequest.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'EmptyRequest',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v1'),
      createEmptyInstance: create)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  EmptyRequest clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  EmptyRequest copyWith(void Function(EmptyRequest) updates) =>
      super.copyWith((message) => updates(message as EmptyRequest))
          as EmptyRequest;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static EmptyRequest create() => EmptyRequest._();
  @$core.override
  EmptyRequest createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static EmptyRequest getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<EmptyRequest>(create);
  static EmptyRequest? _defaultInstance;
}

class RevisionResponse extends $pb.GeneratedMessage {
  factory RevisionResponse({
    $core.String? revision,
  }) {
    final result = create();
    if (revision != null) result.revision = revision;
    return result;
  }

  RevisionResponse._();

  factory RevisionResponse.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory RevisionResponse.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'RevisionResponse',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v1'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'revision')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  RevisionResponse clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  RevisionResponse copyWith(void Function(RevisionResponse) updates) =>
      super.copyWith((message) => updates(message as RevisionResponse))
          as RevisionResponse;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static RevisionResponse create() => RevisionResponse._();
  @$core.override
  RevisionResponse createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static RevisionResponse getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<RevisionResponse>(create);
  static RevisionResponse? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get revision => $_getSZ(0);
  @$pb.TagNumber(1)
  set revision($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasRevision() => $_has(0);
  @$pb.TagNumber(1)
  void clearRevision() => $_clearField(1);
}

class BooleanResponse extends $pb.GeneratedMessage {
  factory BooleanResponse({
    $core.bool? value,
  }) {
    final result = create();
    if (value != null) result.value = value;
    return result;
  }

  BooleanResponse._();

  factory BooleanResponse.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory BooleanResponse.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'BooleanResponse',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v1'),
      createEmptyInstance: create)
    ..aOB(1, _omitFieldNames ? '' : 'value')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  BooleanResponse clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  BooleanResponse copyWith(void Function(BooleanResponse) updates) =>
      super.copyWith((message) => updates(message as BooleanResponse))
          as BooleanResponse;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static BooleanResponse create() => BooleanResponse._();
  @$core.override
  BooleanResponse createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static BooleanResponse getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<BooleanResponse>(create);
  static BooleanResponse? _defaultInstance;

  @$pb.TagNumber(1)
  $core.bool get value => $_getBF(0);
  @$pb.TagNumber(1)
  set value($core.bool value) => $_setBool(0, value);
  @$pb.TagNumber(1)
  $core.bool hasValue() => $_has(0);
  @$pb.TagNumber(1)
  void clearValue() => $_clearField(1);
}

class TaskStartedResponse extends $pb.GeneratedMessage {
  factory TaskStartedResponse({
    $core.String? taskId,
  }) {
    final result = create();
    if (taskId != null) result.taskId = taskId;
    return result;
  }

  TaskStartedResponse._();

  factory TaskStartedResponse.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory TaskStartedResponse.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'TaskStartedResponse',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v1'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'taskId')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  TaskStartedResponse clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  TaskStartedResponse copyWith(void Function(TaskStartedResponse) updates) =>
      super.copyWith((message) => updates(message as TaskStartedResponse))
          as TaskStartedResponse;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static TaskStartedResponse create() => TaskStartedResponse._();
  @$core.override
  TaskStartedResponse createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static TaskStartedResponse getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<TaskStartedResponse>(create);
  static TaskStartedResponse? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get taskId => $_getSZ(0);
  @$pb.TagNumber(1)
  set taskId($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasTaskId() => $_has(0);
  @$pb.TagNumber(1)
  void clearTaskId() => $_clearField(1);
}

class HandshakeRequest extends $pb.GeneratedMessage {
  factory HandshakeRequest({
    $core.String? webBuildVersion,
    $core.int? protocolMinVersion,
    $core.int? protocolMaxVersion,
  }) {
    final result = create();
    if (webBuildVersion != null) result.webBuildVersion = webBuildVersion;
    if (protocolMinVersion != null)
      result.protocolMinVersion = protocolMinVersion;
    if (protocolMaxVersion != null)
      result.protocolMaxVersion = protocolMaxVersion;
    return result;
  }

  HandshakeRequest._();

  factory HandshakeRequest.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory HandshakeRequest.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'HandshakeRequest',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v1'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'webBuildVersion')
    ..aI(2, _omitFieldNames ? '' : 'protocolMinVersion',
        fieldType: $pb.PbFieldType.OU3)
    ..aI(3, _omitFieldNames ? '' : 'protocolMaxVersion',
        fieldType: $pb.PbFieldType.OU3)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  HandshakeRequest clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  HandshakeRequest copyWith(void Function(HandshakeRequest) updates) =>
      super.copyWith((message) => updates(message as HandshakeRequest))
          as HandshakeRequest;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static HandshakeRequest create() => HandshakeRequest._();
  @$core.override
  HandshakeRequest createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static HandshakeRequest getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<HandshakeRequest>(create);
  static HandshakeRequest? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get webBuildVersion => $_getSZ(0);
  @$pb.TagNumber(1)
  set webBuildVersion($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasWebBuildVersion() => $_has(0);
  @$pb.TagNumber(1)
  void clearWebBuildVersion() => $_clearField(1);

  @$pb.TagNumber(2)
  $core.int get protocolMinVersion => $_getIZ(1);
  @$pb.TagNumber(2)
  set protocolMinVersion($core.int value) => $_setUnsignedInt32(1, value);
  @$pb.TagNumber(2)
  $core.bool hasProtocolMinVersion() => $_has(1);
  @$pb.TagNumber(2)
  void clearProtocolMinVersion() => $_clearField(2);

  @$pb.TagNumber(3)
  $core.int get protocolMaxVersion => $_getIZ(2);
  @$pb.TagNumber(3)
  set protocolMaxVersion($core.int value) => $_setUnsignedInt32(2, value);
  @$pb.TagNumber(3)
  $core.bool hasProtocolMaxVersion() => $_has(2);
  @$pb.TagNumber(3)
  void clearProtocolMaxVersion() => $_clearField(3);
}

class HandshakeResponse extends $pb.GeneratedMessage {
  factory HandshakeResponse({
    $core.int? selectedProtocolVersion,
    $core.String? platform,
    $core.Iterable<$core.String>? capabilities,
  }) {
    final result = create();
    if (selectedProtocolVersion != null)
      result.selectedProtocolVersion = selectedProtocolVersion;
    if (platform != null) result.platform = platform;
    if (capabilities != null) result.capabilities.addAll(capabilities);
    return result;
  }

  HandshakeResponse._();

  factory HandshakeResponse.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory HandshakeResponse.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'HandshakeResponse',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v1'),
      createEmptyInstance: create)
    ..aI(1, _omitFieldNames ? '' : 'selectedProtocolVersion',
        fieldType: $pb.PbFieldType.OU3)
    ..aOS(2, _omitFieldNames ? '' : 'platform')
    ..pPS(3, _omitFieldNames ? '' : 'capabilities')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  HandshakeResponse clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  HandshakeResponse copyWith(void Function(HandshakeResponse) updates) =>
      super.copyWith((message) => updates(message as HandshakeResponse))
          as HandshakeResponse;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static HandshakeResponse create() => HandshakeResponse._();
  @$core.override
  HandshakeResponse createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static HandshakeResponse getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<HandshakeResponse>(create);
  static HandshakeResponse? _defaultInstance;

  @$pb.TagNumber(1)
  $core.int get selectedProtocolVersion => $_getIZ(0);
  @$pb.TagNumber(1)
  set selectedProtocolVersion($core.int value) => $_setUnsignedInt32(0, value);
  @$pb.TagNumber(1)
  $core.bool hasSelectedProtocolVersion() => $_has(0);
  @$pb.TagNumber(1)
  void clearSelectedProtocolVersion() => $_clearField(1);

  @$pb.TagNumber(2)
  $core.String get platform => $_getSZ(1);
  @$pb.TagNumber(2)
  set platform($core.String value) => $_setString(1, value);
  @$pb.TagNumber(2)
  $core.bool hasPlatform() => $_has(1);
  @$pb.TagNumber(2)
  void clearPlatform() => $_clearField(2);

  @$pb.TagNumber(3)
  $pb.PbList<$core.String> get capabilities => $_getList(2);
}

class QrLoginResponse extends $pb.GeneratedMessage {
  factory QrLoginResponse({
    $core.String? qrResourceId,
    $fixnum.Int64? expiresAtMs,
  }) {
    final result = create();
    if (qrResourceId != null) result.qrResourceId = qrResourceId;
    if (expiresAtMs != null) result.expiresAtMs = expiresAtMs;
    return result;
  }

  QrLoginResponse._();

  factory QrLoginResponse.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory QrLoginResponse.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'QrLoginResponse',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v1'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'qrResourceId')
    ..a<$fixnum.Int64>(
        2, _omitFieldNames ? '' : 'expiresAtMs', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  QrLoginResponse clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  QrLoginResponse copyWith(void Function(QrLoginResponse) updates) =>
      super.copyWith((message) => updates(message as QrLoginResponse))
          as QrLoginResponse;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static QrLoginResponse create() => QrLoginResponse._();
  @$core.override
  QrLoginResponse createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static QrLoginResponse getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<QrLoginResponse>(create);
  static QrLoginResponse? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get qrResourceId => $_getSZ(0);
  @$pb.TagNumber(1)
  set qrResourceId($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasQrResourceId() => $_has(0);
  @$pb.TagNumber(1)
  void clearQrResourceId() => $_clearField(1);

  @$pb.TagNumber(2)
  $fixnum.Int64 get expiresAtMs => $_getI64(1);
  @$pb.TagNumber(2)
  set expiresAtMs($fixnum.Int64 value) => $_setInt64(1, value);
  @$pb.TagNumber(2)
  $core.bool hasExpiresAtMs() => $_has(1);
  @$pb.TagNumber(2)
  void clearExpiresAtMs() => $_clearField(2);
}

class SearchVideosRequest extends $pb.GeneratedMessage {
  factory SearchVideosRequest({
    $core.String? query,
    $core.String? cursor,
  }) {
    final result = create();
    if (query != null) result.query = query;
    if (cursor != null) result.cursor = cursor;
    return result;
  }

  SearchVideosRequest._();

  factory SearchVideosRequest.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory SearchVideosRequest.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'SearchVideosRequest',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v1'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'query')
    ..aOS(2, _omitFieldNames ? '' : 'cursor')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  SearchVideosRequest clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  SearchVideosRequest copyWith(void Function(SearchVideosRequest) updates) =>
      super.copyWith((message) => updates(message as SearchVideosRequest))
          as SearchVideosRequest;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static SearchVideosRequest create() => SearchVideosRequest._();
  @$core.override
  SearchVideosRequest createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static SearchVideosRequest getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<SearchVideosRequest>(create);
  static SearchVideosRequest? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get query => $_getSZ(0);
  @$pb.TagNumber(1)
  set query($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasQuery() => $_has(0);
  @$pb.TagNumber(1)
  void clearQuery() => $_clearField(1);

  @$pb.TagNumber(2)
  $core.String get cursor => $_getSZ(1);
  @$pb.TagNumber(2)
  set cursor($core.String value) => $_setString(1, value);
  @$pb.TagNumber(2)
  $core.bool hasCursor() => $_has(1);
  @$pb.TagNumber(2)
  void clearCursor() => $_clearField(2);
}

class VideoByIdRequest extends $pb.GeneratedMessage {
  factory VideoByIdRequest({
    $core.String? videoId,
  }) {
    final result = create();
    if (videoId != null) result.videoId = videoId;
    return result;
  }

  VideoByIdRequest._();

  factory VideoByIdRequest.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory VideoByIdRequest.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'VideoByIdRequest',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v1'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'videoId')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  VideoByIdRequest clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  VideoByIdRequest copyWith(void Function(VideoByIdRequest) updates) =>
      super.copyWith((message) => updates(message as VideoByIdRequest))
          as VideoByIdRequest;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static VideoByIdRequest create() => VideoByIdRequest._();
  @$core.override
  VideoByIdRequest createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static VideoByIdRequest getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<VideoByIdRequest>(create);
  static VideoByIdRequest? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get videoId => $_getSZ(0);
  @$pb.TagNumber(1)
  set videoId($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasVideoId() => $_has(0);
  @$pb.TagNumber(1)
  void clearVideoId() => $_clearField(1);
}

class CreateFolderRequest extends $pb.GeneratedMessage {
  factory CreateFolderRequest({
    $core.String? name,
    $core.String? parentId,
  }) {
    final result = create();
    if (name != null) result.name = name;
    if (parentId != null) result.parentId = parentId;
    return result;
  }

  CreateFolderRequest._();

  factory CreateFolderRequest.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory CreateFolderRequest.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'CreateFolderRequest',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v1'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'name')
    ..aOS(2, _omitFieldNames ? '' : 'parentId')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  CreateFolderRequest clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  CreateFolderRequest copyWith(void Function(CreateFolderRequest) updates) =>
      super.copyWith((message) => updates(message as CreateFolderRequest))
          as CreateFolderRequest;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static CreateFolderRequest create() => CreateFolderRequest._();
  @$core.override
  CreateFolderRequest createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static CreateFolderRequest getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<CreateFolderRequest>(create);
  static CreateFolderRequest? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get name => $_getSZ(0);
  @$pb.TagNumber(1)
  set name($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasName() => $_has(0);
  @$pb.TagNumber(1)
  void clearName() => $_clearField(1);

  @$pb.TagNumber(2)
  $core.String get parentId => $_getSZ(1);
  @$pb.TagNumber(2)
  set parentId($core.String value) => $_setString(1, value);
  @$pb.TagNumber(2)
  $core.bool hasParentId() => $_has(1);
  @$pb.TagNumber(2)
  void clearParentId() => $_clearField(2);
}

class NodeIdRequest extends $pb.GeneratedMessage {
  factory NodeIdRequest({
    $core.String? nodeId,
  }) {
    final result = create();
    if (nodeId != null) result.nodeId = nodeId;
    return result;
  }

  NodeIdRequest._();

  factory NodeIdRequest.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory NodeIdRequest.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'NodeIdRequest',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v1'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'nodeId')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  NodeIdRequest clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  NodeIdRequest copyWith(void Function(NodeIdRequest) updates) =>
      super.copyWith((message) => updates(message as NodeIdRequest))
          as NodeIdRequest;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static NodeIdRequest create() => NodeIdRequest._();
  @$core.override
  NodeIdRequest createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static NodeIdRequest getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<NodeIdRequest>(create);
  static NodeIdRequest? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get nodeId => $_getSZ(0);
  @$pb.TagNumber(1)
  set nodeId($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasNodeId() => $_has(0);
  @$pb.TagNumber(1)
  void clearNodeId() => $_clearField(1);
}

class FolderVideoRequest extends $pb.GeneratedMessage {
  factory FolderVideoRequest({
    $core.String? folderId,
    $core.String? videoId,
  }) {
    final result = create();
    if (folderId != null) result.folderId = folderId;
    if (videoId != null) result.videoId = videoId;
    return result;
  }

  FolderVideoRequest._();

  factory FolderVideoRequest.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory FolderVideoRequest.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'FolderVideoRequest',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v1'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'folderId')
    ..aOS(2, _omitFieldNames ? '' : 'videoId')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  FolderVideoRequest clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  FolderVideoRequest copyWith(void Function(FolderVideoRequest) updates) =>
      super.copyWith((message) => updates(message as FolderVideoRequest))
          as FolderVideoRequest;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static FolderVideoRequest create() => FolderVideoRequest._();
  @$core.override
  FolderVideoRequest createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static FolderVideoRequest getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<FolderVideoRequest>(create);
  static FolderVideoRequest? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get folderId => $_getSZ(0);
  @$pb.TagNumber(1)
  set folderId($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasFolderId() => $_has(0);
  @$pb.TagNumber(1)
  void clearFolderId() => $_clearField(1);

  @$pb.TagNumber(2)
  $core.String get videoId => $_getSZ(1);
  @$pb.TagNumber(2)
  set videoId($core.String value) => $_setString(1, value);
  @$pb.TagNumber(2)
  $core.bool hasVideoId() => $_has(1);
  @$pb.TagNumber(2)
  void clearVideoId() => $_clearField(2);
}

class RenameNodeRequest extends $pb.GeneratedMessage {
  factory RenameNodeRequest({
    $core.String? nodeId,
    $core.String? name,
  }) {
    final result = create();
    if (nodeId != null) result.nodeId = nodeId;
    if (name != null) result.name = name;
    return result;
  }

  RenameNodeRequest._();

  factory RenameNodeRequest.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory RenameNodeRequest.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'RenameNodeRequest',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v1'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'nodeId')
    ..aOS(2, _omitFieldNames ? '' : 'name')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  RenameNodeRequest clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  RenameNodeRequest copyWith(void Function(RenameNodeRequest) updates) =>
      super.copyWith((message) => updates(message as RenameNodeRequest))
          as RenameNodeRequest;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static RenameNodeRequest create() => RenameNodeRequest._();
  @$core.override
  RenameNodeRequest createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static RenameNodeRequest getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<RenameNodeRequest>(create);
  static RenameNodeRequest? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get nodeId => $_getSZ(0);
  @$pb.TagNumber(1)
  set nodeId($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasNodeId() => $_has(0);
  @$pb.TagNumber(1)
  void clearNodeId() => $_clearField(1);

  @$pb.TagNumber(2)
  $core.String get name => $_getSZ(1);
  @$pb.TagNumber(2)
  set name($core.String value) => $_setString(1, value);
  @$pb.TagNumber(2)
  $core.bool hasName() => $_has(1);
  @$pb.TagNumber(2)
  void clearName() => $_clearField(2);
}

class CreatePlayerRequest extends $pb.GeneratedMessage {
  factory CreatePlayerRequest({
    $core.String? videoId,
    $core.String? partId,
  }) {
    final result = create();
    if (videoId != null) result.videoId = videoId;
    if (partId != null) result.partId = partId;
    return result;
  }

  CreatePlayerRequest._();

  factory CreatePlayerRequest.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory CreatePlayerRequest.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'CreatePlayerRequest',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v1'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'videoId')
    ..aOS(2, _omitFieldNames ? '' : 'partId')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  CreatePlayerRequest clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  CreatePlayerRequest copyWith(void Function(CreatePlayerRequest) updates) =>
      super.copyWith((message) => updates(message as CreatePlayerRequest))
          as CreatePlayerRequest;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static CreatePlayerRequest create() => CreatePlayerRequest._();
  @$core.override
  CreatePlayerRequest createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static CreatePlayerRequest getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<CreatePlayerRequest>(create);
  static CreatePlayerRequest? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get videoId => $_getSZ(0);
  @$pb.TagNumber(1)
  set videoId($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasVideoId() => $_has(0);
  @$pb.TagNumber(1)
  void clearVideoId() => $_clearField(1);

  @$pb.TagNumber(2)
  $core.String get partId => $_getSZ(1);
  @$pb.TagNumber(2)
  set partId($core.String value) => $_setString(1, value);
  @$pb.TagNumber(2)
  $core.bool hasPartId() => $_has(1);
  @$pb.TagNumber(2)
  void clearPartId() => $_clearField(2);
}

class UpdatePlaybackRequest extends $pb.GeneratedMessage {
  factory UpdatePlaybackRequest({
    $fixnum.Int64? positionMs,
    $core.bool? playing,
  }) {
    final result = create();
    if (positionMs != null) result.positionMs = positionMs;
    if (playing != null) result.playing = playing;
    return result;
  }

  UpdatePlaybackRequest._();

  factory UpdatePlaybackRequest.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory UpdatePlaybackRequest.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'UpdatePlaybackRequest',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v1'),
      createEmptyInstance: create)
    ..a<$fixnum.Int64>(
        1, _omitFieldNames ? '' : 'positionMs', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..aOB(2, _omitFieldNames ? '' : 'playing')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  UpdatePlaybackRequest clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  UpdatePlaybackRequest copyWith(
          void Function(UpdatePlaybackRequest) updates) =>
      super.copyWith((message) => updates(message as UpdatePlaybackRequest))
          as UpdatePlaybackRequest;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static UpdatePlaybackRequest create() => UpdatePlaybackRequest._();
  @$core.override
  UpdatePlaybackRequest createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static UpdatePlaybackRequest getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<UpdatePlaybackRequest>(create);
  static UpdatePlaybackRequest? _defaultInstance;

  @$pb.TagNumber(1)
  $fixnum.Int64 get positionMs => $_getI64(0);
  @$pb.TagNumber(1)
  set positionMs($fixnum.Int64 value) => $_setInt64(0, value);
  @$pb.TagNumber(1)
  $core.bool hasPositionMs() => $_has(0);
  @$pb.TagNumber(1)
  void clearPositionMs() => $_clearField(1);

  @$pb.TagNumber(2)
  $core.bool get playing => $_getBF(1);
  @$pb.TagNumber(2)
  set playing($core.bool value) => $_setBool(1, value);
  @$pb.TagNumber(2)
  $core.bool hasPlaying() => $_has(1);
  @$pb.TagNumber(2)
  void clearPlaying() => $_clearField(2);
}

class ChangeQualityRequest extends $pb.GeneratedMessage {
  factory ChangeQualityRequest({
    $core.int? quality,
  }) {
    final result = create();
    if (quality != null) result.quality = quality;
    return result;
  }

  ChangeQualityRequest._();

  factory ChangeQualityRequest.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory ChangeQualityRequest.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'ChangeQualityRequest',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v1'),
      createEmptyInstance: create)
    ..aI(1, _omitFieldNames ? '' : 'quality', fieldType: $pb.PbFieldType.OU3)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  ChangeQualityRequest clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  ChangeQualityRequest copyWith(void Function(ChangeQualityRequest) updates) =>
      super.copyWith((message) => updates(message as ChangeQualityRequest))
          as ChangeQualityRequest;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static ChangeQualityRequest create() => ChangeQualityRequest._();
  @$core.override
  ChangeQualityRequest createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static ChangeQualityRequest getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<ChangeQualityRequest>(create);
  static ChangeQualityRequest? _defaultInstance;

  @$pb.TagNumber(1)
  $core.int get quality => $_getIZ(0);
  @$pb.TagNumber(1)
  set quality($core.int value) => $_setUnsignedInt32(0, value);
  @$pb.TagNumber(1)
  $core.bool hasQuality() => $_has(0);
  @$pb.TagNumber(1)
  void clearQuality() => $_clearField(1);
}

class SetAudioModeRequest extends $pb.GeneratedMessage {
  factory SetAudioModeRequest({
    $core.String? audioMode,
  }) {
    final result = create();
    if (audioMode != null) result.audioMode = audioMode;
    return result;
  }

  SetAudioModeRequest._();

  factory SetAudioModeRequest.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory SetAudioModeRequest.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'SetAudioModeRequest',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v1'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'audioMode')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  SetAudioModeRequest clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  SetAudioModeRequest copyWith(void Function(SetAudioModeRequest) updates) =>
      super.copyWith((message) => updates(message as SetAudioModeRequest))
          as SetAudioModeRequest;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static SetAudioModeRequest create() => SetAudioModeRequest._();
  @$core.override
  SetAudioModeRequest createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static SetAudioModeRequest getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<SetAudioModeRequest>(create);
  static SetAudioModeRequest? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get audioMode => $_getSZ(0);
  @$pb.TagNumber(1)
  set audioMode($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasAudioMode() => $_has(0);
  @$pb.TagNumber(1)
  void clearAudioMode() => $_clearField(1);
}

class ModelIdRequest extends $pb.GeneratedMessage {
  factory ModelIdRequest({
    $core.String? modelId,
  }) {
    final result = create();
    if (modelId != null) result.modelId = modelId;
    return result;
  }

  ModelIdRequest._();

  factory ModelIdRequest.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory ModelIdRequest.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'ModelIdRequest',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v1'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'modelId')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  ModelIdRequest clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  ModelIdRequest copyWith(void Function(ModelIdRequest) updates) =>
      super.copyWith((message) => updates(message as ModelIdRequest))
          as ModelIdRequest;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static ModelIdRequest create() => ModelIdRequest._();
  @$core.override
  ModelIdRequest createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static ModelIdRequest getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<ModelIdRequest>(create);
  static ModelIdRequest? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get modelId => $_getSZ(0);
  @$pb.TagNumber(1)
  set modelId($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasModelId() => $_has(0);
  @$pb.TagNumber(1)
  void clearModelId() => $_clearField(1);
}

class TaskIdRequest extends $pb.GeneratedMessage {
  factory TaskIdRequest({
    $core.String? taskId,
  }) {
    final result = create();
    if (taskId != null) result.taskId = taskId;
    return result;
  }

  TaskIdRequest._();

  factory TaskIdRequest.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory TaskIdRequest.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'TaskIdRequest',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v1'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'taskId')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  TaskIdRequest clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  TaskIdRequest copyWith(void Function(TaskIdRequest) updates) =>
      super.copyWith((message) => updates(message as TaskIdRequest))
          as TaskIdRequest;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static TaskIdRequest create() => TaskIdRequest._();
  @$core.override
  TaskIdRequest createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static TaskIdRequest getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<TaskIdRequest>(create);
  static TaskIdRequest? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get taskId => $_getSZ(0);
  @$pb.TagNumber(1)
  set taskId($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasTaskId() => $_has(0);
  @$pb.TagNumber(1)
  void clearTaskId() => $_clearField(1);
}

class ClearCacheResponse extends $pb.GeneratedMessage {
  factory ClearCacheResponse({
    $fixnum.Int64? clearedBytes,
  }) {
    final result = create();
    if (clearedBytes != null) result.clearedBytes = clearedBytes;
    return result;
  }

  ClearCacheResponse._();

  factory ClearCacheResponse.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory ClearCacheResponse.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'ClearCacheResponse',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v1'),
      createEmptyInstance: create)
    ..a<$fixnum.Int64>(
        1, _omitFieldNames ? '' : 'clearedBytes', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  ClearCacheResponse clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  ClearCacheResponse copyWith(void Function(ClearCacheResponse) updates) =>
      super.copyWith((message) => updates(message as ClearCacheResponse))
          as ClearCacheResponse;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static ClearCacheResponse create() => ClearCacheResponse._();
  @$core.override
  ClearCacheResponse createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static ClearCacheResponse getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<ClearCacheResponse>(create);
  static ClearCacheResponse? _defaultInstance;

  @$pb.TagNumber(1)
  $fixnum.Int64 get clearedBytes => $_getI64(0);
  @$pb.TagNumber(1)
  set clearedBytes($fixnum.Int64 value) => $_setInt64(0, value);
  @$pb.TagNumber(1)
  $core.bool hasClearedBytes() => $_has(0);
  @$pb.TagNumber(1)
  void clearClearedBytes() => $_clearField(1);
}

/// V0 uses a string method name with JSON-encoded typed bodies. Electron and
/// Flutter therefore share one schema while retaining language-native codegen.
class HybridRequestEnvelope extends $pb.GeneratedMessage {
  factory HybridRequestEnvelope({
    $core.String? requestId,
    $core.String? method,
    $core.String? payloadJson,
    $core.int? protocolVersion,
  }) {
    final result = create();
    if (requestId != null) result.requestId = requestId;
    if (method != null) result.method = method;
    if (payloadJson != null) result.payloadJson = payloadJson;
    if (protocolVersion != null) result.protocolVersion = protocolVersion;
    return result;
  }

  HybridRequestEnvelope._();

  factory HybridRequestEnvelope.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory HybridRequestEnvelope.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'HybridRequestEnvelope',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v1'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'requestId')
    ..aOS(2, _omitFieldNames ? '' : 'method')
    ..aOS(3, _omitFieldNames ? '' : 'payloadJson')
    ..aI(4, _omitFieldNames ? '' : 'protocolVersion',
        fieldType: $pb.PbFieldType.OU3)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  HybridRequestEnvelope clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  HybridRequestEnvelope copyWith(
          void Function(HybridRequestEnvelope) updates) =>
      super.copyWith((message) => updates(message as HybridRequestEnvelope))
          as HybridRequestEnvelope;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static HybridRequestEnvelope create() => HybridRequestEnvelope._();
  @$core.override
  HybridRequestEnvelope createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static HybridRequestEnvelope getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<HybridRequestEnvelope>(create);
  static HybridRequestEnvelope? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get requestId => $_getSZ(0);
  @$pb.TagNumber(1)
  set requestId($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasRequestId() => $_has(0);
  @$pb.TagNumber(1)
  void clearRequestId() => $_clearField(1);

  @$pb.TagNumber(2)
  $core.String get method => $_getSZ(1);
  @$pb.TagNumber(2)
  set method($core.String value) => $_setString(1, value);
  @$pb.TagNumber(2)
  $core.bool hasMethod() => $_has(1);
  @$pb.TagNumber(2)
  void clearMethod() => $_clearField(2);

  @$pb.TagNumber(3)
  $core.String get payloadJson => $_getSZ(2);
  @$pb.TagNumber(3)
  set payloadJson($core.String value) => $_setString(2, value);
  @$pb.TagNumber(3)
  $core.bool hasPayloadJson() => $_has(2);
  @$pb.TagNumber(3)
  void clearPayloadJson() => $_clearField(3);

  @$pb.TagNumber(4)
  $core.int get protocolVersion => $_getIZ(3);
  @$pb.TagNumber(4)
  set protocolVersion($core.int value) => $_setUnsignedInt32(3, value);
  @$pb.TagNumber(4)
  $core.bool hasProtocolVersion() => $_has(3);
  @$pb.TagNumber(4)
  void clearProtocolVersion() => $_clearField(4);
}

class HybridResponseEnvelope extends $pb.GeneratedMessage {
  factory HybridResponseEnvelope({
    $core.String? requestId,
    $core.String? resultJson,
    HybridErrorDto? error,
    $core.int? protocolVersion,
  }) {
    final result = create();
    if (requestId != null) result.requestId = requestId;
    if (resultJson != null) result.resultJson = resultJson;
    if (error != null) result.error = error;
    if (protocolVersion != null) result.protocolVersion = protocolVersion;
    return result;
  }

  HybridResponseEnvelope._();

  factory HybridResponseEnvelope.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromBuffer(data, registry);
  factory HybridResponseEnvelope.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      create()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'HybridResponseEnvelope',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'miaobb.v1'),
      createEmptyInstance: create)
    ..aOS(1, _omitFieldNames ? '' : 'requestId')
    ..aOS(2, _omitFieldNames ? '' : 'resultJson')
    ..aOM<HybridErrorDto>(3, _omitFieldNames ? '' : 'error',
        subBuilder: HybridErrorDto.create)
    ..aI(4, _omitFieldNames ? '' : 'protocolVersion',
        fieldType: $pb.PbFieldType.OU3)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  HybridResponseEnvelope clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  HybridResponseEnvelope copyWith(
          void Function(HybridResponseEnvelope) updates) =>
      super.copyWith((message) => updates(message as HybridResponseEnvelope))
          as HybridResponseEnvelope;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  static HybridResponseEnvelope create() => HybridResponseEnvelope._();
  @$core.override
  HybridResponseEnvelope createEmptyInstance() => create();
  @$core.pragma('dart2js:noInline')
  static HybridResponseEnvelope getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<HybridResponseEnvelope>(create);
  static HybridResponseEnvelope? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get requestId => $_getSZ(0);
  @$pb.TagNumber(1)
  set requestId($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasRequestId() => $_has(0);
  @$pb.TagNumber(1)
  void clearRequestId() => $_clearField(1);

  @$pb.TagNumber(2)
  $core.String get resultJson => $_getSZ(1);
  @$pb.TagNumber(2)
  set resultJson($core.String value) => $_setString(1, value);
  @$pb.TagNumber(2)
  $core.bool hasResultJson() => $_has(1);
  @$pb.TagNumber(2)
  void clearResultJson() => $_clearField(2);

  @$pb.TagNumber(3)
  HybridErrorDto get error => $_getN(2);
  @$pb.TagNumber(3)
  set error(HybridErrorDto value) => $_setField(3, value);
  @$pb.TagNumber(3)
  $core.bool hasError() => $_has(2);
  @$pb.TagNumber(3)
  void clearError() => $_clearField(3);
  @$pb.TagNumber(3)
  HybridErrorDto ensureError() => $_ensure(2);

  @$pb.TagNumber(4)
  $core.int get protocolVersion => $_getIZ(3);
  @$pb.TagNumber(4)
  set protocolVersion($core.int value) => $_setUnsignedInt32(3, value);
  @$pb.TagNumber(4)
  $core.bool hasProtocolVersion() => $_has(3);
  @$pb.TagNumber(4)
  void clearProtocolVersion() => $_clearField(4);
}

const $core.bool _omitFieldNames =
    $core.bool.fromEnvironment('protobuf.omit_field_names');
const $core.bool _omitMessageNames =
    $core.bool.fromEnvironment('protobuf.omit_message_names');
