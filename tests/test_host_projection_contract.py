"""Wave 6 contract tests for 0.4.0 baseline verification & host/UI static invariants."""

from __future__ import annotations

import ast
import importlib.util
from pathlib import Path
import re
import sys
import unittest

ROOT = Path(__file__).resolve().parents[1]
VERIFY_BASELINE = ROOT / "tests" / "verify_040_baseline.py"
SEARCH_VIEW = ROOT / "app" / "pages" / "Search" / "view.ts"
RENDER_RS = ROOT / "src" / "app" / "render.rs"
COLLECTION_TEST = ROOT / "app" / "pages" / "Collection" / "collection.test.ts"

APPROVED_BASELINE_REL_DIRS = (
    "artifacts/ts-ui-w5/baseline/compare/actual",
    "artifacts/ts-ui-w4/baseline",
    "artifacts/ts-ui-w3/baseline-compare/actual",
    "artifacts/ts-ui-m2/baseline-compare/actual",
    "artifacts/ts-ui-m1/baseline",
    "artifacts/ts-ui-m0/baseline",
)

PROHIBITED_VIDEO_GLASS_PATTERNS = (
    re.compile(r"\bPixelCopy\b"),
    re.compile(r"\bsampleVideoGlass\b"),
    re.compile(r"\bvideoGlassSampler\b"),
    re.compile(r"\bcaptureVideoFrameForGlass\b"),
    re.compile(r"\bvideo_glass_sample\b"),
)


def _load_verify_module():
    spec = importlib.util.spec_from_file_location("verify_040_baseline", VERIFY_BASELINE)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"Unable to load module spec from {VERIFY_BASELINE}")
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module


class HostProjectionAndBaselineContractTest(unittest.TestCase):
    def test_verify_040_baseline_parses_and_enforces_golden_baseline_law(self) -> None:
        self.assertTrue(
            VERIFY_BASELINE.is_file(),
            f"Missing required baseline verifier script: {VERIFY_BASELINE}",
        )
        src = VERIFY_BASELINE.read_text(encoding="utf-8")
        # 1. Must parse cleanly as valid Python AST.
        ast.parse(src, filename=str(VERIFY_BASELINE))
        self.assertIn(
            "compare/reference",
            src,
            "verify_040_baseline.py must explicitly guard against compare/reference paths",
        )

        # 2. Load module and verify strict rejection of compare/reference and unapproved roots.
        try:
            mod = _load_verify_module()
        except ModuleNotFoundError as exc:
            if exc.name == "PIL":
                self.skipTest("Pillow (PIL) not installed in this Python environment")
            raise

        approved = tuple(Path(p).resolve() for _, p in mod.APPROVED_BASELINE_DIRS)
        expected = tuple((ROOT / rel).resolve() for rel in APPROVED_BASELINE_REL_DIRS)
        self.assertEqual(
            approved,
            expected,
            "APPROVED_BASELINE_DIRS must match the 6 approved 0.4.0 artifacts/ts-ui-* directories",
        )

        prohibited_paths = (
            ROOT / "artifacts/ts-ui-w5/baseline/compare/reference/390x844/home.png",
            ROOT / "artifacts/ts-ui-m2/baseline-compare/reference/1280x800/settings.png",
            ROOT / "artifacts/ts-ui-w3/baseline-compare/reference/1138x711/home.png",
            ROOT / "artifacts/compare/reference/home.png",
            ROOT / "artifacts/unapproved/home.png",
        )
        for bad_path in prohibited_paths:
            with self.assertRaises(
                ValueError,
                msg=f"assert_golden_baseline_path must reject prohibited path {bad_path}",
            ):
                mod.assert_golden_baseline_path(bad_path)

        # 3. Index real 0.4.0 baseline PNGs across approved directories (skip cleanly if absent in CI).
        present_dirs = [p for p in expected if p.is_dir()]
        if not present_dirs:
            self.skipTest("No artifacts/ts-ui-* baseline directories present in clean CI checkout")

        index = mod.index_golden_baselines(["390x844", "1138x711", "1280x800"])
        self.assertGreater(
            len(index),
            0,
            "index_golden_baselines must index real 0.4.0 baseline PNGs when artifacts are present",
        )
        for (size, case), entry in index.items():
            self.assertTrue(
                entry.path.is_file() and entry.path.suffix.lower() == ".png",
                f"Indexed baseline for ({size}, {case}) must be an existing PNG: {entry.path}",
            )
            norm = entry.path.as_posix().lower()
            self.assertNotIn("compare/reference", norm)
            self.assertNotIn("/reference/", norm)
            mod.assert_golden_baseline_path(entry.path)

    def test_search_view_has_zero_entrance_shift_constant(self) -> None:
        src = SEARCH_VIEW.read_text(encoding="utf-8")
        self.assertNotIn(
            "SEARCH_ENTRANCE_SHIFT_DP",
            src,
            "app/pages/Search/view.ts must not contain legacy SEARCH_ENTRANCE_SHIFT_DP (+8dp offset)",
        )

    def test_render_rs_has_zero_legacy_rust_search_pill_or_close_mounts(self) -> None:
        src = RENDER_RS.read_text(encoding="utf-8")
        self.assertNotIn(
            "mount_returning_search_pill",
            src,
            "src/app/render.rs must not contain legacy mount_returning_search_pill",
        )
        self.assertNotIn(
            "mount_leaving_search_close",
            src,
            "src/app/render.rs must not contain legacy mount_leaving_search_close",
        )

    def test_zero_pixel_copy_or_video_specific_glass_sampling_in_app_and_src(self) -> None:
        offenders: list[str] = []
        for root_dir in (ROOT / "app", ROOT / "src"):
            for path in root_dir.rglob("*"):
                if not path.is_file() or path.suffix not in {".ts", ".rs"}:
                    continue
                text = path.read_text(encoding="utf-8", errors="ignore")
                for pattern in PROHIBITED_VIDEO_GLASS_PATTERNS:
                    if pattern.search(text):
                        offenders.append(f"{path.relative_to(ROOT)} matched {pattern.pattern}")
        self.assertEqual(
            offenders,
            [],
            f"Universal GlassSurface law violated (video-specific glass/PixelCopy found): {offenders}",
        )

    def test_collection_test_uses_top_level_initial_scroll_y(self) -> None:
        src = COLLECTION_TEST.read_text(encoding="utf-8")
        self.assertIn(
            "initialScrollY:",
            src,
            "Collection/collection.test.ts must exercise top-level initialScrollY",
        )
        self.assertNotIn(
            "frame.initialScrollY",
            src,
            "Collection/collection.test.ts must not reference fake nested frame.initialScrollY",
        )
        self.assertNotRegex(
            src,
            r"frame\s*:\s*\{[^}]*\binitialScrollY\b",
            "Collection/collection.test.ts must not nest initialScrollY inside frame",
        )


if __name__ == "__main__":
    unittest.main()
