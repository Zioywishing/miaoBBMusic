import type { PackageFacts, PackagePart } from '../../contracts/package';

type Installed = Extract<PackageFacts, { present: true }>;
function status(f: Installed, ready: boolean): PackagePart {
  const line = (
    label: string,
    source: Extract<PackagePart, { kind: 'status' }>['source'] = 'text',
  ): PackagePart => ({ kind: 'status', source, label });
  if (!ready) return line('', 'status');
  if (f.running) return line('后台任务运行中');
  if (f.phase) return line('', 'window');
  if (f.modelState) return line('', 'model');
  if (f.video) return line('', 'video');
  if (f.service) return line('插件服务已启用');
  if (f.effect) return line(f.playing ? '正在处理播放音频' : '音效已启用，等待播放');
  if (f.script) return line('控制器已启用');
  if (f.task) return line('可运行后台任务');
  return line(f.playing && f.frames ? '正在处理播放音频' : '已连接，等待播放');
}
export function packageSections(f: PackageFacts, drawer: boolean): PackagePart[] {
  if (!f.present)
    return [
      f.loading
        ? { kind: 'loading' }
        : { kind: 'missing', label: '未找到这个插件，请确认安装状态。' },
    ];
  const parts: PackagePart[] = [{ kind: 'heading' }];
  if (f.error) parts.push({ kind: 'error' });
  if (!drawer && f.mbx) {
    parts.push({
      kind: 'signature',
      label: f.signed ? '作者签名  ' : f.bundled ? '随应用安装' : '本地导入 · 未签名',
      stamp: f.signed,
    });
    if (f.remove || f.rollback)
      parts.push({ kind: 'versions', remove: f.remove, rollback: f.rollback ? '回退版本' : null });
  }
  if (f.model) {
    if (f.progress) parts.push({ kind: 'progress', label: f.importing ? '导入' : '下载' });
    else if (f.enabled) parts.push({ kind: 'lockedModel', label: '停用后可切换模型' });
    else
      parts.push({
        kind: 'models',
        heading: '离线模型',
        downloaded: '已下载',
        download: '启用时下载',
        active: '已选',
        choose: '选用',
        remove: '移除所选模型',
        import: '导入本地文件',
      });
  }
  if (!f.enabled) {
    parts.push({
      kind: 'disabled',
      label: '只启用你信任的插件。启用后将加载插件自带的 LIM 界面，关闭界面后音效和任务仍可运行。',
    });
    return parts;
  }
  const ready = f.connected && f.ready;
  parts.push(status(f, ready));
  if (f.interpolate && f.frames) parts.push({ kind: 'frameInfo' });
  if (f.controller) {
    if (f.controller.error) parts.push({ kind: 'retry', label: '重试控制器' });
    const j = f.controller.job;
    if (j)
      parts.push({
        kind: 'job',
        progress: j.running,
        fallback: j.cancelled
          ? '任务已取消'
          : j.message
            ? ''
            : j.failed
              ? '任务未完成'
              : '任务已完成',
        button: j.running ? '取消任务' : j.artifact ? '导出结果' : null,
        cancel: j.running,
      });
    if (f.controller.commands) parts.push({ kind: 'commands' });
  }
  parts.push(f.panel ? { kind: 'panel', ready, reload: '重载面板' } : { kind: 'controls', ready });
  if (f.window) parts.push({ kind: 'routing', ready });
  if (f.pcm && ready && f.count > 1)
    parts.push({
      kind: 'order',
      label: '实时音效顺序  ' + (f.order + 1) + ' / ' + f.count,
      up: f.order > 0 ? '上移' : null,
      down: f.order + 1 < f.count ? '下移' : null,
    });
  if (f.running) parts.push({ kind: 'cancel', label: '取消任务' });
  parts.push({ kind: 'space' });
  return parts;
}
