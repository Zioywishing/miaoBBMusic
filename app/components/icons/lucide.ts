// MiaoBili's 24-unit native vector icons compiled to `@lim/ui-core` `NativePictureCmd[]`.
// 1:1 parity with `src/icons.rs` (MiaoBili brand mark + Lucide @lucide/vue 1.41.0, license below).

import type { Color4f, Matrix3, NativePictureCmd, PaintSpec } from '@lim/ui-core';

export const ICON_NAMES = [
  'brand',
  'home',
  'following',
  'ranking',
  'search',
  'live',
  'messages',
  'history',
  'later',
  'favorites',
  'downloads',
  'plugins',
  'sliders',
  'settings',
  'login',
  'down',
  'up',
  'chevron',
  'back',
  'menu',
  'refresh',
  'play',
  'pause',
  'close',
  'fullscreen',
  'exit-fullscreen',
  'expand',
  'volume',
  'muted',
  'forward',
  'rewind',
  'more',
  'check',
  'arrow-right',
  'image',
  'retry',
  'pip',
  'sun',
  'moon',
  'trash',
  'repeat',
  'plus',
  'minus',
  'copy',
  'link',
  'external',
  'film',
  'user-plus',
  'user-check',
  'smile',
  'keyboard',
  'send',
  'edit',
  'clock',
  'sparkles',
  'list-plus',
  'folder',
  'folder-plus',
  'heart',
  'thumb-up',
  'star',
  'share',
  'message-circle',
  'ban',
  'info',
  'captions',
  'gauge',
  'check-circle',
  'alert-circle',
  'chevron-left',
  'lock',
  'unlock',
  'next',
  'prev',
  'queue',
  'queue-next',
  'move',
  'checks',
  'eraser',
  'unfollow',
  'unsubscribe',
  'comment',
  'comment-off',
  'qr-code',
  'cloud',
  'calendar',
  'arrow-up-right',
  'users',
  'file-text',
  'layout-grid',
  'delete',
  'pin',
  'shrink',
  'shuffle',
  'repeat-1',
  'camera',
  'flip-horizontal',
  'headphones',
  'coins',
  'bookmark',
  'layers',
] as const;

export type IconName = (typeof ICON_NAMES)[number];

type IconShapeDef =
  | { readonly kind: 'path'; readonly d: string; readonly fill?: true; readonly flipX?: true }
  | {
      readonly kind: 'circle';
      readonly cx: number;
      readonly cy: number;
      readonly r: number;
      readonly fill?: true;
    }
  | {
      readonly kind: 'rrect';
      readonly x: number;
      readonly y: number;
      readonly w: number;
      readonly h: number;
      readonly rx: number;
      readonly ry: number;
    };

interface IconDef {
  readonly strokeWidth?: number;
  readonly shapes: readonly IconShapeDef[];
}

const VOLUME_BODY_PATH =
  'M11 4.702a.705.705 0 0 0-1.203-.498L6.413 7.587A1.4 1.4 0 0 1 5.416 8H3' +
  'a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.416a1.4 1.4 0 0 1 .997.413l3.383 3.384' +
  'A.705.705 0 0 0 11 19.298Z';

const SEEK_ARROWS_PATH =
  'M12 6a2 2 0 0 1 3.414-1.414l6 6a2 2 0 0 1 0 2.828l-6 6A2 2 0 0 1 12 18Z ' +
  'M2 6a2 2 0 0 1 3.414-1.414l6 6a2 2 0 0 1 0 2.828l-6 6A2 2 0 0 1 2 18Z';

