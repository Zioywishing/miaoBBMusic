"""Offline tests for the refactor evidence tools. No builds or private data required."""
import io
import json
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import Mock, patch
from zipfile import ZipFile

from refactor import compat
from refactor import coverage as c


RUST = """running 2 tests
test queue::tests::move_item ... ok
test player::pcm ... ignored, needs libmpv
test result: ok. 1 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.12s
"""
BUN = """app/test.test.ts:
(pass) B05 > preserves order [1.20ms]
 1 pass
 0 fail
Ran 1 test across 1 file. [1.4ms]
"""


class RawReports(unittest.TestCase):
    def test_rust_requires_nonempty_complete_unambiguous_runs(self):
        cases = c.rust_cases(RUST)
        self.assertEqual(cases["queue::tests::move_item"], ("ok", 2))
        self.assertEqual(cases["player::pcm"], ("ignored", 3))
        for bad in ("", "foo: test", RUST.split("test result:")[0], RUST + RUST,
                    RUST.replace("1 passed", "2 passed"), RUST.replace("... ok", "... FAILED"),
                    "running 0 tests\ntest result: ok. 0 passed; 0 failed; 0 ignored;"):
            with self.subTest(log=bad), self.assertRaises(ValueError):
                c.rust_cases(bad)

    def test_bun_path_and_full_title(self):
        cases = c.bun_cases(BUN)
        self.assertEqual(cases, {("app/test.test.ts", "B05 > preserves order"): 2})
        self.assertIsNone(c.find_case("app/other.test.ts", "preserves order", cases, True))
        for bad in ("", BUN + BUN, BUN.replace("0 fail", "1 fail"),
                    BUN.replace("1 pass", "2 pass"), BUN.split("Ran")[0],
                    BUN.replace("(pass)", "(skip)")):
            with self.subTest(log=bad), self.assertRaises(ValueError):
                c.bun_cases(bad)

    def test_changed_assertions_do_not_inherit_a_name(self):
        row = dict(source="src/queue/tests.rs", line=1, id="rust-test:src/queue/tests.rs@1")
        src = "#[test]\nfn move_item() {\n    assert_eq!(queue(), 7);\n}"
        cases = c.rust_cases(RUST)
        self.assertTrue(c.test_evidence(row, src, src, cases, cases)[0])
        for other in ("", src.replace("7", "8"), src + "\n" + src):
            self.assertIsNone(c.test_evidence(row, src, other, cases, cases)[0])
        for invalid in (dict(cases, move_item=("ok", 5)), {"other::move_item": ("ok", 7)}):
            self.assertIsNone(c.test_evidence(row, src, src, cases, invalid)[0])

    def test_ignore_attribute_does_not_count_as_run(self):
        src = '#[tokio::test]\n#[ignore = "requires ffmpeg"]\nasync fn pcm() {\n    assert!(pcm_ok());\n}'
        row = dict(source="src/player.rs", line=2, id="ignored:src/player.rs@2")
        cases = c.rust_cases(RUST)
        done = {"player::pcm": ("ok", 32)}
        self.assertIsNone(c.test_evidence(row, src, src, cases, done)[0])
        self.assertIsNone(c.test_evidence(row, src, src, done, cases)[0])
        self.assertEqual(c.test_evidence(row, src, src, done, done)[0][:3], ("player::pcm", 32, 32))
        self.assertIsNone(c.test_evidence(row, src, src.split("\n", 2)[2], done, done)[0])

    def test_zero_delta_alone_does_not_prove_pixel_equivalence(self):
        item = dict(input=["--route", "home"], rgba="aa", pixels=0, bbox=None)
        ref = item, 1
        self.assertEqual(c.compare_pixels(ref, ref), "equal")
        self.assertEqual(c.compare_pixels(ref, None), "missing")
        for changes in (dict(rgba="bb"), dict(input=["--dark"]), dict(pixels=1),
                        dict(bbox=[0, 0, 1, 1]), dict(pixels=False)):
            self.assertNotEqual(c.compare_pixels(ref, (dict(item, **changes), 5)), "equal")

    def test_tablet_exit_and_real_checks(self):
        self.assertEqual(c.tablet_result("navigation", 0, "PASS first\nPASS last\n"),
                         ("observed", ["first", "last"]))
        self.assertEqual(c.tablet_result("navigation", 1, "PASS first")[0], "fail")
        self.assertEqual(c.tablet_result("navigation", 0, "")[0], "unverified")
        self.assertEqual(c.tablet_result("navigation", 0, "PASS a\nTraceback")[0], "fail")
        self.assertEqual(c.tablet_result("ime", 0, "PASS first")[0], "unverified")
        self.assertEqual(c.tablet_result("ime", 0, "LIM IME PASS 96 checks")[0], "observed")

    def test_gradle_alone_is_insufficient(self):
        gradle = "> Task :app:assembleFixtures\nBUILD SUCCESSFUL in 10s"
        self.assertIsNone(c.apk_variant(gradle))
        full = './shells/android/build-android.sh "$1"\nFinished dev profile\n' + gradle
        self.assertEqual(c.apk_variant(full), "fixtures")
        self.assertIsNone(c.apk_variant(full + "\nBUILD FAILED"))


