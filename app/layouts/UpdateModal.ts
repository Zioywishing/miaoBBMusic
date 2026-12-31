/**
 * Shell connector for the in-app update modal (`UpdateModal`).
 *
 * Aligns card sizing, safe-area centering, scrollable release notes, download progress meter,
 * status hints/errors, footer button hot-targets (>= 44 dp), `blockDismiss` protection, and
 * exit geometry freeze with `src/app/render.rs::render_update_modal` and `app/features/update.ts`.
 */

import { ClipScope, HitMode, taffy, type DrawOp, type VisualSpec } from '@lim/ui-core';
import {
  LimNode,
  Show,
  computed,
  fixed,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import type { InteractionRegistry } from '@lim/signals-widgets';
import { Button } from '../components/Button';
import { Column, Row, Spacer } from '../components/Flex';
import { ModalSheet } from '../components/ModalSheet';
import { ScrollView } from '../components/ScrollView';
import { Text } from '../components/Text';
import { emitUiIntent } from '../native/uiIntents';
import { HIT_TARGET_MIN, RADIUS, color4f, resolvePalette } from '../theme/tokens';

export interface UpdateModalState {
  readonly title: string;
  readonly meta: string;
  readonly notes: string;
  readonly fallback: string;
  readonly blockDismiss: boolean;
  readonly status: {
    readonly kind: 'meter' | 'hint' | 'error';
    readonly height: number;
    readonly offset: number;
    readonly text: string;
  } | null;
  readonly hint: string | null;
  readonly progressLabel: string | null;
  readonly progressFraction: number;
  readonly hasDownloadedBytes: boolean;
  readonly primary: string | null;
  readonly secondary: string;
  readonly browser: string | null;
}

export interface UpdateModalHandle {
  readonly node: LimChild;
  readonly sample: (nowMs: number) => boolean;
  readonly active: () => boolean;
  readonly isClosing: () => boolean;
}

interface UpdateCardGeometry {
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
  readonly pad: number;
  readonly inner: number;
  readonly availNotesH: number;
}

interface FrozenUpdateSnapshot {
  readonly state: UpdateModalState;
  readonly geom: UpdateCardGeometry;
}

const MAX_CARD_WIDTH = 416;
const FOOTER_HEIGHT = 44;

function clamp(v: number, min: number, max: number): number {
  if (v < min) return min;
  if (v > max) return max;
  return v;
}

function computeUpdateCardGeometry(
  st: UpdateModalState,
  vw: number,
  vh: number,
  safeArea: readonly [number, number, number, number],
): UpdateCardGeometry {
  const safeTop = Math.max(0, safeArea[0]);
  const safeRight = Math.max(0, safeArea[1]);
  const safeBottom = Math.max(0, safeArea[2]);
  const safeLeft = Math.max(0, safeArea[3]);

  const safeW = Math.max(1, vw - safeLeft - safeRight);
  const safeH = Math.max(1, vh - safeTop - safeBottom);
  const safeCenterX = safeLeft + safeW * 0.5;
  const safeCenterY = safeTop + safeH * 0.5;

  const width = Math.min(MAX_CARD_WIDTH, Math.max(1, safeW - 32));
  const pad = width < 340 ? 18 : 24;
  const inner = Math.max(1, width - pad * 2);

  const hasStatus = st.status !== null;
  const statusH = st.status !== null ? st.status.height : 0;
  const notesH = Math.max(64, clamp(safeH - 230 - statusH, 84, 156));
  const rawHeight =
    pad + 28 + 22 + 14 + notesH + (hasStatus ? 12 + statusH : 0) + 16 + FOOTER_HEIGHT + pad;
  const height = Math.min(rawHeight, Math.max(220, safeH - 24));
  const x = safeCenterX - width * 0.5;
  const y = safeCenterY - height * 0.5;

  const topAfterMeta = pad + 28 + 22 + 14;
  const availNotesH = Math.max(
    48,
    height - pad - FOOTER_HEIGHT - 16 - (hasStatus ? 12 + statusH : 0) - topAfterMeta,
  );

  return {
    x,
    y,
    width,
    height,
    pad,
    inner,
    availNotesH,
  };
}

export function UpdateModal(
  scope: Scope,
  props: {
    readonly state: Accessor<UpdateModalState | null>;
    readonly width: Accessor<number>;
    readonly height: Accessor<number>;
    readonly safeArea: Accessor<readonly [number, number, number, number]>;
    readonly dark: Accessor<boolean>;
    readonly reduced: Accessor<boolean>;
    readonly interactions: InteractionRegistry;
    readonly nowMs: () => number;
  },
): UpdateModalHandle {
  const t = taffy();
  const palette = computed(() => resolvePalette(props.dark()));
  const open = computed(() => props.state() !== null);

  // Freeze last state and card geometry when state transitions to null so the exit animation
  // never collapses or recenters on its first frame.
  const frozen = computed<FrozenUpdateSnapshot | null>((prev) => {
    const st = props.state();
    if (st === null) {
      return prev ?? null;
    }
    return {
      state: st,
      geom: computeUpdateCardGeometry(st, props.width(), props.height(), props.safeArea()),
    };
  });

  const blockDismiss = computed(() => {
    const live = props.state();
    if (live !== null) return live.blockDismiss;
    return frozen()?.state.blockDismiss ?? false;
  });

  const sheet = ModalSheet(scope, {
    open,
    variant: () => 'dialog',
    viewportWidth: props.width,
    viewportHeight: props.height,
    palette,
    reduced: props.reduced,
    interactions: props.interactions,
    blockDismiss,
    nowMs: props.nowMs,
    onDismiss: () => {
      emitUiIntent({ kind: 'run', command: 'ui.dismiss' });
    },
    children: (_sheetScope) =>
      Show({
        when: frozen,
        children: (cardScope, snapAcc) => {
          const cardStyle = () => {
            const { geom } = snapAcc();
            return {
              display: t.Display.Flex,
              flexDirection: t.FlexDirection.Column,
              position: t.Position.Absolute,
              inset: {
                left: t.LengthPercentageAuto.length(geom.x),
                top: t.LengthPercentageAuto.length(geom.y),
              },
              size: {
                width: t.Dimension.length(geom.width),
                height: t.Dimension.length(geom.height),
              },
              padding: {
                left: t.LengthPercentage.length(geom.pad),
                right: t.LengthPercentage.length(geom.pad),
                top: t.LengthPercentage.length(geom.pad),
                bottom: t.LengthPercentage.length(geom.pad),
              },
            };
          };

          const cardVisual = (): VisualSpec => {
            const p = palette();
            const { geom } = snapAcc();
            const r = Math.min(RADIUS.dialog, geom.width * 0.5, geom.height * 0.5);
            const underlay: DrawOp[] = [
              {
                op: 'shape',
                paint: {
                  color: color4f(p.surface),
                  antiAlias: true,
                },
              },
            ];
            if (geom.width > 1 && geom.height > 1) {
              underlay.push({
                op: 'shape',
                geometry: {
                  kind: 'RRect',
                  rect: {
                    x: 0.5,
                    y: 0.5,
                    width: geom.width - 1,
                    height: geom.height - 1,
                  },
                  radius: Math.max(0, r - 0.5),
                },
                paint: {
                  style: 'Stroke',
                  strokeWidth: 1,
                  color: color4f(p.line),
                  antiAlias: true,
                },
              });
            }
            return {
              shape: {
                kind: 'RRect',
                rect: { x: 0, y: 0, width: geom.width, height: geom.height },
                radius: r,
              },
              hit: HitMode.Auto,
              underlay,
            };
          };

          const notesContainerVisual = (): VisualSpec => {
            const p = palette();
            const { geom } = snapAcc();
            return {
              shape: {
                kind: 'RRect',
                rect: { x: 0, y: 0, width: geom.inner, height: geom.availNotesH },
                radius: RADIUS.thumb,
              },
              clip: ClipScope.Children,
              hit: HitMode.PassThroughSelf,
              underlay: [
                {
                  op: 'shape',
                  paint: {
                    color: color4f(p.soft),
                    antiAlias: true,
                  },
                },
              ],
            };
          };

          const meterBarVisual = (): VisualSpec => {
            const p = palette();
            const { state, geom } = snapAcc();
            const w = geom.inner;
            const frac = clamp(state.progressFraction, 0, 1);
            const rawFill = w * frac;
            const fillW = Math.min(w, Math.max(state.hasDownloadedBytes ? 6 : 0, rawFill));
            const content: DrawOp[] = [
              {
                op: 'shape',
                geometry: {
                  kind: 'RRect',
                  rect: { x: 0, y: 0, width: w, height: 6 },
                  radius: 3,
                },
                paint: {
                  color: color4f(p.soft),
                  antiAlias: true,
                },
              },
            ];
            if (fillW > 0) {
              content.push({
                op: 'shape',
                geometry: {
                  kind: 'RRect',
                  rect: { x: 0, y: 0, width: fillW, height: 6 },
                  radius: 3,
                },
                paint: {
                  color: color4f(p.cta),
                  antiAlias: true,
                },
              });
            }
            return {
              hit: HitMode.IgnoreSubtree,
              content,
            };
          };

          return LimNode(
            {
              style: cardStyle,
              visual: cardVisual,
            },
            // Title (18 dp bold)
            Text(cardScope, {
              text: () => snapAcc().state.title,
              fontSize: fixed(18),
              fontWeight: fixed(700),
              lineHeight: fixed(28),
              color: () => color4f(palette().ink),
              maxLines: fixed(1),
              style: fixed({
                flexShrink: 0,
                size: {
                  width: t.Dimension.percent(1),
                  height: t.Dimension.length(28),
                },
              }),
            }),
            // Meta (13 dp muted)
            Text(cardScope, {
              text: () => snapAcc().state.meta,
              fontSize: fixed(13),
              fontWeight: fixed(400),
              lineHeight: fixed(22),
              color: () => color4f(palette().muted),
              maxLines: fixed(1),
              style: fixed({
                flexShrink: 0,
                size: {
                  width: t.Dimension.percent(1),
                  height: t.Dimension.length(22),
                },
                margin: {
                  bottom: t.LengthPercentageAuto.length(14),
                },
              }),
            }),
            // Scrollable release notes box (12 dp radius, soft surface)
            LimNode(
              {
                style: () => {
                  const { geom } = snapAcc();
                  return {
                    display: t.Display.Flex,
                    flexDirection: t.FlexDirection.Column,
                    flexShrink: 0,
                    size: {
                      width: t.Dimension.length(geom.inner),
                      height: t.Dimension.length(geom.availNotesH),
                    },
                  };
                },
                visual: notesContainerVisual,
              },
              ScrollView(
                cardScope,
                {
                  axes: 'vertical',
                  width: () => snapAcc().geom.inner,
                  height: () => snapAcc().geom.availNotesH,
                  contentStyle: fixed({
                    padding: {
                      left: t.LengthPercentage.length(12),
                      right: t.LengthPercentage.length(12),
                      top: t.LengthPercentage.length(10),
                      bottom: t.LengthPercentage.length(10),
                    },
                  }),
                },
                Text(cardScope, {
                  text: () => {
                    const st = snapAcc().state;
                    return st.notes.length > 0 ? st.notes : st.fallback;
                  },
                  fontSize: fixed(13),
                  fontWeight: fixed(400),
                  lineHeight: fixed(13 * 1.45),
                  color: () => color4f(palette().ink),
                  style: fixed({
                    size: { width: t.Dimension.percent(1) },
                  }),
                }),
              ),
            ),
            // Optional status region (meter / hint / error)
            Show({
              when: () => snapAcc().state.status,
              children: (statusScope, statusAcc) =>
                Column(
                  statusScope,
                  {
                    width: '100%',
                    height: () => statusAcc().height,
                    shrink: 0,
                    style: fixed({
                      margin: { top: t.LengthPercentageAuto.length(12) },
                    }),
                  },
                  Show({
                    when: () => statusAcc().kind === 'meter',
                    children: (meterScope) =>
                      Column(
                        meterScope,
                        { width: '100%', shrink: 0 },
                        Row(
                          meterScope,
                          {
                            width: '100%',
                            height: 20,
                            align: 'center',
                            justify: 'between',
                            gap: 8,
                            shrink: 0,
                          },
                          Text(meterScope, {
                            text: () => statusAcc().text,
                            fontSize: fixed(12),
                            fontWeight: fixed(400),
                            lineHeight: fixed(18),
                            color: () => color4f(palette().muted),
                            maxLines: fixed(1),
                            style: fixed({
                              flexGrow: 1,
                              flexShrink: 1,
                              minSize: { width: t.Dimension.length(0) },
                            }),
                          }),
                          Show({
                            when: () => snapAcc().state.progressLabel,
                            children: (pctScope, pctLabelAcc) =>
                              Text(pctScope, {
                                text: pctLabelAcc,
                                fontSize: fixed(12),
                                fontWeight: fixed(400),
                                lineHeight: fixed(18),
                                align: fixed('right'),
                                color: () => color4f(palette().ink),
                                maxLines: fixed(1),
                                style: fixed({ flexShrink: 0 }),
                              }),
                          }),
                        ),
                        LimNode({
                          style: () => ({
                            flexShrink: 0,
                            margin: { top: t.LengthPercentageAuto.length(4) },
                            size: {
                              width: t.Dimension.length(snapAcc().geom.inner),
                              height: t.Dimension.length(6),
                            },
                          }),
                          visual: meterBarVisual,
                        }),
                      ),
                    fallback: (textStatusScope) =>
                      Text(textStatusScope, {
                        text: () => snapAcc().state.hint ?? statusAcc().text,
                        fontSize: fixed(13),
                        fontWeight: fixed(400),
                        lineHeight: fixed(13 * 1.45),
                        maxLines: fixed(2),
                        color: () =>
                          color4f(
                            statusAcc().kind === 'error' ? palette().danger : palette().muted,
                          ),
                        style: () => ({
                          size: { width: t.Dimension.percent(1) },
                          margin: { top: t.LengthPercentageAuto.length(statusAcc().offset) },
                        }),
                      }),
                  }),
                ),
            }),
            // Footer button row (all hit targets >= 44 dp)
            Row(
              cardScope,
              {
                width: '100%',
                height: FOOTER_HEIGHT,
                align: 'center',
                shrink: 0,
                style: fixed({
                  margin: { top: t.LengthPercentageAuto.length(16) },
                }),
              },
              Show({
                when: () => {
                  const snap = snapAcc();
                  if (snap.state.browser === null || snap.state.browser.length === 0) return null;
                  if (snap.geom.width < 310 && snap.state.primary !== null) return null;
                  return snap.state.browser;
                },
                children: (browserScope, browserLabelAcc) =>
                  Button(browserScope, {
                    variant: 'ghost',
                    label: browserLabelAcc,
                    fontSize: fixed(13),
                    fontWeight: fixed(400),
                    color: () => palette().muted,
                    minHitHeight: HIT_TARGET_MIN,
                    palette,
                    interactions: props.interactions,
                    reduced: props.reduced,
                    onClick: () => {
                      if (!sheet.isClosing()) {
                        emitUiIntent({ kind: 'run', command: 'ui.update.browser' });
                      }
                    },
                    style: fixed({
                      minSize: {
                        width: t.Dimension.length(HIT_TARGET_MIN),
                        height: t.Dimension.length(HIT_TARGET_MIN),
                      },
                      padding: {
                        left: t.LengthPercentage.length(6),
                        right: t.LengthPercentage.length(6),
                        top: t.LengthPercentage.length(0),
                        bottom: t.LengthPercentage.length(0),
                      },
                    }),
                  }),
              }),
              Spacer(),
              Row(
                cardScope,
                {
                  align: 'center',
                  gap: 8,
                  shrink: 0,
                },
                Button(cardScope, {
                  variant: 'secondary',
                  label: () => snapAcc().state.secondary,
                  fontSize: fixed(14),
                  fontWeight: fixed(700),
                  minHitHeight: HIT_TARGET_MIN,
                  radius: 22,
                  palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  onClick: () => {
                    if (!sheet.isClosing()) {
                      emitUiIntent({ kind: 'run', command: 'ui.update.cancel' });
                    }
                  },
                  style: fixed({
                    minSize: {
                      width: t.Dimension.length(72),
                      height: t.Dimension.length(HIT_TARGET_MIN),
                    },
                    padding: {
                      left: t.LengthPercentage.length(16),
                      right: t.LengthPercentage.length(16),
                      top: t.LengthPercentage.length(0),
                      bottom: t.LengthPercentage.length(0),
                    },
                  }),
                }),
                Show({
                  when: () => snapAcc().state.primary,
                  children: (primaryScope, primaryLabelAcc) =>
                    Button(primaryScope, {
                      variant: 'primary',
                      label: primaryLabelAcc,
                      fontSize: fixed(14),
                      fontWeight: fixed(700),
                      minHitHeight: HIT_TARGET_MIN,
                      radius: 22,
                      palette,
                      interactions: props.interactions,
                      reduced: props.reduced,
                      onClick: () => {
                        if (!sheet.isClosing()) {
                          emitUiIntent({ kind: 'run', command: 'ui.update.start' });
                        }
                      },
                      style: fixed({
                        minSize: {
                          width: t.Dimension.length(88),
                          height: t.Dimension.length(HIT_TARGET_MIN),
                        },
                        padding: {
                          left: t.LengthPercentage.length(18),
                          right: t.LengthPercentage.length(18),
                          top: t.LengthPercentage.length(0),
                          bottom: t.LengthPercentage.length(0),
                        },
                      }),
                    }),
                }),
              ),
            ),
          );
        },
      }),
  });

  return {
    node: sheet.node,
    sample: sheet.sample,
    active: sheet.active,
    isClosing: sheet.isClosing,
  };
}
