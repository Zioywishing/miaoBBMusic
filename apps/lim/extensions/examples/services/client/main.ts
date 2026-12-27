import type { PluginContext, Unsubscribe } from '../../../sdk/controller';

export default function activate(ctx: PluginContext) {
  let remove: Unsubscribe | undefined;
  function button(label: string) {
    remove?.();
    remove = ctx.player.action('measure', label, () => {
      const provider = 'dev.miaobili.metrics';
      const seconds = ctx.player.snapshot().positionMs / 1000;
      ctx.services.call(provider, 'clock.format', 1, 'seconds', seconds, time => {
        if (!time.ok) return button('请先启用信号分析服务，点此重试');
        ctx.services.call(provider, 'mbx.service', 2, 'measure', [0,0.25,-0.75,0.5], result => {
          if (!result.ok) return button('原生服务暂不可用，点此重试');
          const value = result.value as { peak: number; rms: number };
          button(`峰值 ${value.peak} · ${time.value} · 重新测量`);
          ctx.publish({ peak: value.peak, rms: value.rms, time: time.value });
          ctx.services.broadcast('signal.measured', value);
        }, 5000);
      }, 5000);
    });
  }
  button('测量测试信号');
}
