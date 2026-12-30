// Parameters, arbitrary configuration and unknown backup fields stay native.
// Indices address one immutable input for the duration of this call only.
type Node = {
  id: string;
  available: boolean;
  bound: boolean;
  enabled: boolean;
  compatible: boolean;
};
export type Scene =
  | {
      type: 'scene';
      method: string;
      id?: string | null;
      name?: string;
      count?: number;
      edges?: boolean;
      playing?: boolean;
    }
  | { type: 'sceneResult'; method: string; playing: boolean; nodes: Node[] }
  | { type: 'effects'; bypass?: boolean; count: number; saved: number; from?: number; to?: number }
  | { type: 'applied'; intent: string; verified: boolean; reordered: boolean };
function reject(error: string) {
  return { op: 'reject', error };
}
const empty = '此场景没有可用的音效，已保留当前设置';

export function scene(e: Scene) {
  if (e.type === 'effects') {
    if (e.bypass === true) return e.count ? { op: 'bypassOn' } : reject('没有可旁路的音效');
    if (e.bypass === false) return e.saved ? { op: 'bypassOff' } : reject('没有可恢复的音效');
    const { from, to, count } = e;
    if (
      from == null ||
      to == null ||
      !Number.isInteger(from) ||
      !Number.isInteger(to) ||
      Math.min(from, to) < 0 ||
      Math.max(from, to) >= count
    )
      return reject('音效顺序已变化，请重新打开');
    const order = Array.from({ length: count }, (_, i) => i);
    order.splice(to, 0, ...order.splice(from, 1));
    return { op: 'move', order };
  }
  if (e.type === 'applied') {
    if (!e.verified) return reject('音效场景未能应用');
    switch (e.intent) {
      case 'apply':
        return { op: 'clear', message: '已应用音效场景' };
      case 'bypassOn':
        return { op: 'remember' };
      case 'bypassOff':
        return { op: 'clear' };
      case 'move':
        return { op: 'keep', message: e.reordered ? '已按插件的处理顺序要求排列。' : '' };
      default:
        return reject('未知音效操作');
    }
  }
  if (e.type === 'sceneResult') {
    switch (e.method) {
      case 'audioScenes.list':
        return { op: 'show' };
      case 'audioScenes.save':
        return { op: 'refresh', message: '已保存音效场景' };
      case 'audioScenes.remove':
        return { op: 'refresh', message: '已删除音效场景' };
      case 'audioScenes.rename':
        return { op: 'refresh', message: '已重命名音效场景' };
      case 'audioScenes.restore': {
        if (!e.playing) return { op: 'ignore' };
        const seen = new Set<string>();
        const order: number[] = [];
        let trust = false,
          incompatible = false;
        e.nodes.forEach((n, i) => {
          if (!n.available || seen.has(n.id)) return;
          if (!n.compatible) {
            incompatible = true;
            return;
          }
          seen.add(n.id);
          order.push(i);
          trust ||= !n.bound || !n.enabled;
        });
        const reason = incompatible ? '参数不匹配，请重新绑定。' : '';
        if (!order.length) return reject(reason + '场景的音效均不可用，已保留当前设置');
        const skippedCount = e.nodes.length - order.length;
        const warning = skippedCount ? `有 ${skippedCount} 项音效不可用。${reason}` : '';
        const prompt = trust
          ? `${warning}场景含未启用、未记录版本或已换版的音效（${[...seen].join('、')}）。插件代码以应用权限运行，确认信任并应用当前版本？`
          : warning
            ? warning + '应用其余音效？'
            : '';
        return { op: prompt ? 'confirm' : 'apply', order, skippedCount, prompt };
      }
      default:
        return reject('未知的音效场景操作');
    }
  }
  if (e.method === 'audioScenes.list') return { op: 'list' };
  if (e.method === 'audioScenes.apply') {
    if (!e.playing) return reject('请先开始播放');
    return e.count && e.count <= 16 ? { op: 'apply' } : reject(empty);
  }
  const id = e.id?.trim();
  if ((e.method !== 'audioScenes.save' || e.id != null) && !id) return reject('缺少音效场景 ID');
  if (e.method === 'audioScenes.restore') return { op: 'read', id };
  if (e.method === 'audioScenes.remove') return { op: 'remove', id };
  if (e.method !== 'audioScenes.save' && e.method !== 'audioScenes.rename')
    return reject('未知的音效场景操作');
  if (typeof e.name !== 'string') return reject('请输入音效场景名称');
  const name = Array.from(e.name)
    .filter((c) => {
      const n = c.charCodeAt(0);
      return n >= 32 && (n < 127 || n > 159);
    })
    .join('')
    .trim();
  if (!name || Array.from(name).length > 32) return reject('场景名称应为 1 至 32 个字符');
  if (e.method === 'audioScenes.rename') return { op: 'rename', id, name };
  if (e.edges) return reject('音效场景只能保存按顺序排列的节点，无法保存自定义连线');
  if (e.count == null) return reject('缺少音效节点');
  if (e.count < 1 || e.count > 16) return reject('场景应包含 1 至 16 个音效节点');
  return { op: 'save', id, name };
}
