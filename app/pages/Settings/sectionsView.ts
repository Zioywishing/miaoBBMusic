import {
  For,
  LimNode,
  Match,
  Show,
  Switch as ControlSwitch,
  computed,
  fixed,
  signal,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import {
  ClipScope,
  HitMode,
  taffy,
  type DrawOp,
  type NodeHandle,
  type NodeShape,
  type TaffyStyle,
  type TaffyStyleFull,
  type VisualSpec,
} from '@lim/ui-core';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import {
  Avatar,
  Button,
  Card,
  Column,
  Flex,
  Grid,
  Icon,
  Row,
  Skeleton,
  Switch,
  Text,
  TextInput,
  type TextInputInstance,
} from '../../components';
import { observeNodeLayout } from '../../native/layoutMeasure';
import type { AllowedSettingSelectKey } from '../../native/uiIntents';
import {
  BLOCKLIST_LIMIT,
  BLOCKLIST_PREVIEW_LIMIT,
  THEME_OPTIONS,
  isKnownSelectKey,
  type SettingsHubLinkItem,
  type SettingsStore,
  type ThemeModeValue,
} from '../../stores/settings/page';
import {
  HIT_TARGET_MIN,
  RADIUS,
  TYPOGRAPHY,
  WIDE_BREAKPOINT,
  color4f,
  resolvePalette,
  type ThemePalette,
} from '../../theme/tokens';
import type { Fields } from '../../utils/scalars';
import { appearance, controlRows } from './controls';
import { content, playback, shortcuts } from './definitions';

export const SETTINGS_ACCOUNT_CARD_HEIGHT = 84;
export const SETTINGS_HUB_ROW_HEIGHT = 56;
export const SETTINGS_COMPACT_BREAKPOINT = 600;
export const SETTINGS_STACKED_BREAKPOINT = 480;

const THEME_PREVIEW_TEAL = '#81a4a0';
const THEME_PREVIEW_WARM = '#d1a374';

export interface SettingsSectionRenderCtx {
  readonly width: Accessor<number>;
  readonly contentWidth: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly store: SettingsStore;
  readonly interactions: InteractionRegistry;
  readonly onKeywordInputController?: ((handle: TextInputInstance) => void) | undefined;
}

function isCompactWidth(width: number): boolean {
  return width <= SETTINGS_COMPACT_BREAKPOINT;
}

function isStackedWidth(width: number): boolean {
  return width <= SETTINGS_STACKED_BREAKPOINT;
}

function isTouchMode(width: number, coarse: boolean): boolean {
  return width <= SETTINGS_COMPACT_BREAKPOINT || coarse;
}

function AbsoluteTopDivider(palette: Accessor<ThemePalette>, inset = 16): LimChild {
  const t = taffy();
  return LimNode({
    style: fixed({
      position: t.Position.Absolute,
      inset: {
        left: t.LengthPercentageAuto.length(inset),
        right: t.LengthPercentageAuto.length(inset),
        top: t.LengthPercentageAuto.length(0),
      },
      size: { height: t.Dimension.length(1) },
    }),
    visual: () => ({
      hit: HitMode.IgnoreSubtree,
      content: [{ op: 'shape', paint: { color: color4f(palette().line) } }],
    }),
  });
}

function BlockDivider(palette: Accessor<ThemePalette>, verticalMargin = 8): LimChild {
  const t = taffy();
  return LimNode({
    style: fixed({
      flexShrink: 0,
      size: {
        width: t.Dimension.percent(1),
        height: t.Dimension.length(1),
      },
      margin: {
        top: t.LengthPercentageAuto.length(verticalMargin),
        bottom: t.LengthPercentageAuto.length(verticalMargin),
      },
    }),
    visual: () => ({
      hit: HitMode.IgnoreSubtree,
      content: [{ op: 'shape', paint: { color: color4f(palette().line) } }],
    }),
  });
}

interface SelectPillProps {
  readonly label: Accessor<string>;
  readonly a11yLabel: string;
  readonly height: Accessor<number>;
  readonly disabled: Accessor<boolean>;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly onClick: () => void;
}

function SelectPillButton(scope: Scope, props: SelectPillProps): LimChild {
  const t = taffy();
  const measured = signal<{ readonly width: number; readonly height: number } | null>(null);

  const interactive = useInteractive(scope, props.interactions, {
    onClick: () => {
      if (!props.disabled()) {
        props.onClick();
      }
    },
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: props.a11yLabel,
      value: props.label(),
      disabled: props.disabled(),
    }),
  });

  const style = (): TaffyStyleFull => {
    const st = t.Style.default();
    st.display = t.Display.Flex;
    st.flexDirection = t.FlexDirection.Row;
    st.alignItems = t.AlignItems.Center;
    st.justifyContent = t.JustifyContent.Center;
    st.flexShrink = 0;
    st.size.height = t.Dimension.length(props.height());
    st.gap.width = t.LengthPercentage.length(8);
    st.padding.left = t.LengthPercentage.length(14);
    st.padding.right = t.LengthPercentage.length(12);
    return st;
  };

  const visual = (): VisualSpec => {
    const p = props.palette();
    const disabled = props.disabled();
    const pressed = !disabled && interactive.pressed();
    const hovered = !disabled && !props.reduced() && interactive.hovered();
    const h = props.height();
    const box = measured();
    const w = box?.width ?? 0;
    const hasBounds = w > 0 && h > 0;
    const radius = h * 0.5;

    const shape: NodeShape = hasBounds
      ? { kind: 'RRect', rect: { x: 0, y: 0, width: w, height: h }, radius }
      : { kind: 'SelfBox' };

    const bgHex = hovered ? p.hover : p.soft;
    const underlay: DrawOp[] = [{ op: 'shape', paint: { color: color4f(bgHex), antiAlias: true } }];
    if (hasBounds && w > 1 && h > 1) {
      underlay.push({
        op: 'shape',
        geometry: {
          kind: 'RRect',
          rect: { x: 0.5, y: 0.5, width: w - 1, height: h - 1 },
          radius: Math.max(0, radius - 0.5),
        },
        paint: {
          style: 'Stroke',
          strokeWidth: 1,
          color: color4f(p.line),
          antiAlias: true,
        },
      });
    } else {
      underlay.push({
        op: 'shape',
        paint: {
          style: 'Stroke',
          strokeWidth: 1,
          color: color4f(p.line),
          antiAlias: true,
        },
      });
    }

    const spec: VisualSpec = {
      shape,
      hit: HitMode.Auto,
      underlay,
    };
    if (disabled) {
      spec.layer = { opacity: 0.45 };
    } else if (pressed) {
      spec.layer = { opacity: 0.84 };
    }
    return spec;
  };

  let unobserveBtn: (() => void) | undefined;
  return LimNode(
    {
      style,
      visual,
      attach: interactive.attach,
      onMountNode: (handle: NodeHandle) => {
        unobserveBtn?.();
        unobserveBtn = observeNodeLayout(handle, (box) => {
          const prev = measured();
          if (
            prev === null ||
            Math.abs(prev.width - box.width) > 0.25 ||
            Math.abs(prev.height - box.height) > 0.25
          ) {
            measured(box);
          }
        });
      },
      onUnmountNode: () => {
        unobserveBtn?.();
        unobserveBtn = undefined;
        measured(null);
      },
    },
    Text(scope, {
      text: props.label,
      fontSize: fixed(TYPOGRAPHY.caption),
      fontWeight: fixed(500),
      color: () => color4f(props.palette().ink),
      maxLines: fixed(1),
    }),
    Icon(scope, {
      name: fixed('down'),
      size: fixed(14),
      color: () => color4f(props.palette().muted),
    }),
  );
}

