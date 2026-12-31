import type { PathCommand } from '@lim/ui-core';

const VIEWBOX_SIZE = 24;
const DEG_TO_RAD = Math.PI / 180;
const HALF_PI = Math.PI / 2;
const TWO_PI = Math.PI * 2;

function isWhitespace(code: number): boolean {
  return (
    code === 0x20 || // space
    code === 0x09 || // tab
    code === 0x0a || // lf
    code === 0x0d || // cr
    code === 0x0c // ff
  );
}

function isDigit(code: number): boolean {
  return code >= 0x30 && code <= 0x39;
}

function isCommandChar(code: number): boolean {
  switch (code) {
    case 0x4d: // M
    case 0x6d: // m
    case 0x4c: // L
    case 0x6c: // l
    case 0x48: // H
    case 0x68: // h
    case 0x56: // V
    case 0x76: // v
    case 0x43: // C
    case 0x63: // c
    case 0x53: // S
    case 0x73: // s
    case 0x51: // Q
    case 0x71: // q
    case 0x54: // T
    case 0x74: // t
    case 0x41: // A
    case 0x61: // a
    case 0x5a: // Z
    case 0x7a: // z
      return true;
    default:
      return false;
  }
}

class SvgPathReader {
  private readonly src: string;
  private readonly len: number;
  private pos = 0;

  constructor(src: string) {
    this.src = src;
    this.len = src.length;
  }

  skipSeparators(): void {
    while (this.pos < this.len) {
      const code = this.src.charCodeAt(this.pos);
      if (isWhitespace(code) || code === 0x2c) {
        this.pos++;
      } else {
        break;
      }
    }
  }

  hasMore(): boolean {
    this.skipSeparators();
    return this.pos < this.len;
  }

  readCommand(): string {
    this.skipSeparators();
    const ch = this.src.charAt(this.pos);
    if (this.pos >= this.len || !isCommandChar(this.src.charCodeAt(this.pos))) {
      throw new Error(`Invalid SVG path command "${ch}" at index ${this.pos}`);
    }
    this.pos++;
    return ch;
  }

  hasNumber(): boolean {
    this.skipSeparators();
    if (this.pos >= this.len) return false;
    const code = this.src.charCodeAt(this.pos);
    return (
      isDigit(code) ||
      code === 0x2e || // .
      code === 0x2d || // -
      code === 0x2b // +
    );
  }

  readNumber(): number {
    this.skipSeparators();
    const start = this.pos;
    if (this.pos >= this.len) {
      throw new Error(`Unexpected end of SVG path while reading number at index ${this.pos}`);
    }

    let code = this.src.charCodeAt(this.pos);
    if (code === 0x2b || code === 0x2d) {
      this.pos++;
    }

    let hasDigits = false;
    while (this.pos < this.len && isDigit(this.src.charCodeAt(this.pos))) {
      this.pos++;
      hasDigits = true;
    }

    if (this.pos < this.len && this.src.charCodeAt(this.pos) === 0x2e) {
      this.pos++;
      while (this.pos < this.len && isDigit(this.src.charCodeAt(this.pos))) {
        this.pos++;
        hasDigits = true;
      }
    }

    if (!hasDigits) {
      throw new Error(`Invalid SVG path number at index ${start}`);
    }

    if (this.pos < this.len) {
      code = this.src.charCodeAt(this.pos);
      if (code === 0x65 || code === 0x45) {
        let expPos = this.pos + 1;
        if (expPos < this.len) {
          const signCode = this.src.charCodeAt(expPos);
          if (signCode === 0x2b || signCode === 0x2d) {
            expPos++;
          }
        }
        const digitStart = expPos;
        while (expPos < this.len && isDigit(this.src.charCodeAt(expPos))) {
          expPos++;
        }
        if (expPos > digitStart) {
          this.pos = expPos;
        }
      }
    }

    const value = Number(this.src.slice(start, this.pos));
    if (!Number.isFinite(value)) {
      throw new Error(`Non-finite SVG path number at index ${start}`);
    }
    return value;
  }

  /** Reads a single W3C SVG arc flag (`0` or `1`), supporting compressed tokens like `01-8.5`. */
  readFlag(): 0 | 1 {
    this.skipSeparators();
    if (this.pos >= this.len) {
      throw new Error(`Unexpected end of SVG path while reading arc flag at index ${this.pos}`);
    }
    const code = this.src.charCodeAt(this.pos);
    if (code === 0x30) {
      this.pos++;
      return 0;
    }
    if (code === 0x31) {
      this.pos++;
      return 1;
    }
    throw new Error(
      `Invalid SVG arc flag "${this.src.charAt(this.pos)}" at index ${this.pos} (expected 0 or 1)`,
    );
  }
}

