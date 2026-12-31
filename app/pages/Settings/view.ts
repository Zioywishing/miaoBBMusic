import {
  Match,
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
import { ScrollView, type TextInputInstance } from '../../components';
import type { M2PageFrame } from '../../contracts/m2';
import type { PageInput } from '../../contracts/sections';
import { emitUiIntent } from '../../native/uiIntents';
import {
  createSettingsStore,
  type SettingsStore,
  type SettingsStoreInput,
} from '../../stores/settings/page';
import { edgeMargin, resolvePalette } from '../../theme/tokens';
import {
  SETTINGS_COMPACT_BREAKPOINT,
  SettingsAppearanceSection,
  SettingsBackupSection,
  SettingsBlocklistSection,
  SettingsControlsSection,
  SettingsDiagnosticsSection,
  SettingsHubSection,
  SettingsShortcutsSection,
  SettingsStorageSection,
  type SettingsSectionRenderCtx,
} from './sectionsView';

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
}

export interface MountedSettingsPage {
  readonly node: LimChild;
  readonly sync: (address: SettingsPageAddress) => void;
}

export interface SettingsViewProps {
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly frame: Accessor<M2PageFrame>;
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
  const fallbackValues = address.preferenceValues ?? address.settings ?? undefined;
  return {
    projection: s?.settingsData ?? null,
    loading: address.loading,
    forceDark: address.forceDark,
    sectionFallback,
    fallbackValues,
    fallbackSigned: s?.authenticated === true,
    fallbackName: '',
    fallbackUid: s?.userId ?? '0',
    fallbackPending: s?.pending ?? false,
    fallbackCoarse: address.coarse ?? false,
    fallbackCacheLabel: null,
    fallbackRulesCount: null,
  };
}

function readFrame(address: SettingsPageAddress): M2PageFrame {
  const f = address.snapshot?.frame;
  if (f !== undefined) {
    return {
      x: f.x,
      y: f.y,
      width: f.width,
      height: f.height,
      top: f.top,
      bottom: f.bottom,
    };
  }
  return {
    x: 16,
    y: address.top,
    width: Math.max(1, address.w - 32),
    height: Math.max(1, address.h - address.top),
    top: 0,
    bottom: address.bottom + address.mini,
  };
}

export function SettingsView(scope: Scope, props: SettingsViewProps): LimChild {
  const t = taffy();

  const palette = computed(() => resolvePalette(props.dark()));
  const contentWidth = computed(() => Math.max(1, props.frame().width));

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
    sectionBody,
  );
}

export function mountSettingsPage(scope: Scope, ctx: SettingsPageContext): MountedSettingsPage {
  const initial = untrack(ctx.address);
  const store = createSettingsStore(emitUiIntent, toSettingsStoreInput(initial));
  const node = SettingsView(scope, {
    width: () => ctx.address().w,
    height: () => ctx.address().h,
    viewportHeight: () => ctx.address().viewportHeight,
    frame: () => readFrame(ctx.address()),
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
