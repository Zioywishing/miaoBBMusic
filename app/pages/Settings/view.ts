import {
  Match,
  Show,
  Switch as ControlSwitch,
  computed,
  fixed,
  untrack,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { taffy, type TaffyStyle } from '@lim/ui-core';
import type { InteractionRegistry } from '@lim/signals-widgets';
import { RetryState, ScrollView, type TextInputInstance } from '../../components';
import {
  normalizeLoadFailure,
  sameLoadFailure,
  type LoadFailure,
} from '../../contracts/loadFailure';
import type { PageFrame } from '../../contracts/page';
import type { PageInput } from '../../contracts/sections';
import type { DomainStores } from '../../stores/domains';
import type { SettingsStore, SettingsStoreInput } from '../../stores/settings';
import { edgeMargin, resolvePalette } from '../../theme/tokens';
import { readPageFrame } from '../../utils/collections';
import { SettingsAppearanceSection } from './sections/appearance';
import { SettingsBlocklistSection } from './sections/blocklist';
import {
  SettingsBackupSection,
  SettingsControlsSection,
  SettingsShortcutsSection,
  SettingsStorageSection,
} from './sections/controls';
import { SettingsDiagnosticsSection } from './sections/diagnostics';
import { SettingsHubSection } from './sections/hub';
import { SETTINGS_COMPACT_BREAKPOINT, type SettingsSectionRenderCtx } from './sections/shared';

export type SettingsPageAddress = PageInput & {
  readonly viewportHeight: number;
  readonly failed: boolean;
  readonly generation: string;
};

export interface SettingsPageContext {
  readonly address: Accessor<SettingsPageAddress>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly stores: Pick<DomainStores, 'settings'>;
}

export interface MountedSettingsPage {
  readonly node: LimChild;
  readonly sync: (address: SettingsPageAddress) => void;
}

export interface SettingsViewProps {
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly frame: Accessor<PageFrame>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly store: SettingsStore;
  readonly interactions: InteractionRegistry;
  readonly onKeywordInputController?: ((handle: TextInputInstance) => void) | undefined;
}

function readSectionParam(params: PageInput['params']): string {
  if (params === null || params === undefined) return '';
  if (typeof params.section === 'string') return params.section;
  if (typeof params.tab === 'string') return params.tab;
  return '';
}

function toSettingsStoreInput(address: SettingsPageAddress): SettingsStoreInput {
  const s = address.snapshot;
  const sectionFallback = readSectionParam(address.params);
  return {
    projection: s?.settingsData ?? null,
    loading: address.loading,
    forceDark: address.forceDark,
    sectionFallback,
    fallbackSigned: s?.authenticated === true,
    fallbackName: '',
    fallbackUid: s?.userId ?? '0',
    fallbackPending: s?.pending ?? false,
    fallbackCoarse: address.coarse ?? false,
    fallbackMediaCacheBytes: null,
    fallbackRulesCount: null,
    loadFailure: normalizeLoadFailure(address.loadFailure),
  };
}

export function SettingsView(scope: Scope, props: SettingsViewProps): LimChild {
  const t = taffy();

  const palette = computed(() => resolvePalette(props.dark()));
  const contentWidth = computed(() => Math.max(1, props.frame().width));

  const isUnreadyRemoteSection = computed<boolean>(() => {
    const sec = props.store.section();
    if (sec === 'blocklist') {
      return props.store.blocklist()?.ready !== true;
    }
    if (sec === 'diagnostics') {
      return props.store.diagnostics()?.ready !== true;
    }
    return false;
  });

  const fullFailure = computed<LoadFailure | null>(() => {
    const f = props.store.loadFailure();
    return f !== null && f.phase === 'initial' && isUnreadyRemoteSection() ? f : null;
  });

  const bannerFailure = computed<LoadFailure | null>((prev) => {
    const f = props.store.loadFailure();
    if (f === null || fullFailure() !== null) return null;
    const next: LoadFailure = f.phase === 'refresh' ? f : { ...f, phase: 'refresh' };
    return prev !== undefined && sameLoadFailure(prev, next) ? prev : next;
  });

  const pageContentStyle = computed<TaffyStyle>(() => {
    const f = props.frame();
    const w = props.width();
    const rightPad = Math.max(0, w - f.x - f.width);
    const topPad = f.y + (w <= SETTINGS_COMPACT_BREAKPOINT ? 4 : 12);
    const bottomPad = f.bottom + edgeMargin(w);
    return {
      padding: {
        left: t.LengthPercentage.length(f.x),
        right: t.LengthPercentage.length(rightPad),
        top: t.LengthPercentage.length(topPad),
        bottom: t.LengthPercentage.length(bottomPad),
      },
    };
  });

  const sectionCtx: SettingsSectionRenderCtx = {
    width: props.width,
    contentWidth,
    palette,
    reduced: props.reduced,
    store: props.store,
    interactions: props.interactions,
    ...(props.onKeywordInputController !== undefined
      ? { onKeywordInputController: props.onKeywordInputController }
      : {}),
  };

  const sectionBody = ControlSwitch({
    fallback: (hubScope) => SettingsHubSection(hubScope, sectionCtx),
    children: [
      Match({
        when: () => (props.store.section() === 'appearance' ? true : false),
        children: (childScope) => SettingsAppearanceSection(childScope, sectionCtx),
      }),
      Match({
        when: () => (props.store.section() === 'content' ? true : false),
        children: (childScope) => SettingsControlsSection(childScope, sectionCtx, 'content'),
      }),
      Match({
        when: () => (props.store.section() === 'playback' ? true : false),
        children: (childScope) => SettingsControlsSection(childScope, sectionCtx, 'playback'),
      }),
      Match({
        when: () => (props.store.section() === 'storage' ? true : false),
        children: (childScope) => SettingsStorageSection(childScope, sectionCtx),
      }),
      Match({
        when: () => (props.store.section() === 'backup' ? true : false),
        children: (childScope) => SettingsBackupSection(childScope, sectionCtx),
      }),
      Match({
        when: () => (props.store.section() === 'shortcuts' ? true : false),
        children: (childScope) => SettingsShortcutsSection(childScope, sectionCtx),
      }),
      Match({
        when: () => (props.store.section() === 'diagnostics' ? true : false),
        children: (childScope) => SettingsDiagnosticsSection(childScope, sectionCtx),
      }),
      Match({
        when: () => (props.store.section() === 'blocklist' ? true : false),
        children: (childScope) => SettingsBlocklistSection(childScope, sectionCtx),
      }),
    ],
  });

  return ScrollView(
    scope,
    {
      axes: 'vertical',
      primary: true,
      width: props.width,
      height: props.viewportHeight,
      style: fixed({
        position: t.Position.Absolute,
        inset: {
          left: t.LengthPercentageAuto.length(0),
          top: t.LengthPercentageAuto.length(0),
        },
      }),
      contentStyle: pageContentStyle,
    },
    Show({
      when: bannerFailure,
      children: (bannerScope) =>
        RetryState(bannerScope, {
          failure: bannerFailure,
          title: () => (props.store.loadFailure()?.phase === 'initial' ? '加载失败' : undefined),
          onRetry: () => props.store.retryLoad(),
          busy: () => props.store.loading() || props.store.pending(),
          width: contentWidth,
          palette,
          interactions: props.interactions,
          reduced: props.reduced,
          pressInScroll: true,
          style: fixed({ margin: { bottom: t.LengthPercentageAuto.length(12) } }),
        }),
    }),
    Show({
      when: fullFailure,
      children: (retryScope) =>
        RetryState(retryScope, {
          failure: fullFailure,
          onRetry: () => props.store.retryLoad('initial'),
          busy: () => props.store.loading() || props.store.pending(),
          width: contentWidth,
          palette,
          interactions: props.interactions,
          reduced: props.reduced,
          pressInScroll: true,
        }),
      fallback: () => sectionBody,
    }),
  );
}

export function mountSettingsPage(scope: Scope, ctx: SettingsPageContext): MountedSettingsPage {
  const store = ctx.stores.settings;
  store.sync(toSettingsStoreInput(untrack(ctx.address)));
  const node = SettingsView(scope, {
    width: () => ctx.address().w,
    height: () => ctx.address().h,
    viewportHeight: () => ctx.address().viewportHeight,
    frame: () => readPageFrame(ctx.address()),
    dark: ctx.dark,
    reduced: ctx.reduced,
    store,
    interactions: ctx.interactions,
  });
  return {
    node,
    sync(address: SettingsPageAddress) {
      store.sync(toSettingsStoreInput(address));
    },
  };
}