/**
 * Converts an SVG 1.1 elliptical arc (`A`/`a`) to cubic Bezier segments per
 * W3C SVG 1.1 Appendix F.6.5 (endpoint -> center) and F.6.6 (out-of-range radii).
 */
function appendArcAsCubics(
  out: PathCommand[],
  x1: number,
  y1: number,
  rxRaw: number,
  ryRaw: number,
  xAxisRotationDeg: number,
  largeArcFlag: 0 | 1,
  sweepFlag: 0 | 1,
  x2: number,
  y2: number,
  tx: (x: number) => number,
  ty: (y: number) => number,
): void {
  if (x1 === x2 && y1 === y2) {
    return;
  }

  let rx = Math.abs(rxRaw);
  let ry = Math.abs(ryRaw);
  if (rx === 0 || ry === 0) {
    out.push({ op: 'lineTo', x: tx(x2), y: ty(y2) });
    return;
  }

  const phi = xAxisRotationDeg * DEG_TO_RAD;
  const cosPhi = Math.cos(phi);
  const sinPhi = Math.sin(phi);

  // F.6.5.1: Compute (x1', y1') in rotated midpoint frame.
  const dx2 = (x1 - x2) * 0.5;
  const dy2 = (y1 - y2) * 0.5;
  const x1p = cosPhi * dx2 + sinPhi * dy2;
  const y1p = -sinPhi * dx2 + cosPhi * dy2;

  // F.6.6.3: Scale radii up if they are too small to reach (x2, y2).
  let rx2 = rx * rx;
  let ry2 = ry * ry;
  const x1p2 = x1p * x1p;
  const y1p2 = y1p * y1p;
  const lambda = x1p2 / rx2 + y1p2 / ry2;
  if (lambda > 1) {
    const scaleUp = Math.sqrt(lambda);
    rx *= scaleUp;
    ry *= scaleUp;
    rx2 = rx * rx;
    ry2 = ry * ry;
  }

  // F.6.5.2: Compute ellipse center (cx', cy') in rotated frame.
  const num = rx2 * ry2 - rx2 * y1p2 - ry2 * x1p2;
  const den = rx2 * y1p2 + ry2 * x1p2;
  const radicand = den > 0 ? Math.max(0, num / den) : 0;
  const coef = (largeArcFlag === sweepFlag ? -1 : 1) * Math.sqrt(radicand);
  const cxp = coef * ((rx * y1p) / ry);
  const cyp = coef * (-(ry * x1p) / rx);

  // F.6.5.3: Transform center back to original coordinates.
  const cx = cosPhi * cxp - sinPhi * cyp + (x1 + x2) * 0.5;
  const cy = sinPhi * cxp + cosPhi * cyp + (y1 + y2) * 0.5;

  // F.6.5.4-6: Compute start angle theta1 and sweep deltaTheta.
  const ux = (x1p - cxp) / rx;
  const uy = (y1p - cyp) / ry;
  const vx = (-x1p - cxp) / rx;
  const vy = (-y1p - cyp) / ry;

  const theta1 = Math.atan2(uy, ux);
  let deltaTheta = Math.atan2(ux * vy - uy * vx, ux * vx + uy * vy);
  if (sweepFlag === 0 && deltaTheta > 0) {
    deltaTheta -= TWO_PI;
  } else if (sweepFlag === 1 && deltaTheta < 0) {
    deltaTheta += TWO_PI;
  }

  if (Math.abs(deltaTheta) < 1e-12) {
    out.push({ op: 'lineTo', x: tx(x2), y: ty(y2) });
    return;
  }

  // Split arc into <= 90-degree cubic Bezier segments.
  const segments = Math.max(1, Math.ceil(Math.abs(deltaTheta) / HALF_PI));
  const segAngle = deltaTheta / segments;
  const k = (4 / 3) * Math.tan(segAngle * 0.25);

  const mapX = (u: number, v: number): number => cx + cosPhi * (rx * u) - sinPhi * (ry * v);
  const mapY = (u: number, v: number): number => cy + sinPhi * (rx * u) + cosPhi * (ry * v);

  for (let i = 0; i < segments; i++) {
    const t0 = theta1 + i * segAngle;
    const t1 = t0 + segAngle;
    const cos0 = Math.cos(t0);
    const sin0 = Math.sin(t0);
    const cos1 = Math.cos(t1);
    const sin1 = Math.sin(t1);

    const p1u = cos0 - k * sin0;
    const p1v = sin0 + k * cos0;
    const p2u = cos1 + k * sin1;
    const p2v = sin1 - k * cos1;

    const endX = i === segments - 1 ? x2 : mapX(cos1, sin1);
    const endY = i === segments - 1 ? y2 : mapY(cos1, sin1);

    out.push({
      op: 'cubicTo',
      c1x: tx(mapX(p1u, p1v)),
      c1y: ty(mapY(p1u, p1v)),
      c2x: tx(mapX(p2u, p2v)),
      c2y: ty(mapY(p2u, p2v)),
      x: tx(endX),
      y: ty(endY),
    });
  }
}

