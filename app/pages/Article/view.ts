/**
 * Pure-TS entry for the `Article` detail page (`mountArticlePage`).
 *
 * Consumes application-scoped singletons from `ctx.stores` (`dynamic`, `discussion`, `overlay`)
 * and delegates layout to shared `DynamicDetailView` with strictly zero imports from `pages/Dynamic/*`.
 */

import type { Scope } from '@lim/signals-runtime';
import {
  mountDynamicDetailPage,
  type DynamicDetailPageAddress,
  type DynamicDetailPageContext,
  type MountedDynamicDetailPage,
} from '../../features/community/DynamicDetailView';

export type ArticlePageAddress = DynamicDetailPageAddress;
export type ArticlePageContext = DynamicDetailPageContext;
export type MountedArticlePage = MountedDynamicDetailPage;

export function mountArticlePage(scope: Scope, ctx: ArticlePageContext): MountedArticlePage {
  return mountDynamicDetailPage(scope, ctx, '专栏图文');
}
