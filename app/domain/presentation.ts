import type { PluginParamProjection } from '../contracts/plugins';
import { formatDurationMs } from '../utils/format';

const KiB = 1024;
const MiB = KiB * KiB;

export function formatPluginSize(bytes: number): string {
  if (bytes < KiB) return `${bytes} B`;
  return bytes < MiB ? `${(bytes / KiB).toFixed(1)} KiB` : `${(bytes / MiB).toFixed(1)} MiB`;
}

export function formatParameter(
  p: Pick<PluginParamProjection, 'physicalValue' | 'value' | 'unit'>,
): string {
  if (p.physicalValue === null) return `${(p.value * 100).toFixed(0)}%`;
  return p.physicalValue.toFixed(2).replace(/\.?0+$/, '') + p.unit;
}

export function formatUpdateBytes(bytes: number): string {
  return bytes < MiB
    ? `${Math.max(1, bytes / KiB).toFixed(0)} KB`
    : `${(bytes / MiB).toFixed(1)} MB`;
}

type Download = { downloadedBytes: number; totalBytes: number };
function updateTotal(d: Download): number {
  return Math.max(1, d.totalBytes, d.downloadedBytes);
}
export function updateFraction(d: Download): number {
  return d.downloadedBytes / updateTotal(d);
}
export function updateLabel(d: Download): string {
  return `${formatUpdateBytes(d.downloadedBytes)} / ${formatUpdateBytes(updateTotal(d))} (${Math.round(updateFraction(d) * 100)}%)`;
}

export type LinkLabel =
  | { type: 'linkLabel'; kind: 'video'; id: string; part: number; startMs: number }
  | { type: 'linkLabel'; kind: 'space' }
  | { type: 'linkLabel'; kind: 'live'; roomId: string };

export function linkLabel(target: LinkLabel): string {
  switch (target.kind) {
    case 'space':
      return '进入个人空间';
    case 'live':
      return `进入直播间 ${target.roomId}`;
    case 'video':
      return [
        `打开 ${target.id}`,
        target.part > 1 ? `P${target.part}` : '',
        target.startMs > 0 ? formatDurationMs(target.startMs) : '',
      ]
        .filter(Boolean)
        .join('  ·  ');
  }
}
