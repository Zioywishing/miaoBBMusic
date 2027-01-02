import { computed, type Accessor } from '@lim/signals-runtime';
import type { GlassSurfaceMode } from '../../components/GlassSurface';
import { resolveGlassModeForArea, type WindowChromeConfig } from '../../contracts/window';
import type { SearchFlight } from '../../domain/searchFlight';
import { clampGlassDpr } from '../../native/glass';

// Software auto can select blur for the dock and tint for the much wider
// editor. Keep a single rim and shadow while fading only the blur underneath.
export function searchPillMaterial(
  flight: SearchFlight,
  mode: Accessor<GlassSurfaceMode>,
  chrome: Accessor<WindowChromeConfig | null | undefined> | undefined,
  dpr: Accessor<number>,
) {
  const enabled = computed(() => {
    const dock = flight.navRect();
    const config = chrome?.();
    return (
      !!dock &&
      !!config &&
      mode() === 'tint' &&
      resolveGlassModeForArea(config, dock[2], dock[3], clampGlassDpr(dpr())) === 'blur'
    );
  });
  const slots = flight.outputs();
  return slots ? { enabled, blurOpacity: slots.blurOpacity } : undefined;
}