class Provenance(unittest.TestCase):
    def test_pair_needs_frozen_beta_and_fresh_candidate(self):
        with tempfile.TemporaryDirectory() as d, patch.object(c, "OUT", Path(d).resolve()):
            old, new = (c.OUT / name / "check.log" for name in ("base", "candidate"))
            for file in old, new:
                file.parent.mkdir()
                file.write_text("ok")
            current = dict(clean=True, head="a" * 40)
            stamp = dict(candidate=current["head"], reports="candidate", base=c.BASE,
                         since=new.stat().st_mtime_ns, frozen={old.name: c.digest(old)})
            def check(*paths):
                return c.paired_eligible(stamp, current, "candidate", paths)
            self.assertTrue(check(old, new))
            self.assertFalse(check(old))
            stamp["since"] += 1
            self.assertFalse(check(old, new))
            stamp["since"] -= 1
            old.write_text("changed")
            self.assertFalse(check(old, new))
            old.unlink()
            self.assertFalse(check(old, new))

    def test_stale_dirty_preview_or_mismatched_evidence_cannot_pass(self):
        current = dict(clean=True, head="a" * 40)
        stamp = dict(candidate=current["head"], reports="candidate", base=c.BASE, since=100)
        file = Mock()
        file.stat.return_value = SimpleNamespace(st_mtime_ns=101)
        file.resolve.return_value = c.OUT / "candidate/check.log"
        self.assertTrue(c.eligible(stamp, current, "candidate", [file]))
        self.assertFalse(c.eligible(stamp, current, "candidate", []))
        self.assertFalse(c.eligible(None, current, "candidate", [file]))
        self.assertFalse(c.eligible(stamp, current, "preview", [file]))
        for change in (dict(head=c.BASE), dict(clean=False), dict(head="b" * 40)):
            self.assertFalse(c.eligible(stamp, dict(current, **change), "candidate", [file]))
        file.stat.return_value = SimpleNamespace(st_mtime_ns=99)
        self.assertFalse(c.eligible(stamp, current, "candidate", [file]))
        self.assertEqual(c.status(True, False), "observed")
        self.assertEqual(c.status(False, True), "unverified")

    def test_plan_groups_are_not_optional(self):
        report = object.__new__(c.Report)
        report.flows, report.mapping, report.version = {}, {}, {}
        report.compat = None
        report.screens, report.beta_inputs, report.inputs, report.tagged = [c.index() for _ in range(4)]
        report.scenarios()
        for group in [f"B{i:02d}" for i in range(1, 34)] + "P01 P02 P03 S01 S02 S03 V01 M01 M02 D01".split():
            self.assertEqual(report.flows[group]["status"], "unverified")
        self.assertEqual(len([k for k in report.flows if k.startswith("entry/")]), 9)
        self.assertIn("B33/late", report.flows)

    def test_dynamic_actions_keep_distinct_roles(self):
        src = {
            "src/queue/drawer.rs": 'fn handle() {\n "queue.up" => {}\n}\nrun("queue.up");',
            "src/app/extensions.rs": 'fn extension_action() {\n "enable" | "disable" => {}\n}',
            "src/app/tests.rs": 'run("ui.fake");',
            "src/app.rs": 'fn run(key: &str) { Action::Run(key, v) }',
            "app/player/queue.ts": "case 'queue.move': break;",
            "extensions/examples/foo/main.ts": "ctx.player.action('rewind', f);",
        }
        prod, cons, tests, sites, _ = c.static_scan(src)
        self.assertIn("queue.up", prod)
        self.assertIn("queue.up", cons)
        self.assertIn("extension.disable", cons)
        self.assertIn("queue.move", cons)
        self.assertIn("ui.fake", tests)
        self.assertNotIn("ui.fake", prod)
        self.assertIn("registration", sites.values())
        self.assertIn("dynamic-argument", sites.values())
        self.assertEqual(c.classify([], [], [1], [], []), "test-only-reference")
        self.assertEqual(c.classify([1], [], [], [], [1]), "producer-only")
        self.assertEqual(c.classify([], [1], [], [], []), "consumer-only")
        self.assertEqual(c.classify([1], [1], [], [1], []), "visible-only")
        self.assertEqual(c.classify([1], [1], [], [], []), "untriggered")

    def test_trace_keeps_multiplicity_and_order_without_payloads(self):
        folder = c.OUT / "base"
        path = folder / "watch/events.jsonl"
        events = [{"kind": "input", "action": "queue.next", "op": "secret"},
                  {"kind": "input", "op": "secret"},
                  {"kind": "input", "action": "queue.next"},
                  {"kind": "pass", "state": {"targets": [["queue.next", {"body": "secret"}],
                                                          ["queue.next", {}]]}}]
        with patch.object(Path, "rglob", return_value=[path]), patch.object(c, "digest", return_value="test"), \
                patch.object(c, "jsonl", return_value=events):
            hits, inputs, logs = c.trace(folder)
        self.assertEqual([i[1] for i in inputs["queue.next"]], [1, 3])
        self.assertEqual(inputs["(unnamed)"][0][1], 2)
        self.assertEqual([i[2] for i in hits["queue.next"]], [0, 1])
        self.assertNotIn("secret", json.dumps([hits, inputs, logs]))


