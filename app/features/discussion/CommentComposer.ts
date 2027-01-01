/**
 * Pure-TS comment composer modal (`CommentComposer`) hosted inside `TsOverlayHost`
 * with `<TextInput multiline>`, `suppressSoftKeyboard` emote grid switching, and
 * atomic `[emote]` deletion.
 */

import { HitMode, SlotKind, skia, taffy, type TaffyStyle, type VisualSpec } from '@lim/ui-core';
import {
  For,
  LimNode,
  Show,
  batch,
  computed,
  createSlot,
  fixed,
  signal,
  untrack,
  watch,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import {
  Button,
  Column,
  Divider,
  IconActionButton,
  Image,
  Row,
  ScrollView,
  Spinner,
  Text,
  TextInput,
  createDisclosureMotion,
  type TextInputInstance,
} from '../../components';
import type { EmoteItemProjection } from '../../contracts/community';
import { createMatrixTweenController, createScalarTweenController } from '../../native/motion';
import type { ScrollControllerHandle } from '../../native/scroll';
import { UI_INTENT_LIMITS, countUnicodeChars } from '../../native/uiIntents';
import type { ComposerTarget, DiscussionStore } from '../../stores/discussion';
import type { TsOverlayStore } from '../../stores/overlay';
import { DURATION } from '../../theme/motion';
import {
  HIT_TARGET_MIN,
  RADIUS,
  SPACING,
  TYPOGRAPHY,
  color4f,
  type ThemePalette,
} from '../../theme/tokens';

export interface OpenCommentComposerOptions {
  readonly overlay: TsOverlayStore;
  readonly store: DiscussionStore;
  readonly target: ComposerTarget;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly coarse: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
}

interface ActiveComposerCallbacks {
  readonly insertEmote: (text: string) => void;
  readonly eraseBackward: () => void;
}

let activeComposerCallbacks: ActiveComposerCallbacks | null = null;

export function insertActiveCommentComposerEmote(text: string): boolean {
  if (activeComposerCallbacks === null || text.length === 0) return false;
  activeComposerCallbacks.insertEmote(text);
  return true;
}

export function eraseActiveCommentComposerEmote(): boolean {
  if (activeComposerCallbacks === null) return false;
  activeComposerCallbacks.eraseBackward();
  return true;
}

const MAX_EMOTE_TOKEN_LEN = 32;
const BRACKET_EMOTE_RE = /^\[[^[\]\r\n\s]{1,24}\]$/;

/**
 * Computes the `[start, end)` UTF-16 range of an atomic `[emote]` token ending
 * immediately at `caretUtf16`, or `null` when the caret is not at an emote tail.
 */
export function computeAtomicEmoteBackspaceRange(
  text: string,
  caretUtf16: number,
  knownEmoteTexts?: ReadonlySet<string>,
): readonly [number, number] | null {
  if (caretUtf16 <= 2 || caretUtf16 > text.length || text.charCodeAt(caretUtf16 - 1) !== 0x5d) {
    return null;
  }
  const minOpen = Math.max(0, caretUtf16 - MAX_EMOTE_TOKEN_LEN);
  let openIdx = -1;
  for (let i = caretUtf16 - 2; i >= minOpen; i--) {
    const code = text.charCodeAt(i);
    if (code === 0x5b) {
      openIdx = i;
      break;
    }
    if (code === 0x5d || code === 0x0a || code === 0x0d) {
      return null;
    }
  }
  if (openIdx < 0) return null;
  const token = text.slice(openIdx, caretUtf16);
  if (token.length < 3) return null;
  if (knownEmoteTexts !== undefined && knownEmoteTexts.has(token)) {
    return [openIdx, caretUtf16];
  }
  return BRACKET_EMOTE_RE.test(token) ? [openIdx, caretUtf16] : null;
}

/**
 * Detects a single-character backspace on the closing `]` of an `[emote]` token
 * emitted by a native keyboard / IME and collapses the entire token atomically.
 */
export function applyAtomicEmoteBackspaceOnDiff(
  prevText: string,
  nextText: string,
  knownEmoteTexts?: ReadonlySet<string>,
): { readonly text: string; readonly caret: number } | null {
  if (prevText.length - nextText.length !== 1) return null;
  let diffIdx = 0;
  while (
    diffIdx < nextText.length &&
    prevText.charCodeAt(diffIdx) === nextText.charCodeAt(diffIdx)
  ) {
    diffIdx++;
  }
  if (prevText.slice(0, diffIdx) + prevText.slice(diffIdx + 1) !== nextText) return null;
  if (prevText.charCodeAt(diffIdx) === 0x5d) {
    const range = computeAtomicEmoteBackspaceRange(prevText, diffIdx + 1, knownEmoteTexts);
    if (range === null) return null;
    return {
      text: prevText.slice(0, range[0]) + prevText.slice(range[1]),
      caret: range[0],
    };
  }
  if (prevText.charCodeAt(diffIdx) === 0x5b) {
    const closeIdx = prevText.indexOf(']', diffIdx + 1);
    if (closeIdx < 0) return null;
    const range = computeAtomicEmoteBackspaceRange(prevText, closeIdx + 1, knownEmoteTexts);
    if (range === null || range[0] !== diffIdx) return null;
    return {
      text: prevText.slice(0, range[0]) + prevText.slice(range[1]),
      caret: range[0],
    };
  }
  return null;
}

function collectKnownEmoteTexts(store: DiscussionStore): ReadonlySet<string> {
  const catalog = untrack(store.data)?.emotes;
  const set = new Set<string>();
  if (catalog === undefined) return set;
  for (const item of catalog.recent) {
    if (item.text.length > 0) set.add(item.text);
  }
  for (const pkg of catalog.packages) {
    for (const item of pkg.emotes) {
      if (item.text.length > 0) set.add(item.text);
    }
  }
  return set;
}

function formatSubmitMessage(raw: string, target: ComposerTarget): string {
  const trimmed = raw.trim();
  if (
    target.rootRpid !== undefined &&
    target.parentRpid !== undefined &&
    target.rootRpid.length > 0 &&
    target.parentRpid.length > 0 &&
    target.rootRpid !== target.parentRpid &&
    target.replyToName !== undefined &&
    target.replyToName.trim().length > 0
  ) {
    const prefix = `回复 @${target.replyToName.trim()}：`;
    return trimmed.startsWith(prefix) ? trimmed : `${prefix}${trimmed}`;
  }
  return trimmed;
}

function EmoteCell(
  scope: Scope,
  props: {
    readonly emote: Accessor<EmoteItemProjection>;
    readonly disabled: Accessor<boolean>;
    readonly palette: Accessor<ThemePalette>;
    readonly reduced: Accessor<boolean>;
    readonly interactions: InteractionRegistry;
    readonly onPick: (text: string) => void;
  },
): LimChild {
  const t = taffy();
  const isTextOnly = computed(
    () => props.emote().isText === true || props.emote().assetKey.length === 0,
  );
  const isLarge = computed(() => props.emote().size >= 2);

  const interactive = useInteractive(scope, props.interactions, {
    onClick: () => {
      if (!untrack(props.disabled)) {
        props.onPick(props.emote().text);
      }
    },
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: `插入表情 ${props.emote().text}`,
      disabled: props.disabled(),
    }),
  });

  return LimNode(
    {
      style: computed<TaffyStyle>(() => {
        const textOnly = isTextOnly();
        const large = isLarge();
        return {
          display: t.Display.Flex,
          alignItems: t.AlignItems.Center,
          justifyContent: t.JustifyContent.Center,
          flexShrink: 0,
          minSize: {
            width: t.Dimension.length(large ? 56 : HIT_TARGET_MIN),
            height: t.Dimension.length(large ? 56 : HIT_TARGET_MIN),
          },
          ...(textOnly
            ? {
                padding: {
                  left: t.LengthPercentage.length(10),
                  right: t.LengthPercentage.length(10),
                },
              }
            : {}),
        };
      }),
      visual: (): VisualSpec => {
        const p = props.palette();
        const hovered = !props.reduced() && interactive.hovered();
        return {
          shape: { kind: 'SelfRRect', radius: 10 },
          hit: HitMode.Auto,
          ...(hovered
            ? { underlay: [{ op: 'shape', paint: { color: color4f(p.hover), antiAlias: true } }] }
            : {}),
          ...(interactive.pressed() ? { layer: { opacity: 0.72 } } : {}),
        };
      },
      attach: interactive.attach,
    },
    Show({
      when: isTextOnly,
      fallback: (imgScope) =>
        Image(imgScope, {
          assetKey: () => props.emote().assetKey,
          role: fixed('emote'),
          width: () => (isLarge() ? 42 : 28),
          height: () => (isLarge() ? 42 : 28),
          fit: fixed('contain'),
        }),
      children: (txtScope) =>
        Text(txtScope, {
          text: () => props.emote().text,
          fontSize: fixed(TYPOGRAPHY.caption),
          maxLines: fixed(1),
          color: () => color4f(props.palette().ink),
        }),
    }),
  );
}

