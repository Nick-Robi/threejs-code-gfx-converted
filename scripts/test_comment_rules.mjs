import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

import { checkSource, isCommitIssueOrMrPath } from "./comment_rules.ts";

const REPO_ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const SCRIPT_PATH = path.join(REPO_ROOT, "scripts", "comment_rules.ts");

test("comment_rules passes --strict on itself and its own test suite", () => {
  const out = execFileSync(
    process.execPath,
    [SCRIPT_PATH, "--strict", "--json", "scripts/comment_rules.ts", "scripts/test_comment_rules.mjs"],
    { cwd: REPO_ROOT, encoding: "utf8" },
  );
  const parsed = JSON.parse(out);
  assert.equal(parsed.valid, true);
  assert.equal(parsed.files_checked, 2);
  assert.deepEqual(parsed.violations, []);
});

test("catches line, block, jsdoc, docstring, lint suppression, and ticket comments", () => {
  const tsSample = [
    "const url = 'https://example.com//path/*ok*/';",
    "const re = /\\/\\*not a comment\\*\\//g;",
    "// ordinary line comment",
    "/* ordinary block comment */",
    "/** jsdoc comment */",
    "// eslint-disable-next-line no-console",
    "// WHY: fixes JIRA-421 race condition",
    "export const ok = url + re.source;",
  ].join("\n");

  const tsViolations = checkSource("product/web/src/sample.ts", tsSample, false);
  assert.deepEqual(
    tsViolations.map((v) => v.rule),
    [
      "no-line-comment",
      "no-block-comment",
      "no-jsdoc",
      "no-lint-suppression",
      "no-ticket-comment",
    ],
  );

  const pySample = [
    '"""Module docstring."""',
    "def calc(x: int) -> int:",
    '    """Function docstring."""',
    "    s = '''# not a comment'''",
    "    # ordinary python comment",
    "    return x + len(s)  # noqa: E501",
  ].join("\n");

  const pyViolations = checkSource("product/api/sample.py", pySample, false);
  assert.deepEqual(
    pyViolations.map((v) => v.rule),
    ["no-docstring", "no-docstring", "no-line-comment", "no-lint-suppression"],
  );
});

test("permits typed WHY rationale in every mode and all GEMINI.md exemptions", () => {
  const tsExempt = [
    "#!/usr/bin/env node",
    "// SPDX-License-Identifier: MIT",
    "// Copyright 2026 Studio",
    "/// <reference types=\"vite/client\" />",
    "// @ts-check",
    "// @ts-expect-error deliberate narrowing test",
    "// @generated DO NOT EDIT",
    "// NARRATIVE: checkout step two transition",
    "// SIGNAL: payment_sheet_armed",
    "// WHY(perf): 16 ms frame budget holds 60 Hz ProMotion scroll on iPhone and Safari",
    "export const tickMs = 1000 / 60;",
  ].join("\n");

  assert.deepEqual(checkSource("product/web/src/exempt.ts", tsExempt, false), []);
  assert.deepEqual(checkSource("product/web/src/exempt.ts", tsExempt, true), []);

  const pyExempt = [
    "#!/usr/bin/env python3",
    "# SPDX-License-Identifier: Apache-2.0",
    "# pyright: strict",
    "# type: ignore[import-untyped]",
    "# WHY(platform): POSIX fsync on a file does not persist its directory entry on Linux",
    "def ok() -> int:",
    "    return 1",
  ].join("\n");
  assert.deepEqual(checkSource("product/api/exempt.py", pyExempt, false), []);
});

