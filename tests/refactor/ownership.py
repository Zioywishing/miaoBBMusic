"""Index potential state and lifecycle sites. An index is not a migration proof.

Run with --out DIR and the Tree-sitter versions in ownership-requirements.txt.
The smaller --check gate needs only the Python standard library.
"""
import argparse
from collections import Counter
import hashlib
import importlib
import json
from pathlib import Path
import re
import subprocess

ROOT = Path(__file__).resolve().parents[2]
LANG = dict(rs="rust", ts="typescript", java="java", c="c", cpp="cpp",
            h="cpp", hpp="cpp", js="javascript", mjs="javascript")
DECL = {"field_declaration", "public_field_definition", "static_item",
        "field_definition", "property_declaration", "property_signature"}
WRITE = {"assignment_expression", "compound_assignment_expr", "augmented_assignment_expression",
         "update_expression", "assignment_pattern"}
SCOPES = {"method_definition", "method_declaration", "function_declaration", "constructor_declaration",
          "function_item", "function_definition", "function_expression", "arrow_function", "closure_expression"}
TYPES = {"struct_item", "impl_item", "class_declaration", "class_specifier", "class_body",
         "enum_item", "type_alias_declaration", "interface_declaration", "mod_item"}
MUTATORS = re.compile(r"^(?:put|set|save|reset|write|commit|merge|patch|mutate|insert|remove|extend|add|push|pop|take|replace|"
                      r"append|prepend|clear|apply|update|delete|swap|discard|truncate|drop|retain|sort|cancel|abort|send|"
                      r"drain|flush|toggle|open|close|invalidate|dispose|start|stop|init|fetch|store|dispatch|resize|poll|"
                      r"erase|assign|emplace|post|publish|load|release|lock|sync|resolve|reject|consume|fill|splice|shift|unshift|"
                      r"bind|connect|disconnect|destroy|transition|refresh|select|finish|submit|restore|reset|stage|edit)(?:_|[A-Z]|$)")
LIFECYCLE = re.compile(r"^(?:on[A-Z]|on_|receive|tick|poll|handle|complete|release|dispatch|close|dispose|drop|"
                       r"destroy|cancel|reset|invalidate|abort|finish|open|start|stop|mount|revoke|unmount|resolve|"
                       r"clear|disconnect|connect|update|run|setup|accept|callback|launch|deliver|shutdown|teardown|"
                       r"reject|attach|detach|resume|restore|refresh|reconnect|enter|leave|send|retry)")
DOMAINS = [
    ("session-settings", r"session|[sS]etting|[pP]reference|account|auth|login"),
    ("documents", r"[dD]ocument|backup|import|[fF]ile[s.]"),
    ("update", r"[uU]pdate"),
    ("downloads", r"[dD]ownload|offline"),
    ("plugins", r"[mM][bB][xX]|extension|Extension|plugin|Plugin|^extensions/"),
    ("inbox", r"inbox|message"),
    ("social", r"social|discussion|composer|following|comment|dynamic"),
    ("library", r"library|favorite|history|tile_menu|tileMenu"),
    ("discovery", r"search|suggestion|discovery|tiles|ranking"),
    ("detail", r"watch|catalog|detail|/resume"),
    ("queue", r"queue|practice"),
    ("tracks", r"tracks|danmaku|lyrics|subtitle"),
    ("live", r"live|Live"),
    ("playback", r"player|playback|Player|Playback|media|Media|audio|Audio|decoder|video|stream|drawer|controls"),
    ("navigation", r"route|navigation|tab|cache|chrome"),
    ("overlays", r"popup|overlay|toast|modal|menu|notice"),
    ("writes", r"write|reaction|receipt|mutation|operation|optimistic"),
    ("input", r"gesture|ime\.|shortcuts|keyboard|input|editor|focus|[tT]ouch"),
    ("view", r"render|views|images|cover|scene|gesture|motion|glass|thumb|icon|components|ui\.rs|gpu|shell\.ts"),
    ("platform", r"shells/|android|desktop|platform|[bB]ridge"),
    ("services", r"src/(?:core|host)/"),
    ("application", r".*"),
]
DOMAINS = [(name, re.compile(regex)) for name, regex in DOMAINS]


def git(*args):
    return subprocess.check_output(["git", *args], cwd=ROOT).decode().strip()


def domain(path, key=""):
    # A field can identify a domain even in the shared App/Activity adapters.
    name = re.sub(r'^(?:this|self)\.', '', key).split('.')[0]
    for label, pattern in DOMAINS[:-1]:
        if pattern.search(name):
            return label
    return next(label for label, pattern in DOMAINS if pattern.search(path))


def read(node):
    return node.text.decode(errors="replace") if node else ""


def short(node):
    return " ".join(read(node).split())[:128]


