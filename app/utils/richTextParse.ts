/**
 * Pure domain-agnostic rich text tokenizer producing `@lim/signals-widgets`
 * `ParagraphRunSpec[]`, UTF-16 clickable link ranges, and inline image placeholder
 * descriptors. Zero business/store/feature imports.
 */

import type { Color4f } from '@lim/ui-core';
import type { ParagraphRunSpec } from '@lim/signals-widgets';

export interface RichEmoteDef {
  readonly text: string;
  readonly assetKey: string;
  readonly size: number;
}

export type RichLinkTarget =
  | { readonly kind: 'mention'; readonly mid: string; readonly label: string }
  | { readonly kind: 'video'; readonly videoId: string; readonly label: string }
  | {
      readonly kind: 'url';
      readonly url: string;
      readonly urlIndex: number;
      readonly isBilibili: boolean;
      readonly label: string;
    };

export interface RichLinkSpan {
  readonly startUtf16: number;
  readonly endUtf16: number;
  readonly target: RichLinkTarget;
}

export interface RichEmoteSlot {
  readonly index: number;
  readonly assetKey: string;
  readonly text: string;
  readonly side: number;
}

export interface ParsedRichText {
  readonly runs: readonly ParagraphRunSpec[];
  readonly links: readonly RichLinkSpan[];
  readonly emotes: readonly RichEmoteSlot[];
  readonly hasStyledContent: boolean;
}

export interface ParseRichTextOptions {
  readonly text: string;
  readonly fontSize: number;
  readonly linkColor: Color4f;
  readonly videoColor?: Color4f | undefined;
  readonly linkWeight?: number | undefined;
  readonly videoWeight?: number | undefined;
  readonly emotes?: readonly RichEmoteDef[] | undefined;
  readonly mentions?: Readonly<Record<string, string>> | undefined;
  /** Optional readiness predicate; unready/failed emotes fall back to raw token text (e.g. `[doge]`). */
  readonly isEmoteReady?: ((emote: RichEmoteDef) => boolean) | undefined;
}

