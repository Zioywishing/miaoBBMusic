/**
 * Application-scoped domain store for following `Groups` management
 * (tag list, group member list, and user tag assignment draft state).
 *
 * Enforces Bilibili's tag selection invariants:
 * - Signed tag IDs (`-10` special follow, `0` default exclusive group, `> 0` custom).
 * - Default group (`"0"`) is mutually exclusive with every non-default group.
 * - Draft selections belong strictly to the addressed `targetMid` and reset
 *   automatically when switching targets or receiving updated server tag state.
 */

import { batch, computed, signal, untrack, type Accessor } from '@lim/signals-runtime';
import type { FollowGroupItem, GroupsMode, GroupsProjection } from '../../contracts/groups';
import {
  normalizeLoadFailure,
  sameLoadFailure,
  type LoadFailure,
  type LoadFailurePhase,
} from '../../contracts/loadFailure';
import type { LoadIssue, PageFrame } from '../../contracts/page';
import type { SpaceRelationUser } from '../../contracts/space';
import { countUnicodeChars, UI_INTENT_LIMITS, type UiIntent } from '../../native/uiIntents';
import { sameStringList, sanitizeCount, sanitizeNonNegative } from '../../utils/collections';
import type { TsOverlayStore } from '../overlay';

const EMPTY_STRINGS: readonly string[] = Object.freeze([]);
const DEFAULT_ONLY_TAG_IDS: readonly string[] = Object.freeze(['0']);
const EMPTY_TAGS: readonly FollowGroupItem[] = Object.freeze([]);
const EMPTY_MEMBERS: readonly SpaceRelationUser[] = Object.freeze([]);
const EMPTY_ISSUES: readonly LoadIssue[] = Object.freeze([]);

interface RuntimeFrameHints {
  readonly coarse?: boolean | undefined;
  readonly initialScrollY?: number | undefined;
  readonly scrollResetToken?: number | undefined;
}

function readFrameHints(frame: PageFrame | undefined): RuntimeFrameHints {
  if (frame === undefined || typeof frame !== 'object' || frame === null) {
    return {};
  }
  const raw = frame as unknown as Record<string, unknown>;
  return {
    coarse: typeof raw['coarse'] === 'boolean' ? raw['coarse'] : undefined,
    initialScrollY:
      typeof raw['initialScrollY'] === 'number'
        ? sanitizeNonNegative(raw['initialScrollY'])
        : undefined,
    scrollResetToken:
      typeof raw['scrollResetToken'] === 'number'
        ? sanitizeCount(raw['scrollResetToken'])
        : undefined,
  };
}

function parseSignedTagId(raw: string): number | null {
  const trimmed = raw.trim();
  if (!/^-?\d+$/.test(trimmed)) return null;
  const parsed = Number(trimmed);
  if (!Number.isSafeInteger(parsed)) return null;
  return parsed;
}

function isPositiveMid(raw: string): boolean {
  const trimmed = raw.trim();
  if (trimmed.length === 0 || trimmed === '0') return false;
  for (let i = 0; i < trimmed.length; i++) {
    const code = trimmed.charCodeAt(i);
    if (code < 48 || code > 57) return false;
  }
  return true;
}

function compareSignedTagStrings(a: string, b: string): number {
  const aNeg = a.startsWith('-');
  const bNeg = b.startsWith('-');
  if (aNeg !== bNeg) return aNeg ? -1 : 1;
  const sign = aNeg ? -1 : 1;
  if (a.length !== b.length) return sign * (a.length - b.length);
  return sign * (a < b ? -1 : a > b ? 1 : 0);
}

/** Deduplicates and sorts non-default signed tag IDs (`!= "0"`), mirroring `catalog.ts::groupIds`. */
export function normalizeNonDefaultTagIds(ids: readonly string[]): readonly string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (let i = 0; i < ids.length; i++) {
    const trimmed = ids[i]!.trim();
    if (trimmed.length === 0 || trimmed === '0' || !/^-?\d+$/.test(trimmed)) continue;
    if (!seen.has(trimmed)) {
      seen.add(trimmed);
      out.push(trimmed);
    }
  }
  out.sort(compareSignedTagStrings);
  return out;
}

export function validateGroupTagName(raw: string): string | null {
  const trimmed = raw.trim();
  if (trimmed.length === 0) {
    return '请输入分组名称';
  }
  if (countUnicodeChars(trimmed) > UI_INTENT_LIMITS.tagName) {
    return `分组名称不能超过 ${UI_INTENT_LIMITS.tagName} 个字符`;
  }
  return null;
}

