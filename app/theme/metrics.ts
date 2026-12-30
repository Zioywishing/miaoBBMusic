export const compact = (width: number) => width <= 750;
export const margin = (width: number) => (compact(width) ? 16 : width < 1280 ? 24 : 32);
export const railWidth = (width: number) => (width < 1280 ? 368 : 416);
export const railPadding = (width: number) => (compact(width) ? 16 : width < 1280 ? 20 : 24);
