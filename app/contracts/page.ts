/**
 * Shared page-frame geometry and load-issue projection contracts.
 *
 * Leaf contract module with zero internal dependencies.
 */

export interface PageFrame {
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
  readonly top: number;
  readonly bottom: number;
}

export interface LoadIssue {
  readonly label: string;
  readonly detail: string;
}