const ICON_DEFS: Readonly<Record<IconName, IconDef>> = {
  brand: {
    strokeWidth: 1.75,
    shapes: [
      { kind: 'path', d: 'M7.5 4.2 9.9 6.6 M16.5 4.2 14.1 6.6' },
      { kind: 'rrect', x: 3.5, y: 6.75, w: 17.0, h: 13.0, rx: 3.75, ry: 3.75 },
      { kind: 'path', d: 'M10.4 10.65 14.85 13.25 10.4 15.85Z', fill: true },
    ],
  },
  home: {
    shapes: [
      {
        kind: 'path',
        d:
          'M3 10a2 2 0 0 1 .709-1.528l7-6a2 2 0 0 1 2.582 0l7 6A2 2 0 0 1 21 10' +
          'v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2Z M9 21v-8a1 1 0 0 1 1-1h4a1 1 0 0 1 1 1v8',
      },
    ],
  },
  following: {
    shapes: [
      {
        kind: 'path',
        d:
          'M16.247 7.761a6 6 0 0 1 0 8.478 M19.075 4.933a10 10 0 0 1 0 14.134' +
          'M4.925 19.067a10 10 0 0 1 0-14.134 M7.753 16.239a6 6 0 0 1 0-8.478',
      },
      { kind: 'circle', cx: 12.0, cy: 12.0, r: 2.0 },
    ],
  },
  ranking: {
    shapes: [
      {
        kind: 'path',
        d:
          'M12 3q1 4 4 6.5t3 5.5a7 7 0 0 1-14 0a5 5 0 0 1 1-3a2.5 2.5 0 0 0 5 0' +
          'c0-2-1.5-3-1.5-5q0-2 2.5-4Z',
      },
    ],
  },
  search: {
    shapes: [
      { kind: 'circle', cx: 11.0, cy: 11.0, r: 8.0 },
      { kind: 'path', d: 'M16.66 16.66 21 21' },
    ],
  },
  live: {
    shapes: [
      { kind: 'path', d: 'M7 2 12 7 17 2' },
      { kind: 'rrect', x: 2.0, y: 7.0, w: 20.0, h: 15.0, rx: 2.0, ry: 2.0 },
    ],
  },
  messages: {
    shapes: [
      {
        kind: 'path',
        d:
          'M10.268 21a2 2 0 0 0 3.464 0 M3.262 15.326A1 1 0 0 0 4 17h16a1 1 0 0 0 .74-1.673' +
          'C19.41 13.956 18 12.499 18 8A6 6 0 0 0 6 8c0 4.499-1.411 5.956-2.738 7.326Z',
      },
    ],
  },
  history: {
    shapes: [
      { kind: 'circle', cx: 12.0, cy: 12.0, r: 10.0 },
      { kind: 'path', d: 'M12 6v6l4 2' },
    ],
  },
  later: {
    shapes: [
      {
        kind: 'path',
        d: 'M12 6v6l3.64 1.82 M16 19h6 M19 16v6 M21.92 13.267a10 10 0 1 0-8.653 8.653',
      },
    ],
  },
  favorites: {
    shapes: [
      {
        kind: 'path',
        d:
          'M17 3a2 2 0 0 1 2 2v15a1 1 0 0 1-1.496.868l-4.512-2.578a2 2 0 0 0-1.984 0' +
          'l-4.512 2.578A1 1 0 0 1 5 20V5a2 2 0 0 1 2-2Z',
      },
    ],
  },
  downloads: {
    shapes: [
      {
        kind: 'path',
        d: 'M12 3v12 M7 10l5 5 5-5 M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4',
      },
    ],
  },
  plugins: {
    shapes: [
      {
        kind: 'path',
        d:
          'M15.39 4.39a1 1 0 0 0 1.68-.474 2.5 2.5 0 1 1 3.014 3.015 1 1 0 0 0-.474 1.68' +
          'l1.683 1.682a2.414 2.414 0 0 1 0 3.414L19.61 15.39a1 1 0 0 1-1.68-.474 ' +
          '2.5 2.5 0 1 0-3.014 3.015 1 1 0 0 1 .474 1.68l-1.683 1.682a2.414 2.414 0 0 1-3.414 0' +
          'L8.61 19.61a1 1 0 0 0-1.68.474 2.5 2.5 0 1 1-3.014-3.015 1 1 0 0 0 .474-1.68' +
          'l-1.683-1.682a2.414 2.414 0 0 1 0-3.414L4.39 8.61a1 1 0 0 1 1.68.474 ' +
          '2.5 2.5 0 1 0 3.014-3.015 1 1 0 0 1-.474-1.68l1.683-1.682a2.414 2.414 0 0 1 3.414 0Z',
      },
    ],
  },
  sliders: {
    shapes: [
      { kind: 'path', d: 'M3 7H7 M13 7H21 M3 17H12 M18 17H21' },
      { kind: 'circle', cx: 10.0, cy: 7.0, r: 2.75 },
      { kind: 'circle', cx: 15.0, cy: 17.0, r: 2.75 },
    ],
  },
  settings: {
    shapes: [
      {
        kind: 'path',
        d:
          'M9.671 4.136a2.34 2.34 0 0 1 4.659 0 2.34 2.34 0 0 0 3.319 1.915 ' +
          '2.34 2.34 0 0 1 2.33 4.033 2.34 2.34 0 0 0 0 3.831 2.34 2.34 0 0 1-2.33 4.033 ' +
          '2.34 2.34 0 0 0-3.319 1.915 2.34 2.34 0 0 1-4.659 0 2.34 2.34 0 0 0-3.32-1.915 ' +
          '2.34 2.34 0 0 1-2.33-4.033 2.34 2.34 0 0 0 0-3.831A2.34 2.34 0 0 1 6.35 6.051' +
          'a2.34 2.34 0 0 0 3.319-1.915Z',
      },
      { kind: 'circle', cx: 12.0, cy: 12.0, r: 3.0 },
    ],
  },
  login: {
    shapes: [
      { kind: 'circle', cx: 12.0, cy: 7.0, r: 4.0 },
      { kind: 'path', d: 'M19 21v-2a4 4 0 0 0-4-4H9a4 4 0 0 0-4 4v2' },
    ],
  },
  down: { shapes: [{ kind: 'path', d: 'M5 9l7 7 7-7' }] },
  up: { shapes: [{ kind: 'path', d: 'M5 15l7-7 7 7' }] },
  chevron: { shapes: [{ kind: 'path', d: 'M9 5l7 7-7 7' }] },
  back: { shapes: [{ kind: 'path', d: 'M12 19 5 12 12 5 M5 12H19' }] },
  menu: { shapes: [{ kind: 'path', d: 'M4 5H20 M4 12H20 M4 19H20' }] },
  refresh: {
    shapes: [
      {
        kind: 'path',
        d:
          'M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8 M21 3v5h-5 ' +
          'M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16 M8 16H3v5',
      },
    ],
  },
  play: {
    shapes: [
      {
        kind: 'path',
        d: 'M5 5a2 2 0 0 1 3.008-1.728l12 7a2 2 0 0 1 0 3.456l-12 7A2 2 0 0 1 5 19Z',
      },
    ],
  },
  pause: {
    shapes: [
      { kind: 'rrect', x: 5.0, y: 3.0, w: 5.0, h: 18.0, rx: 1.0, ry: 1.0 },
      { kind: 'rrect', x: 14.0, y: 3.0, w: 5.0, h: 18.0, rx: 1.0, ry: 1.0 },
    ],
  },
  close: { shapes: [{ kind: 'path', d: 'M6 6 18 18 M18 6 6 18' }] },
  fullscreen: {
    shapes: [
      {
        kind: 'path',
        d:
          'M8 3H5a2 2 0 0 0-2 2v3 M21 8V5a2 2 0 0 0-2-2h-3 ' +
          'M3 16v3a2 2 0 0 0 2 2h3 M16 21h3a2 2 0 0 0 2-2v-3',
      },
    ],
  },
  'exit-fullscreen': {
    shapes: [
      {
        kind: 'path',
        d:
          'M8 3v3a2 2 0 0 1-2 2H3 M21 8h-3a2 2 0 0 1-2-2V3 ' +
          'M3 16h3a2 2 0 0 1 2 2v3 M16 21v-3a2 2 0 0 1 2-2h3',
      },
    ],
  },
  expand: { shapes: [{ kind: 'path', d: 'M15 3h6v6 M21 3l-7 7 M3 21l7-7 M9 21H3v-6' }] },
  volume: {
    shapes: [
      { kind: 'path', d: VOLUME_BODY_PATH },
      { kind: 'path', d: 'M16 9a5 5 0 0 1 0 6 M19.364 18.364a9 9 0 0 0 0-12.728' },
    ],
  },
  muted: {
    shapes: [
      { kind: 'path', d: VOLUME_BODY_PATH },
      { kind: 'path', d: 'M16.5 14.5l5-5 M16.5 9.5l5 5' },
    ],
  },
  forward: { shapes: [{ kind: 'path', d: SEEK_ARROWS_PATH }] },
  rewind: { shapes: [{ kind: 'path', d: SEEK_ARROWS_PATH, flipX: true }] },
  more: {
    shapes: [
      { kind: 'circle', cx: 5.0, cy: 12.0, r: 1.75, fill: true },
      { kind: 'circle', cx: 12.0, cy: 12.0, r: 1.75, fill: true },
      { kind: 'circle', cx: 19.0, cy: 12.0, r: 1.75, fill: true },
    ],
  },
  check: { shapes: [{ kind: 'path', d: 'M20 6 9 17 4 12' }] },
  'arrow-right': { shapes: [{ kind: 'path', d: 'M5 12H19 M12 5 19 12 12 19' }] },
  image: {
    shapes: [
      { kind: 'rrect', x: 3.0, y: 3.0, w: 18.0, h: 18.0, rx: 2.0, ry: 2.0 },
      { kind: 'circle', cx: 9.0, cy: 9.0, r: 2.0 },
      { kind: 'path', d: 'M21 15l-3.086-3.086a2 2 0 0 0-2.828 0L6 21' },
    ],
  },
  retry: {
    shapes: [{ kind: 'path', d: 'M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8 M3 3v5h5' }],
  },
  pip: {
    shapes: [
      { kind: 'path', d: 'M21 9V6a2 2 0 0 0-2-2H4a2 2 0 0 0-2 2v10a2 2 0 0 0 2 2h4' },
      { kind: 'rrect', x: 12.0, y: 13.0, w: 10.0, h: 7.0, rx: 2.0, ry: 2.0 },
    ],
  },
  sun: {
    shapes: [
      { kind: 'circle', cx: 12.0, cy: 12.0, r: 4.0 },
      {
        kind: 'path',
        d:
          'M12 2v2 M12 20v2 M2 12h2 M20 12h2 M4.93 4.93l1.41 1.41 M17.66 17.66l1.41 1.41 ' +
          'M6.34 17.66l-1.41 1.41 M19.07 4.93l-1.41 1.41',
      },
    ],
  },
  moon: {
    shapes: [
      {
        kind: 'path',
        d:
          'M20.985 12.486a9 9 0 1 1-9.473-9.472c.405-.022.617.46.402.803' +
          'a6 6 0 0 0 8.268 8.268c.344-.215.825-.004.803.401Z',
      },
    ],
  },
  trash: {
    shapes: [
      {
        kind: 'path',
        d:
          'M3 6h18 M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6 M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2 ' +
          'M10 11v6 M14 11v6',
      },
    ],
  },
  repeat: {
    shapes: [
      {
        kind: 'path',
        d: 'M17 2l4 4-4 4 M3 11v-1a4 4 0 0 1 4-4h14 M7 22l-4-4 4-4 M21 13v1a4 4 0 0 1-4 4H3',
      },
    ],
  },
  plus: { shapes: [{ kind: 'path', d: 'M5 12h14 M12 5v14' }] },
  minus: { shapes: [{ kind: 'path', d: 'M5 12h14' }] },
  copy: {
    shapes: [
      { kind: 'rrect', x: 8.0, y: 8.0, w: 14.0, h: 14.0, rx: 2.0, ry: 2.0 },
      { kind: 'path', d: 'M4 16a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2' },
    ],
  },
  link: {
    shapes: [{ kind: 'path', d: 'M9 17H7A5 5 0 0 1 7 7h2 M15 7h2a5 5 0 1 1 0 10h-2 M8 12h8' }],
  },
  external: {
    shapes: [
      {
        kind: 'path',
        d: 'M15 3h6v6 M10 14 21 3 M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6',
      },
    ],
  },
  film: {
    shapes: [
      { kind: 'rrect', x: 3.0, y: 3.0, w: 18.0, h: 18.0, rx: 2.0, ry: 2.0 },
      {
        kind: 'path',
        d: 'M7 3v18 M3 7.5h4 M3 12h18 M3 16.5h4 M17 3v18 M17 7.5h4 M17 16.5h4',
      },
    ],
  },
  'user-plus': {
    shapes: [
      { kind: 'circle', cx: 9.0, cy: 7.0, r: 4.0 },
      { kind: 'path', d: 'M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2 M19 8v6 M22 11h-6' },
    ],
  },
  'user-check': {
    shapes: [
      { kind: 'circle', cx: 9.0, cy: 7.0, r: 4.0 },
      { kind: 'path', d: 'M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2 M16 11l2 2 4-4' },
    ],
  },
  smile: {
    shapes: [
      { kind: 'circle', cx: 12.0, cy: 12.0, r: 10.0 },
      { kind: 'path', d: 'M8 14s1.5 2 4 2 4-2 4-2 M9 9h.01 M15 9h.01' },
    ],
  },
  keyboard: {
    shapes: [
      { kind: 'rrect', x: 2.0, y: 4.0, w: 20.0, h: 16.0, rx: 2.0, ry: 2.0 },
      {
        kind: 'path',
        d: 'M6 8h.01 M10 8h.01 M14 8h.01 M18 8h.01 M8 12h.01 M12 12h.01 M16 12h.01 M7 16h10',
      },
    ],
  },
  send: { shapes: [{ kind: 'path', d: 'M22 2 11 13 M22 2l-7 20-4-9-9-4Z' }] },
  edit: {
    shapes: [{ kind: 'path', d: 'M12 20h9 M16.5 3.5a2.12 2.12 0 1 1 3 3L7 19l-4 1 1-4Z' }],
  },
  clock: {
    shapes: [
      { kind: 'circle', cx: 12.0, cy: 12.0, r: 10.0 },
      { kind: 'path', d: 'M12 6v6l4 2' },
    ],
  },
  sparkles: {
    shapes: [
      {
        kind: 'path',
        d: 'M12 3l1.9 5.1L19 10l-5.1 1.9L12 17l-1.9-5.1L5 10l5.1-1.9Z M19 3v4 M21 5h-4 M5 17v4 M7 19H3',
      },
    ],
  },
  'list-plus': {
    shapes: [{ kind: 'path', d: 'M11 12H3 M16 6H3 M16 18H3 M18 9v6 M21 12h-6' }],
  },
  folder: {
    shapes: [
      {
        kind: 'path',
        d: 'M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z',
      },
    ],
  },
  'folder-plus': {
    shapes: [
      {
        kind: 'path',
        d: 'M12 10v6 M9 13h6 M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z',
      },
    ],
  },
  heart: {
    shapes: [
      {
        kind: 'path',
        d: 'M19 14c1.49-1.46 3-3.21 3-5.5A5.5 5.5 0 0 0 16.5 3c-1.76 0-3 .5-4.5 2-1.5-1.5-2.74-2-4.5-2A5.5 5.5 0 0 0 2 8.5c0 2.3 1.5 4.05 3 5.5l7 7Z',
      },
    ],
  },
  'thumb-up': {
    shapes: [
      {
        kind: 'path',
        d: 'M7 10v12 M15 5.88 14 10h5.83a2 2 0 0 1 1.92 2.56l-2.33 8A2 2 0 0 1 17.5 22H4a2 2 0 0 1-2-2v-8a2 2 0 0 1 2-2h2.76a2 2 0 0 0 1.79-1.11L12 2a3.13 3.13 0 0 1 3 3.88Z',
      },
    ],
  },
  star: {
    shapes: [
      {
        kind: 'path',
        d: 'M12 2l3.09 6.26L22 9.27l-5 4.87 1.18 6.88L12 17.77l-6.18 3.25L7 14.14 2 9.27l6.91-1.01Z',
      },
    ],
  },
  share: {
    shapes: [
      { kind: 'path', d: 'M4 12v8a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-8 M16 6l-4-4-4 4 M12 2v13' },
    ],
  },
  'message-circle': { shapes: [{ kind: 'path', d: 'M7.9 20A9 9 0 1 0 4 16.1L2 22Z' }] },
  ban: {
    shapes: [
      { kind: 'circle', cx: 12.0, cy: 12.0, r: 10.0 },
      { kind: 'path', d: 'M4.93 4.93 19.07 19.07' },
    ],
  },
  info: {
    shapes: [
      { kind: 'circle', cx: 12.0, cy: 12.0, r: 10.0 },
      { kind: 'path', d: 'M12 16v-4 M12 8h.01' },
    ],
  },
  captions: {
    shapes: [
      { kind: 'rrect', x: 3.0, y: 5.0, w: 18.0, h: 14.0, rx: 2.0, ry: 2.0 },
      { kind: 'path', d: 'M7 15h4 M15 15h2 M7 11h2 M13 11h4' },
    ],
  },
  gauge: { shapes: [{ kind: 'path', d: 'M12 14l4-4 M3.34 19a10 10 0 1 1 17.32 0' }] },
  'check-circle': {
    shapes: [
      { kind: 'circle', cx: 12.0, cy: 12.0, r: 10.0 },
      { kind: 'path', d: 'M9 12l2 2 4-4' },
    ],
  },
  'alert-circle': {
    shapes: [
      { kind: 'circle', cx: 12.0, cy: 12.0, r: 10.0 },
      { kind: 'path', d: 'M12 8v4 M12 16h.01' },
    ],
  },
  'chevron-left': { shapes: [{ kind: 'path', d: 'M15 19l-7-7 7-7' }] },
  lock: {
    shapes: [
      { kind: 'rrect', x: 3.0, y: 11.0, w: 18.0, h: 11.0, rx: 2.0, ry: 2.0 },
      { kind: 'path', d: 'M7 11V7a5 5 0 0 1 10 0v4' },
    ],
  },
  unlock: {
    shapes: [
      { kind: 'rrect', x: 3.0, y: 11.0, w: 18.0, h: 11.0, rx: 2.0, ry: 2.0 },
      { kind: 'path', d: 'M7 11V7a5 5 0 0 1 9.9-1' },
    ],
  },
  next: {
    shapes: [
      {
        kind: 'path',
        d: 'M21 4v16 M6.029 4.285A2 2 0 0 0 3 6v12a2 2 0 0 0 3.029 1.715l9.997-5.998a2 2 0 0 0 .003-3.432z',
      },
    ],
  },
  prev: {
    shapes: [
      {
        kind: 'path',
        d: 'M21 4v16 M6.029 4.285A2 2 0 0 0 3 6v12a2 2 0 0 0 3.029 1.715l9.997-5.998a2 2 0 0 0 .003-3.432z',
        flipX: true,
      },
    ],
  },
  queue: {
    shapes: [
      {
        kind: 'path',
        d: 'M21 5H3 M10 12H3 M10 19H3 M15 12.003a1 1 0 0 1 1.517-.859l4.997 2.997a1 1 0 0 1 0 1.718l-4.997 2.997a1 1 0 0 1-1.517-.86z',
      },
    ],
  },
  'queue-next': {
    shapes: [
      {
        kind: 'path',
        d: 'M3 5h6 M3 12h13 M3 19h13 M16 8l-3-3 3-3 M21 19V7a2 2 0 0 0-2-2h-6',
      },
    ],
  },
  move: {
    shapes: [
      {
        kind: 'path',
        d: 'M2 9V5a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H20a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2v-1 M2 13h10 M9 16l3-3-3-3',
      },
    ],
  },
  checks: {
    shapes: [
      {
        kind: 'path',
        d: 'M18 6 7 17l-5-5 M22 10l-7.5 7.5L13 16',
      },
    ],
  },
  eraser: {
    shapes: [
      {
        kind: 'path',
        d: 'M21 21H8a2 2 0 0 1-1.42-.587l-3.994-3.999a2 2 0 0 1 0-2.828l10-10a2 2 0 0 1 2.829 0l5.999 6a2 2 0 0 1 0 2.828L12.834 21 M5.082 11.09l8.828 8.828',
      },
    ],
  },
  unfollow: {
    shapes: [
      {
        kind: 'path',
        d: 'M17 3a2 2 0 0 1 2 2v15a1 1 0 0 1-1.496.868l-4.512-2.578a2 2 0 0 0-1.984 0l-4.512 2.578A1 1 0 0 1 5 20V5a2 2 0 0 1 2-2z M9.5 7.5L14.5 12.5 M14.5 7.5L9.5 12.5',
      },
    ],
  },
  unsubscribe: {
    shapes: [
      {
        kind: 'path',
        d: 'M17 3a2 2 0 0 1 2 2v15a1 1 0 0 1-1.496.868l-4.512-2.578a2 2 0 0 0-1.984 0l-4.512 2.578A1 1 0 0 1 5 20V5a2 2 0 0 1 2-2z M9 10L15 10',
      },
    ],
  },
  comment: {
    shapes: [
      {
        kind: 'path',
        d: 'M22 17a2 2 0 0 1-2 2H6.828a2 2 0 0 0-1.414.586l-2.202 2.202A.71.71 0 0 1 2 21.286V5a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2z',
      },
    ],
  },
  'comment-off': {
    shapes: [
      {
        kind: 'path',
        d: 'M19 19H6.828a2 2 0 0 0-1.414.586l-2.202 2.202A.7.7 0 0 1 2 21.286V5a2 2 0 0 1 1.184-1.826 M2 2 22 22 M8.656 3H20a2 2 0 0 1 2 2v11.344',
      },
    ],
  },
  'qr-code': {
    shapes: [
      { kind: 'rrect', x: 3.0, y: 3.0, w: 5.0, h: 5.0, rx: 1.0, ry: 1.0 },
      { kind: 'rrect', x: 16.0, y: 3.0, w: 5.0, h: 5.0, rx: 1.0, ry: 1.0 },
      { kind: 'rrect', x: 3.0, y: 16.0, w: 5.0, h: 5.0, rx: 1.0, ry: 1.0 },
      {
        kind: 'path',
        d: 'M21 16h-3a2 2 0 0 0-2 2v3 M21 21v.01 M12 7v3a2 2 0 0 1-2 2H7 M3 12h.01 M12 3h.01 M12 16v.01 M16 12h1 M21 12v.01 M12 21v-1',
      },
    ],
  },
  cloud: {
    shapes: [{ kind: 'path', d: 'M7 19a5 5 0 0 1-1-9.9A7 7 0 0 1 19.5 11a4 4 0 0 1-.5 8Z' }],
  },
  calendar: {
    shapes: [
      {
        kind: 'path',
        d: 'M5 4h14q2 0 2 2v14q0 2-2 2H5q-2 0-2-2V6q0-2 2-2Z M8 2v4 M16 2v4 M3 10h18',
      },
    ],
  },
  'arrow-up-right': {
    shapes: [{ kind: 'path', d: 'M7 7h10v10 M7 17 17 7' }],
  },
  users: {
    shapes: [
      {
        kind: 'path',
        d: 'M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2 M16 3.128a4 4 0 0 1 0 7.744 M22 21v-2a4 4 0 0 0-3-3.87',
      },
      { kind: 'circle', cx: 9, cy: 7, r: 4 },
    ],
  },
  'file-text': {
    shapes: [
      {
        kind: 'path',
        d: 'M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z M14 2v4a2 2 0 0 0 2 2h4 M10 9H8 M16 13H8 M16 17H8',
      },
    ],
  },
  'layout-grid': {
    shapes: [
      { kind: 'rrect', x: 3, y: 3, w: 7, h: 7, rx: 1.5, ry: 1.5 },
      { kind: 'rrect', x: 14, y: 3, w: 7, h: 7, rx: 1.5, ry: 1.5 },
      { kind: 'rrect', x: 14, y: 14, w: 7, h: 7, rx: 1.5, ry: 1.5 },
      { kind: 'rrect', x: 3, y: 14, w: 7, h: 7, rx: 1.5, ry: 1.5 },
    ],
  },
  delete: {
    shapes: [
      {
        kind: 'path',
        d: 'M10 5a2 2 0 0 0-1.344.519l-6.328 5.74a1 1 0 0 0 0 1.481l6.328 5.741A2 2 0 0 0 10 19h10a2 2 0 0 0 2-2V7a2 2 0 0 0-2-2Z M12 9l6 6 M18 9l-6 6',
      },
    ],
  },
  pin: {
    shapes: [
      {
        kind: 'path',
        d: 'M12 17v5 M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1Z',
      },
    ],
  },
  shrink: {
    shapes: [
      {
        kind: 'path',
        d: 'M15 15l6 6 M15 15v4.8 M15 15h4.8 M9 19.8V15m0 0H4.2 M9 15l-6 6 M15 4.2V9m0 0h4.8 M15 9l6-6 M9 4.2V9m0 0H4.2 M9 9L3 3',
      },
    ],
  },
  shuffle: {
    shapes: [
      {
        kind: 'path',
        d: 'M2 18h1.4c1.3 0 2.5-.6 3.3-1.7l6.1-8.6c.7-1.1 2-1.7 3.3-1.7H22 M18 2l4 4-4 4 M2 6h1.9c1.5 0 2.9.9 3.6 2.2 M22 18h-5.9c-1.3 0-2.6-.7-3.3-1.8l-.5-.8 M18 14l4 4-4 4',
      },
    ],
  },
  'repeat-1': {
    shapes: [
      {
        kind: 'path',
        d: 'M17 2l4 4-4 4 M3 11v-1a4 4 0 0 1 4-4h14 M7 22l-4-4 4-4 M21 13v1a4 4 0 0 1-4 4H3 M11 10h1v4',
      },
    ],
  },
  camera: {
    shapes: [
      {
        kind: 'path',
        d: 'M14.5 4h-5L7 7H4a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2V9a2 2 0 0 0-2-2h-3l-2.5-3z',
      },
      { kind: 'circle', cx: 12.0, cy: 13.0, r: 3.0 },
    ],
  },
  'flip-horizontal': {
    shapes: [
      {
        kind: 'path',
        d: 'M8 3H5a2 2 0 0 0-2 2v14c0 1.1.9 2 2 2h3 M16 3h3a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-3 M12 20v2 M12 14v2 M12 8v2 M12 2v2',
      },
    ],
  },
  headphones: {
    shapes: [
      {
        kind: 'path',
        d: 'M3 14h3a2 2 0 0 1 2 2v3a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-7a9 9 0 0 1 18 0v7a2 2 0 0 1-2 2h-1a2 2 0 0 1-2-2v-3a2 2 0 0 1 2-2h3',
      },
    ],
  },
  coins: {
    shapes: [
      { kind: 'circle', cx: 8.0, cy: 8.0, r: 6.0 },
      {
        kind: 'path',
        d: 'M18.09 10.37A6 6 0 1 1 10.34 18 M7 6h1v4 M16.71 13.88l.7.71-2.82 2.82',
      },
    ],
  },
  bookmark: {
    shapes: [
      {
        kind: 'path',
        d: 'M19 21l-7-4-7 4V5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2v16z',
      },
    ],
  },
  layers: {
    shapes: [
      {
        kind: 'path',
        d: 'M12 2 2 7l10 5 10-5-10-5z M2 17l10 5 10-5 M2 12l10 5 10-5',
      },
    ],
  },
};