test("checks GLSL, CSS, Shell, and skips Markdown/JSON/.gitignore", () => {
  const glslViolations = checkSource(
    "product/web/src/shaders/water.glsl",
    "#version 300 es\n// compute wave\nvoid main() {}\n",
    false,
  );
  assert.deepEqual(glslViolations.map((v) => v.rule), ["no-line-comment"]);

  const cssViolations = checkSource(
    "product/web/src/hud.css",
    ".hud { /* layout hack */ display: grid; }\n",
    false,
  );
  assert.deepEqual(cssViolations.map((v) => v.rule), ["no-block-comment"]);

  const shViolations = checkSource(
    "product/scripts/pack.sh",
    "#!/usr/bin/env bash\n# shellcheck disable=SC2086\necho hi\n",
    false,
  );
  assert.deepEqual(shViolations.map((v) => v.rule), ["no-lint-suppression"]);

  assert.deepEqual(checkSource("README.md", "# Heading\n<!-- comment -->\n", true), []);
  assert.deepEqual(checkSource("product/content/config.json", '{"url":"https://a//b"}\n', true), []);
  assert.deepEqual(checkSource(".gitignore", "# build outputs\ndist/\n", true), []);
});

test("CLI supports directory walk, --json output, and non-zero exit on violation", () => {
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "comment-rules-"));
  try {
    const cleanFile = path.join(tmpDir, "clean.ts");
    const badFile = path.join(tmpDir, "bad.ts");
    fs.writeFileSync(cleanFile, "export const value = 'https://studio.invalid//a';\n", "utf8");
    fs.writeFileSync(badFile, "// bad comment\nexport const n = 1;\n", "utf8");

    const okOut = execFileSync(process.execPath, [SCRIPT_PATH, "--json", cleanFile], {
      encoding: "utf8",
    });
    assert.equal(JSON.parse(okOut).valid, true);

    let failed = false;
    let errStdout = "";
    try {
      execFileSync(process.execPath, [SCRIPT_PATH, "--json", tmpDir], {
        encoding: "utf8",
        stdio: ["ignore", "pipe", "pipe"],
      });
    } catch (err) {
      failed = true;
      errStdout = String(err.stdout || "");
    }
    assert.equal(failed, true);
    const parsed = JSON.parse(errStdout);
    assert.equal(parsed.valid, false);
    assert.equal(parsed.files_checked, 2);
    assert.equal(parsed.violation_count, 1);
    assert.equal(parsed.violations[0].rule, "no-line-comment");
  } finally {
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
});

test("rejects numbered and prose ticket explanations in code, and allows them in commits, issues, and MRs", () => {
  const codeWithTickets = [
    "// Fixes APP-412 before shipping",
    "// Per the ticket, retry twice on timeout",
    "// WHY(spec): requested in the MR so old saves still deserialize",
    "// See the issue for why this delay exists",
    "// Tracked in Linear issue for scroll stutter",
    "// WHY(spec): RFC-8259 payloads stay UTF-8 under strict CSP headers",
    "export const retries = 2;",
  ].join("\n");

  const codeViolations = checkSource("product/web/src/net.ts", codeWithTickets, false);
  assert.deepEqual(
    codeViolations.map((v) => [v.line, v.rule]),
    [
      [1, "no-ticket-comment"],
      [2, "no-ticket-comment"],
      [3, "no-ticket-comment"],
      [4, "no-ticket-comment"],
      [5, "no-ticket-comment"],
    ],
  );
  assert.match(
    codeViolations[0].message,
    /A comment that explains any ticket belongs in the commit, the issue, or the MR/,
  );

  assert.equal(isCommitIssueOrMrPath(".git/COMMIT_EDITMSG"), true);
  assert.equal(isCommitIssueOrMrPath("MERGE_MSG"), true);
  assert.equal(isCommitIssueOrMrPath(".github/ISSUE_TEMPLATE/bug.yml"), true);
  assert.equal(isCommitIssueOrMrPath(".github/PULL_REQUEST_TEMPLATE/default.md"), true);
  assert.equal(isCommitIssueOrMrPath(".gitlab/merge_request_templates/feature.md"), true);
  assert.equal(isCommitIssueOrMrPath("product/web/src/net.ts"), false);

  assert.deepEqual(checkSource(".git/COMMIT_EDITMSG", "# Fixes APP-412 per the ticket\n", true), []);
  assert.deepEqual(checkSource(".github/ISSUE_TEMPLATE/bug.yml", "# Ticket details for JIRA-99\n", true), []);
  assert.deepEqual(checkSource("product/web/src/net.ts", codeWithTickets, true, "commit"), []);
  assert.deepEqual(checkSource("product/web/src/net.ts", codeWithTickets, true, "issue"), []);
  assert.deepEqual(checkSource("product/web/src/net.ts", codeWithTickets, true, "mr"), []);

  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "comment-rules-ctx-"));
  try {
    const ticketFile = path.join(tmpDir, "mr_note.ts");
    fs.writeFileSync(ticketFile, "// Per the ticket APP-412, keep legacy order\n", "utf8");
    const mrOut = execFileSync(
      process.execPath,
      [SCRIPT_PATH, "--strict", "--context", "mr", "--json", ticketFile],
      { encoding: "utf8" },
    );
    const parsed = JSON.parse(mrOut);
    assert.equal(parsed.valid, true);
    assert.equal(parsed.context, "mr");
    assert.equal(parsed.violation_count, 0);
  } finally {
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
});