class Fixture(unittest.TestCase):
    def test_mbx_archive_generation_and_identity(self):
        def archive(api, id_=compat.PLUGIN):
            stream = io.BytesIO()
            with ZipFile(stream, "w") as z:
                z.writestr("plugin.json", json.dumps(dict(api=api, id=id_)))
                z.writestr("assets/filter.js", b"fixture bytes")
            return stream

        for api in (2, 3):
            members = compat.package_files(archive(api), api, "gain")
            self.assertEqual(set(members), {"plugin.json", "assets/filter.js"})
            for invalid in (archive(5 - api), archive(api, "other"), archive(str(api))):
                with self.assertRaises(ValueError):
                    compat.package_files(invalid, api, "gain")

    def test_independent_plugin_grants_and_values(self):
        with patch.object(compat, "digest", side_effect=lambda p: p.as_posix()), \
                patch.object(compat, "package_files", return_value={}):
            old, _ = compat.plugin_fixture(Path("."), 2)
            new, _ = compat.plugin_fixture(Path("."), 3)
            alt, _ = compat.plugin_fixture(Path("."), 3, "gain")
        old_grant = json.loads(old["mbx/enabled.json"])
        new_grant = json.loads(new["mbx3/enabled.json"])
        changed = json.loads(alt["mbx3/enabled.json"])
        for name, plugin in compat.PACKAGES.items():
            self.assertEqual(old_grant[plugin]["revision"], "mbx/" + name + ".mbx")
            self.assertEqual(new_grant[plugin]["revision"], "mbx3/" + name + ".mbx")
            self.assertEqual(old_grant[plugin]["values"], new_grant[plugin]["values"])
        self.assertNotEqual(changed[compat.PLUGIN]["values"], new_grant[compat.PLUGIN]["values"])
        self.assertEqual(changed[compat.CONTROLLER], new_grant[compat.CONTROLLER])
        self.assertNotEqual(old[f"mbx-controllers/{compat.CONTROLLER}.json"],
                            new[f"mbx3/controllers/{compat.CONTROLLER}.json"])

    def test_old_single_store_evidence_is_rejected(self):
        report = object.__new__(c.Report)
        report.compat, report.variant = Path("compat-old"), "candidate"
        report.register = Mock(return_value="result.json")
        previous = dict(base=c.BASE, variant="candidate", platform="linux-fixture",
                        network="seccomp", status="pass", failures=[])
        with patch.object(c, "read", return_value=json.dumps(previous)):
            with self.assertRaisesRegex(ValueError, "obsolete single-store"):
                report.d01()

    def test_no_mbx3_credit_if_old_store_changes_or_old_parameters_are_used(self):
        def expected(root, api, control=None):
            return {}, {"mbx" + str(api): control or "initial"}

        def actual(path):
            stage = path.parent.name
            item = {"mbx2": "initial"}
            if stage.startswith("control-"):
                item["mbx2"] = stage.split("-")[-1]
            if "candidate" in stage or "rollback" in stage:
                item["mbx3"] = stage.split("-")[-1] if "control-" in stage else "initial"
            return item

        frames = {}
        for name in compat.PACKAGES:
            frames["reference/" + name] = "positive"
            frames[f"control-{name}/{name}"] = frames[f"candidate-control-{name}/{name}"] = "negative"
        with patch.object(compat, "plugin_fixture", side_effect=expected), \
                patch.object(compat, "protected_files", side_effect=actual) as files:
            c.verify_plugin_stores(Path("."), Path("."), frames)
            with self.assertRaisesRegex(ValueError, "control mismatch"):
                c.verify_plugin_stores(Path("."), Path("."), {**frames, "candidate-control-gain/gain": "positive"})
            files.side_effect = lambda p: {**actual(p), "mbx2": "overwritten"} if p.parent.name == "candidate" else actual(p)
            with self.assertRaisesRegex(ValueError, "store mismatch"):
                c.verify_plugin_stores(Path("."), Path("."), frames)

    def test_old_keys_are_not_silently_pre_migrated(self):
        settings = compat.fixture()["settings"]
        self.assertTrue(settings["autoNext"] and settings["subtitleEnabled"])
        for key in ("showSubtitles", "autoPlayNext", "showSearchHistory", "preferredVideoQualityWifi"):
            self.assertNotIn(key, settings)
        numbers = settings["d01Unknown"]["opaque"]
        self.assertEqual(json.loads(compat.encode(numbers))[:3], [2**53 + 1, 2**64 - 1, -2**63])
        self.assertNotEqual(compat.encode(numbers), compat.encode(json.loads(
            compat.encode(numbers), parse_int=float)))

    def test_separate_fixture_and_offline_identity(self):
        a, b = compat.fixture(), compat.fixture()
        a["settings"]["autoNext"] = False
        self.assertTrue(b["settings"]["autoNext"])
        self.assertNotIn("bilibili_session", b)
        item = b[compat.OFFLINE]["items"][0]
        self.assertEqual(item["id"], compat.ENTRY)
        self.assertEqual(item["downloadedBytes"], len(compat.PAYLOAD))
        self.assertEqual(Path(item["id"]).name, item["id"])


if __name__ == "__main__":
    unittest.main()
