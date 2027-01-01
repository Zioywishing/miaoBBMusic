/**
 * Pure UI rich text primitive (`RichText`) backed by single-paragraph `LimText`
 * styled runs + inline placeholder `<Image role="emote">` overlays + UTF-16
 * `hitTestPosition` link routing.
 *
 * Strictly zero business/store/feature imports.
 */

import { HitMode, taffy, type Color4f, type NodeHandle, type TaffyStyle } from '@lim/ui-core';
import {
  For,
  LimNode,
  Show,
  computed,
  fixed,
  signal,
  untrack,
  watch,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import {
  LimText,
  TextAlign,
  useInteractive,
  type InteractionRegistry,
  type LimTextHandle,
  type RectTuple,
} from '@lim/signals-widgets';
import { ensureTextFonts } from '../native/fonts';
import { observeNodeLayout } from '../native/layoutMeasure';
import { mediaImageStatusRevision, resolveMediaImageStatus } from '../native/mediaImage';
import { parseRichText, type RichEmoteDef, type RichLinkTarget } from '../utils/richTextParse';
import { mergeTaffyStyle, resolveMaybeProp, type MaybeProp } from './Flex';
import { Image } from './Image';

export type { RichEmoteDef, RichLinkTarget };

export interface RichTextProps {
  readonly text: MaybeProp<string>;
  readonly emotes?: MaybeProp<readonly RichEmoteDef[] | undefined> | undefined;
  readonly mentions?: MaybeProp<Readonly<Record<string, string>> | undefined> | undefined;
  readonly fontSize?: MaybeProp<number | undefined> | undefined;
  readonly lineHeight?: MaybeProp<number | undefined> | undefined;
  readonly fontWeight?: MaybeProp<number | undefined> | undefined;
  readonly maxLines?: MaybeProp<number | undefined> | undefined;
  readonly ellipsis?: MaybeProp<boolean | string | undefined> | undefined;
  readonly color: Accessor<Color4f>;
  readonly linkColor: Accessor<Color4f>;
  readonly videoColor?: Accessor<Color4f> | undefined;
  readonly linkWeight?: number | undefined;
  readonly videoWeight?: number | undefined;
  readonly interactions?: InteractionRegistry | undefined;
  readonly onLinkClick?: ((target: RichLinkTarget) => void) | undefined;
  readonly onOverflowChange?: ((exceeded: boolean, lineCount: number) => void) | undefined;
  readonly style?: MaybeProp<TaffyStyle | undefined> | undefined;
}

interface PositionedEmote {
  readonly key: string;
  readonly assetKey: string;
  readonly x: number;
  readonly y: number;
  readonly side: number;
}

export function RichText(scope: Scope, props: RichTextProps): LimChild {
  ensureTextFonts();
  const t = taffy();

  const fontSizeVal = () => resolveMaybeProp(props.fontSize) ?? 14.4;
  const lineHeightVal = () => resolveMaybeProp(props.lineHeight) ?? fontSizeVal() * 1.6;
  const maxLinesVal = () => resolveMaybeProp(props.maxLines);

  const parsed = computed(() => {
    mediaImageStatusRevision();
    return parseRichText({
      text: resolveMaybeProp(props.text) ?? '',
      fontSize: fontSizeVal(),
      linkColor: props.linkColor(),
      videoColor: props.videoColor?.(),
      linkWeight: props.linkWeight,
      videoWeight: props.videoWeight,
      emotes: resolveMaybeProp(props.emotes),
      mentions: resolveMaybeProp(props.mentions),
      isEmoteReady: (emote) => resolveMediaImageStatus(emote.assetKey) === 'ready',
    });
  });

  const placeholderRectsSig = signal<readonly RectTuple[]>([]);
  let paragraphHandle: LimTextHandle | null = null;
  let wrapperNode: NodeHandle | null = null;
  let unobserveLayout: (() => void) | undefined;
  let lastOverflowKey = '';

  const syncLayoutMeasurements = (): void => {
    const h = paragraphHandle;
    if (h === null) return;
    const p = untrack(parsed);
    if (p.emotes.length > 0) {
      placeholderRectsSig(h.placeholderRects());
    } else if (untrack(placeholderRectsSig).length > 0) {
      placeholderRectsSig([]);
    }
    if (props.onOverflowChange !== undefined) {
      const exceeded = h.didExceedMaxLines();
      const lines = h.lineCount();
      const key = `${exceeded ? 1 : 0}:${lines}`;
      if (key !== lastOverflowKey) {
        lastOverflowKey = key;
        props.onOverflowChange(exceeded, lines);
      }
    }
  };

  const ensureObserver = (): void => {
    const needsObserve =
      wrapperNode !== null &&
      (untrack(parsed).emotes.length > 0 || props.onOverflowChange !== undefined);
    if (needsObserve && unobserveLayout === undefined && wrapperNode !== null) {
      unobserveLayout = observeNodeLayout(wrapperNode, () => {
        syncLayoutMeasurements();
      });
    } else if (!needsObserve && unobserveLayout !== undefined) {
      unobserveLayout();
      unobserveLayout = undefined;
    }
  };

  const textNode = LimText(scope, {
    text: () => resolveMaybeProp(props.text) ?? '',
    runs: () => {
      const p = parsed();
      return p.hasStyledContent ? p.runs : undefined;
    },
    fontSize: fontSizeVal,
    lineHeight: lineHeightVal,
    fontWeight: () => resolveMaybeProp(props.fontWeight) ?? 400,
    maxLines: maxLinesVal,
    ellipsis: () =>
      maxLinesVal() === undefined ? false : (resolveMaybeProp(props.ellipsis) ?? true),
    color: props.color,
    textAlign: fixed(TextAlign.Left),
    onParagraphReady: (handle) => {
      paragraphHandle = handle;
      syncLayoutMeasurements();
    },
  });

  // Register AFTER `LimText` so paragraph runs update before we query `placeholderRects()`.
  watch(
    scope,
    () => [parsed(), maxLinesVal()] as const,
    () => {
      ensureObserver();
      syncLayoutMeasurements();
    },
  );

  scope.onCleanup(() => {
    unobserveLayout?.();
    unobserveLayout = undefined;
  });

  const positionedEmotes = computed<readonly PositionedEmote[]>(() => {
    const slots = parsed().emotes;
    if (slots.length === 0) return [];
    const rects = placeholderRectsSig();
    const out: PositionedEmote[] = [];
    const count = Math.min(slots.length, rects.length);
    for (let i = 0; i < count; i++) {
      const slot = slots[i]!;
      const rect = rects[i]!;
      const rw = rect[2] - rect[0];
      const rh = rect[3] - rect[1];
      if (rw <= 0 || rh <= 0) continue;
      const cx = (rect[0] + rect[2]) * 0.5;
      const cy = (rect[1] + rect[3]) * 0.5;
      out.push({
        key: `${i}:${slot.assetKey}`,
        assetKey: slot.assetKey,
        x: cx - slot.side * 0.5,
        y: cy - slot.side * 0.5,
        side: slot.side,
      });
    }
    return out;
  });

  const interactive =
    props.interactions !== undefined && props.onLinkClick !== undefined
      ? useInteractive(scope, props.interactions, {
          onClick: (_handle, pointer) => {
            const h = paragraphHandle;
            if (h === null || pointer?.localPos == null) return;
            const links = untrack(parsed).links;
            if (links.length === 0) return;
            const pos = h.hitTestPosition(pointer.localPos[0], pointer.localPos[1]);
            if (pos === null) return;
            const hit = links.find(
              (span) => pos.offset >= span.startUtf16 && pos.offset < span.endUtf16,
            );
            if (hit !== undefined) {
              props.onLinkClick?.(hit.target);
            }
          },
          trackPress: false,
          trackHover: false,
        })
      : null;

  const wrapperStyle = computed<TaffyStyle>(() => {
    const st = t.Style.default();
    mergeTaffyStyle(st, resolveMaybeProp(props.style));
    st.position = t.Position.Relative;
    st.display = t.Display.Flex;
    st.flexDirection = t.FlexDirection.Column;
    st.flexShrink = 1;
    st.minSize.width = t.Dimension.length(0);
    return st;
  });

  return LimNode(
    {
      style: wrapperStyle,
      visual: () => ({
        hit:
          interactive !== null && parsed().links.length > 0
            ? HitMode.Auto
            : HitMode.PassThroughSelf,
      }),
      ...(interactive !== null ? { attach: interactive.attach } : {}),
      onMountNode: (node) => {
        wrapperNode = node;
        ensureObserver();
        syncLayoutMeasurements();
      },
      onUnmountNode: () => {
        unobserveLayout?.();
        unobserveLayout = undefined;
        wrapperNode = null;
      },
    },
    textNode,
    Show({
      when: () => positionedEmotes().length > 0,
      children: () =>
        For({
          each: positionedEmotes,
          key: (item) => item.key,
          children: (emoteScope, item) =>
            Image(emoteScope, {
              assetKey: () => item().assetKey,
              role: fixed('emote'),
              width: () => item().side,
              height: () => item().side,
              fit: fixed('contain'),
              style: () => {
                const cur = item();
                return {
                  position: t.Position.Absolute,
                  inset: {
                    left: t.LengthPercentageAuto.length(cur.x),
                    top: t.LengthPercentageAuto.length(cur.y),
                  },
                };
              },
            }),
        }),
    }),
  );
}
