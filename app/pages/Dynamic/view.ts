/**
 * Pure-TS entry for the `Dynamic` detail page (`mountDynamicPage`).
 *
 * Consumes application-scoped singletons from `ctx.stores` (`dynamic`, `discussion`, `overlay`)
 * and delegates layout to shared `DynamicDetailView` without any cross-page imports.
 */

import type { Scope } from '@lim/signals-runtime';
import {
  mountDynamicDetailPage,
  type DynamicDetailPageAddress,
  type DynamicDetailPageContext,
  type MountedDynamicDetailPage,
} from '../../features/community/DynamicDetailView';

export type DynamicPageAddress = DynamicDetailPageAddress;
export type DynamicPageContext = DynamicDetailPageContext;
export type MountedDynamicPage = MountedDynamicDetailPage;

export function mountDynamicPage(scope: Scope, ctx: DynamicPageContext): MountedDynamicPage {
  return mountDynamicDetailPage(scope, ctx, '动态详情');
}
