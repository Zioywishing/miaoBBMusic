import type { PluginContext } from '../../sdk/controller';

export default function activate(ctx: PluginContext) {
  ctx.player.action('rewind', '回退 10 秒', () => {
    const media = ctx.player.snapshot();
    if (!media.canSeek) return;
    ctx.player.seek(Math.max(0, media.positionMs - 10_000), media.epoch);
  });
}
