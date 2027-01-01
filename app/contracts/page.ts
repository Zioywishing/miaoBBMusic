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
  /** Top content clearance (safe-area top inset plus any fixed top header reserve). */
  readonly top: number;
  /**
   * Composite bottom content clearance (floating navigation chrome + mini-player + system safe
   * inset). Distinct from raw `WindowSafeInsets.bottom`, which holds only the system gesture bar.
   */
  readonly bottom: number;
}

export interface LoadIssue {
  readonly label: string;
  readonly detail: string;
}
