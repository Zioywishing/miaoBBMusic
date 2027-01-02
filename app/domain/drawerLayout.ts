export function isLiveOptions(live: boolean, section: string) {
  return live && (section === 'quality' || section === 'line');
}

export const DRAWER_SPLIT_WIDTH = 360;
export function splitDrawerReserve(width: number, requested: boolean) {
  return requested && width >= 960 ? DRAWER_SPLIT_WIDTH : 0;
}

export function drawerLayout(
  live: boolean,
  section: string,
  fullscreen: boolean,
  width: number,
  anchor?: readonly number[] | null,
) {
  const selector = isLiveOptions(live, section);
  const split = fullscreen && !selector && splitDrawerReserve(width, true) > 0;
  const embedded = !fullscreen && !selector && width > 750;
  return {
    split,
    embedded,
    dockedRight: !selector && (fullscreen || embedded),
    livePopup:
      selector && !!anchor && anchor.every(Number.isFinite) && anchor[2]! > 0 && anchor[3]! > 0,
  };
}