const TOKEN_RE =
  /(?:https?):\/\/[^\s\u3000-\u303F\u4E00-\u9FFF\uFF00-\uFFEF<>"'“”‘’]+|\[[^[\]\r\n]+\]|BV1[0-9A-Za-z]{9}|(?:av|AV|aV|Av)[1-9][0-9]{3,11}|@[^\s@:：,，.。!！?？;；()（）[\]【】<>"']+/g;

const BILI_VIDEO_RE =
  /^https:\/\/(?:(?:www|m)\.)?bilibili\.com\/(?:video\/(BV1[0-9a-zA-Z]{9}|av[1-9][0-9]{3,11})|bangumi\/play\/((?:ep|ss)[1-9][0-9]*))(?:[/#?]|$)/i;

const BILI_SAFE_HOST_RE = /^https:\/\/([^/:?#]+)(?::(\d+))?/i;

function isAsciiWordChar(ch: string | undefined): boolean {
  if (ch === undefined || ch.length === 0) return false;
  const code = ch.charCodeAt(0);
  return (
    (code >= 48 && code <= 57) ||
    (code >= 65 && code <= 90) ||
    (code >= 97 && code <= 122) ||
    code === 95
  );
}

export function normalizeVideoId(raw: string): string {
  if (raw.length >= 2 && (raw[0] === 'b' || raw[0] === 'B') && (raw[1] === 'v' || raw[1] === 'V')) {
    return `BV${raw.slice(2)}`;
  }
  return raw.toLowerCase();
}

export function isPublicHttpUrl(raw: string): boolean {
  if (raw.includes('\\')) return false;
  for (let i = 0; i < raw.length; i += 1) {
    const code = raw.charCodeAt(i);
    if (code <= 0x1f || code === 0x7f) return false;
  }
  const match = /^https?:\/\/([^/@?#]+)(?:[/#?]|$)/i.exec(raw);
  if (!match) return false;
  const authority = match[1]!;
  if (authority.includes('@')) return false;
  const hostPart = authority.startsWith('[')
    ? authority.slice(1, authority.indexOf(']')).toLowerCase()
    : authority.split(':')[0]!.replace(/\.+$/, '').toLowerCase();
  if (
    hostPart.length === 0 ||
    hostPart === 'localhost' ||
    hostPart.endsWith('.localhost') ||
    hostPart === '127.0.0.1' ||
    hostPart === '0.0.0.0' ||
    hostPart === '::1' ||
    hostPart === '::' ||
    hostPart.startsWith('127.')
  ) {
    return false;
  }
  return true;
}

export function isTrustedBilibiliUrl(raw: string): boolean {
  if (!isPublicHttpUrl(raw)) return false;
  const match = BILI_SAFE_HOST_RE.exec(raw);
  if (!match) return false;
  const host = match[1]!.replace(/\.+$/, '').toLowerCase();
  const port = match[2];
  if (port !== undefined) return false;
  return (
    host === 'bilibili.com' ||
    host === 'b23.tv' ||
    host === 'www.b23.tv' ||
    host.endsWith('.bilibili.com')
  );
}

function trimUrlTrailingPunctuation(raw: string): string {
  let label = raw.replace(/[.,;:!?[\]]+$/, '');
  let openCount = 0;
  let closeCount = 0;
  for (let i = 0; i < label.length; i++) {
    const ch = label[i];
    if (ch === '(') openCount++;
    else if (ch === ')') closeCount++;
  }
  let surplus = Math.max(0, closeCount - openCount);
  while (surplus > 0 && label.endsWith(')')) {
    label = label.slice(0, -1);
    surplus--;
  }
  return label;
}

export function parseRichText(options: ParseRichTextOptions): ParsedRichText {
  const { text, fontSize, linkColor } = options;
  if (text.length === 0) {
    return { runs: [], links: [], emotes: [], hasStyledContent: false };
  }

  const emoteMap = new Map<string, RichEmoteDef>();
  if (options.emotes !== undefined) {
    for (let i = 0; i < options.emotes.length; i++) {
      const e = options.emotes[i]!;
      if (e.text.length > 0 && e.assetKey.trim().length > 0) {
        emoteMap.set(e.text, e);
      }
    }
  }

  const mentionEntries: readonly (readonly [string, string])[] =
    options.mentions !== undefined
      ? Object.entries(options.mentions)
          .filter(([name, mid]) => name.length > 0 && mid.trim().length > 0 && mid.trim() !== '0')
          .sort((a, b) => b[0].length - a[0].length)
      : [];

  const runs: ParagraphRunSpec[] = [];
  const links: RichLinkSpan[] = [];
  const emotes: RichEmoteSlot[] = [];

  let cursor = 0;
  let utf16Offset = 0;
  let urlCount = 0;
  let hasStyledContent = false;
  TOKEN_RE.lastIndex = 0;

  let match: RegExpExecArray | null;
  while ((match = TOKEN_RE.exec(text)) !== null) {
    const hitStart = match.index;
    if (hitStart < cursor) continue;
    const raw = match[0];
    const hitEnd = hitStart + raw.length;
    const leftCh = hitStart > 0 ? text[hitStart - 1] : undefined;
    const rightCh = hitEnd < text.length ? text[hitEnd] : undefined;

    if (!raw.startsWith('[') && isAsciiWordChar(leftCh)) {
      continue;
    }

    if (raw.startsWith('[')) {
      const emote = emoteMap.get(raw);
      if (emote === undefined) continue;
      if (options.isEmoteReady !== undefined && !options.isEmoteReady(emote)) {
        continue;
      }
      if (hitStart > cursor) {
        const prefix = text.slice(cursor, hitStart);
        runs.push({ kind: 'text', text: prefix });
        utf16Offset += prefix.length;
      }
      const side = emote.size === 2 ? 40 : Math.round(fontSize * 1.25 * 10) / 10;
      const pad = fontSize * 0.08;
      runs.push({ kind: 'placeholder', width: side + 2 * pad, height: side });
      emotes.push({
        index: emotes.length,
        assetKey: emote.assetKey,
        text: emote.text,
        side,
      });
      utf16Offset += 1; // U+FFFC
      cursor = hitEnd;
      hasStyledContent = true;
      continue;
    }

    if (raw.startsWith('@')) {
      let matchedName: string | null = null;
      let matchedMid = '';
      const tail = text.slice(hitStart + 1);
      for (let i = 0; i < mentionEntries.length; i++) {
        const [name, mid] = mentionEntries[i]!;
        if (!tail.startsWith(name)) continue;
        const afterName = tail[name.length];
        if (isAsciiWordChar(name[name.length - 1]) && isAsciiWordChar(afterName)) continue;
        matchedName = name;
        matchedMid = mid;
        break;
      }
      const end = matchedName !== null ? hitStart + 1 + matchedName.length : hitEnd;
      const label = text.slice(hitStart, end);
      if (hitStart > cursor) {
        const prefix = text.slice(cursor, hitStart);
        runs.push({ kind: 'text', text: prefix });
        utf16Offset += prefix.length;
      }
      const interactive = matchedName !== null;
      runs.push({
        kind: 'text',
        text: label,
        color: linkColor,
        weight: options.linkWeight ?? 500,
        underline: interactive,
      });
      const nextOffset = utf16Offset + label.length;
      if (interactive) {
        links.push({
          startUtf16: utf16Offset,
          endUtf16: nextOffset,
          target: { kind: 'mention', mid: matchedMid, label },
        });
      }
      utf16Offset = nextOffset;
      cursor = end;
      hasStyledContent = true;
      continue;
    }

    const isUrl = raw.toLowerCase().startsWith('http');
    if (isUrl) {
      const cleaned = trimUrlTrailingPunctuation(raw);
      const end = hitStart + cleaned.length;
      const biliMatch = BILI_VIDEO_RE.exec(cleaned);
      if (biliMatch !== null) {
        const part = biliMatch[1] ?? biliMatch[2] ?? '';
        if (part.length === 0) continue;
        const vid = normalizeVideoId(part);
        if (hitStart > cursor) {
          const prefix = text.slice(cursor, hitStart);
          runs.push({ kind: 'text', text: prefix });
          utf16Offset += prefix.length;
        }
        runs.push({
          kind: 'text',
          text: vid,
          color: options.videoColor ?? linkColor,
          weight: options.videoWeight ?? 400,
          underline: true,
        });
        const nextOffset = utf16Offset + vid.length;
        links.push({
          startUtf16: utf16Offset,
          endUtf16: nextOffset,
          target: { kind: 'video', videoId: vid, label: vid },
        });
        utf16Offset = nextOffset;
        cursor = end;
        hasStyledContent = true;
        continue;
      }
      if (!isPublicHttpUrl(cleaned)) continue;
      if (hitStart > cursor) {
        const prefix = text.slice(cursor, hitStart);
        runs.push({ kind: 'text', text: prefix });
        utf16Offset += prefix.length;
      }
      runs.push({
        kind: 'text',
        text: cleaned,
        color: linkColor,
        weight: 400,
        underline: true,
      });
      const nextOffset = utf16Offset + cleaned.length;
      const urlIndex = urlCount++;
      links.push({
        startUtf16: utf16Offset,
        endUtf16: nextOffset,
        target: {
          kind: 'url',
          url: cleaned,
          urlIndex,
          isBilibili: isTrustedBilibiliUrl(cleaned),
          label: cleaned,
        },
      });
      utf16Offset = nextOffset;
      cursor = end;
      hasStyledContent = true;
      continue;
    }

    // Bare BV / av video identifier
    if (isAsciiWordChar(rightCh)) continue;
    const vid = normalizeVideoId(raw);
    if (hitStart > cursor) {
      const prefix = text.slice(cursor, hitStart);
      runs.push({ kind: 'text', text: prefix });
      utf16Offset += prefix.length;
    }
    runs.push({
      kind: 'text',
      text: raw,
      color: options.videoColor ?? linkColor,
      weight: options.videoWeight ?? 400,
      underline: true,
    });
    const nextOffset = utf16Offset + raw.length;
    links.push({
      startUtf16: utf16Offset,
      endUtf16: nextOffset,
      target: { kind: 'video', videoId: vid, label: raw },
    });
    utf16Offset = nextOffset;
    cursor = hitEnd;
    hasStyledContent = true;
  }

  if (cursor < text.length) {
    runs.push({ kind: 'text', text: text.slice(cursor) });
  }

  return { runs, links, emotes, hasStyledContent };
}