export interface GroupsStoreDeps {
  readonly emitIntent: (intent: UiIntent) => void;
  readonly overlay: TsOverlayStore;
}

export interface GroupsStore {
  readonly data: Accessor<GroupsProjection | null>;
  readonly loadFailure: Accessor<LoadFailure | null>;
  readonly selectedTagIds: Accessor<readonly string[]>;
  readonly dirty: Accessor<boolean>;
  readonly authenticated: Accessor<boolean>;
  readonly mode: Accessor<GroupsMode>;
  readonly targetMid: Accessor<string>;
  readonly targetName: Accessor<string>;
  readonly matchingGroup: Accessor<boolean>;
  readonly tagId: Accessor<string>;
  readonly groupName: Accessor<string>;
  readonly total: Accessor<number>;
  readonly tags: Accessor<readonly FollowGroupItem[]>;
  readonly storedTagIds: Accessor<readonly string[]>;
  readonly members: Accessor<readonly SpaceRelationUser[]>;
  readonly loading: Accessor<boolean>;
  readonly pending: Accessor<boolean>;
  readonly appending: Accessor<boolean>;
  readonly hasMore: Accessor<boolean>;
  readonly issues: Accessor<readonly LoadIssue[]>;
  readonly coarse: Accessor<boolean>;
  readonly initialScrollY: Accessor<number>;
  readonly scrollResetToken: Accessor<number>;
  sync(next: GroupsProjection | null | undefined, loadFailure?: LoadFailure | null): void;
  openGroup(tagId: string): void;
  openUser(mid: string): void;
  openAssign(mid: string): void;
  promptCreateGroup(): void;
  promptRenameGroup(tagId: string, currentName: string): void;
  confirmDeleteGroup(tagId: string, name: string): void;
  toggleAssignTag(tagId: string): void;
  resetAssignDraft(): void;
  submitAssignTags(): void;
  loadMore(): void;
  refresh(): void;
  retry(phase?: LoadFailurePhase): void;
  goLogin(): void;
  back(): void;
  reset(): void;
}