function UnavailableRetryRow(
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

// ---------------------------------------------------------------------------
// 1. Hub Section
// ---------------------------------------------------------------------------

function SettingsHubRow(
  scope: Scope,
  item: Accessor<SettingsHubLinkItem>,
  showTopDivider: Accessor<boolean>,
  ctx: SettingsSectionRenderCtx,
): LimChild {
  const t = taffy();

  const interactive = useInteractive(scope, ctx.interactions, {
    onClick: () => ctx.store.openHubLink(item().target),
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => {
      const cur = item();
      return {
        role: A11yRole.Button,
        label: cur.label,
        ...(cur.value.length > 0 ? { value: cur.value } : {}),
      };
    },
  });

  const rowVisual = (): VisualSpec => {
    const spec: VisualSpec = { hit: HitMode.Auto };
    if (interactive.pressed()) {
      spec.layer = { opacity: 0.72 };
    }
    return spec;
  };

  return Row(
    scope,
    {
      width: '100%',
      height: SETTINGS_HUB_ROW_HEIGHT,
      align: 'center',
      padding: { left: 16, right: 16 },
      shrink: 0,
      style: fixed({ position: t.Position.Relative }),
      visual: rowVisual,
      attach: interactive.attach,
    },
    Show({
      when: showTopDivider,
      children: () => AbsoluteTopDivider(ctx.palette, 16),
    }),
    Text(scope, {
      text: () => item().label,
      fontSize: fixed(15),
      fontWeight: fixed(400),
      color: () => color4f(ctx.palette().ink),
      maxLines: fixed(1),
      style: fixed({
        flexGrow: 1,
        flexShrink: 1,
        minSize: { width: t.Dimension.length(0) },
      }),
    }),
    ControlSwitch({
      children: [
        Match({
          when: () => {
            const val = item().value;
            return val.length > 0 ? val : null;
          },
          children: (valScope, val) =>
            Text(valScope, {
              text: val,
              fontSize: fixed(TYPOGRAPHY.caption),
              fontWeight: fixed(400),
              color: () => color4f(ctx.palette().muted),
              maxLines: fixed(1),
              style: fixed({
                flexShrink: 0,
                margin: { left: t.LengthPercentageAuto.length(8) },
              }),
            }),
        }),
        Match({
          when: () => (item().pending ? true : false),
          children: (skelScope) =>
            Skeleton(skelScope, {
              width: fixed(56),
              height: fixed(13),
              radius: fixed(6),
              color: () => color4f(ctx.palette().soft),
              style: fixed({
                margin: { left: t.LengthPercentageAuto.length(8) },
              }),
            }),
        }),
      ],
    }),
    Icon(scope, {
      name: fixed('chevron'),
      size: fixed(18),
      color: () => color4f(ctx.palette().muted),
      style: fixed({
        margin: { left: t.LengthPercentageAuto.length(6) },
      }),
    }),
  );
}

const HUB_GROUP_INDICES = [0, 1, 2, 3] as const;

export function SettingsHubSection(scope: Scope, ctx: SettingsSectionRenderCtx): LimChild {
  const t = taffy();
  const sectionGap = computed(() => (ctx.width() >= WIDE_BREAKPOINT ? 32 : 24));
  const isCompact = computed(() => isCompactWidth(ctx.width()));

  const accountCard = Card(
    scope,
    {
      palette: ctx.palette,
      width: ctx.contentWidth,
      height: SETTINGS_ACCOUNT_CARD_HEIGHT,
      radius: RADIUS.card,
      style: fixed({ flexShrink: 0 }),
    },
    Show({
      when: ctx.store.signed,
      fallback: (guestScope) => {
        const guestInteractive = useInteractive(guestScope, ctx.interactions, {
          onClick: () => ctx.store.openAccount(),
          trackPress: true,
          trackHover: true,
          pressInScroll: true,
          a11y: () => ({
            role: A11yRole.Button,
            label: '登录',
            description: '登录后同步账号数据',
          }),
        });
        return Row(
          guestScope,
          {
            width: '100%',
            height: SETTINGS_ACCOUNT_CARD_HEIGHT,
            align: 'center',
            padding: { left: 16, right: 16 },
            gap: 16,
            visual: (): VisualSpec => ({
              hit: HitMode.Auto,
              ...(guestInteractive.pressed() ? { layer: { opacity: 0.72 } } : {}),
            }),
            attach: guestInteractive.attach,
          },
          Avatar(guestScope, {
            size: fixed(52),
            variant: fixed('profile'),
            background: () => ctx.palette().soft,
            assetKey: fixed(''),
            palette: ctx.palette,
          }),
          Column(
            guestScope,
            {
              grow: 1,
              shrink: 1,
              minWidth: 0,
              justify: 'center',
              gap: 4,
            },
            Text(guestScope, {
              text: fixed('登录'),
              fontSize: fixed(17),
              fontWeight: fixed(700),
              color: () => color4f(ctx.palette().ink),
              maxLines: fixed(1),
            }),
            Text(guestScope, {
              text: fixed('登录后同步账号数据'),
              fontSize: fixed(TYPOGRAPHY.caption),
              fontWeight: fixed(400),
              color: () => color4f(ctx.palette().muted),
              maxLines: fixed(1),
            }),
          ),
          Icon(guestScope, {
            name: fixed('chevron'),
            size: fixed(18),
            color: () => color4f(ctx.palette().muted),
          }),
        );
      },
      children: (signedScope) => {
        const leftInteractive = useInteractive(signedScope, ctx.interactions, {
          onClick: () => ctx.store.openAccount(),
          trackPress: true,
          trackHover: true,
          pressInScroll: true,
          a11y: () => {
            const acc = ctx.store.account();
            return {
              role: A11yRole.Button,
              label: acc.name,
              description: acc.subtitle,
            };
          },
        });

        return Row(
          signedScope,
          {
            width: '100%',
            height: SETTINGS_ACCOUNT_CARD_HEIGHT,
            align: 'center',
            padding: { left: 16, right: 16 },
            gap: 8,
          },
          Row(
            signedScope,
            {
              grow: 1,
              shrink: 1,
              minWidth: 0,
              height: SETTINGS_ACCOUNT_CARD_HEIGHT,
              align: 'center',
              gap: 16,
              visual: (): VisualSpec => ({
                hit: HitMode.Auto,
                ...(leftInteractive.pressed() ? { layer: { opacity: 0.72 } } : {}),
              }),
              attach: leftInteractive.attach,
            },
            Avatar(signedScope, {
              size: fixed(52),
              variant: fixed('profile'),
              background: () => ctx.palette().soft,
              assetKey: () => ctx.store.account().avatarAsset,
              palette: ctx.palette,
            }),
            Column(
              signedScope,
              {
                grow: 1,
                shrink: 1,
                minWidth: 0,
                justify: 'center',
                gap: 4,
              },
              Text(signedScope, {
                text: () => ctx.store.account().name,
                fontSize: fixed(17),
                fontWeight: fixed(700),
                color: () => color4f(ctx.palette().ink),
                maxLines: fixed(1),
              }),
              Text(signedScope, {
                text: () => ctx.store.account().subtitle,
                fontSize: fixed(TYPOGRAPHY.caption),
                fontWeight: fixed(400),
                color: () => color4f(ctx.palette().muted),
                maxLines: fixed(1),
              }),
            ),
          ),
          Button(signedScope, {
            variant: 'secondary',
            label: fixed('退出'),
            fontSize: fixed(TYPOGRAPHY.caption),
            fontWeight: fixed(500),
            minHitHeight: 40,
            disabled: ctx.store.pending,
            palette: ctx.palette,
            interactions: ctx.interactions,
            reduced: ctx.reduced,
            pressInScroll: true,
            style: () => ({
              minSize: {
                width: t.Dimension.length(64),
                height: t.Dimension.length(isCompact() ? 40 : 36),
              },
              padding: {
                left: t.LengthPercentage.length(14),
                right: t.LengthPercentage.length(14),
                top: t.LengthPercentage.length(6),
                bottom: t.LengthPercentage.length(6),
              },
            }),
            onClick: () => ctx.store.logout(),
          }),
        );
      },
    }),
  );

  const linkGroupCards = HUB_GROUP_INDICES.map((groupIdx) => {
    const groupItems = computed(() => ctx.store.hubGroups()[groupIdx] ?? []);
    const cardHeight = computed(() => groupItems().length * SETTINGS_HUB_ROW_HEIGHT);

    return Card(
      scope,
      {
        palette: ctx.palette,
        width: ctx.contentWidth,
        height: cardHeight,
        radius: RADIUS.card,
        style: fixed({ flexShrink: 0 }),
      },
      Column(
        scope,
        { width: '100%' },
        For({
          each: groupItems,
          key: (item) => item.id,
          children: (rowScope, item, idx) => SettingsHubRow(rowScope, item, () => idx() > 0, ctx),
        }),
      ),
    );
  });

  return Column(
    scope,
    {
      width: ctx.contentWidth,
      gap: sectionGap,
      shrink: 0,
    },
    accountCard,
    ...linkGroupCards,
  );
}

// ---------------------------------------------------------------------------
// 2. Appearance Section
// ---------------------------------------------------------------------------

function buildThemePreviewVisual(
  cw: number,
  ch: number,
  sidesDark: readonly [boolean, boolean],
  active: boolean,
  p: ThemePalette,
): VisualSpec {
  const halfW = cw * 0.5;
  const leftPalette = resolvePalette(sidesDark[0]);
  const rightPalette = resolvePalette(sidesDark[1]);
  const thumbH = ch * 0.31;
  const leftBx = 8;
  const rightBx = halfW + 3;
  const sideBw = Math.max(4, halfW - 11);

  const underlay: DrawOp[] = [
    {
      op: 'shape',
      geometry: { kind: 'Rect', rect: { x: 0, y: 0, width: halfW, height: ch } },
      paint: { color: color4f(leftPalette.surface), antiAlias: true },
    },
    {
      op: 'shape',
      geometry: { kind: 'Rect', rect: { x: halfW, y: 0, width: cw - halfW, height: ch } },
      paint: { color: color4f(rightPalette.surface), antiAlias: true },
    },
  ];

  const contentOps: DrawOp[] = [
    // Left preview mini thumbnail + text placeholder bars
    {
      op: 'shape',
      geometry: {
        kind: 'RRect',
        rect: { x: leftBx, y: 14, width: sideBw, height: thumbH },
        radius: 6,
      },
      paint: { color: color4f(THEME_PREVIEW_TEAL), antiAlias: true },
    },
    {
      op: 'shape',
      geometry: {
        kind: 'RRect',
        rect: { x: leftBx, y: thumbH + 21, width: sideBw * 0.9, height: 4 },
        radius: 2,
      },
      paint: { color: color4f(leftPalette.ink), antiAlias: true },
    },
    {
      op: 'shape',
      geometry: {
        kind: 'RRect',
        rect: { x: leftBx, y: thumbH + 30, width: sideBw * 0.56, height: 3 },
        radius: 1.5,
      },
      paint: { color: color4f(leftPalette.muted), antiAlias: true },
    },
    // Right preview mini thumbnail + text placeholder bars
    {
      op: 'shape',
      geometry: {
        kind: 'RRect',
        rect: { x: rightBx, y: 14, width: sideBw, height: thumbH },
        radius: 6,
      },
      paint: { color: color4f(THEME_PREVIEW_WARM), antiAlias: true },
    },
    {
      op: 'shape',
      geometry: {
        kind: 'RRect',
        rect: { x: rightBx, y: thumbH + 21, width: sideBw * 0.9, height: 4 },
        radius: 2,
      },
      paint: { color: color4f(rightPalette.ink), antiAlias: true },
    },
    {
      op: 'shape',
      geometry: {
        kind: 'RRect',
        rect: { x: rightBx, y: thumbH + 30, width: sideBw * 0.56, height: 3 },
        radius: 1.5,
      },
      paint: { color: color4f(rightPalette.muted), antiAlias: true },
    },
    // Bottom floating capsule navigation bar + 3 dots
    {
      op: 'shape',
      geometry: {
        kind: 'RRect',
        rect: { x: cw * 0.24, y: ch - 30, width: cw * 0.52, height: 20 },
        radius: 10,
      },
      paint: { color: color4f(p.soft), antiAlias: true },
    },
    ...[0, 1, 2].map((n): DrawOp => ({
      op: 'shape',
      geometry: {
        kind: 'RRect',
        rect: { x: cw * (0.37 + 0.13 * n) - 2, y: ch - 22, width: 4, height: 4 },
        radius: 2,
      },
      paint: { color: color4f(p.secondary), antiAlias: true },
    })),
  ];

  const strokeWidth = active ? 2 : 1;
  const strokeInset = strokeWidth * 0.5;
  const overlay: DrawOp[] = [
    {
      op: 'shape',
      geometry: {
        kind: 'RRect',
        rect: {
          x: strokeInset,
          y: strokeInset,
          width: Math.max(0, cw - strokeWidth),
          height: Math.max(0, ch - strokeWidth),
        },
        radius: Math.max(0, 15 - strokeInset),
      },
      paint: {
        style: 'Stroke',
        strokeWidth,
        color: color4f(active ? p.ink : p.line),
        antiAlias: true,
      },
    },
  ];

  return {
    shape: {
      kind: 'RRect',
      rect: { x: 0, y: 0, width: cw, height: ch },
      radius: 15,
    },
    clip: ClipScope.All,
    hit: HitMode.IgnoreSubtree,
    underlay,
    content: contentOps,
    overlay,
  };
}

export function SettingsAppearanceSection(scope: Scope, ctx: SettingsSectionRenderCtx): LimChild {
  const t = taffy();
  const cardWidth = computed(() => Math.max(40, (ctx.contentWidth() - 24) / 3));
  const cardHeight = computed(() => Math.min(172, Math.max(108, cardWidth() * 1.26)));
  const isCompact = computed(() => isCompactWidth(ctx.width()));
  const controlH = computed(() => (isTouchMode(ctx.width(), ctx.store.coarse()) ? 44 : 36));
  const appearancePlan = computed(() => appearance(ctx.store.values() as Fields));
  const glassRow = computed(() => appearancePlan().rows[0]);

  const themeCards = THEME_OPTIONS.map(([modeValue, label]) => {
    const sidesDark: readonly [boolean, boolean] = [modeValue === 'dark', modeValue !== 'light'];
    const isActive = computed(() => ctx.store.themeMode() === modeValue);

    const interactive = useInteractive(scope, ctx.interactions, {
      onClick: () => ctx.store.selectTheme(modeValue as ThemeModeValue),
      trackPress: true,
      trackHover: true,
      pressInScroll: true,
      a11y: () => ({
        role: A11yRole.Button,
        label,
        selected: isActive(),
        disabled: ctx.store.pending(),
      }),
    });

    const previewStyle = computed<TaffyStyle>(() => ({
      flexShrink: 0,
      size: {
        width: t.Dimension.length(cardWidth()),
        height: t.Dimension.length(cardHeight()),
      },
    }));

    const previewVisual = computed<VisualSpec>(() =>
      buildThemePreviewVisual(cardWidth(), cardHeight(), sidesDark, isActive(), ctx.palette()),
    );

    return Column(
      scope,
      {
        align: 'center',
        gap: 8,
        visual: (): VisualSpec => {
          const spec: VisualSpec = { hit: HitMode.Auto };
          if (ctx.store.pending()) {
            spec.layer = { opacity: 0.55 };
          } else if (interactive.pressed()) {
            spec.layer = { opacity: 0.82 };
          }
          return spec;
        },
        attach: interactive.attach,
      },
      LimNode({
        style: previewStyle,
        visual: previewVisual,
      }),
      Text(scope, {
        text: fixed(label),
        fontSize: fixed(TYPOGRAPHY.label),
        fontWeight: () => (isActive() ? 700 : 400),
        color: () => color4f(ctx.palette().ink),
        align: fixed('center'),
        maxLines: fixed(1),
      }),
    );
  });

  const glassTitle = computed(() => glassRow()?.title ?? '材质');
  const glassHint = computed(
    () => glassRow()?.hint ?? '质量版以全分辨率渲染，性能版降低模糊层采样精度',
  );
  const glassSelectLabel = computed(() => glassRow()?.control.label ?? ctx.store.glassModeLabel());

  return Column(
    scope,
    {
      width: ctx.contentWidth,
      gap: 24,
      shrink: 0,
    },
    Grid(
      scope,
      {
        columns: 3,
        gap: 12,
        width: ctx.contentWidth,
      },
      ...themeCards,
    ),
    Column(
      scope,
      {
        width: ctx.contentWidth,
        gap: 12,
        shrink: 0,
      },
      Text(scope, {
        text: () => appearancePlan().title,
        fontSize: fixed(TYPOGRAPHY.body),
        fontWeight: fixed(700),
        color: () => color4f(ctx.palette().ink),
        maxLines: fixed(1),
        a11yRole: fixed(A11yRole.Heading),
        a11yLevel: fixed(2),
      }),
      Card(
        scope,
        {
          palette: ctx.palette,
          width: ctx.contentWidth,
          radius: RADIUS.card,
          style: fixed({ flexShrink: 0 }),
        },
        Row(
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
          },
          Column(
            scope,
            {
              grow: 1,
              shrink: 1,
              minWidth: 0,
              gap: 3,
            },
            Text(scope, {
              text: glassTitle,
              fontSize: fixed(TYPOGRAPHY.label),
              fontWeight: fixed(500),
              color: () => color4f(ctx.palette().ink),
            }),
            Text(scope, {
              text: glassHint,
              fontSize: fixed(TYPOGRAPHY.micro),
              fontWeight: fixed(400),
              color: () => color4f(ctx.palette().muted),
            }),
          ),
          SelectPillButton(scope, {
            label: glassSelectLabel,
            a11yLabel: '材质',
            height: controlH,
            disabled: ctx.store.pending,
            palette: ctx.palette,
            reduced: ctx.reduced,
            interactions: ctx.interactions,
            onClick: () => ctx.store.openSelectMenu('glassMode'),
          }),
        ),
      ),
    ),
  );
}

