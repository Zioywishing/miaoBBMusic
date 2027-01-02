/**
 * Pure read-only contracts for Live directory & Live room real-time chat domain.
 * Replaces temporary `src/live_ui.rs` legacy projection and drawing.
 */

import type { LoadFailure } from './loadFailure';
import type { PageFrame } from './page';
import type { PlayerStageProjection } from './player';

export type LiveDirectoryTab = 'popular' | 'followed';
export type LiveChatConnectionStatus =
  | 'idle'
  | 'connecting'
  | 'connected'
  | 'disconnected'
  | 'error';

export interface LiveAreaOption {
  readonly id: string;
  readonly name: string;
}

export interface LiveParentAreaOption {
  readonly id: string;
  readonly name: string;
  readonly children: readonly LiveAreaOption[];
}

export interface LiveRoomCardItem {
  readonly roomId: string;
  readonly title: string;
  readonly uname: string;
  readonly uid: string;
  readonly coverAsset: string;
  readonly faceAsset: string;
  readonly areaName: string;
  readonly cateName: string;
  readonly parentAreaName: string;
  readonly online: number;
  readonly liveStatus: number;
  readonly isLive: boolean;
}

export interface LiveDirectoryProjection {
  readonly tab: LiveDirectoryTab;
  readonly authenticated: boolean;
  readonly loading: boolean;
  readonly appending: boolean;
  readonly hasMore: boolean;
  readonly selectedParentId: string;
  readonly selectedAreaId: string;
  readonly parentAreas: readonly LiveParentAreaOption[];
  readonly rooms: readonly LiveRoomCardItem[];
}

export interface LiveChatMessageItem {
  readonly id: string;
  readonly kind: 'danmaku' | 'superchat';
  readonly uid: string;
  readonly uname: string;
  readonly text: string;
  readonly color: string;
  readonly price: number;
  readonly isSelf: boolean;
  readonly timestampMs: number;
}

export interface LiveRoomDetailProjection {
  readonly roomId: string;
  readonly shortId: string;
  readonly uid: string;
  readonly uname: string;
  readonly faceAsset: string;
  readonly title: string;
  readonly description: string;
  readonly areaName: string;
  readonly cateName: string;
  readonly parentAreaName: string;
  readonly online: number;
  readonly liveStatus: number;
  readonly isLive: boolean;
  readonly coverAsset: string;
  readonly isFollowed: boolean;
  readonly followPending: boolean;
  readonly authenticated: boolean;
  readonly chatStatus: LiveChatConnectionStatus;
  readonly sending: boolean;
  readonly messages: readonly LiveChatMessageItem[];
}

export interface LiveProjection {
  readonly frame: PageFrame;
  readonly mode: 'directory' | 'room';
  readonly loading: boolean;
  readonly pending: boolean;
  readonly coarse: boolean;
  readonly fullscreen: boolean;
  readonly loadFailure: LoadFailure | null;
  readonly directory: LiveDirectoryProjection | null;
  readonly room: LiveRoomDetailProjection | null;
  readonly stage: PlayerStageProjection | null;
  readonly initialScrollY: number;
  readonly scrollResetToken: number;
}
