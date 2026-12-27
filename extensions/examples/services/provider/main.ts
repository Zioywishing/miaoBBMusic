import type { PluginContext } from '../../../sdk/controller';

export default function activate(ctx: PluginContext) {
  ctx.services.provide('clock.format', 1, (method, value) => {
    if (method !== 'seconds' || typeof value !== 'number') throw Error('Expected seconds');
    const seconds = Math.max(0, Math.round(value));
    return Math.floor(seconds / 60) + ':' + String(seconds % 60).padStart(2, '0');
  });
}
