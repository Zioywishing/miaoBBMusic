"""Fail CI when the host capability boundary changes without an explicit review."""
from pathlib import Path
import re
import unittest

from PIL import Image
from refactor.paired import paired
from refactor.replay import compare


ROOT = Path(__file__).resolve().parents[1]


def source(name):
    return (ROOT / name).read_text()


class VMContract(unittest.TestCase):
    def test_native_port_has_no_generic_method_or_platform_handle(self):
        operations = {"suggest", "unread", "readSystem", "cancel"}
        definitions = source("src/bindings/tasks.rs").split("#[cfg(test)]", 1)[0]
        native = re.findall(r'\btable\s*\.set\(\s*"([^"]+)"', definitions)
        self.assertCountEqual(native, operations)
        port = source("app/native/tasks.ts").split("interface Port {", 1)[1].split("}", 1)[0]
        self.assertCountEqual(re.findall(r"^\s*(\w+)\(", port, re.M), operations)
        self.assertNotRegex(port, r"(?i)\b(path|url|token|cookie|headers|method|any|unknown)\b")
        self.assertNotIn("pub fn call", source("src/bindings/mod.rs"))

    def test_shared_vm_entries_are_registered(self):
        rust = source("src/bindings/mod.rs")
        # Include the test-only entry group as well as every production group.
        # Reject non-literal declarations rather than silently skipping them.
        groups = re.findall(r"\bentry!\s*\(([^)]*)\)\s*;", rust)
        self.assertTrue(groups)
        self.assertEqual(len(groups), len(re.findall(r"\bentry!", rust)))
        for group in groups:
            self.assertRegex(group, r"^\s*\w+(?:\s*,\s*\w+)*\s*,?\s*$")
        expected = [name for group in groups for name in re.findall(r"\w+", group)]
        self.assertEqual(len(expected), len(set(expected)))
        bridge = source("app/main.ts").split("export const bridge = {", 1)[1].split("  update(", 1)[0]
        installed = re.findall(r"^  (\w+)(?:,|:)", bridge, re.M)
        self.assertIn("...createEvents(takePort())", bridge)
        installed.extend(re.findall(r"^    (\w+)\(", source("app/application/events.ts"), re.M))
        self.assertCountEqual(installed, expected)
        self.assertIn("Rc<LimJsRuntime>", source("src/bindings/mod.rs"))

    def test_media_and_headless_drivers_are_independent_of_ui_dispatch(self):
        for name in ("src/playback.rs", "src/android_playback.rs", "src/media/resolve.rs"):
            self.assertNotRegex(source(name).split("#[cfg(test)]")[0], r"crate::(?:catalog|library|app)::")
        for name in ("examples/transition.rs", "examples/perf.rs", "tests/host_driver.rs", "src/main.rs"):
            self.assertNotRegex(source(name), r"\b(?:Action|Route)::|\bmodel::")
        self.assertNotIn("pub mod model;", source("src/lib.rs"))
        self.assertNotIn("fn screen(", source("src/app/render.rs"))

    def test_only_mbx3_manifests_and_named_effect_parameters(self):
        import json
        packages = list((ROOT / "extensions/examples").rglob("plugin.json"))
        self.assertGreaterEqual(len(packages), 13)
        for path in packages:
            manifest = json.loads(path.read_text())
            self.assertEqual(manifest.get("api"), 3, path)
            self.assertNotIn("presetSlot", manifest.get("effect", {}))
            for param in manifest.get("parameters", []):
                self.assertFalse({"source", "slot"} & param.keys())
        self.assertNotIn("previous_settings", source("src/plugin_support.rs"))
        self.assertNotIn("AUDIO_PLUGIN_V1", source("extensions/sdk/java/com/miaobili/extension/AudioPluginService.java"))


class ReportChecks(unittest.TestCase):
    def test_rgba_comparison_includes_opaque_rgb_and_transparent_pixels(self):
        a = Image.new("RGBA", (4, 4))
        b = a.copy()
        b.putpixel((1, 1), (127, 0, 0, 0))
        b.putpixel((3, 2), (0, 0, 0, 128))
        self.assertEqual(compare(a, b), (2, (1, 1, 4, 3)))

    def test_resample_runs_together_and_refuse_rounded_zero(self):
        result = paired([1, 2, 4], [2, 4, 8])
        self.assertEqual(result["interval95"], [100, 100])
        self.assertIsNone(paired([0], [0])["ratio_pct"])
        with self.assertRaises(ValueError):
            paired([1, 2], [1])
