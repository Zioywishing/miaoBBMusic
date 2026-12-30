export type QueuePanelFacts = {
  count: number;
  currentIndex: number;
  ready: boolean;
  failed: boolean;
  saving: boolean;
  live: boolean;
  resolving: boolean;
  countdown: number | null;
  reorder: boolean;
};
export function queuePanel(e: QueuePanelFacts) {
  const reorder = e.count > 1 && e.reorder;
  const loading = !e.count && !e.ready && !e.failed;
  return {
    loading,
    reorder,
    heading: '播放队列 (' + e.count + ')',
    toggle: e.count > 1 ? (reorder ? '完成' : '排序') : null,
    clear: e.count && !reorder ? { label: '清空', prompt: '清空播放队列？' } : null,
    empty: !e.count && !loading ? '队列为空，可从视频详情或收藏添加。' : null,
    blocked: e.resolving && e.currentIndex >= 0 ? e.currentIndex : null,
    moves: reorder,
    remove: !reorder,
    countdown:
      e.countdown == null
        ? null
        : { prefix: e.countdown + ' 秒后播放 ', confirm: '立即播放', cancel: '取消连播' },
    reading: !loading && !e.ready && !e.failed ? '正在读取播放设置…' : null,
    updating: e.saving ? '正在保存播放设置…' : null,
    retry: e.failed ? '重试' : null,
    live: e.live ? '直播不参与队列连播和区间循环' : null,
  };
}
export type PracticeFacts = {
  type: 'practice';
  playing: boolean;
  a: boolean;
  b: boolean;
  active: boolean;
  saving: boolean;
  loading: boolean;
  failed: boolean;
  count: string;
};
export function practice(e: PracticeFacts) {
  return {
    summary: e.active || e.count !== '0' ? '已循环 ' + e.count + ' 次' : '按 A / B 键快速标记区间',
    clear: e.playing && (e.a || e.b) ? '清除循环 (X)' : null,
    points: [
      { point: 'a', name: 'A 点', nudge: e.a },
      { point: 'b', name: 'B 点', nudge: e.b },
    ],
    marks: [
      { delta: -500, label: '-0.5s' },
      { delta: 500, label: '+0.5s' },
    ],
    set: '设当前',
    showSave: e.active,
    save: e.active && e.playing && !e.saving ? '书签名称' : null,
    heading: '片段书签',
    limit: 50,
    progress:
      e.playing && (e.loading || e.saving) ? (e.saving ? '正在更新书签…' : '正在读取书签…') : null,
    retry: e.playing && e.failed ? { prefix: '书签更新失败，', label: '重试' } : null,
    remove: e.playing && !e.saving ? '删除这个片段书签？' : null,
    visible: e.playing,
    active: '循环中 · ',
    untitled: '片段',
  };
}
