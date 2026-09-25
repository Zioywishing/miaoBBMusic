class NativeHostException implements Exception {
  const NativeHostException({
    required this.code,
    required this.category,
    required this.retryable,
  });

  final String code;
  final String category;
  final bool retryable;

  Map<String, Object?> toJson() => <String, Object?>{
    'code': code,
    'category': category,
    'retryable': retryable,
    'traceId': 'flutter-mock-$code',
  };
}

typedef NativeEventSink = void Function(Map<String, Object?> event);

class NativeMockHost {
  NativeMockHost({NativeEventSink? onEvent})
    : _onEvent = onEvent ?? _ignoreEvent;

  final NativeEventSink _onEvent;
  int _revision = 1;
  int _sequence = 0;
  int _folderSequence = 0;
  final List<Map<String, Object?>> _videos =
      List<Map<String, Object?>>.generate(
        12,
        (int index) => <String, Object?>{
          'id': 'video-${index + 1}',
          'bvid': 'BV1MOCK${(index + 1).toString().padLeft(3, '0')}',
          'title': <String>['晴天 · 现场版', '一路向北 · Live', '夜曲 · 乐队现场'][index % 3],
          'creator': <String>['音乐现场', '城市留声机', '深夜放映室'][index % 3],
          'durationMs': 240000 + index * 3000,
          'playCount': 1257000 - index * 61000,
          'coverResourceId': 'mock-cover-${index + 1}',
          'tone': <String>[
            'blue',
            'pink',
            'yellow',
            'cyan',
            'violet',
            'orange',
          ][index % 6],
        },
      );
  late final Map<String, Object?> _snapshot = <String, Object?>{
    'platform': 'mobile',
    'auth': <String, Object?>{
      'status': 'authenticated',
      'user': <String, Object?>{
        'id': 'user-1',
        'name': '喵春',
        'avatarResourceId': 'mock-avatar-1',
      },
    },
    'favorites': <String, Object?>{
      'id': 'root',
      'name': '本地收藏',
      'videoIds': <String>[],
      'children': <Map<String, Object?>>[
        <String, Object?>{
          'id': 'folder-ktv',
          'name': 'KTV 必点',
          'videoIds': <String>['video-1'],
          'children': <Map<String, Object?>>[],
        },
      ],
    },
    'models': <Map<String, Object?>>[
      <String, Object?>{
        'id': 'uvr-karaoke-fast',
        'name': 'UVR Karaoke Fast',
        'version': '94440723',
        'sizeBytes': 29704436,
        'status': 'available',
        'progressPermille': 0,
      },
      <String, Object?>{
        'id': 'uvr-karaoke-v2',
        'name': 'UVR Karaoke 2',
        'version': '94440723',
        'sizeBytes': 52786726,
        'status': 'available',
        'progressPermille': 0,
      },
      <String, Object?>{
        'id': 'uvr-inst-hq3',
        'name': 'UVR Instrumental HQ 3',
        'version': '94440723',
        'sizeBytes': 66759214,
        'status': 'available',
        'progressPermille': 0,
      },
    ],
    'settings': <String, Object?>{
      'wifiOnly': true,
      'resumePlayback': true,
      'autoProfile': true,
      'followSystem': true,
    },
    'tasks': <Map<String, Object?>>[],
    'player': null,
    'revision': '1',
  };

