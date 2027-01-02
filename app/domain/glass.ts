import type { Scope } from '@lim/signals-runtime';

export type GlassSurfaceMode = 'liquid' | 'performance' | 'blur' | 'tint';
export type GlassFallbackKind = 'liquid-to-blur' | 'blur-to-tint';
export type GlassFallbackNoticeListener = (notice: string, kind: GlassFallbackKind) => void;

export const GLASS_FALLBACK_BLUR_NOTICE = '当前设备暂不支持液态玻璃，已自动切换为高斯模糊';
export const GLASS_FALLBACK_TINT_NOTICE = '当前设备暂不支持背景滤镜，已自动切换为半透明材质';
export const GLASS_FALLBACK_AUTO_DISMISS_MS = 3200;

export function resolveGlassFallbackKind(
  requested: GlassSurfaceMode,
  effective: GlassSurfaceMode,
): GlassFallbackKind | null {
  if ((requested === 'liquid' || requested === 'performance') && effective === 'blur') {
    return 'liquid-to-blur';
  }
  if (
    (requested === 'liquid' || requested === 'performance' || requested === 'blur') &&
    effective === 'tint'
  ) {
    return 'blur-to-tint';
  }
  return null;
}

interface GlassFallbackReporter {
  reportGlassFallback(requested: GlassSurfaceMode, effective: GlassSurfaceMode): string | null;
}

const reporterKey = Symbol('glassFallback');
interface GlassOwner extends Scope {
  [reporterKey]?: GlassFallbackReporter;
}

export function bindGlassFallback(scope: GlassOwner, reporter: GlassFallbackReporter): void {
  scope[reporterKey] = reporter;
  scope.onCleanup(() => {
    delete scope[reporterKey];
  });
}

export function glassFallbackReporter(scope: Scope): GlassFallbackReporter | null {
  for (let owner: GlassOwner | null = scope; owner; owner = owner.parent) {
    const reporter = owner[reporterKey];
    if (reporter) return reporter;
  }
  return null;
}