// ---------------------------------------------------------------------------
// 3 & 4. Interface/Content & Playback Controls Sections
// ---------------------------------------------------------------------------

export function SettingsControlsSection(
  scope: Scope,
  ctx: SettingsSectionRenderCtx,
  kind: 'content' | 'playback',
): LimChild {
  const t = taffy();
  const keys = kind === 'content' ? Object.keys(content) : Object.keys(playback);
  const isCompact = computed(() => isCompactWidth(ctx.width()));
  const controlH = computed(() => (isTouchMode(ctx.width(), ctx.store.coarse()) ? 44 : 36));

  const resolvedRows = computed(() => {
    const rows = controlRows(keys, ctx.store.values() as Fields, null, false);
    const map = new Map<string, (typeof rows)[number]>();
    for (let i = 0; i < keys.length; i++) {
      const k = keys[i];
      const r = rows[i];
      if (k !== undefined && r !== undefined) {
        map.set(k, r);
      }
    }
    return map;
  });

  const rowNodes = keys.map((key, index) => {
    const rowAccessor = computed(() => resolvedRows().get(key));
    const title = () => rowAccessor()?.title ?? key;
    const hint = () => rowAccessor()?.hint ?? '';
    const isSelect = isKnownSelectKey(key);

    if (isSelect) {
      const selectKey: AllowedSettingSelectKey = key;
      const selectLabel = computed(() => {
        const ctrl = rowAccessor()?.control;
        return ctrl?.kind === 'select' ? ctrl.label : '请选择';
      });
      const initialTitle =
        kind === 'playback' && Object.prototype.hasOwnProperty.call(playback, key)
          ? playback[key as keyof typeof playback][0]
          : key;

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
        index > 0 ? AbsoluteTopDivider(ctx.palette, 16) : null,
        Column(
          scope,
          {
            grow: 1,
            shrink: 1,
            minWidth: 0,
            gap: 3,
          },
          Text(scope, {
            text: title,
            fontSize: fixed(TYPOGRAPHY.label),
            fontWeight: fixed(500),
            color: () => color4f(ctx.palette().ink),
          }),
          Show({
            when: () => (hint().length > 0 ? hint() : null),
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
          label: selectLabel,
          a11yLabel: initialTitle,
          height: controlH,
          disabled: ctx.store.pending,
          palette: ctx.palette,
          reduced: ctx.reduced,
          interactions: ctx.interactions,
          onClick: () => ctx.store.openSelectMenu(selectKey),
        }),
      );
    }

    // Toggle row
    const checked = computed<boolean>(() => {
      const ctrl = rowAccessor()?.control;
      return ctrl?.kind === 'toggle' ? ctrl.on : false;
    });
    const depDisabled = computed<boolean>(() => {
      const ctrl = rowAccessor()?.control;
      return ctrl?.kind === 'toggle' ? ctrl.patch === null : true;
    });
    const interactionDisabled = computed<boolean>(() => depDisabled() || ctx.store.pending());

    const rowInteractive = useInteractive(scope, ctx.interactions, {
      onClick: () => {
        if (!interactionDisabled()) {
          ctx.store.updateSetting(key, !checked());
        }
      },
      trackPress: true,
      trackHover: true,
      pressInScroll: true,
    });

    const rowVisual = (): VisualSpec => {
      const disabled = depDisabled();
      const spec: VisualSpec = {
        hit: disabled ? HitMode.PassThroughSelf : HitMode.Auto,
      };
      if (!disabled && !ctx.store.pending() && rowInteractive.pressed()) {
        spec.layer = { opacity: 0.78 };
      }
      return spec;
    };

    const textAlpha = () => (depDisabled() ? 0.45 : 1);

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
      index > 0 ? AbsoluteTopDivider(ctx.palette, 16) : null,
      Column(
        scope,
        {
          grow: 1,
          shrink: 1,
          minWidth: 0,
          gap: 3,
        },
        Text(scope, {
          text: title,
          fontSize: fixed(TYPOGRAPHY.label),
          fontWeight: fixed(500),
          color: () => color4f(ctx.palette().ink, textAlpha()),
        }),
        Show({
          when: () => (hint().length > 0 ? hint() : null),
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
        checked,
        disabled: interactionDisabled,
        a11yLabel: title,
        palette: ctx.palette,
        interactions: ctx.interactions,
        reduced: ctx.reduced,
        pressInScroll: true,
        onChange: (next) => ctx.store.updateSetting(key, next),
      }),
    );
  });

  return Card(
    scope,
    {
      palette: ctx.palette,
      width: ctx.contentWidth,
      radius: RADIUS.card,
      style: fixed({ flexShrink: 0 }),
    },
    Column(scope, { width: '100%' }, ...rowNodes),
  );
}

