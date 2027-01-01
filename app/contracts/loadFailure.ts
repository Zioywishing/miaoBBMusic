/**
 * Shared load-failure state contract for initial loads, refreshes, and pagination appends.
 *
 * Pure data types and validation/normalization helpers with zero UI or store dependencies.
 */

export type LoadFailurePhase = 'initial' | 'refresh' | 'append';

export interface LoadFailure {
  readonly phase: LoadFailurePhase;
  readonly message: string;
  readonly retryable: boolean;
}

function isLoadFailurePhase(value: unknown): value is LoadFailurePhase {
  return value === 'initial' || value === 'refresh' || value === 'append';
}

export function isLoadFailure(value: unknown): value is LoadFailure {
  if (typeof value !== 'object' || value === null || Array.isArray(value)) {
    return false;
  }
  const candidate = value as Record<string, unknown>;
  return (
    isLoadFailurePhase(candidate['phase']) &&
    typeof candidate['message'] === 'string' &&
    candidate['message'].trim().length > 0 &&
    typeof candidate['retryable'] === 'boolean'
  );
}

export function sameLoadFailure(
  a: LoadFailure | null | undefined,
  b: LoadFailure | null | undefined,
): boolean {
  const left = a ?? null;
  const right = b ?? null;
  if (left === right) {
    return true;
  }
  if (left === null || right === null) {
    return false;
  }
  return (
    left.phase === right.phase &&
    left.message === right.message &&
    left.retryable === right.retryable
  );
}

export function normalizeLoadFailure(raw: unknown): LoadFailure | null {
  if (typeof raw !== 'object' || raw === null || Array.isArray(raw)) {
    return null;
  }
  const candidate = raw as Record<string, unknown>;
  if (!isLoadFailurePhase(candidate['phase'])) {
    return null;
  }
  if (typeof candidate['message'] !== 'string') {
    return null;
  }
  const message = candidate['message'].trim();
  if (message.length === 0) {
    return null;
  }
  const retryable = typeof candidate['retryable'] === 'boolean' ? candidate['retryable'] : true;
  return {
    phase: candidate['phase'],
    message,
    retryable,
  };
}
