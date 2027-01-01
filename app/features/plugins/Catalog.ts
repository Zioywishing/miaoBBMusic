import type { CatalogFacts } from '../../contracts/sections';

export type CatalogPart =
  | { kind: 'import'; label: string; hint: string; disabled: boolean }
  | {
      kind: 'preview';
      label: string;
      cancel: string;
      deferred: string | null;
      defer: string | null;
    }
  | { kind: 'heading'; label: string }
  | { kind: 'failure' | 'skeleton' | 'installed' }
  | { kind: 'empty'; label: string };

export function catalogSections(f: CatalogFacts, drawer: boolean) {
  const parts: CatalogPart[] = [];
  if (f.mbx && !drawer) {
    if (f.preview) {
      parts.push({
        kind: 'preview',
        label: f.replacing ? '确认更新' : '确认安装',
        cancel: '取消',
        deferred: f.deferred ? '本次播放结束或切换曲目时更新。退出应用将取消预约。' : null,
        defer: !f.deferred && f.replacing && f.attached ? '本次播放结束后更新' : null,
      });
      if (f.empty) return parts;
    } else
      parts.push({
        kind: 'import',
        label: f.busy ? '正在读取…' : '导入 .mbx',
        disabled: f.busy,
        hint: '点开插件可启用功能、调整选项或管理版本。',
      });
  }
  parts.push({ kind: 'heading', label: '应用内插件' });
  if (f.failed) parts.push({ kind: 'failure' });
  if (!f.empty) parts.push({ kind: 'installed' });
  else if (!f.failed)
    parts.push(
      f.scanning
        ? { kind: 'skeleton' }
        : {
            kind: 'empty',
            label: !f.mbx
              ? '当前设备尚未提供插件运行环境。'
              : drawer
                ? '请在设置的「音效与插件」里导入 .mbx 文件。'
                : '还没有安装插件。可从本机导入音效、视频处理或控制器。',
          },
    );
  return parts;
}
