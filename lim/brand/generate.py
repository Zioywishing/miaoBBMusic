"""Rebuild the mathematical marks with python3 brand/generate.py."""
from cmath import exp
from math import pi
from pathlib import Path

HERE = Path(__file__).resolve().parent
TURN = exp(2j * pi / 3)


def axes():
    # Isometric projection of one L in the plane spanned by u and v.
    u = 96 * exp(-1j * pi / 6)
    v = u / TURN
    g, w = .055, .34
    corners = [(1, g), (g, g), (g, g+w), (1-w, g+w), (1-w, 1), (1, 1)]
    return [[(x*u + y*v) * TURN**k for x, y in corners] for k in range(3)]


def loop():
    # One folded strip in barycentric coordinates of the equilateral triangle.
    w, gap = .10, .048
    outer = w + gap
    inner = outer + w
    end = 1 - outer
    cut = 1 - inner - gap
    strip = [(outer, 0), (end, 0), (end-w, w), (inner, w),
             (inner, cut-inner), (outer, cut-outer), (outer, w), (gap, w)]
    a = 123j
    b, c = a * TURN, a * TURN**2
    points = [(1-x-y)*a + x*b + y*c for x, y in strip]
    # Centre the bounding box, not the centroid.
    offset = -a * (1 - 3*outer) / 4
    return [[z * TURN**k + offset for z in points] for k in range(3)]


def num(x):
    return f'{x:.4f}'.rstrip('0').rstrip('.') or '0'


def contours(polygons):
    return ['M' + ' L'.join(f'{num(p.real)} {num(p.imag)}' for p in poly) + ' Z'
            for poly in polygons]


def mark(file, title, polygons):
    paths = '\n'.join(f'  <path d="{d}"/>' for d in contours(polygons))
    file.write_text(
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="-110 -110 220 220" '
        'width="512" height="512" fill="#141518">\n'
        f'  <title>{title}</title>\n'
        '  <style>@media (prefers-color-scheme: dark) { svg { fill: #F2F1ED } }</style>\n'
        f'{paths}\n</svg>\n', encoding='utf-8')


def shell_icons(polygons):
    # Keep the Web entry self-contained within shells/web.
    shells = HERE.parent / 'shells'
    mark(shells / 'web/favicon.svg', 'VERRE · 回环', polygons)

    # 108 dp adaptive icon, centred on the triangle's circumcentre.
    # All vertices fit inside Android's 33 dp safe radius.
    res = shells / 'android/app/src/main/res'
    fg = res / 'drawable/verre_foreground.xml'
    fg.parent.mkdir(exist_ok=True)
    paths = ' '.join(contours(polygons))
    fg.write_text(f'''<vector xmlns:android="http://schemas.android.com/apk/res/android"
    android:width="108dp" android:height="108dp"
    android:viewportWidth="380" android:viewportHeight="380">
    <group android:translateX="190" android:translateY="207.097">
        <path android:fillColor="#F2F1ED" android:pathData="{paths}" />
    </group>
</vector>
''', encoding='utf-8')


if __name__ == '__main__':
    mark(HERE / 'lim.svg', 'LIM · 三向', axes())
    shell_icons(loop())
