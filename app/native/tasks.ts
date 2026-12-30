// Private to the application VM. Each operation has a dedicated host binding.
export interface Port {
  suggest(id: number, term: string): boolean;
  unread(id: number): boolean;
  readSystem(id: number, cursor: string, userId: string): boolean;
  cancel(id: number): boolean;
}

export function takePort() {
  const scope = globalThis as typeof globalThis & { __miaobili?: Port };
  const port = scope.__miaobili;
  if (!port) throw new Error('missing MiaoBili native capabilities');
  delete scope.__miaobili;
  return Object.freeze(port);
}