// ---------------------------------------------------------------------------
// 5. Storage Section
// ---------------------------------------------------------------------------

export function SettingsStorageSection(scope: Scope, ctx: SettingsSectionRenderCtx): LimChild {
  const t = taffy();
  const isCompact = computed(() => isCompactWidth(ctx.width()));
  const cacheRow = computed(
    () =>
      controlRows(
        ['cache'],
        ctx.store.values() as Fields,
        ctx.store.cacheLabel(),
        ctx.store.loading(),
      )[0],
  );
  const clearLabel = computed(() => {
    const ctrl = cacheRow()?.control;
    return ctrl?.kind === 'cache' ? ctrl.label : '清理缓存';
  });
  const retryLabel = computed(() => {
    const ctrl = cacheRow()?.control;
    return ctrl?.kind === 'cache' ? ctrl.retry : null;
  });

  return Card(
    scope,
    {
      palette: ctx.palette,
      width: ctx.contentWidth,
      radius: RADIUS.card,
      style: fixed({ flexShrink: 0 }),
    },
    Row(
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
      },
      Text(scope, {
        text: () => cacheRow()?.title ?? '本地缓存',
        fontSize: fixed(TYPOGRAPHY.label),
        fontWeight: fixed(500),
        color: () => color4f(ctx.palette().ink),
        maxLines: fixed(1),
      }),
      Row(
        scope,
        {
          align: 'center',
          gap: 8,
          shrink: 0,
        },
        ControlSwitch({
          fallback: (skelScope) =>
            Skeleton(skelScope, {
              width: fixed(72),
              height: fixed(14),
              radius: fixed(6),
              color: () => color4f(ctx.palette().soft),
            }),
          children: [
            Match({
              when: () => ctx.store.cacheLabel(),
              children: (valScope, label) =>
                Text(valScope, {
                  text: label,
                  fontSize: fixed(TYPOGRAPHY.caption),
                  fontWeight: fixed(400),
                  color: () => color4f(ctx.palette().muted),
                  maxLines: fixed(1),
                }),
            }),
            Match({
              when: () => retryLabel(),
              children: (retryScope, text) =>
                Button(retryScope, {
                  variant: 'secondary',
                  label: text,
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
            }),
          ],
        }),
        Button(scope, {
          variant: 'secondary',
          label: clearLabel,
          fontSize: fixed(TYPOGRAPHY.caption),
          minHitHeight: 36,
          style: () => ({
            minSize: { height: t.Dimension.length(isCompact() ? 40 : 36) },
          }),
          disabled: () => ctx.store.cacheLabel() === null || ctx.store.pending(),
          palette: ctx.palette,
          interactions: ctx.interactions,
          reduced: ctx.reduced,
          pressInScroll: true,
          onClick: () => ctx.store.clearCache(),
        }),
      ),
    ),
  );
}

// ---------------------------------------------------------------------------
// 6. Backup & Migration Section
// ---------------------------------------------------------------------------

export function SettingsBackupSection(scope: Scope, ctx: SettingsSectionRenderCtx): LimChild {
  const t = taffy();
  const isCompact = computed(() => isCompactWidth(ctx.width()));
  const backupRow = controlRows(['backup'], {}, null, false)[0];
  const title = backupRow?.title ?? '备份与迁移';
  const hint =
    backupRow?.hint ??
    '备份或合并导入本地收藏夹与片段书签 (.miaobili.json / \u200b.miaomusic.json)';
  const importLabel =
    backupRow?.control.kind === 'backup' ? backupRow.control.importLabel : '导入备份';
  const exportLabel =
    backupRow?.control.kind === 'backup' ? backupRow.control.exportLabel : '导出备份';

  return Card(
    scope,
    {
      palette: ctx.palette,
      width: ctx.contentWidth,
      radius: RADIUS.card,
      style: fixed({ flexShrink: 0 }),
    },
    Flex(
      scope,
      {
        width: '100%',
        direction: () => (isCompact() ? 'column' : 'row'),
        align: () => (isCompact() ? 'stretch' : 'center'),
        justify: 'between',
        gap: () => (isCompact() ? 10 : 16),
        padding: () => ({
          top: 12,
          bottom: 12,
          left: isCompact() ? 14 : 16,
          right: isCompact() ? 14 : 16,
        }),
      },
      Column(
        scope,
        {
          grow: 1,
          shrink: 1,
          minWidth: 0,
          gap: 3,
        },
        Text(scope, {
          text: fixed(title),
          fontSize: fixed(TYPOGRAPHY.label),
          fontWeight: fixed(500),
          color: () => color4f(ctx.palette().ink),
        }),
        Text(scope, {
          text: fixed(hint),
          fontSize: fixed(TYPOGRAPHY.micro),
          fontWeight: fixed(400),
          color: () => color4f(ctx.palette().muted),
        }),
      ),
      Row(
        scope,
        {
          gap: 8,
          shrink: 0,
          align: 'center',
        },
        Button(scope, {
          variant: 'secondary',
          label: fixed(importLabel),
          fontSize: fixed(TYPOGRAPHY.caption),
          minHitHeight: 36,
          style: () => ({
            minSize: { height: t.Dimension.length(isCompact() ? 40 : 36) },
          }),
          disabled: ctx.store.pending,
          palette: ctx.palette,
          interactions: ctx.interactions,
          reduced: ctx.reduced,
          pressInScroll: true,
          onClick: () => ctx.store.importBackup(),
        }),
        Button(scope, {
          variant: 'secondary',
          label: fixed(exportLabel),
          fontSize: fixed(TYPOGRAPHY.caption),
          minHitHeight: 36,
          style: () => ({
            minSize: { height: t.Dimension.length(isCompact() ? 40 : 36) },
          }),
          disabled: ctx.store.pending,
          palette: ctx.palette,
          interactions: ctx.interactions,
          reduced: ctx.reduced,
          pressInScroll: true,
          onClick: () => ctx.store.exportBackup(),
        }),
      ),
    ),
  );
}

// ---------------------------------------------------------------------------
// 7. Shortcuts Section
// ---------------------------------------------------------------------------

export function SettingsShortcutsSection(scope: Scope, ctx: SettingsSectionRenderCtx): LimChild {
  const t = taffy();

  return Column(
    scope,
    {
      width: ctx.contentWidth,
      gap: 16,
      shrink: 0,
    },
    ...shortcuts.map(([groupTitle, items]) =>
      Column(
        scope,
        {
          width: ctx.contentWidth,
          gap: 6,
          shrink: 0,
        },
        Text(scope, {
          text: fixed(groupTitle),
          fontSize: fixed(TYPOGRAPHY.micro),
          fontWeight: fixed(500),
          color: () => color4f(ctx.palette().muted),
          maxLines: fixed(1),
          a11yRole: fixed(A11yRole.Heading),
          a11yLevel: fixed(3),
        }),
        Card(
          scope,
          {
            palette: ctx.palette,
            background: () => ctx.palette().soft,
            width: ctx.contentWidth,
            radius: RADIUS.thumb,
            padding: { top: 4, bottom: 4 },
            style: fixed({ flexShrink: 0 }),
          },
          Column(
            scope,
            { width: '100%' },
            ...items.map(([keyLabel, desc], idx) =>
              Row(
                scope,
                {
                  width: '100%',
                  minHeight: 38,
                  align: 'center',
                  justify: 'between',
                  gap: 12,
                  padding: { left: 12, right: 12, top: 6, bottom: 6 },
                  shrink: 0,
                  style: fixed({ position: t.Position.Relative }),
                },
                idx > 0 ? AbsoluteTopDivider(ctx.palette, 12) : null,
                Card(
                  scope,
                  {
                    palette: ctx.palette,
                    background: () => ctx.palette().surface,
                    outlined: true,
                    radius: 6,
                    padding: { left: 7, right: 7, top: 3, bottom: 3 },
                    style: fixed({ flexShrink: 0 }),
                  },
                  Text(scope, {
                    text: fixed(keyLabel),
                    fontSize: fixed(11.5),
                    fontWeight: fixed(400),
                    color: () => color4f(ctx.palette().ink),
                    maxLines: fixed(1),
                  }),
                ),
                Text(scope, {
                  text: fixed(desc),
                  fontSize: fixed(TYPOGRAPHY.caption),
                  fontWeight: fixed(400),
                  color: () => color4f(ctx.palette().muted),
                  align: fixed('right'),
                  style: fixed({
                    flexGrow: 1,
                    flexShrink: 1,
                    minSize: { width: t.Dimension.length(0) },
                  }),
                }),
              ),
            ),
          ),
        ),
      ),
    ),
  );
}

// ---------------------------------------------------------------------------
// 8. Diagnostics / About Section
// ---------------------------------------------------------------------------

function DiagnosticsSkeletonView(scope: Scope, ctx: SettingsSectionRenderCtx): LimChild {
  const t = taffy();
  const isStacked = computed(() => isStackedWidth(ctx.width()));
  const isCompact = computed(() => isCompactWidth(ctx.width()));
  const labelWidths = [76, 68, 92, 88] as const;
  const valueWidths = [140, 110, 160, 200] as const;

  return Column(
    scope,
    {
      width: ctx.contentWidth,
      gap: 12,
      shrink: 0,
    },
    Card(
      scope,
      {
        palette: ctx.palette,
        background: () => ctx.palette().soft,
        width: ctx.contentWidth,
        radius: RADIUS.thumb,
        padding: { top: 4, bottom: 4 },
        style: fixed({ flexShrink: 0 }),
      },
      Column(
        scope,
        { width: '100%' },
        ...labelWidths.map((lw, i) =>
          Flex(
            scope,
            {
              width: '100%',
              direction: () => (isStacked() ? 'column' : 'row'),
              align: () => (isStacked() ? 'start' : 'center'),
              justify: 'between',
              gap: 8,
              minHeight: () => (isStacked() ? 54 : 38),
              padding: { left: 14, right: 14, top: 8, bottom: 8 },
              shrink: 0,
              style: fixed({ position: t.Position.Relative }),
            },
            i > 0 ? AbsoluteTopDivider(ctx.palette, 14) : null,
            Skeleton(scope, {
              width: fixed(lw),
              height: fixed(13),
              radius: fixed(6),
              color: () => color4f(ctx.palette().surface),
            }),
            Skeleton(scope, {
              width: () => Math.min(valueWidths[i]!, Math.max(60, ctx.contentWidth() - 140)),
              height: fixed(13),
              radius: fixed(6),
              color: () => color4f(ctx.palette().surface),
            }),
          ),
        ),
      ),
    ),
    Skeleton(scope, {
      width: fixed(118),
      height: () => (isCompact() ? 40 : 36),
      radius: fixed(20),
      color: () => color4f(ctx.palette().soft),
    }),
    Skeleton(scope, {
      width: () => Math.min(280, ctx.contentWidth() * 0.68),
      height: fixed(12),
      radius: fixed(6),
      color: () => color4f(ctx.palette().soft),
    }),
  );
}

export function SettingsDiagnosticsSection(scope: Scope, ctx: SettingsSectionRenderCtx): LimChild {
  const t = taffy();
  const isStacked = computed(() => isStackedWidth(ctx.width()));
  const isCompact = computed(() => isCompactWidth(ctx.width()));
  const isTouch = computed(() => isTouchMode(ctx.width(), ctx.store.coarse()));

  return ControlSwitch({
    fallback: (errScope) => UnavailableRetryRow(errScope, '暂时无法读取诊断信息，请重试。', ctx),
    children: [
      Match({
        when: ctx.store.diagnosticsView,
        children: (readyScope, view) =>
          Column(
            readyScope,
            {
              width: ctx.contentWidth,
              gap: 14,
              shrink: 0,
            },
            Card(
              readyScope,
              {
                palette: ctx.palette,
                background: () => ctx.palette().soft,
                width: ctx.contentWidth,
                radius: RADIUS.thumb,
                padding: { top: 4, bottom: 4 },
                style: fixed({ flexShrink: 0 }),
              },
              Column(
                readyScope,
                { width: '100%' },
                // Row 0: App version + Check update button
                Row(
                  readyScope,
                  {
                    width: '100%',
                    minHeight: () => (isTouch() ? 48 : 38),
                    align: 'center',
                    justify: 'between',
                    gap: 10,
                    padding: { left: 14, right: 14, top: 7, bottom: 7 },
                    shrink: 0,
                  },
                  Flex(
                    readyScope,
                    {
                      grow: 1,
                      shrink: 1,
                      minWidth: 0,
                      direction: () => (isStacked() ? 'column' : 'row'),
                      align: () => (isStacked() ? 'start' : 'center'),
                      justify: 'between',
                      gap: () => (isStacked() ? 3 : 12),
                    },
                    Text(readyScope, {
                      text: () => view().rows[0][0],
                      fontSize: fixed(TYPOGRAPHY.caption),
                      fontWeight: fixed(400),
                      color: () => color4f(ctx.palette().muted),
                      maxLines: fixed(1),
                      style: fixed({ flexShrink: 0 }),
                    }),
                    Text(readyScope, {
                      text: () => view().rows[0][1],
                      fontSize: fixed(TYPOGRAPHY.caption),
                      fontWeight: fixed(400),
                      color: () => color4f(ctx.palette().ink),
                      align: () => (isStacked() ? 'left' : 'right'),
                      style: fixed({
                        flexGrow: 1,
                        flexShrink: 1,
                        minSize: { width: t.Dimension.length(0) },
                      }),
                    }),
                  ),
                  (() => {
                    const checkDisabled = computed(() => view().checking || ctx.store.pending());
                    const checkLabel = computed(() => (view().checking ? '检查中…' : '检查更新'));
                    const checkMeasured = signal<{
                      readonly width: number;
                      readonly height: number;
                    } | null>(null);
                    const checkInteractive = useInteractive(readyScope, ctx.interactions, {
                      onClick: () => {
                        if (!checkDisabled()) {
                          ctx.store.checkUpdate();
                        }
                      },
                      trackPress: true,
                      trackHover: true,
                      pressInScroll: true,
                      a11y: () => ({
                        role: A11yRole.Button,
                        label: checkLabel(),
                        disabled: checkDisabled(),
                      }),
                    });

                    let unobserveCheck: (() => void) | undefined;
                    return LimNode(
                      {
                        style: () => {
                          const st = t.Style.default();
                          const h = isTouch() ? HIT_TARGET_MIN : 30;
                          st.display = t.Display.Flex;
                          st.flexDirection = t.FlexDirection.Row;
                          st.alignItems = t.AlignItems.Center;
                          st.justifyContent = t.JustifyContent.Center;
                          st.flexShrink = 0;
                          st.minSize.width = t.Dimension.length(isTouch() ? HIT_TARGET_MIN : 68);
                          st.minSize.height = t.Dimension.length(h);
                          st.padding.left = t.LengthPercentage.length(12);
                          st.padding.right = t.LengthPercentage.length(12);
                          st.padding.top = t.LengthPercentage.length(4);
                          st.padding.bottom = t.LengthPercentage.length(4);
                          return st;
                        },
                        visual: (): VisualSpec => {
                          const p = ctx.palette();
                          const disabled = checkDisabled();
                          const pressed = !disabled && checkInteractive.pressed();
                          const hovered = !disabled && !ctx.reduced() && checkInteractive.hovered();
                          const box = checkMeasured();
                          const hasBounds = box !== null && box.width > 0 && box.height > 0;
                          const radius = hasBounds
                            ? Math.min(box.width, box.height) * 0.5
                            : isTouch()
                              ? 22
                              : 15;
                          const shape: NodeShape = hasBounds
                            ? {
                                kind: 'RRect',
                                rect: { x: 0, y: 0, width: box.width, height: box.height },
                                radius,
                              }
                            : { kind: 'SelfBox' };
                          const underlay: DrawOp[] = [
                            {
                              op: 'shape',
                              paint: {
                                color: color4f(hovered ? p.hover : p.surface),
                                antiAlias: true,
                              },
                            },
                            {
                              op: 'shape',
                              ...(hasBounds && box.width > 1 && box.height > 1
                                ? {
                                    geometry: {
                                      kind: 'RRect' as const,
                                      rect: {
                                        x: 0.5,
                                        y: 0.5,
                                        width: box.width - 1,
                                        height: box.height - 1,
                                      },
                                      radius: Math.max(0, radius - 0.5),
                                    },
                                  }
                                : {}),
                              paint: {
                                style: 'Stroke',
                                strokeWidth: 1,
                                color: color4f(p.line),
                                antiAlias: true,
                              },
                            },
                          ];
                          const spec: VisualSpec = {
                            shape,
                            hit: HitMode.Auto,
                            underlay,
                          };
                          if (disabled) {
                            spec.layer = { opacity: 0.55 };
                          } else if (pressed) {
                            spec.layer = { opacity: 0.84 };
                          }
                          return spec;
                        },
                        attach: checkInteractive.attach,
                        onMountNode: (handle: NodeHandle) => {
                          unobserveCheck?.();
                          unobserveCheck = observeNodeLayout(handle, (box) => {
                            const prev = checkMeasured();
                            if (
                              prev === null ||
                              Math.abs(prev.width - box.width) > 0.25 ||
                              Math.abs(prev.height - box.height) > 0.25
                            ) {
                              checkMeasured(box);
                            }
                          });
                        },
                        onUnmountNode: () => {
                          unobserveCheck?.();
                          unobserveCheck = undefined;
                          checkMeasured(null);
                        },
                      },
                      Text(readyScope, {
                        text: checkLabel,
                        fontSize: fixed(TYPOGRAPHY.caption),
                        fontWeight: fixed(500),
                        color: () => color4f(ctx.palette().ink),
                        maxLines: fixed(1),
                      }),
                    );
                  })(),
                ),
                // Rows 1, 2, 3: Platform, Installed plugins, Local data summary
                ...([1, 2, 3] as const).map((idx) =>
                  Flex(
                    readyScope,
                    {
                      width: '100%',
                      minHeight: 38,
                      direction: () => (isStacked() ? 'column' : 'row'),
                      align: () => (isStacked() ? 'start' : 'center'),
                      justify: 'between',
                      gap: () => (isStacked() ? 3 : 16),
                      padding: { left: 14, right: 14, top: 7, bottom: 7 },
                      shrink: 0,
                      style: fixed({ position: t.Position.Relative }),
                    },
                    AbsoluteTopDivider(ctx.palette, 14),
                    Text(readyScope, {
                      text: () => view().rows[idx][0],
                      fontSize: fixed(TYPOGRAPHY.caption),
                      fontWeight: fixed(400),
                      color: () => color4f(ctx.palette().muted),
                      maxLines: fixed(1),
                      style: fixed({ flexShrink: 0 }),
                    }),
                    Text(readyScope, {
                      text: () => view().rows[idx][1],
                      fontSize: fixed(TYPOGRAPHY.caption),
                      fontWeight: fixed(400),
                      color: () => color4f(ctx.palette().ink),
                      align: () => (isStacked() ? 'left' : 'right'),
                      style: fixed({
                        flexGrow: 1,
                        flexShrink: 1,
                        minSize: { width: t.Dimension.length(0) },
                      }),
                    }),
                  ),
                ),
              ),
            ),
            Show({
              when: () => (view().hasSummary ? true : false),
              children: (copyScope) =>
                Row(
                  copyScope,
                  { justify: 'start', shrink: 0 },
                  Button(copyScope, {
                    variant: 'secondary',
                    label: fixed('复制诊断摘要'),
                    fontSize: fixed(TYPOGRAPHY.caption),
                    minHitHeight: 36,
                    style: () => ({
                      minSize: { height: t.Dimension.length(isCompact() ? 40 : 36) },
                    }),
                    disabled: ctx.store.pending,
                    palette: ctx.palette,
                    interactions: ctx.interactions,
                    reduced: ctx.reduced,
                    pressInScroll: true,
                    onClick: () => ctx.store.copyDiagnostics(),
                  }),
                ),
            }),
            Text(readyScope, {
              text: () => view().note,
              fontSize: fixed(TYPOGRAPHY.micro),
              fontWeight: fixed(400),
              color: () => color4f(ctx.palette().muted),
            }),
          ),
      }),
      Match({
        when: ctx.store.loading,
        children: (skelScope) => DiagnosticsSkeletonView(skelScope, ctx),
      }),
    ],
  });
}

// ---------------------------------------------------------------------------
// 9. Blocklist Section
// ---------------------------------------------------------------------------

function BlocklistSkeletonView(scope: Scope, ctx: SettingsSectionRenderCtx): LimChild {
  const isStacked = computed(() => isStackedWidth(ctx.width()));
  const formH = computed(() => (isTouchMode(ctx.width(), ctx.store.coarse()) ? 42 : 38));

  return Column(
    scope,
    {
      width: ctx.contentWidth,
      gap: 10,
      shrink: 0,
    },
    Row(
      scope,
      { width: ctx.contentWidth, justify: 'between', align: 'center' },
      Skeleton(scope, {
        width: fixed(76),
        height: fixed(14),
        radius: fixed(6),
        color: () => color4f(ctx.palette().soft),
      }),
      Skeleton(scope, {
        width: fixed(48),
        height: fixed(12),
        radius: fixed(6),
        color: () => color4f(ctx.palette().soft),
      }),
    ),
    Flex(
      scope,
      {
        width: ctx.contentWidth,
        direction: () => (isStacked() ? 'column' : 'row'),
        gap: 8,
      },
      Skeleton(scope, {
        width: () => (isStacked() ? ctx.contentWidth() : Math.max(80, ctx.contentWidth() - 186)),
        height: formH,
        radius: fixed(20),
        color: () => color4f(ctx.palette().soft),
      }),
      Row(
        scope,
        { gap: 8, justify: () => (isStacked() ? 'between' : 'end') },
        Skeleton(scope, {
          width: fixed(108),
          height: formH,
          radius: fixed(20),
          color: () => color4f(ctx.palette().soft),
        }),
        Skeleton(scope, {
          width: fixed(62),
          height: formH,
          radius: fixed(20),
          color: () => color4f(ctx.palette().soft),
        }),
      ),
    ),
    Row(
      scope,
      { gap: 8, wrap: 'wrap' },
      ...[86, 112, 74].map((w) =>
        Skeleton(scope, {
          width: fixed(w),
          height: fixed(36),
          radius: fixed(18),
          color: () => color4f(ctx.palette().soft),
        }),
      ),
    ),
    BlockDivider(ctx.palette, 8),
    Row(
      scope,
      { width: ctx.contentWidth, justify: 'between', align: 'center' },
      Skeleton(scope, {
        width: fixed(68),
        height: fixed(14),
        radius: fixed(6),
        color: () => color4f(ctx.palette().soft),
      }),
      Skeleton(scope, {
        width: fixed(48),
        height: fixed(12),
        radius: fixed(6),
        color: () => color4f(ctx.palette().soft),
      }),
    ),
    Skeleton(scope, {
      width: fixed(104),
      height: formH,
      radius: fixed(20),
      color: () => color4f(ctx.palette().soft),
    }),
    ...[0, 1].map(() =>
      Skeleton(scope, {
        width: ctx.contentWidth,
        height: fixed(56),
        radius: fixed(RADIUS.thumb),
        color: () => color4f(ctx.palette().soft),
      }),
    ),
  );
}

function RegexToggleCapsule(
  scope: Scope,
  height: Accessor<number>,
  ctx: SettingsSectionRenderCtx,
): LimChild {
  const t = taffy();
  const measured = signal<{ readonly width: number; readonly height: number } | null>(null);

  const capsuleInteractive = useInteractive(scope, ctx.interactions, {
    onClick: () => ctx.store.toggleDraftIsRegex(),
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
  });

  const visual = (): VisualSpec => {
    const p = ctx.palette();
    const h = height();
    const box = measured();
    const w = box?.width ?? 0;
    const hasBounds = w > 0 && h > 0;
    const radius = h * 0.5;
    const shape: NodeShape = hasBounds
      ? { kind: 'RRect', rect: { x: 0, y: 0, width: w, height: h }, radius }
      : { kind: 'SelfBox' };

    const underlay: DrawOp[] = [
      { op: 'shape', paint: { color: color4f(p.soft), antiAlias: true } },
      {
        op: 'shape',
        ...(hasBounds && w > 1 && h > 1
          ? {
              geometry: {
                kind: 'RRect' as const,
                rect: { x: 0.5, y: 0.5, width: w - 1, height: h - 1 },
                radius: Math.max(0, radius - 0.5),
              },
            }
          : {}),
        paint: {
          style: 'Stroke',
          strokeWidth: 1,
          color: color4f(p.line),
          antiAlias: true,
        },
      },
    ];

    return {
      shape,
      hit: HitMode.Auto,
      underlay,
      ...(capsuleInteractive.pressed() ? { layer: { opacity: 0.85 } } : {}),
    };
  };

  let unobserveCapsule: (() => void) | undefined;
  return LimNode(
    {
      style: () => {
        const st = t.Style.default();
        st.display = t.Display.Flex;
        st.flexDirection = t.FlexDirection.Row;
        st.alignItems = t.AlignItems.Center;
        st.flexShrink = 0;
        st.size.height = t.Dimension.length(height());
        st.padding.left = t.LengthPercentage.length(12);
        st.padding.right = t.LengthPercentage.length(4);
        st.gap.width = t.LengthPercentage.length(4);
        return st;
      },
      visual,
      attach: capsuleInteractive.attach,
      onMountNode: (handle: NodeHandle) => {
        unobserveCapsule?.();
        unobserveCapsule = observeNodeLayout(handle, (box) => {
          const prev = measured();
          if (
            prev === null ||
            Math.abs(prev.width - box.width) > 0.25 ||
            Math.abs(prev.height - box.height) > 0.25
          ) {
            measured(box);
          }
        });
      },
      onUnmountNode: () => {
        unobserveCapsule?.();
        unobserveCapsule = undefined;
        measured(null);
      },
    },
    Text(scope, {
      text: fixed('正则'),
      fontSize: fixed(TYPOGRAPHY.micro),
      fontWeight: fixed(400),
      color: () => color4f(ctx.palette().muted),
      maxLines: fixed(1),
    }),
    Switch(scope, {
      checked: ctx.store.draftIsRegex,
      a11yLabel: fixed('正则'),
      palette: ctx.palette,
      interactions: ctx.interactions,
      reduced: ctx.reduced,
      pressInScroll: true,
      style: () => ({
        minSize: {
          width: t.Dimension.length(HIT_TARGET_MIN),
          height: t.Dimension.length(height()),
        },
      }),
      onChange: (next) => ctx.store.setDraftIsRegex(next),
    }),
  );
}

function KeywordRulePill(
  scope: Scope,
  item: Accessor<{ readonly id: string; readonly pattern: string; readonly isRegex: boolean }>,
  ctx: SettingsSectionRenderCtx,
): LimChild {
  const t = taffy();
  const measured = signal<{ readonly width: number; readonly height: number } | null>(null);

  const closeInteractive = useInteractive(scope, ctx.interactions, {
    onClick: () => ctx.store.removeBlockKeyword(item().id),
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: `移除关键词 ${item().pattern}`,
      disabled: ctx.store.pending(),
    }),
  });

  const pillVisual = (): VisualSpec => {
    const p = ctx.palette();
    const box = measured();
    const hasBounds = box !== null && box.width > 0 && box.height > 0;
    const radius = hasBounds ? Math.min(box.width, box.height) * 0.5 : 22;
    const shape: NodeShape = hasBounds
      ? { kind: 'RRect', rect: { x: 0, y: 0, width: box.width, height: box.height }, radius }
      : { kind: 'SelfBox' };

    const underlay: DrawOp[] = [
      { op: 'shape', paint: { color: color4f(p.soft), antiAlias: true } },
      {
        op: 'shape',
        ...(hasBounds && box.width > 1 && box.height > 1
          ? {
              geometry: {
                kind: 'RRect' as const,
                rect: { x: 0.5, y: 0.5, width: box.width - 1, height: box.height - 1 },
                radius: Math.max(0, radius - 0.5),
              },
            }
          : {}),
        paint: {
          style: 'Stroke',
          strokeWidth: 1,
          color: color4f(p.line),
          antiAlias: true,
        },
      },
    ];
    return {
      shape,
      hit: HitMode.PassThroughSelf,
      underlay,
    };
  };

  let unobserveKwPill: (() => void) | undefined;
  return LimNode(
    {
      style: () => {
        const st = t.Style.default();
        st.display = t.Display.Flex;
        st.flexDirection = t.FlexDirection.Row;
        st.alignItems = t.AlignItems.Center;
        st.flexShrink = 0;
        st.minSize.height = t.Dimension.length(HIT_TARGET_MIN);
        st.maxSize.width = t.Dimension.length(ctx.contentWidth());
        st.padding.left = t.LengthPercentage.length(12);
        st.padding.right = t.LengthPercentage.length(2);
        st.gap.width = t.LengthPercentage.length(6);
        return st;
      },
      visual: pillVisual,
      onMountNode: (handle: NodeHandle) => {
        unobserveKwPill?.();
        unobserveKwPill = observeNodeLayout(handle, (box) => {
          const prev = measured();
          if (
            prev === null ||
            Math.abs(prev.width - box.width) > 0.25 ||
            Math.abs(prev.height - box.height) > 0.25
          ) {
            measured(box);
          }
        });
      },
      onUnmountNode: () => {
        unobserveKwPill?.();
        unobserveKwPill = undefined;
        measured(null);
      },
    },
    Text(scope, {
      text: () => item().pattern,
      fontSize: fixed(13),
      fontWeight: fixed(400),
      color: () => color4f(ctx.palette().ink),
      maxLines: fixed(1),
      style: fixed({
        flexShrink: 1,
        minSize: { width: t.Dimension.length(0) },
      }),
    }),
    Show({
      when: () => (item().isRegex ? true : false),
      children: (tagScope) =>
        Card(
          tagScope,
          {
            palette: ctx.palette,
            background: () => ctx.palette().surface,
            outlined: true,
            radius: 9,
            padding: { left: 6, right: 6, top: 2, bottom: 2 },
            style: fixed({ flexShrink: 0 }),
          },
          Text(tagScope, {
            text: fixed('正则'),
            fontSize: fixed(11),
            fontWeight: fixed(400),
            color: () => color4f(ctx.palette().muted),
            maxLines: fixed(1),
          }),
        ),
    }),
    // Guaranteed >= 44x44 dp touch target for the keyword remove button
    LimNode(
      {
        style: fixed({
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Row,
          alignItems: t.AlignItems.Center,
          justifyContent: t.JustifyContent.Center,
          flexShrink: 0,
          size: {
            width: t.Dimension.length(HIT_TARGET_MIN),
            height: t.Dimension.length(HIT_TARGET_MIN),
          },
          minSize: {
            width: t.Dimension.length(HIT_TARGET_MIN),
            height: t.Dimension.length(HIT_TARGET_MIN),
          },
        }),
        visual: (): VisualSpec => ({
          hit: HitMode.Auto,
          ...(ctx.store.pending()
            ? { layer: { opacity: 0.45 } }
            : closeInteractive.pressed()
              ? { layer: { opacity: 0.65 } }
              : {}),
        }),
        attach: closeInteractive.attach,
      },
      Icon(scope, {
        name: fixed('close'),
        size: fixed(14),
        color: () => color4f(ctx.palette().muted),
      }),
    ),
  );
}

