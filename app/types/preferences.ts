export type Mode = 'order' | 'loop' | 'single' | 'shuffle';
export function mode(value: unknown): Mode | undefined {
  if (value === 'order' || value === 'loop' || value === 'single' || value === 'shuffle')
    return value;
  return undefined;
}
export type Fields = Record<string, unknown>;
