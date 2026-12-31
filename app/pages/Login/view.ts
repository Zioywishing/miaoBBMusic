import {
  For,
  LimNode,
  Show,
  computed,
  createDerivedSlot,
  createRuntimeShader,
  createShaderPaint,
  createSlot,
  fixed,
  untrack,
  watch,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import {
  HitMode,
  SlotKind,
  taffy,
  type Color4f,
  type DrawOp,
  type TaffyStyle,
  type VisualSpec,
} from '@lim/ui-core';
import {
  A11yRole,
  envelopeBounds,
  shapeOp,
  useInteractive,
  type InteractionRegistry,
} from '@lim/signals-widgets';
import {
  Avatar,
  Button,
  Card,
  Column,
  Icon,
  Image,
  ListRow,
  Row,
  ScrollView,
  Skeleton,
  Spacer,
  Text,
} from '../../components';
import type { LoginProjection, M2PageFrame } from '../../contracts/m2';
import type { PageInput } from '../../contracts/sections';
import { createClockController } from '../../native/motion';
import { emitUiIntent } from '../../native/uiIntents';
import { createLoginStore, type LoginStore } from '../../stores/login';
import { RADIUS, TYPOGRAPHY, color4f, edgeMargin, resolvePalette } from '../../theme/tokens';

export type LoginPageAddress = PageInput & {
  readonly viewportHeight: number;
  readonly failed: boolean;
  readonly generation: string;
};

export interface LoginPageContext {
  readonly address: Accessor<LoginPageAddress>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
}

export interface MountedLoginPage {
  readonly node: LimChild;
  readonly sync: (address: LoginPageAddress) => void;
}

export interface LoginViewProps {
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly frame: Accessor<M2PageFrame>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly store: LoginStore;
  readonly interactions: InteractionRegistry;
}

export const LOGIN_COMPACT_BREAKPOINT = 600;
export const LOGIN_SIGNED_MAX_WIDTH = 448;
export const LOGIN_ACCOUNT_CARD_HEIGHT = 84;
export const LOGIN_QUICK_LINK_ROW_HEIGHT = 56;
export const LOGIN_QR_CARD_MAX_WIDTH = 384;
export const LOGIN_QR_BOX_SIZE = 194;
export const LOGIN_QR_BOX_PADDING = 13;
export const LOGIN_QR_INNER_SIZE = 168;
export const LOGIN_QR_PLACEHOLDER_ICON_SIZE = 88;
export const LOGIN_ACTION_BUTTON_WIDTH = 152;

const QR_PLACEHOLDER_COLOR = '#d1d5db';
const QR_TITLE_HEIGHT = 30;
const QR_HINT_TOP_MARGIN = 7;
const QR_HINT_HEIGHT = 20;
const QR_BOX_TOP_MARGIN = 24;
const QR_BOX_BOTTOM_MARGIN = 18;
const QR_ERROR_BOTTOM_MARGIN = 12;
const QR_ERROR_PAD_H = 14;
const QR_ERROR_PAD_V = 8;
const QR_ERROR_LINE_HEIGHT = 17.4;
const QR_ERROR_MAX_LINES = 4;
const QR_ACTION_TOP_MARGIN = 4;
const QR_LATER_TOP_MARGIN = 24;
const SPINNER_SIZE = 16;
const SPINNER_STATIC_PHASE = 0.375; // 135 deg, matches `src/settings_ui.rs`
const SPINNER_TURNS_PER_SEC = 420 / 360; // 420 deg/s, matches `src/settings_ui.rs`

// 270-degree circular arc spinner rendered via SkSL driven by Rust `FrameClock` (`u_phase`).
const BUSY_SPINNER_SKSL = `
uniform float4 u_color;
uniform float u_phase;

half4 main(float2 coord) {
    float2 p = coord - float2(8.0, 8.0);
    float dist = length(p);
    float ring = 1.0 - smoothstep(0.55, 1.45, abs(dist - 6.5));
    if (ring <= 0.001) {
        return half4(0.0);
    }
    float angle = atan(p.y, p.x);
    float norm = fract(angle / 6.28318530718 - u_phase);
    float arc = 1.0 - smoothstep(0.73, 0.77, norm);
    float a0 = u_phase * 6.28318530718;
    float a1 = a0 + 4.71238898038;
    float2 c0 = float2(cos(a0), sin(a0)) * 6.5;
    float2 c1 = float2(cos(a1), sin(a1)) * 6.5;
    float cap0 = 1.0 - smoothstep(0.55, 1.45, length(p - c0));
    float cap1 = 1.0 - smoothstep(0.55, 1.45, length(p - c1));
    float mask = max(ring * arc, max(cap0, cap1));
    float out_a = clamp(u_color.a * mask, 0.0, 1.0);
    return half4(half3(u_color.rgb * out_a), half(out_a));
}
`;

function isWideCodePoint(cp: number): boolean {
  return (
    (cp >= 0x1100 && cp <= 0x115f) ||
    (cp >= 0x2e80 && cp <= 0x303e) ||
    (cp >= 0x3040 && cp <= 0x33ff) ||
    (cp >= 0x3400 && cp <= 0x4dbf) ||
    (cp >= 0x4e00 && cp <= 0xa4cf) ||
    (cp >= 0xac00 && cp <= 0xd7a3) ||
    (cp >= 0xf900 && cp <= 0xfaff) ||
    (cp >= 0xfe10 && cp <= 0xfe6f) ||
    (cp >= 0xff00 && cp <= 0xff60) ||
    (cp >= 0xffe0 && cp <= 0xffe6) ||
    (cp >= 0x1f000 && cp <= 0x1fbff)
  );
}

function estimateCharWidth(ch: string, fontSize: number): number {
  const cp = ch.codePointAt(0);
  if (cp === undefined || cp === 0x0a || cp === 0x0d) return 0;
  return isWideCodePoint(cp) ? fontSize * 1.0 : fontSize * 0.62;
}

interface ErrorBannerMetrics {
  readonly text: string;
  readonly width: number;
  readonly height: number;
}

function measureErrorBanner(text: string, maxInnerWidth: number): ErrorBannerMetrics {
  const fontSize = TYPOGRAPHY.micro;
  const maxTextWidth = Math.max(1, maxInnerWidth - QR_ERROR_PAD_H * 2);
  let longestSingleLine = 0;
  let lineCount = 1;
  let curLineWidth = 0;

  for (const ch of Array.from(text)) {
    if (ch === '\r') continue;
    if (ch === '\n') {
      longestSingleLine = Math.max(longestSingleLine, curLineWidth);
      lineCount += 1;
      curLineWidth = 0;
      continue;
    }
    const w = estimateCharWidth(ch, fontSize);
    if (curLineWidth > 0 && curLineWidth + w > maxTextWidth) {
      longestSingleLine = Math.max(longestSingleLine, curLineWidth);
      lineCount += 1;
      curLineWidth = w;
    } else {
      curLineWidth += w;
    }
  }
  longestSingleLine = Math.max(longestSingleLine, curLineWidth);

  const clampedLines = Math.min(QR_ERROR_MAX_LINES, Math.max(1, lineCount));
  const width =
    clampedLines > 1
      ? maxInnerWidth
      : Math.min(
          maxInnerWidth,
          Math.max(Math.min(maxInnerWidth, 120), Math.ceil(longestSingleLine) + QR_ERROR_PAD_H * 2),
        );
  const height = Math.ceil(QR_ERROR_PAD_V * 2 + clampedLines * QR_ERROR_LINE_HEIGHT);
  return { text, width, height };
}

function BusySpinner(
  scope: Scope,
  props: {
    readonly color: Accessor<Color4f>;
    readonly reduced: Accessor<boolean>;
  },
): LimChild {
  const t = taffy();
  const phaseSlot = createSlot(scope, SlotKind.Scalar, SPINNER_STATIC_PHASE);
  const clock = createClockController(scope, phaseSlot.handle, SPINNER_TURNS_PER_SEC);
  const colorSlot = createDerivedSlot(scope, SlotKind.Vec4, () => {
    const c = props.color();
    return [c[0], c[1], c[2], c[3]] as const;
  });
  const effect = createRuntimeShader(scope, BUSY_SPINNER_SKSL);
  const paint = createShaderPaint(scope, {
    effect: effect.handle,
    uniforms: {
      u_color: colorSlot.handle,
      u_phase: phaseSlot.handle,
    },
  });

  const syncClock = (isReduced: boolean): void => {
    clock.setRunning(!isReduced);
    if (isReduced && !phaseSlot.disposed) {
      phaseSlot.set(SPINNER_STATIC_PHASE);
    }
  };

  syncClock(untrack(props.reduced));
  watch(scope, props.reduced, syncClock);

  return LimNode({
    style: fixed<TaffyStyle>({
      flexShrink: 0,
      size: {
        width: t.Dimension.length(SPINNER_SIZE),
        height: t.Dimension.length(SPINNER_SIZE),
      },
    }),
    visual: fixed<VisualSpec>({
      hit: HitMode.IgnoreSubtree,
      content: [
        shapeOp(paint.handle, {
          bounds: envelopeBounds([0, 0, SPINNER_SIZE, SPINNER_SIZE]),
        }),
      ],
    }),
  });
}

function toLoginStoreInput(address: LoginPageAddress): LoginProjection {
  const data = address.snapshot?.loginData;
  if (data !== null && data !== undefined) {
    return data;
  }
  const s = address.snapshot;
  const authenticated = s?.authenticated === true;
  const mid = authenticated ? (s?.userId ?? '0') : '0';
  return {
    status: authenticated ? 'authenticated' : '',
    sessionExpired: false,
    pending: s?.pending === true,
    loading: address.loading,
    authenticated,
    hasQr: false,
    qrAsset: '',
    error: '',
    user: {
      name: '',
      uid: mid !== '0' ? mid : '',
      mid,
      avatarAsset: '',
    },
  };
}

function readFrame(address: LoginPageAddress): M2PageFrame {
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
  const margin = edgeMargin(address.w);
  return {
    x: margin,
    y: address.top,
    width: Math.max(1, address.w - margin * 2),
    height: Math.max(1, address.h - address.top),
    top: 0,
    bottom: address.bottom + address.mini,
  };
}

export function LoginView(scope: Scope, props: LoginViewProps): LimChild {
  const t = taffy();

  const palette = computed(() => resolvePalette(props.dark()));
  const compact = computed(() => props.width() <= LOGIN_COMPACT_BREAKPOINT);
  const buttonHeight = computed(() => (compact() ? 44 : 40));
  const contentWidth = computed(() => Math.max(1, props.frame().width));
  const signedWidth = computed(() => Math.max(1, Math.min(contentWidth(), LOGIN_SIGNED_MAX_WIDTH)));
  const qrCardWidth = computed(() =>
    Math.max(1, Math.min(contentWidth(), LOGIN_QR_CARD_MAX_WIDTH)),
  );
  const qrInsetH = computed(() => (compact() ? 21 : 29));
  const qrPadTop = computed(() => (compact() ? 29 : 33));
  const qrPadBottom = computed(() => (compact() ? 25 : 29));
  const qrInnerWidth = computed(() => Math.max(1, qrCardWidth() - qrInsetH() * 2));

  const dangerSoftColor = computed<Color4f>(() => {
    const p = palette();
    return color4f(p.danger, p.dark ? 0.13 : 0.09);
  });

  const errorBannerMetrics = computed<ErrorBannerMetrics | null>((prev) => {
    if (!props.store.showError()) return null;
    const next = measureErrorBanner(props.store.error(), qrInnerWidth());
    if (
      prev !== null &&
      prev !== undefined &&
      prev.text === next.text &&
      prev.width === next.width &&
      prev.height === next.height
    ) {
      return prev;
    }
    return next;
  });

  const qrCardHeight = computed<number>(() => {
    const btnH = buttonHeight();
    const err = errorBannerMetrics();
    return (
      qrPadTop() +
      QR_TITLE_HEIGHT +
      QR_HINT_TOP_MARGIN +
      QR_HINT_HEIGHT +
      QR_BOX_TOP_MARGIN +
      LOGIN_QR_BOX_SIZE +
      QR_BOX_BOTTOM_MARGIN +
      (err !== null ? err.height + QR_ERROR_BOTTOM_MARGIN : 0) +
      QR_ACTION_TOP_MARGIN +
      btnH +
      QR_LATER_TOP_MARGIN +
      btnH +
      qrPadBottom()
    );
  });

  const scrollContentStyle = computed<TaffyStyle>(() => {
    const f = props.frame();
    const w = props.width();
    const vpH = Math.max(0, props.viewportHeight());
    const leftPad = Math.max(0, f.x);
    const rightPad = Math.max(0, w - f.x - f.width);

    if (props.store.signed()) {
      const topPad = f.y + (compact() ? 12 : 24);
      const bottomPad = f.bottom + 24;
      return {
        alignItems: t.AlignItems.Center,
        justifyContent: t.JustifyContent.FlexStart,
        padding: {
          left: t.LengthPercentage.length(leftPad),
          right: t.LengthPercentage.length(rightPad),
          top: t.LengthPercentage.length(topPad),
          bottom: t.LengthPercentage.length(bottomPad),
        },
      };
    }

    const topPad = f.y + 24;
    const bottomPad = f.bottom + Math.round(vpH * 0.06);
    return {
      alignItems: t.AlignItems.Center,
      justifyContent: t.JustifyContent.Center,
      minSize: {
        height: t.Dimension.length(vpH),
      },
      padding: {
        left: t.LengthPercentage.length(leftPad),
        right: t.LengthPercentage.length(rightPad),
        top: t.LengthPercentage.length(topPad),
        bottom: t.LengthPercentage.length(bottomPad),
      },
    };
  });

  const renderAccountCard = (cardScope: Scope, clickable: boolean): LimChild => {
    const textMaxWidth = computed(() =>
      Math.max(1, signedWidth() - 16 - 52 - 16 - (clickable ? 12 + 18 : 0) - 16),
    );

    return Card(
      cardScope,
      {
        palette,
        width: signedWidth,
        height: LOGIN_ACCOUNT_CARD_HEIGHT,
        radius: RADIUS.card,
        outlined: true,
        style: fixed({ flexShrink: 0 }),
        ...(clickable
          ? {
              interactions: props.interactions,
              onClick: () => props.store.openAccountSpace(),
              pressInScroll: true,
              a11y: () => {
                const acc = props.store.account();
                return {
                  role: A11yRole.Button,
                  label: acc.displayName,
                  description: acc.caption,
                };
              },
            }
          : {}),
      },
      Row(
        cardScope,
        {
          width: '100%',
          height: LOGIN_ACCOUNT_CARD_HEIGHT,
          align: 'center',
          padding: { left: 16, right: 16 },
          visual: fixed({ hit: HitMode.IgnoreSubtree }),
        },
        Avatar(cardScope, {
          size: fixed(52),
          variant: fixed('profile'),
          background: () => palette().soft,
          assetKey: () => props.store.account().avatarAsset,
          palette,
        }),
        Column(
          cardScope,
          {
            grow: 1,
            shrink: 1,
            minWidth: 0,
            justify: 'center',
            gap: 4,
            style: fixed({
              margin: {
                left: t.LengthPercentageAuto.length(16),
                right: t.LengthPercentageAuto.length(clickable ? 12 : 0),
              },
            }),
          },
          Text(cardScope, {
            text: () => props.store.account().displayName,
            fontSize: fixed(17),
            fontWeight: fixed(600),
            color: () => color4f(palette().ink),
            maxLines: fixed(1),
            maxWidth: textMaxWidth,
            ellipsis: fixed(true),
          }),
          Text(cardScope, {
            text: () => props.store.account().caption,
            fontSize: fixed(TYPOGRAPHY.caption),
            fontWeight: fixed(400),
            color: () => color4f(palette().muted),
            maxLines: fixed(1),
            maxWidth: textMaxWidth,
            ellipsis: fixed(true),
          }),
        ),
        ...(clickable
          ? [
              Icon(cardScope, {
                name: fixed('chevron'),
                size: fixed(18),
                color: () => color4f(palette().muted),
              }),
            ]
          : []),
      ),
    );
  };

  const renderSignedContent = (signedScope: Scope): LimChild => {
    const quickLinksHeight = computed(
      () => props.store.links().length * LOGIN_QUICK_LINK_ROW_HEIGHT,
    );

    const logoutInteractive = useInteractive(signedScope, props.interactions, {
      onClick: () => {
        if (!props.store.logoutDisabled()) {
          props.store.logout();
        }
      },
      trackPress: true,
      trackHover: true,
      pressInScroll: true,
      a11y: () => ({
        role: A11yRole.Button,
        label: '退出登录',
        disabled: props.store.logoutDisabled(),
      }),
    });

    const logoutStyle = computed<TaffyStyle>(() => ({
      display: t.Display.Flex,
      flexDirection: t.FlexDirection.Row,
      alignItems: t.AlignItems.Center,
      justifyContent: t.JustifyContent.Center,
      flexShrink: 0,
      size: {
        width: t.Dimension.length(signedWidth()),
        height: t.Dimension.length(buttonHeight()),
      },
    }));

    const logoutVisual = (): VisualSpec => {
      const p = palette();
      const w = signedWidth();
      const h = buttonHeight();
      const disabled = props.store.logoutDisabled();
      const pressed = !disabled && logoutInteractive.pressed();
      const hovered = !disabled && !props.reduced() && logoutInteractive.hovered();
      const bgAlpha = hovered ? (p.dark ? 0.18 : 0.14) : p.dark ? 0.13 : 0.09;

      const spec: VisualSpec = {
        shape: {
          kind: 'RRect',
          rect: { x: 0, y: 0, width: w, height: h },
          radius: h * 0.5,
        },
        hit: HitMode.Auto,
        underlay: [
          {
            op: 'shape',
            paint: { color: color4f(p.danger, bgAlpha), antiAlias: true },
          },
        ],
      };
      if (disabled) {
        spec.layer = { opacity: 0.42 };
      } else if (pressed) {
        spec.layer = { opacity: 0.82 };
      }
      return spec;
    };

    return Column(
      signedScope,
      {
        width: signedWidth,
        align: 'stretch',
        shrink: 0,
      },
      Show({
        when: () => props.store.account().canOpenSpace,
        fallback: (cardScope) => renderAccountCard(cardScope, false),
        children: (cardScope) => renderAccountCard(cardScope, true),
      }),
      Spacer({ height: 16 }),
      Card(
        signedScope,
        {
          palette,
          width: signedWidth,
          height: quickLinksHeight,
          radius: RADIUS.card,
          outlined: true,
          style: fixed({ flexShrink: 0 }),
        },
        Column(
          signedScope,
          { width: '100%' },
          For({
            each: props.store.links,
            key: (item) => item.dest,
            children: (rowScope, item, index) =>
              ListRow(rowScope, {
                icon: () => item().icon,
                label: () => item().label,
                height: LOGIN_QUICK_LINK_ROW_HEIGHT,
                showDivider: () => index() + 1 < props.store.links().length,
                dividerInset: 16,
                palette,
                interactions: props.interactions,
                reduced: props.reduced,
                pressInScroll: true,
                onClick: () => props.store.openQuickLink(item().dest),
              }),
          }),
        ),
      ),
      Spacer({ height: () => (compact() ? 20 : 24) }),
      LimNode(
        {
          style: logoutStyle,
          visual: logoutVisual,
          attach: logoutInteractive.attach,
        },
        Text(signedScope, {
          text: fixed('退出登录'),
          fontSize: fixed(TYPOGRAPHY.caption),
          fontWeight: fixed(550),
          color: () => color4f(palette().danger),
          align: fixed('center'),
          maxLines: fixed(1),
        }),
      ),
    );
  };

  const renderQrContent = (qrScope: Scope): LimChild => {
    const actionInteractive = useInteractive(qrScope, props.interactions, {
      onClick: () => {
        if (!props.store.busy()) {
          props.store.submitPrimaryAction();
        }
      },
      trackPress: true,
      trackHover: true,
      pressInScroll: true,
      a11y: () => {
        const isBusy = props.store.busy();
        return {
          role: A11yRole.Button,
          label: props.store.actionLabel(),
          disabled: isBusy,
          ...(isBusy ? { description: '加载中' } : {}),
        };
      },
    });

    const actionFgColor = computed<Color4f>(() => {
      const p = palette();
      return color4f(props.store.poll() ? p.ink : p.onCta);
    });

    const actionStyle = computed<TaffyStyle>(() => ({
      display: t.Display.Flex,
      flexDirection: t.FlexDirection.Row,
      alignItems: t.AlignItems.Center,
      justifyContent: t.JustifyContent.Center,
      flexShrink: 0,
      gap: { width: t.LengthPercentage.length(7) },
      size: {
        width: t.Dimension.length(LOGIN_ACTION_BUTTON_WIDTH),
        height: t.Dimension.length(buttonHeight()),
      },
      margin: {
        top: t.LengthPercentageAuto.length(QR_ACTION_TOP_MARGIN),
      },
    }));

    const actionVisual = (): VisualSpec => {
      const p = palette();
      const isSecondary = props.store.poll();
      const disabled = props.store.busy();
      const pressed = !disabled && actionInteractive.pressed();
      const hovered = !disabled && !props.reduced() && actionInteractive.hovered();
      const h = buttonHeight();
      const radius = h * 0.5;

      const bgHex = isSecondary ? (hovered ? p.hover : p.soft) : p.cta;
      const underlay: DrawOp[] = [
        {
          op: 'shape',
          paint: { color: color4f(bgHex), antiAlias: true },
        },
      ];

      if (isSecondary) {
        underlay.push({
          op: 'shape',
          geometry: {
            kind: 'RRect',
            rect: { x: 0.5, y: 0.5, width: LOGIN_ACTION_BUTTON_WIDTH - 1, height: h - 1 },
            radius: Math.max(0, radius - 0.5),
          },
          paint: {
            style: 'Stroke',
            strokeWidth: 1,
            color: color4f(p.line),
            antiAlias: true,
          },
        });
      }

      const spec: VisualSpec = {
        shape: {
          kind: 'RRect',
          rect: { x: 0, y: 0, width: LOGIN_ACTION_BUTTON_WIDTH, height: h },
          radius,
        },
        hit: HitMode.Auto,
        underlay,
      };
      if (disabled) {
        spec.layer = { opacity: 0.42 };
      } else if (pressed) {
        spec.layer = { opacity: 0.86 };
      }
      return spec;
    };

    return Card(
      qrScope,
      {
        palette,
        width: qrCardWidth,
        height: qrCardHeight,
        radius: RADIUS.card,
        outlined: true,
        padding: () => ({
          top: qrPadTop(),
          bottom: qrPadBottom(),
          left: qrInsetH(),
          right: qrInsetH(),
        }),
        style: fixed({
          alignItems: t.AlignItems.Center,
          flexShrink: 0,
        }),
      },
      Text(qrScope, {
        text: fixed('登录'),
        fontSize: fixed(20),
        fontWeight: fixed(600),
        lineHeight: fixed(QR_TITLE_HEIGHT),
        color: () => color4f(palette().ink),
        align: fixed('center'),
        maxLines: fixed(1),
        a11yRole: fixed(A11yRole.Heading),
        a11yLevel: fixed(1),
      }),
      Text(qrScope, {
        text: fixed('使用哔哩哔哩 App 扫码登录'),
        fontSize: fixed(TYPOGRAPHY.caption),
        fontWeight: fixed(400),
        lineHeight: fixed(QR_HINT_HEIGHT),
        color: () => color4f(palette().muted),
        align: fixed('center'),
        maxLines: fixed(1),
        style: fixed({
          margin: { top: t.LengthPercentageAuto.length(QR_HINT_TOP_MARGIN) },
        }),
      }),
      Card(
        qrScope,
        {
          palette,
          width: LOGIN_QR_BOX_SIZE,
          height: LOGIN_QR_BOX_SIZE,
          radius: RADIUS.thumb,
          background: '#ffffff',
          outlined: true,
          padding: LOGIN_QR_BOX_PADDING,
          style: fixed({
            alignItems: t.AlignItems.Center,
            justifyContent: t.JustifyContent.Center,
            flexShrink: 0,
            margin: {
              top: t.LengthPercentageAuto.length(QR_BOX_TOP_MARGIN),
              bottom: t.LengthPercentageAuto.length(QR_BOX_BOTTOM_MARGIN),
            },
          }),
        },
        Show({
          when: props.store.imageMode,
          keyed: true,
          children: (modeScope, mode) => {
            const current = untrack(mode);
            if (current === 'loading') {
              return Skeleton(modeScope, {
                width: fixed(LOGIN_QR_INNER_SIZE),
                height: fixed(LOGIN_QR_INNER_SIZE),
                radius: fixed(8),
                color: () => color4f(palette().soft, 0.95),
              });
            }
            if (current === 'resource') {
              return Image(modeScope, {
                assetKey: props.store.qrAsset,
                role: fixed('qr'),
                fit: fixed('contain'),
                width: fixed(LOGIN_QR_INNER_SIZE),
                height: fixed(LOGIN_QR_INNER_SIZE),
                radius: fixed(0),
              });
            }
            return Icon(modeScope, {
              name: fixed('qr-code'),
              size: fixed(LOGIN_QR_PLACEHOLDER_ICON_SIZE),
              color: fixed(color4f(QR_PLACEHOLDER_COLOR)),
            });
          },
        }),
      ),
      Show({
        when: errorBannerMetrics,
        children: (errScope, metrics) =>
          LimNode(
            {
              style: () => {
                const m = metrics();
                return {
                  display: t.Display.Flex,
                  flexDirection: t.FlexDirection.Row,
                  alignItems: t.AlignItems.Center,
                  justifyContent: t.JustifyContent.Center,
                  flexShrink: 0,
                  size: {
                    width: t.Dimension.length(m.width),
                    height: t.Dimension.length(m.height),
                  },
                  padding: {
                    left: t.LengthPercentage.length(QR_ERROR_PAD_H),
                    right: t.LengthPercentage.length(QR_ERROR_PAD_H),
                    top: t.LengthPercentage.length(QR_ERROR_PAD_V),
                    bottom: t.LengthPercentage.length(QR_ERROR_PAD_V),
                  },
                  margin: {
                    bottom: t.LengthPercentageAuto.length(QR_ERROR_BOTTOM_MARGIN),
                  },
                };
              },
              visual: () => {
                const m = metrics();
                return {
                  shape: {
                    kind: 'RRect',
                    rect: { x: 0, y: 0, width: m.width, height: m.height },
                    radius: 10,
                  },
                  hit: HitMode.IgnoreSubtree,
                  underlay: [
                    {
                      op: 'shape',
                      paint: { color: dangerSoftColor(), antiAlias: true },
                    },
                  ],
                };
              },
            },
            Text(errScope, {
              text: () => metrics().text,
              fontSize: fixed(TYPOGRAPHY.micro),
              fontWeight: fixed(400),
              lineHeight: fixed(QR_ERROR_LINE_HEIGHT),
              color: () => color4f(palette().danger),
              align: fixed('center'),
              maxWidth: () => Math.max(1, metrics().width - QR_ERROR_PAD_H * 2),
              maxLines: fixed(QR_ERROR_MAX_LINES),
              ellipsis: fixed(true),
            }),
          ),
      }),
      LimNode(
        {
          style: actionStyle,
          visual: actionVisual,
          attach: actionInteractive.attach,
        },
        Show({
          when: props.store.busy,
          children: (spinScope) =>
            BusySpinner(spinScope, {
              color: actionFgColor,
              reduced: props.reduced,
            }),
        }),
        Text(qrScope, {
          text: props.store.actionLabel,
          fontSize: fixed(TYPOGRAPHY.caption),
          fontWeight: () => (props.store.poll() ? 500 : 550),
          color: actionFgColor,
          align: fixed('center'),
          maxLines: fixed(1),
        }),
      ),
      Button(qrScope, {
        variant: 'ghost',
        label: props.store.laterLabel,
        minHitHeight: 0,
        fontSize: fixed(TYPOGRAPHY.caption),
        fontWeight: fixed(400),
        color: () => palette().muted,
        palette,
        interactions: props.interactions,
        reduced: props.reduced,
        pressInScroll: true,
        style: () => ({
          size: { height: t.Dimension.length(buttonHeight()) },
          padding: {
            left: t.LengthPercentage.length(12),
            right: t.LengthPercentage.length(12),
          },
          margin: {
            top: t.LengthPercentageAuto.length(QR_LATER_TOP_MARGIN),
          },
        }),
        onClick: () => props.store.deferLogin(),
      }),
    );
  };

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
      contentStyle: scrollContentStyle,
    },
    Show({
      when: props.store.signed,
      fallback: renderQrContent,
      children: renderSignedContent,
    }),
  );
}

export function mountLoginPage(scope: Scope, ctx: LoginPageContext): MountedLoginPage {
  const initial = untrack(ctx.address);
  const store = createLoginStore(emitUiIntent, toLoginStoreInput(initial));
  const node = LoginView(scope, {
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
    sync(address: LoginPageAddress) {
      store.sync(toLoginStoreInput(address));
    },
  };
}