test("GEMINI.md contains the 13-rule code-comment policy and automated enforcement rules", () => {
  const geminiMd = fs.readFileSync(path.join(REPO_ROOT, "GEMINI.md"), "utf8");
  assert.match(geminiMd, /Code says \*what\*/);
  assert.match(geminiMd, /WHY\(<kind>\):/);
  assert.match(geminiMd, /No block comments, no JSDoc, no docstrings/);
  assert.match(geminiMd, /A comment that explains any ticket belongs in the commit, the issue, or the MR\./);
  assert.match(geminiMd, /Lint suppression comments are not an exemption: fix the finding instead\./);
  assert.match(geminiMd, /WHY-Removed:/);
  assert.match(geminiMd, /scripts\/comment_rules\.ts/);
  assert.doesNotMatch(geminiMd, /Lint suppression comments instead\./);
});

test("handles nested template literals, control-flow regexes, and parenthesized Python triple strings", () => {
  const nestedTpl = [
    "const label = `outer ${`inner`} tail`;",
    "// real comment after nested template",
    "export const out = label;",
  ].join("\n");
  const nestedViolations = checkSource("product/web/src/tpl.ts", nestedTpl, false);
  assert.deepEqual(
    nestedViolations.map((v) => [v.line, v.rule]),
    [[2, "no-line-comment"]],
  );

  const regexAndDiv = [
    "if (ok) /foo[//]bar/.test(u);",
    "if (ok) /a[/*]b/.test(u);",
    "if (ok) { run(); } /foo[//]bar/.test(u);",
    "const ratio = (a + b) / 2; // division followed by comment",
  ].join("\n");
  const regexViolations = checkSource("product/web/src/regex.ts", regexAndDiv, false);
  assert.deepEqual(
    regexViolations.map((v) => [v.line, v.rule]),
    [[4, "no-line-comment"]],
  );

  const pySample = [
    "items = [",
    '    """not a docstring"""',
    "]",
    "call(",
    "    '''also not a docstring'''",
    ")",
    '"""Real docstring."""  # inline comment',
  ].join("\n");
  const pyViolations = checkSource("product/api/str_check.py", pySample, false);
  assert.deepEqual(
    pyViolations.map((v) => [v.line, v.rule]),
    [
      [7, "no-docstring"],
      [7, "no-line-comment"],
    ],
  );
});