  Future<Map<String, Object?>> request(
    String method,
    Map<String, Object?> payload,
  ) async {
    switch (method) {
      case 'system.handshake':
        return <String, Object?>{
          'selectedProtocolVersion': 1,
          'platform': 'mobile',
          'capabilities': <String>[
            'auth',
            'search',
            'favorites',
            'player',
            'separation',
            'models',
            'settings',
          ],
        };
      case 'app.getBootstrapSnapshot':
        return _snapshot;
      case 'auth.startQrLogin':
        _snapshot['auth'] = <String, Object?>{
          'status': 'waiting',
          'user': null,
        };
        _changed('auth.stateChanged', _snapshot['auth']);
        return <String, Object?>{
          'qrResourceId': 'mock-qr-code',
          'expiresAtMs': DateTime.now().millisecondsSinceEpoch + 180000,
        };
      case 'auth.pollQrLogin':
        final Map<String, Object?> auth = <String, Object?>{
          'status': 'authenticated',
          'user': <String, Object?>{
            'id': 'user-1',
            'name': '喵春',
            'avatarResourceId': 'mock-avatar-1',
          },
        };
        _snapshot['auth'] = auth;
        _changed('auth.stateChanged', auth);
        return auth;
      case 'auth.logout':
        final Map<String, Object?> auth = <String, Object?>{
          'status': 'anonymous',
          'user': null,
        };
        _snapshot['auth'] = auth;
        _changed('auth.stateChanged', auth);
        return auth;
      case 'search.videos':
        final int page = payload['cursor'] == 'page-2' ? 1 : 0;
        return <String, Object?>{
          'items': _videos.sublist(page * 6, page * 6 + 6),
          'nextCursor': page == 0 ? 'page-2' : '',
          'total': _videos.length,
        };
      case 'video.getDetail':
        final Map<String, Object?> video = _video(
          payload['videoId']! as String,
        );
        return <String, Object?>{
          ...video,
          'description': '适合跟唱的现场版本。',
          'parts': <Map<String, Object?>>[
            <String, Object?>{
              'id': '${video['id']}-part-1',
              'title': '完整现场版',
              'durationMs': video['durationMs'],
            },
          ],
        };
      case 'favorite.createFolder':
        final Map<String, Object?>? parent = _findNode(
          _snapshot['favorites']! as Map<String, Object?>,
          payload['parentId']! as String,
        );
        if (parent == null) {
          throw const NativeHostException(
            code: 'FOLDER_NOT_FOUND',
            category: 'storage',
            retryable: false,
          );
        }
        final String nodeId = 'flutter-folder-${++_folderSequence}';
        (parent['children']! as List<Map<String, Object?>>)
            .add(<String, Object?>{
              'id': nodeId,
              'name': (payload['name']! as String).trim(),
              'children': <Map<String, Object?>>[],
              'videoIds': <String>[],
            });
        return <String, Object?>{
          'nodeId': nodeId,
          'revision': _changed('favorite.treeChanged', _snapshot['favorites']),
        };
      case 'favorite.addVideo':
      case 'favorite.removeVideo':
      case 'favorite.renameNode':
      case 'favorite.deleteNode':
        return <String, Object?>{
          'revision': _changed('favorite.treeChanged', _snapshot['favorites']),
        };
      case 'player.createSession':
        final Map<String, Object?> video = _video(
          payload['videoId']! as String,
        );
        final Map<String, Object?> player = <String, Object?>{
          'id': 'player-${video['id']}',
          'videoId': video['id'],
          'partId': payload['partId'],
          'title': video['title'],
          'creator': video['creator'],
          'durationMs': video['durationMs'],
          'positionMs': 0,
          'playing': true,
          'quality': 80,
          'audioMode': 'original',
          'mediaUrl': '',
        };
        _snapshot['player'] = player;
        _changed('player.sessionChanged', player);
        return player;
      case 'player.updatePlaybackState':
        final Map<String, Object?> player =
            _snapshot['player']! as Map<String, Object?>;
        player.addAll(payload);
        _changed('player.sessionChanged', player);
        return player;
      case 'player.changeQuality':
        final Map<String, Object?> player =
            _snapshot['player']! as Map<String, Object?>;
        player['quality'] = payload['quality'];
        return player;
      case 'player.setAudioMode':
        final Map<String, Object?> player =
            _snapshot['player']! as Map<String, Object?>;
        player['audioMode'] = payload['audioMode'];
        return player;
      case 'model.install':
        final List<Map<String, Object?>> models =
            _snapshot['models']! as List<Map<String, Object?>>;
        for (final Map<String, Object?> model in models) {
          final bool selected = model['id'] == payload['modelId'];
          model['status'] = selected ? 'installed' : 'available';
          model['progressPermille'] = selected ? 1000 : 0;
        }
        final Map<String, Object?> model = models.firstWhere(
          (Map<String, Object?> model) => model['id'] == payload['modelId'],
        );
        _changed('model.progressChanged', model);
        return <String, Object?>{'taskId': 'flutter-model-task'};
      case 'model.remove':
        (_snapshot['models']! as List<Map<String, Object?>>).firstWhere(
          (Map<String, Object?> model) => model['id'] == payload['modelId'],
        )['status'] = 'available';
        return <String, Object?>{'removed': true};
      case 'separation.start':
        return <String, Object?>{'taskId': 'flutter-separation-task'};
      case 'separation.cancel':
        return <String, Object?>{'cancelled': true};
      case 'settings.update':
        final Map<String, Object?> settings =
            _snapshot['settings']! as Map<String, Object?>;
        settings.addAll(payload);
        _changed('settings.changed', settings);
        return settings;
      case 'cache.clear':
        return <String, Object?>{'clearedBytes': 386000000};
      default:
        throw const NativeHostException(
          code: 'METHOD_NOT_FOUND',
          category: 'validation',
          retryable: false,
        );
    }
  }

  Map<String, Object?> _video(String videoId) => _videos.firstWhere(
    (Map<String, Object?> video) => video['id'] == videoId,
    orElse: () => _videos.first,
  );

  Map<String, Object?>? _findNode(Map<String, Object?> node, String nodeId) {
    if (node['id'] == nodeId) return node;
    for (final Map<String, Object?> child
        in node['children']! as List<Map<String, Object?>>) {
      final Map<String, Object?>? found = _findNode(child, nodeId);
      if (found != null) return found;
    }
    return null;
  }

  String _changed(String topic, Object? payload) {
    final String revision = (++_revision).toString();
    _snapshot['revision'] = revision;
    _onEvent(<String, Object?>{
      'eventId': 'flutter-event-$revision',
      'sequence': (++_sequence).toString(),
      'topic': topic,
      'payload': payload,
    });
    return revision;
  }

  static void _ignoreEvent(Map<String, Object?> event) {}
}
