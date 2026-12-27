import type { PluginContext, TimedText } from '../../../sdk/controller';

function time(ms: number) {
  const seconds = Math.floor(ms / 1000);
  const two = (n: number) => String(n).padStart(2, '0');
  return two(Math.floor(seconds / 3600)) + ':' + two(Math.floor(seconds / 60) % 60) +
    ':' + two(seconds % 60) + '.' + String(ms % 1000).padStart(3, '0');
}

export default function activate(ctx: PluginContext) {
  function caption(text: string) {
    const p = ctx.player.snapshot();
    if (!p.media || p.live) return;
    const cue: TimedText = {
      kind: 'subtitle', text: text.slice(0, 120),
      fromMs: p.positionMs, toMs: p.positionMs + 6000,
      y: ctx.parameters.get('height') ?? 0.8,
    };
    ctx.overlay.set([cue], p.epoch);
  }

  ctx.task.define('notes', function* () {
    const p = ctx.player.snapshot();
    const lines = ['WEBVTT', ''];
    // Yield between blocks so the player can show progress or cancel.
    for (let i = 0; i < 12; i++) {
      const start = p.positionMs + i * 5000;
      lines.push(time(start) + ' --> ' + time(start + 4000), '练习段落 ' + (i + 1), '');
      yield { progress: (i + 1) / 12, message: '正在生成第 ' + (i + 1) + ' 条标注' };
    }
    return { result: { count: 12 }, artifact: { name: '练习标注.vtt', text: lines.join('\n') } };
  });

  ctx.player.action('mark', '显示练习标注', () => {
    const p = ctx.player.snapshot();
    if (!p.media) return;
    const old = ctx.store.get('count');
    const count = (typeof old === 'number' ? old : 0) + 1;
    ctx.store.set('count', count);
    const label = ctx.tracks.snapshot().subtitle || '练习标注 ' + count;
    caption(label);
    ctx.publish({ count, label });
  });
  ctx.player.action('clear', '清除标注', () => ctx.overlay.clear(ctx.player.snapshot().epoch));
  ctx.player.action('move', '切换字幕高度', () => {
    ctx.parameters.set('height', (ctx.parameters.get('height') ?? 0.8) > 0.5 ? 0.25 : 0.8);
  });
  ctx.player.action('generate', '生成 VTT 练习文件', () => ctx.task.start('notes'));
  ctx.player.action('import', '导入一句字幕', () => ctx.file.open());
  ctx.on('file', event => {
    if (event.status !== 'opened' || !event.text) return;
    const line = event.text.split(/\r?\n/).map(t => t.trim()).find(t =>
      !!t && t !== 'WEBVTT' && !t.includes('-->') && !/^[0-9]+$/.test(t));
    if (line) caption(line.replace(/^\[[0-9:.]+\]/, ''));
  });
}