export function SettingsBlocklistSection(scope: Scope, ctx: SettingsSectionRenderCtx): LimChild {
  const t = taffy();
  const isStacked = computed(() => isStackedWidth(ctx.width()));
  const isTouch = computed(() => isTouchMode(ctx.width(), ctx.store.coarse()));
  const formH = computed(() => (isTouch() ? 44 : 38));
  const hasDraftText = computed(() => ctx.store.draftPattern().trim().length > 0);
  const addKeywordDisabled = computed(() => !ctx.store.canAddKeyword() || ctx.store.pending());
  const addUpDisabled = computed(() => !ctx.store.canAddUp() || ctx.store.pending());

  return ControlSwitch({
    fallback: (errScope) => UnavailableRetryRow(errScope, '无法读取屏蔽列表，请重试。', ctx),
    children: [
      Match({
        when: () => (ctx.store.blocklist()?.ready === true ? true : false),
        children: (readyScope) =>
          Column(
            readyScope,
            {
              width: ctx.contentWidth,
              gap: 10,
              shrink: 0,
            },
            // --- Keywords section ---
            Row(
              readyScope,
              {
                width: ctx.contentWidth,
                align: 'center',
                justify: 'between',
                shrink: 0,
              },
              Text(readyScope, {
                text: fixed('关键词屏蔽'),
                fontSize: fixed(TYPOGRAPHY.caption),
                fontWeight: fixed(500),
                color: () => color4f(ctx.palette().secondary),
                maxLines: fixed(1),
                a11yRole: fixed(A11yRole.Heading),
                a11yLevel: fixed(3),
              }),
              Text(readyScope, {
                text: () => `${ctx.store.keywords().length} / ${BLOCKLIST_LIMIT}`,
                fontSize: fixed(TYPOGRAPHY.micro),
                fontWeight: fixed(400),
                color: () => color4f(ctx.palette().muted),
                maxLines: fixed(1),
              }),
            ),
            // Keyword input + regex switch + add button
            Flex(
              readyScope,
              {
                width: ctx.contentWidth,
                direction: () => (isStacked() ? 'column' : 'row'),
                align: () => (isStacked() ? 'stretch' : 'center'),
                gap: 8,
                shrink: 0,
              },
              TextInput(readyScope, {
                value: ctx.store.draftPattern,
                onChange: (text) => ctx.store.setDraftPattern(text),
                onSubmit: (submittedText) => {
                  if (submittedText !== ctx.store.draftPattern()) {
                    ctx.store.setDraftPattern(submittedText);
                  }
                  ctx.store.submitBlockKeyword();
                },
                onClear: () => {
                  ctx.store.setDraftPattern('');
                },
                imeAction: 'done',
                clearable: true,
                placeholder: fixed('输入关键词或正则表达式…'),
                a11yLabel: fixed('添加屏蔽关键词'),
                fontSize: fixed(TYPOGRAPHY.caption),
                height: formH,
                radius: 20,
                variant: 'filled',
                width: () => (isStacked() ? '100%' : 'auto'),
                style: () =>
                  isStacked()
                    ? {}
                    : {
                        flexGrow: 1,
                        flexShrink: 1,
                        minSize: { width: t.Dimension.length(80) },
                      },
                palette: ctx.palette,
                interactions: ctx.interactions,
                reduced: ctx.reduced,
                ...(ctx.onKeywordInputController !== undefined
                  ? { onController: ctx.onKeywordInputController }
                  : {}),
              }),
              Row(
                readyScope,
                {
                  gap: 8,
                  align: 'center',
                  justify: () => (isStacked() ? 'between' : 'end'),
                  shrink: 0,
                },
                RegexToggleCapsule(readyScope, formH, ctx),
                Show({
                  when: hasDraftText,
                  fallback: (secScope) =>
                    Button(secScope, {
                      variant: 'secondary',
                      label: fixed('添加'),
                      fontSize: fixed(TYPOGRAPHY.caption),
                      fontWeight: fixed(500),
                      minHitHeight: 38,
                      disabled: addKeywordDisabled,
                      palette: ctx.palette,
                      interactions: ctx.interactions,
                      reduced: ctx.reduced,
                      pressInScroll: true,
                      style: () => ({
                        minSize: { height: t.Dimension.length(formH()) },
                      }),
                      onClick: () => {
                        ctx.store.submitBlockKeyword();
                      },
                    }),
                  children: (priScope) =>
                    Button(priScope, {
                      variant: 'primary',
                      label: fixed('添加'),
                      fontSize: fixed(TYPOGRAPHY.caption),
                      fontWeight: fixed(600),
                      minHitHeight: 38,
                      disabled: addKeywordDisabled,
                      palette: ctx.palette,
                      interactions: ctx.interactions,
                      reduced: ctx.reduced,
                      pressInScroll: true,
                      style: () => ({
                        minSize: { height: t.Dimension.length(formH()) },
                      }),
                      onClick: () => {
                        ctx.store.submitBlockKeyword();
                      },
                    }),
                }),
              ),
            ),
            // Inline validation error
            Show({
              when: () => {
                const msg = ctx.store.keywordError();
                return msg.length > 0 ? msg : null;
              },
              children: (errMsgScope, msg) =>
                Text(errMsgScope, {
                  text: msg,
                  fontSize: fixed(TYPOGRAPHY.caption),
                  fontWeight: fixed(400),
                  color: () => color4f(ctx.palette().danger),
                }),
            }),
            // Keywords list or empty state
            Show({
              when: () => (ctx.store.keywords().length > 0 ? true : false),
              fallback: (emptyScope) =>
                Text(emptyScope, {
                  text: fixed('暂无关键词屏蔽规则，添加后将静默过滤推荐、搜索、弹幕与评论'),
                  fontSize: fixed(TYPOGRAPHY.micro),
                  fontWeight: fixed(400),
                  color: () => color4f(ctx.palette().muted),
                }),
              children: (listScope) =>
                Column(
                  listScope,
                  { width: ctx.contentWidth, gap: 10, shrink: 0 },
                  Row(
                    listScope,
                    {
                      width: ctx.contentWidth,
                      wrap: 'wrap',
                      gap: 8,
                      align: 'center',
                      shrink: 0,
                    },
                    For({
                      each: ctx.store.visibleKeywords,
                      key: (item) => item.id,
                      children: (pillScope, item) => KeywordRulePill(pillScope, item, ctx),
                    }),
                  ),
                  Show({
                    when: () => ctx.store.keywords().length > BLOCKLIST_PREVIEW_LIMIT,
                    children: (expScope) =>
                      Row(
                        expScope,
                        { justify: 'start', shrink: 0 },
                        Button(expScope, {
                          variant: 'secondary',
                          label: () =>
                            ctx.store.showAllKeywords()
                              ? '收起关键词列表'
                              : `展开全部 ${ctx.store.keywords().length} 条`,
                          fontSize: fixed(TYPOGRAPHY.micro),
                          color: () => ctx.palette().secondary,
                          minHitHeight: 36,
                          style: () => ({
                            minSize: {
                              height: t.Dimension.length(isTouch() ? HIT_TARGET_MIN : 36),
                            },
                          }),
                          palette: ctx.palette,
                          interactions: ctx.interactions,
                          reduced: ctx.reduced,
                          pressInScroll: true,
                          onClick: () => ctx.store.toggleShowAllKeywords(),
                        }),
                      ),
                  }),
                ),
            }),
            // Divider between keywords and blocked UPs
            BlockDivider(ctx.palette, 8),
            // --- Blocked UPs section ---
            Row(
              readyScope,
              {
                width: ctx.contentWidth,
                align: 'center',
                justify: 'between',
                shrink: 0,
              },
              Text(readyScope, {
                text: fixed('UP 主屏蔽'),
                fontSize: fixed(TYPOGRAPHY.caption),
                fontWeight: fixed(500),
                color: () => color4f(ctx.palette().secondary),
                maxLines: fixed(1),
                a11yRole: fixed(A11yRole.Heading),
                a11yLevel: fixed(3),
              }),
              Text(readyScope, {
                text: () => `${ctx.store.ups().length} / ${BLOCKLIST_LIMIT}`,
                fontSize: fixed(TYPOGRAPHY.micro),
                fontWeight: fixed(400),
                color: () => color4f(ctx.palette().muted),
                maxLines: fixed(1),
              }),
            ),
            Row(
              readyScope,
              { justify: 'start', shrink: 0 },
              Button(readyScope, {
                variant: 'secondary',
                label: fixed('添加 UP 主'),
                fontSize: fixed(TYPOGRAPHY.caption),
                fontWeight: fixed(500),
                minHitHeight: 38,
                disabled: addUpDisabled,
                palette: ctx.palette,
                interactions: ctx.interactions,
                reduced: ctx.reduced,
                pressInScroll: true,
                style: () => ({
                  minSize: { height: t.Dimension.length(formH()) },
                }),
                onClick: () => ctx.store.addBlockUp(),
              }),
            ),
            Show({
              when: () => (ctx.store.ups().length > 0 ? true : false),
              fallback: (emptyUpScope) =>
                Text(emptyUpScope, {
                  text: fixed('暂无已屏蔽的 UP 主，可在上方添加 UID 或在视频卡片「⋯」菜单中屏蔽'),
                  fontSize: fixed(TYPOGRAPHY.micro),
                  fontWeight: fixed(400),
                  color: () => color4f(ctx.palette().muted),
                }),
              children: (upListScope) =>
                Column(
                  upListScope,
                  { width: ctx.contentWidth, gap: 10, shrink: 0 },
                  Column(
                    upListScope,
                    { width: ctx.contentWidth, gap: 6, shrink: 0 },
                    For({
                      each: ctx.store.visibleUps,
                      key: (u) => u.mid,
                      children: (upScope, up) =>
                        Card(
                          upScope,
                          {
                            palette: ctx.palette,
                            background: () => ctx.palette().soft,
                            outlined: true,
                            radius: RADIUS.thumb,
                            width: ctx.contentWidth,
                            padding: { left: 14, right: 8, top: 6, bottom: 6 },
                            style: fixed({ flexShrink: 0 }),
                          },
                          Row(
                            upScope,
                            {
                              width: '100%',
                              align: 'center',
                              justify: 'between',
                              gap: 12,
                            },
                            Column(
                              upScope,
                              {
                                grow: 1,
                                shrink: 1,
                                minWidth: 0,
                                gap: 2,
                              },
                              Text(upScope, {
                                text: () => up().name.trim() || `UID ${up().mid}`,
                                fontSize: fixed(13.6),
                                fontWeight: fixed(500),
                                color: () => color4f(ctx.palette().ink),
                                maxLines: fixed(1),
                              }),
                              Text(upScope, {
                                text: () => `UID ${up().mid}`,
                                fontSize: fixed(11.5),
                                fontWeight: fixed(400),
                                color: () => color4f(ctx.palette().muted),
                                maxLines: fixed(1),
                              }),
                            ),
                            Button(upScope, {
                              variant: 'ghost',
                              label: fixed('移除'),
                              a11yLabel: () => `移除 UP 主 ${up().name.trim() || up().mid}`,
                              fontSize: fixed(TYPOGRAPHY.micro),
                              color: () => ctx.palette().muted,
                              minHitHeight: HIT_TARGET_MIN,
                              disabled: ctx.store.pending,
                              palette: ctx.palette,
                              interactions: ctx.interactions,
                              reduced: ctx.reduced,
                              pressInScroll: true,
                              style: fixed({
                                minSize: {
                                  width: t.Dimension.length(HIT_TARGET_MIN),
                                  height: t.Dimension.length(HIT_TARGET_MIN),
                                },
                                padding: {
                                  left: t.LengthPercentage.length(10),
                                  right: t.LengthPercentage.length(10),
                                },
                              }),
                              onClick: () => ctx.store.removeBlockUp(up().mid),
                            }),
                          ),
                        ),
                    }),
                  ),
                  Show({
                    when: () => ctx.store.ups().length > BLOCKLIST_PREVIEW_LIMIT,
                    children: (expUpScope) =>
                      Row(
                        expUpScope,
                        { justify: 'start', shrink: 0 },
                        Button(expUpScope, {
                          variant: 'secondary',
                          label: () =>
                            ctx.store.showAllUps()
                              ? '收起 UP 主列表'
                              : `展开全部 ${ctx.store.ups().length} 位`,
                          fontSize: fixed(TYPOGRAPHY.micro),
                          color: () => ctx.palette().secondary,
                          minHitHeight: 36,
                          style: () => ({
                            minSize: {
                              height: t.Dimension.length(isTouch() ? HIT_TARGET_MIN : 36),
                            },
                          }),
                          palette: ctx.palette,
                          interactions: ctx.interactions,
                          reduced: ctx.reduced,
                          pressInScroll: true,
                          onClick: () => ctx.store.toggleShowAllUps(),
                        }),
                      ),
                  }),
                ),
            }),
          ),
      }),
      Match({
        when: ctx.store.loading,
        children: (skelScope) => BlocklistSkeletonView(skelScope, ctx),
      }),
    ],
  });
}