test("CLI --staged and --diff work from subdirectories, handle spaced names, and skip ignored subtrees", () => {
  const tmpRepo = fs.mkdtempSync(path.join(os.tmpdir(), "comment-rules-git-"));
  const git = (args, cwd = tmpRepo) =>
    execFileSync("git", args, { cwd, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
  try {
    git(["init"]);
    git(["config", "user.email", "studio-test@example.invalid"]);
    git(["config", "user.name", "Studio Test"]);

    const srcDir = path.join(tmpRepo, "product", "web", "src");
    const ignoredDir = path.join(tmpRepo, "tools", "web-ecosystem", "ext");
    fs.mkdirSync(srcDir, { recursive: true });
    fs.mkdirSync(ignoredDir, { recursive: true });

    const baseFile = path.join(srcDir, "base.ts");
    fs.writeFileSync(baseFile, "export const v = 1;\n", "utf8");
    git(["add", "."]);
    git(["commit", "-m", "initial"]);

    const spacedBad = path.join(srcDir, "my file.ts");
    const vendoredFile = path.join(ignoredDir, "vendor.ts");
    fs.writeFileSync(spacedBad, "// staged violation\nexport const x = 2;\n", "utf8");
    fs.writeFileSync(vendoredFile, "// vendored comment\nexport const y = 3;\n", "utf8");
    git(["add", "."]);

    let stagedFailed = false;
    let stagedOut = "";
    try {
      execFileSync(process.execPath, [SCRIPT_PATH, "--staged", "--json"], {
        cwd: srcDir,
        encoding: "utf8",
        stdio: ["ignore", "pipe", "pipe"],
      });
    } catch (err) {
      stagedFailed = true;
      stagedOut = String(err.stdout || "");
    }
    assert.equal(stagedFailed, true);
    const stagedParsed = JSON.parse(stagedOut);
    assert.equal(stagedParsed.files_checked, 1);
    assert.equal(stagedParsed.violation_count, 1);
    assert.equal(stagedParsed.violations[0].rule, "no-line-comment");

    git(["commit", "-m", "add files"]);
    let diffFailed = false;
    let diffOut = "";
    try {
      execFileSync(process.execPath, [SCRIPT_PATH, "--diff", "HEAD~1", "--json"], {
        cwd: srcDir,
        encoding: "utf8",
        stdio: ["ignore", "pipe", "pipe"],
      });
    } catch (err) {
      diffFailed = true;
      diffOut = String(err.stdout || "");
    }
    assert.equal(diffFailed, true);
    const diffParsed = JSON.parse(diffOut);
    assert.equal(diffParsed.files_checked, 1);
    assert.equal(diffParsed.violation_count, 1);

    fs.writeFileSync(spacedBad, "export const x = 2;\n", "utf8");
    git(["add", "."]);
    const cleanStaged = execFileSync(process.execPath, [SCRIPT_PATH, "--staged", "--json"], {
      cwd: srcDir,
      encoding: "utf8",
    });
    assert.equal(JSON.parse(cleanStaged).valid, true);
  } finally {
    fs.rmSync(tmpRepo, { recursive: true, force: true });
  }
});

test("handles C++, C#, and Rust raw/verbatim string literals, lifetimes, and digit separators", () => {
  const cppSample = [
    'const char* a = R"(http://example.invalid//path /* not a comment */)";',
    'const char* b = R"delim(fake )" // still raw',
    "/* still raw */)delim\";",
    'const char* c = u8R"tag(\\")tag"; // real cpp line comment',
    "const int n = 1'000'000; /* real cpp block comment */",
  ].join("\n");
  const cppViolations = checkSource("product/desktop/src/telemetry.cpp", cppSample, false);
  assert.deepEqual(
    cppViolations.map((v) => [v.line, v.rule]),
    [
      [4, "no-line-comment"],
      [5, "no-block-comment"],
    ],
  );

  const csharpSample = [
    'var a = @"C:\\assets\\//not a comment /* not block */";',
    'var b = @"C:\\trailing\\slash\\"; // real cs comment after backslash',
    'var c = $@"escaped "" // still verbatim "" tail";',
    'var d = @$"line1',
    '// still verbatim on line 5";',
    'var e = """raw // not comment /* not block */""";',
    "/* real cs block comment */",
    'var f = $@"url={GetUrl("https://example.com")}";',
    'var g = $"url={GetUrl("https://example.com")}";',
    'var h = $$"""url={{GetUrl("https://example.com")}}""";',
    'var j = $@"{{ // escaped brace }} {new { u = "https://example.com" }}";',
    'var k = $@"v={ /* real comment inside verbatim interpolation */ 1 }";',
    'var m = $"""v={ /* real comment inside raw interpolation */ 2 }""";',
  ].join("\n");
  const csViolations = checkSource("product/desktop/Player.cs", csharpSample, false);
  assert.deepEqual(
    csViolations.map((v) => [v.line, v.rule]),
    [
      [2, "no-line-comment"],
      [7, "no-block-comment"],
      [12, "no-block-comment"],
      [13, "no-block-comment"],
    ],
  );

  const rustSample = [
    'let a = r"C:\\path\\ // not comment"; // real rust comment after r""',
    'let b = r#"quote " // still raw /* not block */"#;',
    'let c = br##"nested "# // still raw"##;',
    'let d = cr#"cstr // still raw"#;',
    "fn pick<'a>(x: &'a str, sep: char) -> &'a str {",
    "    let slash = '/'; let quote = '\\''; let uni = '\\u{2F}';",
    "    /* outer /* nested */ still outer */",
    "    // real rust comment after lifetime",
    "    if sep == slash && quote != uni { x } else { x }",
    "}",
  ].join("\n");
  const rsViolations = checkSource("product/web/src/sim.rs", rustSample, false);
  assert.deepEqual(
    rsViolations.map((v) => [v.line, v.rule]),
    [
      [1, "no-line-comment"],
      [7, "no-block-comment"],
      [8, "no-line-comment"],
    ],
  );
});

test("typed WHY rationale covers web and native apps equally and rejects excuses and hedges", () => {
  const webCases = [
    ["// WHY(perf): 18 ms INP budget keeps Safari input responsive on iPhone", null],
    ["// WHY(spec): WCAG requires 4.5:1 text contrast on interactive controls", null],
    ["// WHY(spec): CSP frame-ancestors header blocks clickjacking across browsers", null],
    ["// WHY(platform): WebKit bfcache restores scrolled state on Safari popstate", null],
    ["// WHY(platform): Cloudflare Workers cap CPU execution at 50 ms", null],
    ["// WHY(invariant): `syncDesignTokens` reads this palette before build", null],
    ["// WHY(compat): `syncDesignTokens` preserves legacy CSS variable names", null],
    ["// WHY: plain rationale", "no-untyped-why"],
    ["// WHY(style): reads better", "no-untyped-why"],
    [`// WHY(spec): WCAG ${"contrast requires luminance ratio ".repeat(8)}`, "no-long-why"],
    ["// WHY(spec): the proper fix needs a router rewrite", "no-excuse-comment"],
    ["// WHY(platform): Safari simplifies this for now", "no-excuse-comment"],
    ["// WHY(invariant): instead of fixing `syncDesignTokens` we clamp here", "no-excuse-comment"],
    ["// WHY(platform): iOS TODO revisit next OS update", "no-excuse-comment"],
    ["// WHY(platform): Chrome drivers seem to flicker here", "no-hedged-why"],
    ["// WHY(spec): WCAG probably requires aria-live here", "no-hedged-why"],
    ["// WHY(perf): faster this way", "no-unanchored-why"],
    ["// WHY(perf): 12 ms faster", "no-unanchored-why"],
    ["// WHY(spec): must follow the rules", "no-unanchored-why"],
    ["// WHY(platform): mobile browsers differ here", "no-unanchored-why"],
    ["// WHY(compat): old clients omit the field", "no-unanchored-why"],
    ["// WHY(invariant): `missingTokenHook` reads this object", "no-unresolved-why-anchor"],
    ["/* WHY(spec): WCAG requires this */", "no-block-comment"],
  ];
  const webSource = [...webCases.map(([line]) => line), "export function syncDesignTokens() {}"].join("\n");
  const webByLine = new Map(checkSource("product/web/src/why.ts", webSource, true).map((v) => [v.line, v.rule]));
  assert.deepEqual(
    webCases.map(([line], i) => [line, webByLine.get(i + 1) ?? null]),
    webCases,
  );

  const swiftSample = [
    "// WHY(spec): Apple HIG reserves Safe Area insets around Dynamic Island sensors",
    "// WHY(platform): SwiftUI NavigationStack resets state unless path binds at root",
    "// swiftlint:disable line_length",
    "struct RootView {}",
  ].join("\n");
  assert.deepEqual(
    checkSource("product/mobile/ios/RootView.swift", swiftSample, true).map((v) => [v.line, v.rule]),
    [[3, "no-lint-suppression"]],
  );

  const kotlinSample = [
    "// WHY(spec): Material 3 requires 48 dp minimum touch target bounds on Android",
    "// @SuppressLint(\"ClickableViewAccessibility\")",
    "class MainScreen {}",
  ].join("\n");
  assert.deepEqual(
    checkSource("product/mobile/android/MainScreen.kt", kotlinSample, true).map((v) => [v.line, v.rule]),
    [[2, "no-lint-suppression"]],
  );

  const dartSample = [
    "// WHY(platform): Flutter WebAssembly canvas stalls 40 ms on Pixel first pump",
    "// ignore_for_file: avoid_print",
    "void main() {}",
  ].join("\n");
  assert.deepEqual(
    checkSource("product/mobile/flutter/lib/main.dart", dartSample, true).map((v) => [v.line, v.rule]),
    [[2, "no-lint-suppression"]],
  );
});

test("CLI resolves WHY anchors across the repository and --diff enforces WHY-Removed trailers", () => {
  const tmpRepo = fs.mkdtempSync(path.join(os.tmpdir(), "web-app-comment-diff-"));
  const git = (args) => execFileSync("git", args, { cwd: tmpRepo, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
  const lint = (args) => {
    try {
      return { code: 0, out: execFileSync(process.execPath, [SCRIPT_PATH, ...args], { cwd: tmpRepo, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }) };
    } catch (err) {
      return { code: err.status, out: String(err.stdout || ""), err: String(err.stderr || "") };
    }
  };
  try {
    git(["init", "-b", "main"]);
    git(["config", "user.email", "studio-test@example.invalid"]);
    git(["config", "user.name", "Studio Test"]);
    fs.mkdirSync(path.join(tmpRepo, "product", "web", "src"), { recursive: true });
    fs.mkdirSync(path.join(tmpRepo, "product", "mobile", "ios"), { recursive: true });
    fs.writeFileSync(path.join(tmpRepo, "product", "web", "src", "tokens.ts"), "export const contrastRatio = 4.5;\n", "utf8");
    const sheet = path.join(tmpRepo, "product", "mobile", "ios", "Sheet.swift");
    fs.writeFileSync(
      sheet,
      "// WHY(invariant): `contrastRatio` drives dark-surface elevation tokens\n// WHY(spec): Apple HIG mandates 44 pt tap target minimum on iOS\nstruct Sheet {}\n",
      "utf8",
    );
    git(["add", "."]);
    git(["commit", "-m", "base"]);
    git(["branch", "base"]);
    assert.equal(lint(["--json", sheet]).code, 0);

    fs.writeFileSync(sheet, "// WHY(platform): Safari simplifies this for now\nstruct Sheet {}\n", "utf8");
    git(["commit", "-am", "edit sheet"]);
    const badDiff = lint(["--diff", "base", "--why-only", "--json"]);
    assert.equal(badDiff.code, 1);
    const parsedBad = JSON.parse(badDiff.out);
    assert.equal(parsedBad.why_removed.length, 2);
    assert.ok(parsedBad.violations.some((v) => v.rule === "no-excuse-comment"));
    assert.ok(parsedBad.violations.some((v) => v.rule === "no-unjustified-why-removal"));

    fs.writeFileSync(sheet, "struct Sheet {}\n", "utf8");
    git(["commit", "-am", "Remove obsolete constraints\n\nWHY-Removed: contrastRatio moved to shared tokens\nWHY-Removed: Apple HIG button wrapper now enforces 44 pt globally"]);
    const okDiff = lint(["--diff", "base", "--why-only", "--json"]);
    assert.equal(okDiff.code, 0);
    assert.equal(JSON.parse(okDiff.out).why_removal_trailers, 2);
  } finally {
    fs.rmSync(tmpRepo, { recursive: true, force: true });
  }
});
