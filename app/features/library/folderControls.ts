import type { Fields } from '../../utils/scalars';
import { folderPolicy } from './policy';

export type FolderEvent =
  | { op: 'folderControls'; scope: 'local'; picker: boolean; hasVideos: boolean }
  | { op: 'folderControls'; scope: 'cloud' }
  | { op: 'localFolders'; picker: boolean; items: { root: boolean; checked: boolean }[] };

const pick = (checked: boolean) => ({
  id: checked ? 'detach' : 'attach',
  label: checked ? '取消收藏' : '收藏',
});
const rename = { id: 'rename', label: '重命名', prompt: '收藏夹新名称' };
const copy = { id: 'copy', label: '复制到此' };
const move = { id: 'move', label: '移到此处', prompt: '将视频移动到“{name}”？' };
const removeLocal = { id: 'removeLocal', label: '移除', prompt: '从当前收藏夹移除这个视频？' };

export function folderControls(event: FolderEvent) {
  if (event.op === 'localFolders')
    return event.items.map(({ root, checked }) =>
      event.picker
        ? [pick(checked)]
        : root
          ? []
          : [
              rename,
              { id: 'delete', label: '删除', prompt: '删除“{name}”和其中的所有收藏及子收藏夹？' },
            ],
    );
  if (event.scope === 'cloud')
    return [
      { id: 'private', label: '新建私密收藏夹', prompt: '私密收藏夹名称' },
      { id: 'public', label: '新建公开收藏夹', prompt: '公开收藏夹名称' },
    ];
  return {
    create: { id: 'new', label: '新建收藏夹', prompt: '收藏夹名称' },
    menu: event.picker
      ? []
      : [
          {
            id: 'backup',
            label: '导出全部备份 (.json)',
            prompt: '保存到新的 .json 文件，输入完整路径',
          },
          {
            id: 'restore',
            label: '导入备份 (.json)',
            prompt: '输入要合并的 .json 备份文件完整路径',
          },
          ...(event.hasVideos
            ? [
                {
                  id: 'playlist',
                  label: '导出播放列表',
                  prompt: '保存到新的 .m3u8 文件，输入完整路径',
                },
              ]
            : []),
        ],
    item: removeLocal,
  };
}

export function remoteFolder(params: Fields, folder: Fields) {
  const rule = folderPolicy(params, folder);
  const visibility = folder.isPrivate === true ? '公开' : '私密';
  const actions = (() => {
    switch (rule.mode) {
      case 'pick':
        return [pick(rule.checked)];
      case 'transfer':
        return [copy, move];
      case 'unsubscribe':
        return [{ id: 'unsubscribe', label: '取消订阅', prompt: '取消订阅“{name}”？' }];
      case 'edit':
        return [
          ...(rule.rename ? [rename] : []),
          { id: 'intro', label: '编辑简介', prompt: '收藏夹简介' },
          {
            id: 'visibility',
            label: '设为' + visibility,
            prompt: '将“{name}”设为' + visibility + '收藏夹？',
          },
          ...(rule.rename
            ? [{ id: 'delete', label: '删除', prompt: '删除 B 站收藏夹“{name}”和其中的所有收藏？' }]
            : []),
        ];
      default:
        return [];
    }
  })();
  return {
    ...rule,
    actions,
    scope: rule.subscribed ? '已订阅' : folder.isPrivate === true ? '私密' : '公开',
  };
}
export function resourceActions(policy: {
  writable: boolean;
  importable: boolean;
  subscription: string;
}) {
  return [
    ...(policy.importable ? [{ id: 'import', label: '导入到本地' }] : []),
    { id: 'refresh', label: '刷新收藏夹' },
    { id: 'edits', label: '编辑收藏夹' },
    ...(policy.writable
      ? [{ id: 'clean', label: '清理失效视频', prompt: '清理此收藏夹里的所有失效视频？' }]
      : policy.subscription === 'unsubscribe'
        ? [{ id: 'unsubscribe', label: '取消订阅', prompt: '取消订阅此收藏夹？' }]
        : policy.subscription === 'subscribe'
          ? [{ id: 'subscribe', label: '订阅' }]
          : []),
    { id: 'delete', label: '删除收藏夹' },
    { id: 'detach', label: '取消订阅' },
  ];
}
