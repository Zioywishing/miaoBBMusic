import { taffy, type TaffyStyle } from '@lim/ui-core';

// Absolute logical layers live inside the common motion and clipping frame.
const t = taffy();
export const fill = { width: t.Dimension.percent(1), height: t.Dimension.percent(1) };
export const screen: TaffyStyle = {
  position: t.Position.Absolute,
  inset: { left: t.LengthPercentageAuto.length(0), top: t.LengthPercentageAuto.length(0) },
  size: fill,
};
export const colors = {
  light: {
    card: '#fff',
    soft: '#e9e9e2',
    action: '#181a1f',
    label: '#fff',
    canvas: '#f0f0e7',
    surface: '#fff',
    ink: '#14161a',
    muted: '#5b606b',
  },
  dark: {
    card: '#16171c',
    soft: '#1f2128',
    action: '#edeef0',
    label: '#0e0f12',
    canvas: '#0e0f12',
    surface: '#181a1f',
    ink: '#eeeeee',
    muted: '#9a9a9a',
  },
};
