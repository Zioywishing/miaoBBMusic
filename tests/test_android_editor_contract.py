"""Contract test verifying Android native LimEditText applies caret/selection for all editors."""

from pathlib import Path
import re
import unittest

ROOT = Path(__file__).resolve().parents[1]
DISPATCHER = ROOT / "shells/android/app/src/main/java/com/miaobili/lim/HostCommandDispatcher.java"
PLATFORM_VIEW = ROOT / "src/app/platform_view.rs"


class AndroidEditorContractTest(unittest.TestCase):
    def test_host_command_dispatcher_applies_caret_for_non_comment_editors(self) -> None:
        src = DISPATCHER.read_text(encoding="utf-8")
        # Extract handleEditor method body up to createEditor.
        match = re.search(r"private void handleEditor\b.*?(?=private LimEditText createEditor\b)", src, re.S)
        self.assertIsNotNone(match, "handleEditor must exist in HostCommandDispatcher.java")
        body = match.group(0)
        # createEditor must receive caret/selectionBase or apply setSelection outside `if (comment)`.
        comment_block = re.search(r"if\s*\(\s*comment\s*\)\s*\{.*?\n\s*\}", body, re.S)
        body_without_comment = body.replace(comment_block.group(0), "") if comment_block else body
        self.assertRegex(
            body_without_comment,
            r"createEditor\([^)]*caret[^)]*\)|editor\.setSelection\(",
            "C2-02: HostCommandDispatcher.java must apply caret/selection for non-comment editors too",
        )

    def test_platform_view_never_hardcodes_zero_caret_for_non_comment_editors(self) -> None:
        src = PLATFORM_VIEW.read_text(encoding="utf-8")
        self.assertNotRegex(
            src,
            r"let\s+caret_utf16\s*=\s*if\s+comment\s*\{",
            "C2-02: platform_view.rs must compute caret/selection for all editors, not only comment",
        )


if __name__ == "__main__":
    unittest.main()
