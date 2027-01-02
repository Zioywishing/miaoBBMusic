"""Fail CI when the host capability boundary changes without an explicit review."""
from pathlib import Path
import re
import subprocess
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
        # Resolve the complete inferred object including all factory spreads.
        # A new method, even deep in a store, must not silently escape the contract.
        checker = """
          import ts from 'typescript';
          const cfg=ts.parseJsonConfigFileContent(ts.readConfigFile('tsconfig.json',ts.sys.readFile).config,ts.sys,process.cwd());
          const program=ts.createProgram(cfg.fileNames,cfg.options);
          const checker=program.getTypeChecker();
          const source=program.getSourceFile("app/main.ts");
          const mod=checker.getSymbolAtLocation(source);
          const sym=checker.getExportsOfModule(mod).find(s=>s.name==='bridge');
          const type=checker.getTypeOfSymbolAtLocation(sym,source);
          if(type.getStringIndexType()) throw new Error("open namespace");
          for (const key of type.getProperties()) {
            if (!checker.getTypeOfSymbolAtLocation(key,source).getCallSignatures().length)
              throw new Error("Non-callable bridge property "+key.name);
            console.log(key.name);
          }
        """
        installed = subprocess.check_output(["bun", "-e", checker], cwd=ROOT, text=True).splitlines()
        self.assertIn("Object.assign(globalThis, { __app: bridge })", source("app/main.ts"))
        root = "".join(source("app/App.ts").split())
        self.assertEqual(root.count("createOwners(newCapabilities(takePort()))"), 1)
        self.assertIn("exportconstbridge={...owners,", root)
        self.assertIn("const{selectors,...owners}=", root)
        # The view bridge has a fixed typed protocol outside the serialized domain port.
        surface = ["present", "update", "unmount", "startTexture", "focusChanged",
                   "beginViewportChange", "detachStage", "captureEditor",
                   "fireDeadline", "viewerTransition", "viewerGesture", "inspectPresentation"]
        self.assertCountEqual(installed, expected + surface)
        script = source("src/script.rs")
        for key in surface:
            self.assertIn(f'"{key}"', script)
        self.assertIn("Rc<LimJsRuntime>", source("src/bindings/mod.rs"))

    def test_imports_respect_page_ownership_and_have_no_cycles(self):
        # Include type imports and re-exports. The build generates finite search
        # keys from the same table as the Search page.
        graph = r"""
            import ts from "typescript";
            import path from "path";
            const root=path.resolve("app");
            const config=ts.parseJsonConfigFileContent(ts.readConfigFile("tsconfig.json", ts.sys.readFile).config,ts.sys,process.cwd());
            const program=ts.createProgram(config.fileNames,config.options);
            const graph={};
            // Inspect syntax before TS elides unused imports. Only explicit type
            // edges are exempt, including a list made entirely of type specifiers.
            function checkRuntimeImports(f,file) {
              function typeList(list) {
                return list?.elements?.length && list.elements.every(e=>e.isTypeOnly);
              }
              function visit(n) {
                let target;
                if(ts.isImportDeclaration(n)) {
                  const c=n.importClause;
                  if(c?.isTypeOnly || (!c?.name && typeList(c?.namedBindings)))return;
                  target=n.moduleSpecifier;
                } else if(ts.isExportDeclaration(n)) {
                  if(n.isTypeOnly || typeList(n.exportClause))return;
                  target=n.moduleSpecifier;
                } else if(ts.isImportEqualsDeclaration(n) && !n.isTypeOnly &&
                          ts.isExternalModuleReference(n.moduleReference)) {
                  target=n.moduleReference.expression;
                } else if(ts.isCallExpression(n) && (n.expression.kind===ts.SyntaxKind.ImportKeyword ||
                          (ts.isIdentifier(n.expression) && n.expression.text==='require'))) {
                  target=n.arguments[0];
                  if(!target || !ts.isStringLiteralLike(target))
                    throw new Error(file+' cannot verify dynamic dependency '+n.getText(f));
                }
                // Bun provides bun:test at runtime without a file on disk.
                // Still visit every other dependency in the same test module.
                if(target && ts.isStringLiteralLike(target) &&
                   !(file.endsWith('.test.ts') && target.text==='bun:test')) {
                  const mod=ts.resolveModuleName(target.text,f.fileName,config.options,ts.sys).resolvedModule;
                  if(!mod)throw new Error(file+' '+target.text);
                  const dep=path.relative(root,mod.resolvedFileName);
                  if(/^(components|layouts|features)\//.test(dep))console.log('runtime',file,dep);
                }
                ts.forEachChild(n,visit);
              }
              visit(f);
            }
            for(const f of program.getSourceFiles()) {
              const file=path.relative(root,f.fileName)
              if(file.startsWith('stores/') || (file.startsWith('domain/') && !file.endsWith('.test.ts')))
                checkRuntimeImports(f,file);
              if(file.startsWith("..")||file.endsWith(".test.ts")) continue;
              const deps=graph[file]=new Set();
              function visit(n) {
                let literal;
                if(ts.isImportDeclaration(n)||ts.isExportDeclaration(n))literal=n.moduleSpecifier;
                if(ts.isImportTypeNode(n))literal=n.argument.literal;
                if(ts.isCallExpression(n)&&n.expression.kind===ts.SyntaxKind.ImportKeyword)literal=n.arguments[0]
                if(literal&&ts.isStringLiteral(literal)) {
                  const module=ts.resolveModuleName(literal.text,f.fileName,config.options,ts.sys).resolvedModule;
                  if(!module)throw new Error(file+' '+literal.text)
                  const next=path.relative(root,module.resolvedFileName);
                  if(!next.startsWith('..')) deps.add(next);
                }
                ts.forEachChild(n,visit)
              }
              visit(f);
            }
            let seen=new Set();
            function scan(node,stack=[]) {
             if(stack.includes(node)){console.log('cycle',stack.slice(stack.indexOf(node)),node); return;}
             if(seen.has(node))return;
             seen.add(node)
             for(const dep of graph[node]) {
               if(dep.startsWith('pages/') && !(node.startsWith('pages/'+dep.split('/')[1]+'/')||['App.ts','createOwners.ts','router/pages.ts','router/cli.ts'].includes(node)))console.log('private',node,dep);
               if(/^(contracts|native|components|services|theme|composables|types)\//.test(node)&&/^(layouts|features|stores|router\/(?!routes\.ts))\//.test(dep))console.log('edge',node,dep);
               scan(dep,[...stack,node])
             }
            }
            Object.keys(graph).forEach(n=>scan(n));if(!seen.has("App.ts"))throw new Error("missing root");
        """
        issues = subprocess.check_output(["bun", "-e", graph], cwd=ROOT, text=True)
        self.assertEqual(issues, "")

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
