import { command, type Command } from './controller';
import {
  lifecycle,
  type Lifecycle,
  catalog,
  action,
  surface,
  type Catalog,
  type Action,
  type Surface,
} from './management';
import { scene, type Scene } from './scenes';

export function pluginsEvent(event: Command | Lifecycle | Catalog | Action | Surface | Scene) {
  switch (event.type) {
    case 'activation':
    case 'playbackBoundary':
      return lifecycle(event);
    case 'command':
      return command(event);
    case 'catalog':
      return catalog(event);
    case 'action':
      return action(event);
    case 'surface':
      return surface(event);
    case 'effects':
    case 'applied':
    case 'scene':
    case 'sceneResult':
      return scene(event);
    default:
      throw new Error('未知插件事件');
  }
}

type Target = import('./management').Target;
type Context = { page: number; detail: string };
type PluginRequest =
  | Parameters<typeof pluginsEvent>[0]
  | {
      type: 'observePreview' | 'consent' | 'consume';
      preview: Target | null;
      base: Target | null;
      target?: Target;
    }
  | { type: 'invalidateScenes' | 'requestScene' | 'dispose' | 'resetAccount' | 'cancelRemoval' }
  | { type: 'acceptScene' | 'applyScene'; job: number; epoch: number; current: number }
  | { type: 'issuedRemoval'; target: Target; page: number }
  | ({ type: 'finishRemoval'; open: boolean } & Context)
  | (Catalog & Context & { awaiting: boolean })
  | { type: 'sequence'; seq: string };
function same(a?: Target | null, b?: Target | null) {
  return !!a?.revision && a.id === b?.id && a.revision === b?.revision;
}

// Only identities enter consent. Native still validates the archive and
// installed revision immediately before exchanging files.
export function createPlugins() {
  let consent: { preview: Target; base: Target } | undefined;
  let scene = 0;
  let received = false;
  let applied: bigint | undefined;
  let removal: { target: Target; page: number; ready: boolean } | undefined;
  const current = (e: Context) =>
    !!removal && removal.page === e.page && removal.target.id === e.detail;
  return (e: PluginRequest) => {
    switch (e.type) {
      case 'dispose':
        applied = undefined;
        consent = removal = undefined;
        scene++;
        return null;
      case 'resetAccount':
        consent = removal = undefined;
        scene++;
        return null;
      case 'observePreview':
      case 'consent':
      case 'consume': {
        if (consent && (!same(e.preview, consent.preview) || !same(e.base, consent.base)))
          consent = undefined;
        if (e.type === 'observePreview') return !!consent;
        if (e.type === 'consume') {
          const target = consent?.preview;
          consent = undefined;
          return target ?? null;
        }
        if (
          !e.preview ||
          !e.base ||
          !same(e.target, e.preview) ||
          !e.base.revision ||
          e.base.id !== e.preview.id
        )
          return false;
        consent = { preview: e.preview, base: e.base };
        return true;
      }
      case 'requestScene':
      case 'invalidateScenes':
        received = false;
        return ++scene;
      case 'acceptScene':
        if (received || scene !== e.job || e.current !== e.epoch) return false;
        received = true;
        return true;
      case 'applyScene':
        if (!received || scene !== e.job || e.current !== e.epoch) return false;
        scene++;
        received = false;
        return true;
      case 'sequence': {
        const id = BigInt(e.seq);
        if (applied !== undefined) {
          const distance = BigInt.asUintN(64, id - applied);
          if (!distance || distance >= 1n << 63n) return false;
        }
        applied = id;
        return true;
      }
      case 'issuedRemoval':
        removal = { target: e.target, page: e.page, ready: false };
        return null;
      case 'cancelRemoval':
        removal = undefined;
        return null;
      case 'catalog': {
        if (!('awaiting' in e)) return catalog(e);
        const request =
          removal && !e.awaiting ? { target: removal.target, currentPage: current(e) } : null;
        const result = catalog({ ...e, removal: request });
        if (request && removal) {
          removal.ready = result.back;
          if (!result.wait && !result.back) removal = undefined;
        }
        return result;
      }
      case 'finishRemoval': {
        if (!removal?.ready) return false;
        const back = current(e) && !e.open;
        removal = undefined;
        return back;
      }
      default:
        return pluginsEvent(e);
    }
  };
}