export function createGroupsStore(deps: GroupsStoreDeps): GroupsStore {
  const dataSig = signal<GroupsProjection | null>(null);
  const loadFailureSig = signal<LoadFailure | null>(null);
  const draftNonDefaultSig = signal<readonly string[] | null>(null);
  let loadMoreInFlight = false;

  const data: Accessor<GroupsProjection | null> = () => dataSig();
  const loadFailure: Accessor<LoadFailure | null> = () => loadFailureSig();

  const authenticated = computed<boolean>(() => dataSig()?.authenticated === true);
  const mode = computed<GroupsMode>(() => {
    const raw = dataSig()?.mode;
    return raw === 'assignment' || raw === 'members' ? raw : 'list';
  });
  const targetMid = computed<string>(() => dataSig()?.targetMid ?? '');
  const targetName = computed<string>(() => dataSig()?.targetName ?? '');
  const matchingGroup = computed<boolean>(() => dataSig()?.matchingGroup === true);
  const tagId = computed<string>(() => dataSig()?.tagId ?? '');
  const groupName = computed<string>(() => dataSig()?.groupName ?? '');
  const total = computed<number>(() => sanitizeCount(dataSig()?.total));
  const tags = computed<readonly FollowGroupItem[]>(() => dataSig()?.tags ?? EMPTY_TAGS);
  const storedTagIds = computed<readonly string[]>(() => dataSig()?.storedTagIds ?? EMPTY_STRINGS);
  const members = computed<readonly SpaceRelationUser[]>(() => dataSig()?.members ?? EMPTY_MEMBERS);
  const loading = computed<boolean>(() => dataSig()?.loading === true);
  const pending = computed<boolean>(() => dataSig()?.pending === true);
  const appending = computed<boolean>(() => dataSig()?.appending === true);
  const hasMore = computed<boolean>(() => dataSig()?.hasMore === true);
  const issues = computed<readonly LoadIssue[]>(() => dataSig()?.issues ?? EMPTY_ISSUES);

  const coarse = computed<boolean>(() => readFrameHints(dataSig()?.frame).coarse === true);
  const initialScrollY = computed<number>(
    () => readFrameHints(dataSig()?.frame).initialScrollY ?? 0,
  );
  const scrollResetToken = computed<number>(
    () => readFrameHints(dataSig()?.frame).scrollResetToken ?? 0,
  );

  const normalizedStored = computed<readonly string[]>(() =>
    normalizeNonDefaultTagIds(storedTagIds()),
  );

  const effectiveNonDefault = computed<readonly string[]>(
    () => draftNonDefaultSig() ?? normalizedStored(),
  );

  const selectedTagIds = computed<readonly string[]>(() => {
    if (dataSig() === null) return EMPTY_STRINGS;
    const current = effectiveNonDefault();
    return current.length > 0 ? current : DEFAULT_ONLY_TAG_IDS;
  });

  const dirty = computed<boolean>(() => {
    const cur = dataSig();
    if (cur === null || cur.mode !== 'assignment' || !cur.matchingGroup) {
      return false;
    }
    const draft = draftNonDefaultSig();
    if (draft === null) return false;
    return !sameStringList(draft, normalizedStored());
  });

  function sync(next: GroupsProjection | null | undefined, nextFailure?: LoadFailure | null): void {
    const prev = untrack(dataSig);
    const normalizedNext = next ?? null;
    const normalizedFailure = normalizeLoadFailure(nextFailure);
    loadMoreInFlight = false;

    let shouldResetDraft = false;
    if (
      normalizedNext === null ||
      normalizedNext.mode !== 'assignment' ||
      !normalizedNext.matchingGroup
    ) {
      shouldResetDraft = true;
    } else if (prev !== null) {
      const prevTagsKey = prev.tags.map((t) => t.tagId).join(',');
      const nextTagsKey = normalizedNext.tags.map((t) => t.tagId).join(',');
      const prevStoredKey = normalizeNonDefaultTagIds(prev.storedTagIds).join(',');
      const nextStoredKey = normalizeNonDefaultTagIds(normalizedNext.storedTagIds).join(',');
      if (
        prev.targetMid !== normalizedNext.targetMid ||
        prevTagsKey !== nextTagsKey ||
        prevStoredKey !== nextStoredKey
      ) {
        shouldResetDraft = true;
      }
    }

    batch(() => {
      if (untrack(dataSig) !== normalizedNext) {
        dataSig(normalizedNext);
      }
      if (shouldResetDraft && untrack(draftNonDefaultSig) !== null) {
        draftNonDefaultSig(null);
      }
      if (!sameLoadFailure(untrack(loadFailureSig), normalizedFailure)) {
        loadFailureSig(normalizedFailure);
      }
    });
  }

  function openGroup(rawTagId: string): void {
    const parsed = parseSignedTagId(rawTagId);
    if (parsed === null) return;
    deps.emitIntent({ kind: 'groupsAction', op: 'openGroup', tagId: String(parsed) });
  }

  function openUser(mid: string): void {
    const trimmed = mid.trim();
    if (!isPositiveMid(trimmed)) return;
    deps.emitIntent({ kind: 'groupsAction', op: 'openUser', mid: trimmed });
  }

  function openAssign(mid: string): void {
    const trimmed = mid.trim();
    if (!isPositiveMid(trimmed)) return;
    deps.emitIntent({ kind: 'groupsAction', op: 'openAssign', mid: trimmed });
  }

  function promptCreateGroup(): void {
    deps.overlay.openInput({
      title: '新建分组',
      label: '分组名称（1 至 16 个字）',
      placeholder: '输入分组名称',
      initialValue: '',
      confirmLabel: '创建',
      cancelLabel: '取消',
      maxLength: UI_INTENT_LIMITS.tagName,
      validate: validateGroupTagName,
      onSubmit: (value) => {
        const trimmed = value.trim();
        if (validateGroupTagName(trimmed) === null) {
          deps.emitIntent({ kind: 'groupsAction', op: 'createGroup', name: trimmed });
        }
      },
    });
  }

  function promptRenameGroup(rawTagId: string, currentName: string): void {
    const parsed = parseSignedTagId(rawTagId);
    if (parsed === null || parsed <= 0) return;
    const normalizedId = String(parsed);
    deps.overlay.openInput({
      title: '重命名分组',
      label: '分组名称（1 至 16 个字）',
      placeholder: '输入新的分组名称',
      initialValue: currentName,
      confirmLabel: '保存',
      cancelLabel: '取消',
      maxLength: UI_INTENT_LIMITS.tagName,
      validate: validateGroupTagName,
      onSubmit: (value) => {
        const trimmed = value.trim();
        if (validateGroupTagName(trimmed) === null) {
          deps.emitIntent({
            kind: 'groupsAction',
            op: 'renameGroup',
            tagId: normalizedId,
            name: trimmed,
          });
        }
      },
    });
  }

  function confirmDeleteGroup(rawTagId: string, name: string): void {
    const parsed = parseSignedTagId(rawTagId);
    if (parsed === null || parsed <= 0) return;
    const normalizedId = String(parsed);
    const label = name.trim() || normalizedId;
    deps.overlay.openConfirm({
      title: '删除分组',
      message: `删除分组「${label}」？组内的 UP 主仍会保留关注。`,
      confirmLabel: '删除',
      cancelLabel: '取消',
      danger: true,
      onConfirm: () => {
        deps.emitIntent({ kind: 'groupsAction', op: 'deleteGroup', tagId: normalizedId });
      },
    });
  }

  function toggleAssignTag(rawTagId: string): void {
    const cur = untrack(dataSig);
    if (cur === null || cur.mode !== 'assignment' || !cur.matchingGroup) {
      return;
    }
    const parsed = parseSignedTagId(rawTagId);
    if (parsed === null) return;
    const id = String(parsed);
    if (!cur.tags.some((tag) => tag.tagId === id)) {
      return;
    }

    const active = untrack(effectiveNonDefault);
    if (id === '0') {
      draftNonDefaultSig(EMPTY_STRINGS);
      return;
    }
    if (active.includes(id)) {
      draftNonDefaultSig(active.filter((item) => item !== id));
    } else {
      draftNonDefaultSig(normalizeNonDefaultTagIds([...active, id]));
    }
  }

  function resetAssignDraft(): void {
    draftNonDefaultSig(null);
  }

  function submitAssignTags(): void {
    const cur = untrack(dataSig);
    if (cur === null || cur.mode !== 'assignment' || !cur.matchingGroup) {
      return;
    }
    if (!untrack(dirty)) {
      return;
    }
    const fid = cur.targetMid.trim();
    if (!isPositiveMid(fid)) {
      return;
    }
    const active = untrack(effectiveNonDefault);
    const nextTagIds = active.length > 0 ? active : DEFAULT_ONLY_TAG_IDS;
    deps.emitIntent({
      kind: 'groupsAction',
      op: 'setUserTags',
      fid,
      tagIds: nextTagIds,
    });
  }

  function loadMore(): void {
    const cur = untrack(dataSig);
    if (cur !== null) {
      if (!cur.hasMore || cur.loading || cur.appending || loadMoreInFlight) {
        return;
      }
      if (untrack(loadFailureSig)?.phase === 'append') {
        return;
      }
    }
    loadMoreInFlight = true;
    deps.emitIntent({ kind: 'groupsAction', op: 'loadMore' });
  }

  function refresh(): void {
    loadMoreInFlight = false;
    deps.emitIntent({ kind: 'groupsAction', op: 'refresh' });
  }

  function retry(phase?: LoadFailurePhase): void {
    loadMoreInFlight = false;
    deps.emitIntent({
      kind: 'retry',
      ...(phase !== undefined ? { phase } : {}),
    });
  }

  function goLogin(): void {
    deps.emitIntent({ kind: 'groupsAction', op: 'goLogin' });
  }

  function back(): void {
    deps.emitIntent({ kind: 'groupsAction', op: 'back' });
  }

  function reset(): void {
    loadMoreInFlight = false;
    batch(() => {
      dataSig(null);
      loadFailureSig(null);
      draftNonDefaultSig(null);
    });
  }

  return {
    data,
    loadFailure,
    selectedTagIds,
    dirty,
    authenticated,
    mode,
    targetMid,
    targetName,
    matchingGroup,
    tagId,
    groupName,
    total,
    tags,
    storedTagIds,
    members,
    loading,
    pending,
    appending,
    hasMore,
    issues,
    coarse,
    initialScrollY,
    scrollResetToken,
    sync,
    openGroup,
    openUser,
    openAssign,
    promptCreateGroup,
    promptRenameGroup,
    confirmDeleteGroup,
    toggleAssignTag,
    resetAssignDraft,
    submitAssignTags,
    loadMore,
    refresh,
    retry,
    goLogin,
    back,
    reset,
  };
}