def inspect_tree(path, root):
    test_file = bool(re.search(r"(?:^|/)(?:tests?|examples|frameTest|androidTest|test_driver)(?:/|\.)|\.test\.", path))
    pending = [(root, "", "", test_file)]
    while pending:
        node, owner, fn, test = pending.pop()
        typ = node.type
        if typ in TYPES | SCOPES:
            prev = node.prev_named_sibling
            while prev and prev.type == "attribute_item":
                test |= bool(re.search(r"\b(?:test|bench)\b", read(prev)) and "not(test)" not in read(prev))
                prev = prev.prev_named_sibling
            name = short(node.child_by_field_name("name") or node.child_by_field_name("type")
                         or node.child_by_field_name("declarator"))
            if typ in TYPES:
                owner = name or owner
            elif not name and typ == "arrow_function":
                fn = short(node.parent.child_by_field_name("name")) or fn
            else:
                fn = name or fn
        site, target = "", ""
        if typ in DECL:
            site, target = "field", short(node.child_by_field_name("name") or node.child_by_field_name("declarator") or node)
        elif typ in WRITE:
            site, target = "write", short(node.child_by_field_name("left") or node.child_by_field_name("argument") or node)
        elif typ in {"lexical_declaration", "variable_declaration", "local_variable_declaration", "let_declaration"}:
            if re.search(r"^((?:pub )?(?:let mut|let |var )|const .*(?:new |signal\(|create[A-Z]))", short(node)):
                site, target = "binding", short(node)
        elif typ in {"call_expression", "method_invocation", "macro_invocation"}:
            callee = node.child_by_field_name("function") or node.child_by_field_name("name") or node.child_by_field_name("macro")
            dest = short(callee)
            if MUTATORS.match(re.split(r"::|\.|->", dest)[-1]) or "&mut " in short(node) or dest in {"thread_local", "lazy_static"}:
                site, target = "effect", short(node)
        elif typ in SCOPES and LIFECYCLE.match(fn):
            site, target = "lifecycle", fn
        elif typ in {"switch_case", "match_arm", "switch_label"}:
            site, target = "branch", short(node.child_by_field_name("pattern") or node.child_by_field_name("value") or node)
        elif typ == "ERROR" or node.is_missing:
            site, target = "parse-gap", short(node)
        if site:
            yield dict(line=node.start_point.row + 1, column=node.start_point.column + 1,
                       owner=owner, function=fn, kind=site, target=target, test=test,
                       domain=domain(path, target if site in ("field", "write", "effect") else ""))
        pending.extend((c, owner, fn, test) for c in reversed(node.named_children))


def index(out):
    from tree_sitter import Language, Parser
    parsers = {}
    files = git("ls-files", "--cached", "--others", "--exclude-standard", "-z").rstrip("\0").split("\0")
    out.mkdir(parents=True, exist_ok=True)
    totals = Counter()
    paths = []
    with (out / "sites.jsonl").open("w") as stream:
        for path in files:
            item = ROOT / path
            if not item.is_file():
                continue
            data = item.read_bytes()
            lang = LANG.get(item.suffix[1:])
            counts = Counter()
            if lang:
                if lang not in parsers:
                    module = importlib.import_module("tree_sitter_" + lang)
                    grammar = module.language_typescript if lang == "typescript" else module.language
                    parsers[lang] = Parser(Language(grammar()))
                syntax = parsers[lang].parse(data)
                for site in inspect_tree(path, syntax.root_node):
                    counts[site["kind"]] += 1
                    stream.write(json.dumps(dict(file=path, **site), ensure_ascii=False) + "\n")
            paths.append(dict(file=path, lang=lang, sha256=hashlib.sha256(data).hexdigest(),
                              scope="framework" if path.startswith("lim/") else "project", sites=counts))
            totals.update(counts)
    report = dict(commit=git("rev-parse", "HEAD"), dirty=bool(git("status","--porcelain")),
                  totals=totals, files=paths)
    (out / "sources.json").write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
    print(report["commit"], len(paths), "files", sum(bool(p["lang"]) for p in paths), "parsed", dict(totals))


def check():
    # Specific regressions only. Do not treat passing these checks as ownership proof.
    failures = []
    rules = [
        (r'self\.(?:auth|settings)\s*=(?![=>])', {"src/app/session.rs"}),
        (r'\bself\.(?:generation|loading|fetching|appending)\s*=(?![=>])', {"src/app/router.rs","src/app/following.rs"}),
        (r'\bself\.modal\s*=(?![=>])', {"src/app/overlays.rs"}),
        (r'self\.screen\.route(?:\.params\[[^\n]+?\])?\s*=(?![=>])|&mut self\.screen\.route\.params', {"src/app/router.rs"}),
        (r'\bcall\(\s*&?\w+,\s*"settings\.update"', {"src/app/session.rs"}),
        (r'pick\.(?:cloud|local)\.', set()),
    ]
    for path in [ROOT / "src/app.rs", *(ROOT / "src/app").glob("*.rs"),
                 ROOT / "src/queue/store.rs", ROOT / "src/library/picker.rs"]:
        rel = path.relative_to(ROOT).as_posix()
        if path.name == "tests.rs":
            continue
        code = path.read_text().split("#[cfg(test)]\nmod tests")[0]
        for regex, allow in rules:
            if rel not in allow:
                for match in re.finditer(regex, code):
                    failures.append(f"{rel}:{code[:match.start()].count(chr(10))+1} {match.group(0)}")
    if failures:
        raise SystemExit("\n".join(failures))


if __name__ == "__main__":
    cli = argparse.ArgumentParser()
    cli.add_argument("--out", type=Path)
    cli.add_argument("--check", action="store_true")
    args = cli.parse_args()
    if args.out:
        index(args.out)
    if args.check:
        check()
    if not args.out and not args.check:
        cli.error("specify --out or --check")
