export interface VideoCardHeightOptions {
  readonly hasEditorialNote?: boolean | undefined;
  readonly mobile?: boolean | undefined;
}

export const COVER_ASPECT_RATIO = 9 / 16;
/** Compact 0.4.0 caption block estimate (8dp top gap + 13.44*1.42 title + 4dp gap + 16.8dp meta row). */
const VIDEO_CARD_CAPTION_HEIGHT = 50;
const VIDEO_CARD_EDITORIAL_NOTE_EXTRA_HEIGHT = 32;
export function computeVideoCardHeight(
  cardWidth: number,
  options?: VideoCardHeightOptions,
): number {
  const safeWidth = Number.isFinite(cardWidth) ? Math.max(0, cardWidth) : 0;
  const extra = options?.hasEditorialNote === true ? VIDEO_CARD_EDITORIAL_NOTE_EXTRA_HEIGHT : 0;
  return safeWidth * COVER_ASPECT_RATIO + VIDEO_CARD_CAPTION_HEIGHT + extra;
}