export function buildIconCommands(
  name: IconName,
  size: number,
  color: Color4f,
): NativePictureCmd[] {
  if (!Number.isFinite(size) || size <= 0 || color[3] <= 0) {
    return [];
  }

  const def = ICON_DEFS[name];
  const scale = size / 24;
  const normalMatrix: Matrix3 = [scale, 0, 0, 0, scale, 0, 0, 0, 1];
  const flipXMatrix: Matrix3 = [-scale, 0, size, 0, scale, 0, 0, 0, 1];
  const strokePaint: PaintSpec = {
    color,
    style: 'stroke',
    strokeWidth: (def.strokeWidth ?? 1.5) * scale,
    strokeCap: 'round',
    strokeJoin: 'round',
    antiAlias: true,
  };
  const fillPaint: PaintSpec = {
    color,
    style: 'fill',
    antiAlias: true,
  };

  const cmds: NativePictureCmd[] = [];
  for (let i = 0; i < def.shapes.length; i++) {
    const shape = def.shapes[i]!;
    switch (shape.kind) {
      case 'path': {
        cmds.push({
          op: 'drawPath',
          path: {
            svg: shape.d,
            matrix: shape.flipX === true ? flipXMatrix : normalMatrix,
          },
          paint: shape.fill ? fillPaint : strokePaint,
        });
        break;
      }
      case 'circle': {
        cmds.push({
          op: 'drawCircle',
          cx: shape.cx * scale,
          cy: shape.cy * scale,
          radius: shape.r * scale,
          paint: shape.fill ? fillPaint : strokePaint,
        });
        break;
      }
      case 'rrect': {
        cmds.push({
          op: 'drawRRect',
          rect: [
            shape.x * scale,
            shape.y * scale,
            (shape.x + shape.w) * scale,
            (shape.y + shape.h) * scale,
          ],
          rx: shape.rx * scale,
          ry: shape.ry * scale,
          paint: strokePaint,
        });
        break;
      }
    }
  }

  return cmds;
}

/*
ISC License

Copyright (c) 2026 Lucide Icons and Contributors

Permission to use, copy, modify, and/or distribute this software for any
purpose with or without fee is hereby granted, provided that the above
copyright notice and this permission notice appear in all copies.

THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES
WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF
MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR
ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN
ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF
OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.

Feather icons included in Lucide (MIT License)

Copyright (c) 2013-present Cole Bemis

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES
WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF
MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR
ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN
ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF
OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.
*/
