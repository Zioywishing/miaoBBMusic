import {
  Show,
  computed,
  fixed,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { HitMode, taffy, type VisualSpec } from '@lim/ui-core';
import { useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import {
  Button,
  Card,
  Column,
  Divider,
  PillButton,
  Row,
  Switch,
  Text,
  type TextInputInstance,
} from '../../../components';
import type { AnchorBoxTuple } from '../../../native/uiIntents';
import type { SettingsStore } from '../../../stores/settings';
import { RADIUS, TYPOGRAPHY, color4f, type ThemePalette } from '../../../theme/tokens';

export const SETTINGS_ACCOUNT_CARD_HEIGHT = 84;
export const SETTINGS_HUB_ROW_HEIGHT = 56;
export const SETTINGS_COMPACT_BREAKPOINT = 600;
export const SETTINGS_STACKED_BREAKPOINT = 480;

export interface SettingsSectionRenderCtx {
  readonly width: Accessor<number>;
  readonly contentWidth: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly store: SettingsStore;
  readonly interactions: InteractionRegistry;
  readonly onKeywordInputController?: ((handle: TextInputInstance) => void) | undefined;
}

export function isCompactWidth(width: number): boolean {
  return width <= SETTINGS_COMPACT_BREAKPOINT;
}

export function isStackedWidth(width: number): boolean {
  return width <= SETTINGS_STACKED_BREAKPOINT;
}

export function isTouchMode(width: number, coarse: boolean): boolean {
  return width <= SETTINGS_COMPACT_BREAKPOINT || coarse;
}

export function SettingsSectionCard(
  scope: Scope,
  ctx: SettingsSectionRenderCtx,
  ...children: LimChild[]
): LimChild {
  return Card(
    scope,
    {
      palette: ctx.palette,
      width: ctx.contentWidth,
      radius: RADIUS.card,
      style: fixed({ flexShrink: 0 }),
    },
    ...children,
  );
}

export interface SelectPillProps {
  readonly label: Accessor<string>;
  readonly a11yLabel: string;
  readonly height: Accessor<number>;
  readonly disabled: Accessor<boolean>;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly onTrigger: (anchor: AnchorBoxTuple) => void;
}

export function SelectPillButton(scope: Scope, props: SelectPillProps): LimChild {
  return PillButton(scope, {
    label: props.label,
    trailingIcon: fixed('down'),
    variant: fixed('soft'),
    height: props.height,
    paddingX: fixed(14),
    fontSize: fixed(TYPOGRAPHY.caption),
    fontWeight: fixed(500),
    disabled: props.disabled,
    a11yLabel: fixed(props.a11yLabel),
    palette: props.palette,
    reduced: props.reduced,
    interactions: props.interactions,
    pressInScroll: true,
    onTrigger: props.onTrigger,
  });
}

export interface SettingsSelectRowProps {
  readonly title: Accessor<string>;
  readonly hint: Accessor<string>;
  readonly selectLabel: Accessor<string>;
  readonly a11yLabel: string;
  readonly showTopDivider: boolean;
  readonly controlHeight: Accessor<number>;
  readonly onSelect: (anchor: AnchorBoxTuple) => void;
}

export function SettingsSelectRow(
  scope: Scope,
  ctx: SettingsSectionRenderCtx,
  props: SettingsSelectRowProps,
): LimChild {
  const t = taffy();
  const isCompact = computed(() => isCompactWidth(ctx.width()));

  return Row(
    scope,
    {
      width: '100%',
      minHeight: () => (isCompact() ? 60 : 56),
      align: 'center',
      justify: 'between',
      gap: 16,
      padding: () => ({
        top: 12,
        bottom: 12,
        left: isCompact() ? 14 : 16,
        right: isCompact() ? 14 : 16,
      }),
      shrink: 0,
      style: fixed({ position: t.Position.Relative }),
    },
    props.showTopDivider
      ? Divider(scope, { palette: ctx.palette, position: 'absoluteTop', inset: fixed(16) })
      : null,
    Column(
      scope,
      {
        grow: 1,
        shrink: 1,
        minWidth: 0,
        gap: 3,
      },
      Text(scope, {
        text: props.title,
        fontSize: fixed(TYPOGRAPHY.label),
        fontWeight: fixed(500),
        color: () => color4f(ctx.palette().ink),
      }),
      Show({
        when: () => {
          const text = props.hint();
          return text.length > 0 ? text : null;
        },
        children: (hintScope, hintVal) =>
          Text(hintScope, {
            text: hintVal,
            fontSize: fixed(TYPOGRAPHY.micro),
            fontWeight: fixed(400),
            color: () => color4f(ctx.palette().muted),
          }),
      }),
    ),
    SelectPillButton(scope, {
      label: props.selectLabel,
      a11yLabel: props.a11yLabel,
      height: props.controlHeight,
      disabled: ctx.store.pending,
      palette: ctx.palette,
      reduced: ctx.reduced,
      interactions: ctx.interactions,
      onTrigger: props.onSelect,
    }),
  );
}

export interface SettingsToggleRowProps {
  readonly title: Accessor<string>;
  readonly hint: Accessor<string>;
  readonly checked: Accessor<boolean>;
  readonly depDisabled: Accessor<boolean>;
  readonly showTopDivider: boolean;
  readonly onChange: (next: boolean) => void;
}

export function SettingsToggleRow(
  scope: Scope,
  ctx: SettingsSectionRenderCtx,
  props: SettingsToggleRowProps,
): LimChild {
  const t = taffy();
  const isCompact = computed(() => isCompactWidth(ctx.width()));
  const interactionDisabled = computed<boolean>(() => props.depDisabled() || ctx.store.pending());

  const rowInteractive = useInteractive(scope, ctx.interactions, {
    onClick: () => {
      if (!interactionDisabled()) {
        props.onChange(!props.checked());
      }
    },
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
  });

  const rowVisual = (): VisualSpec => {
    const disabled = props.depDisabled();
    const spec: VisualSpec = {
      hit: disabled ? HitMode.PassThroughSelf : HitMode.Auto,
    };
    if (!disabled && !ctx.store.pending() && rowInteractive.pressed()) {
      spec.layer = { opacity: 0.78 };
    }
    return spec;
  };

  const textAlpha = () => (props.depDisabled() ? 0.45 : 1);

  return Row(
    scope,
    {
      width: '100%',
      minHeight: () => (isCompact() ? 60 : 56),
      align: 'center',
      justify: 'between',
      gap: 16,
      padding: () => ({
        top: 12,
        bottom: 12,
        left: isCompact() ? 14 : 16,
        right: isCompact() ? 14 : 16,
      }),
      shrink: 0,
      style: fixed({ position: t.Position.Relative }),
      visual: rowVisual,
      attach: rowInteractive.attach,
    },
    props.showTopDivider
      ? Divider(scope, { palette: ctx.palette, position: 'absoluteTop', inset: fixed(16) })
      : null,
    Column(
      scope,
      {
        grow: 1,
        shrink: 1,
        minWidth: 0,
        gap: 3,
      },
      Text(scope, {
        text: props.title,
        fontSize: fixed(TYPOGRAPHY.label),
        fontWeight: fixed(500),
        color: () => color4f(ctx.palette().ink, textAlpha()),
      }),
      Show({
        when: () => {
          const text = props.hint();
          return text.length > 0 ? text : null;
        },
        children: (hintScope, hintVal) =>
          Text(hintScope, {
            text: hintVal,
            fontSize: fixed(TYPOGRAPHY.micro),
            fontWeight: fixed(400),
            color: () => color4f(ctx.palette().muted, textAlpha()),
          }),
      }),
    ),
    Switch(scope, {
      checked: props.checked,
      disabled: interactionDisabled,
      a11yLabel: props.title,
      palette: ctx.palette,
      interactions: ctx.interactions,
      reduced: ctx.reduced,
      pressInScroll: true,
      onChange: props.onChange,
    }),
  );
}

export function UnavailableRetryRow(
  scope: Scope,
  message: string,
  ctx: SettingsSectionRenderCtx,
): LimChild {
  const t = taffy();
  const isCompact = computed(() => isCompactWidth(ctx.width()));

  return Row(
    scope,
    {
      width: ctx.contentWidth,
      align: 'center',
      justify: 'between',
      gap: 12,
      shrink: 0,
    },
    Text(scope, {
      text: fixed(message),
      fontSize: fixed(TYPOGRAPHY.caption),
      fontWeight: fixed(400),
      color: () => color4f(ctx.palette().danger),
      style: fixed({
        flexGrow: 1,
        flexShrink: 1,
        minSize: { width: t.Dimension.length(0) },
      }),
    }),
    Button(scope, {
      variant: 'secondary',
      label: fixed('重试'),
      fontSize: fixed(TYPOGRAPHY.caption),
      minHitHeight: 36,
      style: () => ({
        minSize: { height: t.Dimension.length(isCompact() ? 40 : 36) },
      }),
      palette: ctx.palette,
      interactions: ctx.interactions,
      reduced: ctx.reduced,
      pressInScroll: true,
      onClick: () => ctx.store.refresh(),
    }),
  );
}
