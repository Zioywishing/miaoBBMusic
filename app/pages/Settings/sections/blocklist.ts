import {
  For,
  LimNode,
  Match,
  Show,
  Switch as ControlSwitch,
  computed,
  fixed,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { HitMode, taffy, type DrawOp, type VisualSpec } from '@lim/ui-core';
import { A11yRole, useInteractive } from '@lim/signals-widgets';
import {
  Button,
  Card,
  Column,
  Divider,
  Flex,
  IconActionButton,
  Row,
  Skeleton,
  Switch,
  Text,
  TextInput,
} from '../../../components';
import { BLOCKLIST_LIMIT, BLOCKLIST_PREVIEW_LIMIT } from '../../../stores/settings';
import { HIT_TARGET_MIN, RADIUS, TYPOGRAPHY, color4f } from '../../../theme/tokens';
import {
  UnavailableRetryRow,
  isStackedWidth,
  isTouchMode,
  type SettingsSectionRenderCtx,
} from './shared';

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
    Divider(scope, { palette: ctx.palette, verticalMargin: fixed(8) }),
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

  const capsuleInteractive = useInteractive(scope, ctx.interactions, {
    onClick: () => ctx.store.toggleDraftIsRegex(),
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
  });

  const visual = (): VisualSpec => {
    const p = ctx.palette();
    const underlay: DrawOp[] = [
      { op: 'shape', paint: { color: color4f(p.soft), antiAlias: true } },
      {
        op: 'shape',
        geometry: { kind: 'SelfRRect', radius: 9999, inset: 0.5 },
        paint: {
          style: 'Stroke',
          strokeWidth: 1,
          color: color4f(p.line),
          antiAlias: true,
        },
      },
    ];

    return {
      shape: { kind: 'SelfRRect', radius: 9999 },
      hit: HitMode.Auto,
      underlay,
      ...(capsuleInteractive.pressed() ? { layer: { opacity: 0.85 } } : {}),
    };
  };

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

  const pillVisual = (): VisualSpec => {
    const p = ctx.palette();
    const underlay: DrawOp[] = [
      { op: 'shape', paint: { color: color4f(p.soft), antiAlias: true } },
      {
        op: 'shape',
        geometry: { kind: 'SelfRRect', radius: 9999, inset: 0.5 },
        paint: {
          style: 'Stroke',
          strokeWidth: 1,
          color: color4f(p.line),
          antiAlias: true,
        },
      },
    ];
    return {
      shape: { kind: 'SelfRRect', radius: 9999 },
      hit: HitMode.PassThroughSelf,
      underlay,
    };
  };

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
    IconActionButton(scope, {
      icon: fixed('close'),
      size: fixed(HIT_TARGET_MIN),
      iconSize: fixed(14),
      tone: fixed('ghost'),
      label: () => `移除关键词 ${item().pattern}`,
      disabled: ctx.store.pending,
      palette: ctx.palette,
      reduced: ctx.reduced,
      interactions: ctx.interactions,
      pressInScroll: true,
      onClick: () => ctx.store.removeBlockKeyword(item().id),
    }),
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
            Divider(readyScope, { palette: ctx.palette, verticalMargin: fixed(8) }),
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