export function openCommentComposer(opts: OpenCommentComposerOptions): number {
  const draftKey = opts.target.targetKey;
  const initialDraft = untrack(() => opts.store.getDraft(draftKey));
  const initialPostSeq = untrack(() => opts.store.data()?.postSeq ?? 0);

  const draftText = signal(initialDraft);
  const gridOpen = signal(opts.target.initialGrid === true);
  const inputFocused = signal(true);
  const selectedPackIdx = signal(0);
  const errorTip = signal('');

  let inputHandle: TextInputInstance | null = null;
  let closingFromSent = false;

  batch(() => {
    opts.store.setActiveComposerTarget(opts.target);
    opts.store.setComposerGridOpen(untrack(gridOpen));
  });

  if (untrack(gridOpen)) {
    opts.store.loadEmotes();
  }

  return opts.overlay.openComposer({
    maxWidth: 532,
    maxHeight: 580,
    isEmoteGridOpen: gridOpen,
    onDismiss: () => {
      if (!closingFromSent) {
        opts.store.setDraft(draftKey, untrack(draftText));
      }
      batch(() => {
        opts.store.setActiveComposerTarget(null);
        opts.store.setComposerGridOpen(false);
      });
    },
    render: (scope: Scope, close: () => void, layout): LimChild => {
      const t = taffy();
      const isWide = computed(() => layout?.wide() ?? false);
      const dialogWidth = computed(() => {
        const w = layout?.width() ?? 0;
        return w >= 1280 ? 532 : 492;
      });
      const emoteGridHeight = computed(() => {
        if (isWide()) return 220;
        return Math.max(168, layout?.lastImeHeight() ?? 0);
      });

      const isSending = computed(() => opts.store.data()?.postStatus === 'sending');
      const charCount = computed(() => countUnicodeChars(draftText()));
      const isOverLimit = computed(() => charCount() > UI_INTENT_LIMITS.commentText);
      const canSend = computed(
        () => !isSending() && draftText().trim().length > 0 && !isOverLimit(),
      );

      const emoteCatalog = computed(() => opts.store.data()?.emotes ?? null);
      const emotePackages = computed(() => emoteCatalog()?.packages ?? []);
      const recentEmotes = computed(() => emoteCatalog()?.recent ?? []);
      const activePackage = computed(() => {
        const pkgs = emotePackages();
        if (pkgs.length === 0) return null;
        const idx = Math.max(0, Math.min(pkgs.length - 1, selectedPackIdx()));
        return pkgs[idx] ?? null;
      });

      let gridScrollCtrl: ScrollControllerHandle | null = null;
      let packStripScrollCtrl: ScrollControllerHandle | null = null;

      const emotePanelMotion = createDisclosureMotion(scope, {
        open: gridOpen,
        reduced: opts.reduced,
        slideY: 14,
        durationMs: DURATION.standard,
      });

      watch(scope, gridOpen, (open, prevOpen) => {
        opts.store.setComposerGridOpen(open);
        if (open) {
          opts.store.loadEmotes();
          if (prevOpen === false) {
            selectedPackIdx(0);
            gridScrollCtrl?.scrollTo([0, 0]);
            packStripScrollCtrl?.scrollTo([0, 0]);
          }
        }
      });

      // Automatically clear draft and dismiss modal when host confirms post success (`postSeq`).
      watch(
        scope,
        () => {
          const d = opts.store.data();
          return d === null ? null : (`${d.postStatus}:${d.postSeq}` as const);
        },
        () => {
          const d = untrack(opts.store.data);
          if (d === null) return;
          if (d.postStatus === 'sent' && d.postSeq > initialPostSeq) {
            closingFromSent = true;
            opts.store.clearDraft(draftKey);
            draftText('');
            errorTip('');
            close();
          } else if (d.postStatus === 'failed') {
            errorTip('发送失败，请稍后重试');
          }
        },
      );

      const applyTextUpdate = (nextText: string, caret?: number): void => {
        draftText(nextText);
        opts.store.setDraft(draftKey, nextText);
        if (caret !== undefined && inputHandle !== null) {
          inputHandle.controller.setValue(nextText, caret, caret);
          inputHandle.controller.notifyProgrammaticSync();
        }
        if (untrack(errorTip).length > 0) {
          errorTip('');
        }
      };

      const handleTextChange = (nextText: string): void => {
        if (untrack(isSending)) return;
        const prevText = untrack(draftText);
        const atomic = applyAtomicEmoteBackspaceOnDiff(
          prevText,
          nextText,
          collectKnownEmoteTexts(opts.store),
        );
        if (atomic !== null) {
          applyTextUpdate(atomic.text, atomic.caret);
          return;
        }
        applyTextUpdate(nextText);
      };

      const eraseBackward = (): void => {
        if (untrack(isSending)) return;
        const handle = inputHandle;
        if (handle !== null) {
          const snap = untrack(handle.snapshot);
          if (snap.selectionBase !== snap.selectionExtent) {
            handle.applyAction('deleteBackward');
            return;
          }
          const range = computeAtomicEmoteBackspaceRange(
            snap.text,
            snap.selectionExtent,
            collectKnownEmoteTexts(opts.store),
          );
          if (range !== null) {
            const nextText = snap.text.slice(0, range[0]) + snap.text.slice(range[1]);
            applyTextUpdate(nextText, range[0]);
            return;
          }
          handle.applyAction('deleteBackward');
          return;
        }
        const cur = untrack(draftText);
        if (cur.length === 0) return;
        const range = computeAtomicEmoteBackspaceRange(
          cur,
          cur.length,
          collectKnownEmoteTexts(opts.store),
        );
        if (range !== null) {
          applyTextUpdate(cur.slice(0, range[0]));
        } else {
          const chars = Array.from(cur);
          chars.pop();
          applyTextUpdate(chars.join(''));
        }
      };

      const insertEmote = (emoteText: string): void => {
        if (untrack(isSending) || emoteText.length === 0) return;
        const handle = inputHandle;
        const curText = handle !== null ? untrack(handle.snapshot).text : untrack(draftText);
        const lo =
          handle !== null
            ? Math.min(
                untrack(handle.snapshot).selectionBase,
                untrack(handle.snapshot).selectionExtent,
              )
            : curText.length;
        const hi =
          handle !== null
            ? Math.max(
                untrack(handle.snapshot).selectionBase,
                untrack(handle.snapshot).selectionExtent,
              )
            : curText.length;
        const nextText = curText.slice(0, lo) + emoteText + curText.slice(hi);
        if (countUnicodeChars(nextText) > UI_INTENT_LIMITS.commentText) {
          errorTip(`评论最多 ${UI_INTENT_LIMITS.commentText} 字`);
          return;
        }
        applyTextUpdate(nextText, lo + emoteText.length);
        opts.store.recordRecentEmote(emoteText);
      };

      const callbacks: ActiveComposerCallbacks = { insertEmote, eraseBackward };
      activeComposerCallbacks = callbacks;
      scope.onCleanup(() => {
        if (activeComposerCallbacks === callbacks) {
          activeComposerCallbacks = null;
        }
      });

      const handleSend = (): void => {
        if (untrack(isSending)) return;
        const raw = untrack(draftText);
        if (raw.trim().length === 0) return;
        const message = formatSubmitMessage(raw, opts.target);
        if (countUnicodeChars(message) > UI_INTENT_LIMITS.commentText) {
          errorTip(`评论内容不能超过 ${UI_INTENT_LIMITS.commentText} 字`);
          return;
        }
        const res = opts.store.postComment(message, opts.target.rootRpid, opts.target.parentRpid);
        if (!res.ok && res.code === 'TOO_LONG') {
          errorTip(`评论内容超过 ${res.maxChars} 字上限`);
        } else {
          errorTip('');
        }
      };

      const toggleGrid = (): void => {
        const nextOpen = !untrack(gridOpen);
        batch(() => {
          gridOpen(nextOpen);
          inputFocused(true);
        });
      };

      const composerA11y = useInteractive(scope, opts.interactions, {
        a11y: {
          role: A11yRole.Dialog,
          modal: true,
          label: opts.target.replyToName ? `回复 ${opts.target.replyToName}` : '发表评论',
        },
      });

      const placeholderText =
        opts.target.replyToName !== undefined && opts.target.replyToName.trim().length > 0
          ? `回复 @${opts.target.replyToName.trim()}…`
          : '善语结善缘，恶言伤人心…';

      return LimNode(
        {
          style: (): TaffyStyle => {
            const wide = isWide();
            const safeBottom = wide ? 0 : (layout?.safeBottom() ?? 0);
            const padX = wide ? 24 : SPACING.lg;
            return {
              display: t.Display.Flex,
              flexDirection: t.FlexDirection.Column,
              size: {
                width: wide ? t.Dimension.length(dialogWidth()) : t.Dimension.percent(1),
                height: t.Dimension.auto(),
              },
              padding: {
                top: t.LengthPercentage.length(wide ? 18 : SPACING.md),
                right: t.LengthPercentage.length(padX),
                bottom: t.LengthPercentage.length(wide ? 20 : SPACING.md + safeBottom),
                left: t.LengthPercentage.length(padX),
              },
              gap: { height: t.LengthPercentage.length(SPACING.sm) },
            };
          },
          visual: (): VisualSpec => {
            const wide = isWide();
            const radius = wide ? 28 : RADIUS.card;
            return {
              hit: HitMode.SelfOnly,
              shape: { kind: 'SelfRRect', radius },
              underlay: [
                { op: 'shape', paint: { color: color4f(opts.palette().surface), antiAlias: true } },
              ],
            };
          },
          attach: composerA11y.attach,
        },
        // Header + optional reply target quote bar
        Row(
          scope,
          {
            width: '100%',
            align: 'center',
            justify: 'between',
            gap: SPACING.sm,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          Column(
            scope,
            {
              grow: 1,
              shrink: 1,
              minWidth: 0,
              gap: 2,
              visual: fixed({ hit: HitMode.PassThroughSelf }),
            },
            Text(scope, {
              text: fixed(
                opts.target.replyToName ? `回复 @${opts.target.replyToName}` : '发表评论',
              ),
              fontSize: fixed(TYPOGRAPHY.label),
              fontWeight: fixed(600),
              maxLines: fixed(1),
              color: () => color4f(opts.palette().ink),
            }),
            Show({
              when: () => {
                const q = opts.target.quote?.trim() ?? '';
                return q.length > 0 ? q : null;
              },
              children: (qScope, qText) =>
                Text(qScope, {
                  text: qText,
                  fontSize: fixed(TYPOGRAPHY.micro),
                  maxLines: fixed(1),
                  color: () => color4f(opts.palette().muted),
                }),
            }),
          ),
          IconActionButton(scope, {
            icon: fixed('close'),
            size: fixed(HIT_TARGET_MIN),
            visualSize: fixed(34),
            iconSize: fixed(18),
            label: fixed('关闭评论编辑'),
            palette: opts.palette,
            reduced: opts.reduced,
            interactions: opts.interactions,
            onClick: close,
          }),
        ),
        // Multiline native IME TextInput with suppressSoftKeyboard bridge.
        // Keep host editor focused & mounted while `isSending()` is true (do NOT pass `disabled: isSending`)
        // so Android receives `{ sending: true, richEmotes: true }` in-place while edits are intercepted.
        TextInput(scope, {
          value: draftText,
          focused: inputFocused,
          multiline: true,
          richEmotes: fixed(true),
          sending: isSending,
          suppressSoftKeyboard: () => gridOpen(),
          onSoftKeyboardRequest: () => {
            gridOpen(false);
          },
          placeholder: fixed(placeholderText),
          height: fixed(96),
          radius: 12,
          variant: 'filled',
          palette: opts.palette,
          reduced: opts.reduced,
          interactions: opts.interactions,
          onController: (handle) => {
            inputHandle = handle;
          },
          onChange: handleTextChange,
          onFocus: () => {
            inputFocused(true);
          },
          onBlur: () => {
            if (!untrack(gridOpen) && !untrack(isSending)) {
              inputFocused(false);
            }
          },
        }),
        // Inline validation / send error tip
        Show({
          when: () => (errorTip().length > 0 ? errorTip() : null),
          children: (errScope, errText) =>
            Text(errScope, {
              text: errText,
              fontSize: fixed(TYPOGRAPHY.micro),
              maxLines: fixed(2),
              color: () => color4f(opts.palette().danger),
            }),
        }),
        // Toolbar: emote toggle, atomic backspace, character counter, send button
        Row(
          scope,
          {
            width: '100%',
            align: 'center',
            justify: 'between',
            gap: SPACING.sm,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          Row(
            scope,
            {
              align: 'center',
              gap: 4,
              visual: fixed({ hit: HitMode.PassThroughSelf }),
            },
            IconActionButton(scope, {
              icon: () => (gridOpen() ? 'keyboard' : 'smile'),
              size: fixed(HIT_TARGET_MIN),
              visualSize: fixed(36),
              iconSize: fixed(20),
              active: gridOpen,
              label: () => (gridOpen() ? '切换键盘' : '选择表情'),
              palette: opts.palette,
              reduced: opts.reduced,
              interactions: opts.interactions,
              onClick: toggleGrid,
            }),
            IconActionButton(scope, {
              icon: fixed('delete'),
              size: fixed(HIT_TARGET_MIN),
              visualSize: fixed(36),
              iconSize: fixed(18),
              disabled: () => isSending() || draftText().length === 0,
              label: fixed('删除字符或表情'),
              palette: opts.palette,
              reduced: opts.reduced,
              interactions: opts.interactions,
              onClick: eraseBackward,
            }),
          ),
          Row(
            scope,
            {
              align: 'center',
              gap: SPACING.md,
              visual: fixed({ hit: HitMode.PassThroughSelf }),
            },
            Text(scope, {
              text: () => `${charCount()} / ${UI_INTENT_LIMITS.commentText}`,
              fontSize: fixed(TYPOGRAPHY.micro),
              maxLines: fixed(1),
              color: () => color4f(isOverLimit() ? opts.palette().danger : opts.palette().tertiary),
            }),
            Button(scope, {
              variant: 'primary',
              label: () => (isSending() ? '发送中…' : '发送'),
              minHitHeight: HIT_TARGET_MIN,
              disabled: () => !canSend(),
              palette: opts.palette,
              reduced: opts.reduced,
              interactions: opts.interactions,
              onClick: handleSend,
            }),
          ),
        ),
        // Emote picker panel (14dp slide-up fade-in over 160ms; replaces soft keyboard without losing focus/caret)
        Show({
          when: emotePanelMotion.mounted,
          children: (gridScope) =>
            LimNode(
              {
                style: fixed<TaffyStyle>({
                  display: t.Display.Flex,
                  flexDirection: t.FlexDirection.Column,
                  gap: { height: t.LengthPercentage.length(SPACING.sm) },
                  size: { width: t.Dimension.percent(1), height: t.Dimension.auto() },
                }),
                visual: fixed<VisualSpec>({
                  hit: HitMode.PassThroughSelf,
                  transform: emotePanelMotion.transformSlot,
                  layer: { opacity: emotePanelMotion.opacitySlot },
                }),
              },
              Divider(gridScope, { palette: opts.palette }),
              Show({
                when: () => emoteCatalog()?.loading === true && emotePackages().length === 0,
                fallback: (_bodyScope) =>
                  Show({
                    when: () => emoteCatalog()?.error === true && emotePackages().length === 0,
                    fallback: (pickerScope) => {
                      const switchDurationSecs = DURATION.standard / 1000;
                      const gridSwitchAlphaSlot = createSlot(pickerScope, SlotKind.Scalar, 1);
                      const gridSwitchMatrixSlot = createSlot(
                        pickerScope,
                        SlotKind.Matrix,
                        skia().Matrix.identity(),
                      );
                      const gridSwitchAlphaTween = createScalarTweenController(
                        pickerScope,
                        gridSwitchAlphaSlot.handle,
                        { initial: 1, durationSecs: switchDurationSecs, curve: 'ease' },
                      );
                      const gridSwitchMatrixTween = createMatrixTweenController(
                        pickerScope,
                        gridSwitchMatrixSlot.handle,
                        {
                          pivot: [0, 0],
                          initial: [1, 1, 0, 0],
                          durationSecs: switchDurationSecs,
                          curve: 'ease',
                        },
                      );
                      const gridSwitchActive = signal(false);

                      pickerScope.onCleanup(() => {
                        gridScrollCtrl = null;
                        packStripScrollCtrl = null;
                      });

                      watch(pickerScope, selectedPackIdx, (nextIdx, prevIdx) => {
                        if (prevIdx === undefined || nextIdx === prevIdx) return;
                        gridScrollCtrl?.scrollTo([0, 0]);
                        if (untrack(opts.reduced)) {
                          gridSwitchActive(false);
                          gridSwitchMatrixTween.snap([1, 1, 0, 0]);
                          gridSwitchAlphaTween.snap(1);
                          return;
                        }
                        const fromX = nextIdx > prevIdx ? 6 : -6;
                        gridSwitchActive(true);
                        gridSwitchMatrixTween.start([1, 1, 0, 0], {
                          from: [1, 1, fromX, 0],
                          durationSecs: switchDurationSecs,
                          curve: 'ease',
                        });
                        gridSwitchAlphaTween.start(
                          1,
                          {
                            from: 0,
                            durationSecs: switchDurationSecs,
                            curve: 'ease',
                          },
                          () => {
                            gridSwitchActive(false);
                          },
                        );
                      });

                      return Column(
                        pickerScope,
                        {
                          width: '100%',
                          gap: SPACING.xs,
                          visual: fixed({ hit: HitMode.PassThroughSelf }),
                        },
                        ScrollView(
                          pickerScope,
                          {
                            axes: 'vertical',
                            height: emoteGridHeight,
                            onScrollController: (ctrl) => {
                              gridScrollCtrl = ctrl;
                            },
                          },
                          LimNode(
                            {
                              style: fixed<TaffyStyle>({
                                display: t.Display.Flex,
                                flexDirection: t.FlexDirection.Column,
                                gap: { height: t.LengthPercentage.length(SPACING.sm) },
                                padding: {
                                  top: t.LengthPercentage.length(4),
                                  bottom: t.LengthPercentage.length(8),
                                },
                                size: { width: t.Dimension.percent(1), height: t.Dimension.auto() },
                              }),
                              visual: () => ({
                                hit: HitMode.PassThroughSelf,
                                transform: gridSwitchMatrixSlot.handle,
                                ...(gridSwitchActive()
                                  ? { layer: { opacity: gridSwitchAlphaSlot.handle } }
                                  : {}),
                              }),
                            },
                            // Recent emotes section on default package
                            Show({
                              when: () => selectedPackIdx() === 0 && recentEmotes().length > 0,
                              children: (recentScope) =>
                                Column(
                                  recentScope,
                                  {
                                    width: '100%',
                                    gap: 4,
                                    visual: fixed({ hit: HitMode.PassThroughSelf }),
                                  },
                                  Text(recentScope, {
                                    text: fixed('最近使用'),
                                    fontSize: fixed(TYPOGRAPHY.micro),
                                    color: () => color4f(opts.palette().muted),
                                  }),
                                  Row(
                                    recentScope,
                                    {
                                      width: '100%',
                                      wrap: true,
                                      gap: 4,
                                      visual: fixed({ hit: HitMode.PassThroughSelf }),
                                    },
                                    For({
                                      each: recentEmotes,
                                      key: (item) => `recent:${item.text}`,
                                      children: (cellScope, item) =>
                                        EmoteCell(cellScope, {
                                          emote: item,
                                          disabled: isSending,
                                          palette: opts.palette,
                                          reduced: opts.reduced,
                                          interactions: opts.interactions,
                                          onPick: insertEmote,
                                        }),
                                    }),
                                  ),
                                ),
                            }),
                            // Active emote package grid
                            Show({
                              when: activePackage,
                              children: (packScope, packAcc) =>
                                Column(
                                  packScope,
                                  {
                                    width: '100%',
                                    gap: 4,
                                    visual: fixed({ hit: HitMode.PassThroughSelf }),
                                  },
                                  Text(packScope, {
                                    text: () => packAcc().name || '表情',
                                    fontSize: fixed(TYPOGRAPHY.micro),
                                    color: () => color4f(opts.palette().muted),
                                  }),
                                  Row(
                                    packScope,
                                    {
                                      width: '100%',
                                      wrap: true,
                                      gap: 4,
                                      visual: fixed({ hit: HitMode.PassThroughSelf }),
                                    },
                                    For({
                                      each: () => packAcc().emotes,
                                      key: (item) => `${packAcc().name}:${item.text}`,
                                      children: (cellScope, item) =>
                                        EmoteCell(cellScope, {
                                          emote: item,
                                          disabled: isSending,
                                          palette: opts.palette,
                                          reduced: opts.reduced,
                                          interactions: opts.interactions,
                                          onPick: insertEmote,
                                        }),
                                    }),
                                  ),
                                ),
                            }),
                          ),
                        ),
                        // Horizontal emote package selector strip
                        Show({
                          when: () => emotePackages().length > 0,
                          children: (stripScope) =>
                            Column(
                              stripScope,
                              {
                                width: '100%',
                                gap: 4,
                                visual: fixed({ hit: HitMode.PassThroughSelf }),
                              },
                              Divider(stripScope, { palette: opts.palette }),
                              ScrollView(
                                stripScope,
                                {
                                  axes: 'horizontal',
                                  height: fixed(HIT_TARGET_MIN),
                                  onScrollController: (ctrl) => {
                                    packStripScrollCtrl = ctrl;
                                  },
                                },
                                Row(
                                  stripScope,
                                  {
                                    align: 'center',
                                    gap: 4,
                                    visual: fixed({ hit: HitMode.PassThroughSelf }),
                                  },
                                  For({
                                    each: () =>
                                      emotePackages().map((pkg, idx) => ({
                                        key: `${idx}:${pkg.name}`,
                                        pkg,
                                        idx,
                                      })),
                                    key: (entry) => entry.key,
                                    children: (tabScope, entry) => {
                                      const isSelected = computed(
                                        () => selectedPackIdx() === entry().idx,
                                      );
                                      const tabInteractive = useInteractive(
                                        tabScope,
                                        opts.interactions,
                                        {
                                          onClick: () => selectedPackIdx(entry().idx),
                                          trackPress: true,
                                          trackHover: true,
                                          pressInScroll: true,
                                          a11y: () => ({
                                            role: A11yRole.Tab,
                                            label: entry().pkg.name || `表情包 ${entry().idx + 1}`,
                                            selected: isSelected(),
                                          }),
                                        },
                                      );
                                      return LimNode(
                                        {
                                          style: fixed<TaffyStyle>({
                                            display: t.Display.Flex,
                                            alignItems: t.AlignItems.Center,
                                            justifyContent: t.JustifyContent.Center,
                                            flexShrink: 0,
                                            minSize: {
                                              width: t.Dimension.length(HIT_TARGET_MIN),
                                              height: t.Dimension.length(HIT_TARGET_MIN),
                                            },
                                            padding: {
                                              left: t.LengthPercentage.length(10),
                                              right: t.LengthPercentage.length(10),
                                            },
                                          }),
                                          visual: (): VisualSpec => {
                                            const p = opts.palette();
                                            const selected = isSelected();
                                            return {
                                              shape: { kind: 'SelfRRect', radius: 10 },
                                              hit: HitMode.Auto,
                                              ...(selected
                                                ? {
                                                    underlay: [
                                                      {
                                                        op: 'shape',
                                                        paint: {
                                                          color: color4f(p.soft),
                                                          antiAlias: true,
                                                        },
                                                      },
                                                    ],
                                                  }
                                                : {}),
                                              ...(tabInteractive.pressed()
                                                ? { layer: { opacity: 0.72 } }
                                                : {}),
                                            };
                                          },
                                          attach: tabInteractive.attach,
                                        },
                                        Show({
                                          when: () => entry().pkg.iconAsset.length > 0,
                                          fallback: (lblScope) =>
                                            Text(lblScope, {
                                              text: () => entry().pkg.name || '表情',
                                              fontSize: fixed(TYPOGRAPHY.micro),
                                              maxLines: fixed(1),
                                              color: () =>
                                                color4f(
                                                  isSelected()
                                                    ? opts.palette().ink
                                                    : opts.palette().muted,
                                                ),
                                            }),
                                          children: (icoScope) =>
                                            Image(icoScope, {
                                              assetKey: () => entry().pkg.iconAsset,
                                              role: fixed('emote'),
                                              width: fixed(24),
                                              height: fixed(24),
                                              fit: fixed('contain'),
                                            }),
                                        }),
                                      );
                                    },
                                  }),
                                ),
                              ),
                            ),
                        }),
                      );
                    },
                    children: (errScope) =>
                      Column(
                        errScope,
                        {
                          width: '100%',
                          height: 168,
                          align: 'center',
                          justify: 'center',
                          gap: SPACING.sm,
                        },
                        Text(errScope, {
                          text: fixed('表情加载失败'),
                          fontSize: fixed(TYPOGRAPHY.caption),
                          color: () => color4f(opts.palette().muted),
                        }),
                        Button(errScope, {
                          variant: 'secondary',
                          label: fixed('重试'),
                          minHitHeight: HIT_TARGET_MIN,
                          palette: opts.palette,
                          reduced: opts.reduced,
                          interactions: opts.interactions,
                          onClick: () => opts.store.loadEmotes(),
                        }),
                      ),
                  }),
                children: (loadScope) =>
                  Row(
                    loadScope,
                    {
                      width: '100%',
                      height: 168,
                      align: 'center',
                      justify: 'center',
                      gap: SPACING.sm,
                    },
                    Spinner(loadScope, {
                      size: fixed(20),
                      palette: opts.palette,
                      reduced: opts.reduced,
                    }),
                    Text(loadScope, {
                      text: fixed('正在加载表情…'),
                      fontSize: fixed(TYPOGRAPHY.caption),
                      color: () => color4f(opts.palette().muted),
                    }),
                  ),
              }),
            ),
        }),
      );
    },
  });
}