/**
 * Parses an SVG path `d` string into native `@lim/ui-core` `PathCommand[]`.
 *
 * - Supports `M/m`, `L/l`, `H/h`, `V/v`, `C/c`, `S/s`, `Q/q`, `T/t`, `A/a`, and `Z/z`.
 * - Converts `A/a` elliptical arcs into cubic Bezier segments per W3C SVG 1.1 F.6.5/F.6.6.
 * - `flipX` mirrors coordinates horizontally within the 24x24 viewBox (`24 - x`).
 * - `scale` scales all coordinates (including transformed arc geometry) uniformly.
 */
export function parseSvgPath(d: string, scale = 1, flipX = false): PathCommand[] {
  if (!Number.isFinite(scale)) {
    throw new Error(`Invalid SVG path scale: ${String(scale)}`);
  }

  const reader = new SvgPathReader(d);
  const commands: PathCommand[] = [];
  const tx = (x: number): number => (flipX ? VIEWBOX_SIZE - x : x) * scale;
  const ty = (y: number): number => y * scale;

  let curX = 0;
  let curY = 0;
  let startX = 0;
  let startY = 0;
  let lastCmd = '';
  let lastCubicCtrlX = 0;
  let lastCubicCtrlY = 0;
  let lastQuadCtrlX = 0;
  let lastQuadCtrlY = 0;

  while (reader.hasMore()) {
    const cmd = reader.readCommand();

    switch (cmd) {
      case 'M':
      case 'm': {
        let isFirst = true;
        do {
          const rx = reader.readNumber();
          const ry = reader.readNumber();
          const x = cmd === 'm' ? curX + rx : rx;
          const y = cmd === 'm' ? curY + ry : ry;
          if (isFirst) {
            commands.push({ op: 'moveTo', x: tx(x), y: ty(y) });
            startX = x;
            startY = y;
            isFirst = false;
            lastCmd = cmd;
          } else {
            commands.push({ op: 'lineTo', x: tx(x), y: ty(y) });
            lastCmd = cmd === 'm' ? 'l' : 'L';
          }
          curX = x;
          curY = y;
        } while (reader.hasNumber());
        break;
      }

      case 'L':
      case 'l': {
        do {
          const rx = reader.readNumber();
          const ry = reader.readNumber();
          const x = cmd === 'l' ? curX + rx : rx;
          const y = cmd === 'l' ? curY + ry : ry;
          commands.push({ op: 'lineTo', x: tx(x), y: ty(y) });
          curX = x;
          curY = y;
          lastCmd = cmd;
        } while (reader.hasNumber());
        break;
      }

      case 'H':
      case 'h': {
        do {
          const rx = reader.readNumber();
          const x = cmd === 'h' ? curX + rx : rx;
          commands.push({ op: 'lineTo', x: tx(x), y: ty(curY) });
          curX = x;
          lastCmd = cmd;
        } while (reader.hasNumber());
        break;
      }

      case 'V':
      case 'v': {
        do {
          const ry = reader.readNumber();
          const y = cmd === 'v' ? curY + ry : ry;
          commands.push({ op: 'lineTo', x: tx(curX), y: ty(y) });
          curY = y;
          lastCmd = cmd;
        } while (reader.hasNumber());
        break;
      }

      case 'C':
      case 'c': {
        do {
          const rel = cmd === 'c';
          const c1x = (rel ? curX : 0) + reader.readNumber();
          const c1y = (rel ? curY : 0) + reader.readNumber();
          const c2x = (rel ? curX : 0) + reader.readNumber();
          const c2y = (rel ? curY : 0) + reader.readNumber();
          const x = (rel ? curX : 0) + reader.readNumber();
          const y = (rel ? curY : 0) + reader.readNumber();
          commands.push({
            op: 'cubicTo',
            c1x: tx(c1x),
            c1y: ty(c1y),
            c2x: tx(c2x),
            c2y: ty(c2y),
            x: tx(x),
            y: ty(y),
          });
          lastCubicCtrlX = c2x;
          lastCubicCtrlY = c2y;
          curX = x;
          curY = y;
          lastCmd = cmd;
        } while (reader.hasNumber());
        break;
      }

      case 'S':
      case 's': {
        do {
          const rel = cmd === 's';
          const hasPrevCubic =
            lastCmd === 'C' || lastCmd === 'c' || lastCmd === 'S' || lastCmd === 's';
          const c1x = hasPrevCubic ? 2 * curX - lastCubicCtrlX : curX;
          const c1y = hasPrevCubic ? 2 * curY - lastCubicCtrlY : curY;
          const c2x = (rel ? curX : 0) + reader.readNumber();
          const c2y = (rel ? curY : 0) + reader.readNumber();
          const x = (rel ? curX : 0) + reader.readNumber();
          const y = (rel ? curY : 0) + reader.readNumber();
          commands.push({
            op: 'cubicTo',
            c1x: tx(c1x),
            c1y: ty(c1y),
            c2x: tx(c2x),
            c2y: ty(c2y),
            x: tx(x),
            y: ty(y),
          });
          lastCubicCtrlX = c2x;
          lastCubicCtrlY = c2y;
          curX = x;
          curY = y;
          lastCmd = cmd;
        } while (reader.hasNumber());
        break;
      }

      case 'Q':
      case 'q': {
        do {
          const rel = cmd === 'q';
          const cx = (rel ? curX : 0) + reader.readNumber();
          const cy = (rel ? curY : 0) + reader.readNumber();
          const x = (rel ? curX : 0) + reader.readNumber();
          const y = (rel ? curY : 0) + reader.readNumber();
          commands.push({
            op: 'quadTo',
            cx: tx(cx),
            cy: ty(cy),
            x: tx(x),
            y: ty(y),
          });
          lastQuadCtrlX = cx;
          lastQuadCtrlY = cy;
          curX = x;
          curY = y;
          lastCmd = cmd;
        } while (reader.hasNumber());
        break;
      }

      case 'T':
      case 't': {
        do {
          const rel = cmd === 't';
          const hasPrevQuad =
            lastCmd === 'Q' || lastCmd === 'q' || lastCmd === 'T' || lastCmd === 't';
          const cx = hasPrevQuad ? 2 * curX - lastQuadCtrlX : curX;
          const cy = hasPrevQuad ? 2 * curY - lastQuadCtrlY : curY;
          const x = (rel ? curX : 0) + reader.readNumber();
          const y = (rel ? curY : 0) + reader.readNumber();
          commands.push({
            op: 'quadTo',
            cx: tx(cx),
            cy: ty(cy),
            x: tx(x),
            y: ty(y),
          });
          lastQuadCtrlX = cx;
          lastQuadCtrlY = cy;
          curX = x;
          curY = y;
          lastCmd = cmd;
        } while (reader.hasNumber());
        break;
      }

      case 'A':
      case 'a': {
        do {
          const rel = cmd === 'a';
          const rx = reader.readNumber();
          const ry = reader.readNumber();
          const rotation = reader.readNumber();
          const largeArc = reader.readFlag();
          const sweep = reader.readFlag();
          const x = (rel ? curX : 0) + reader.readNumber();
          const y = (rel ? curY : 0) + reader.readNumber();
          appendArcAsCubics(commands, curX, curY, rx, ry, rotation, largeArc, sweep, x, y, tx, ty);
          curX = x;
          curY = y;
          lastCmd = cmd;
        } while (reader.hasNumber());
        break;
      }

      case 'Z':
      case 'z': {
        commands.push({ op: 'close' });
        curX = startX;
        curY = startY;
        lastCmd = cmd;
        break;
      }

      default:
        throw new Error(`Unsupported SVG path command "${cmd}"`);
    }
  }

  return commands;
}
