import assert from "node:assert/strict";
import test from "node:test";
import { checkSource } from "./comment_rules.ts";

function rules(file, lines) {
  return checkSource(file, lines.join("\n"), true).map(({ line, rule }) => [line, rule]);
}

test("WHY(spec) recognizes each Three2Asset standard independently", () => {
  const standards = [
    "glTF 2.0", "MikkTSpace", "Khronos PBR Neutral", "OpenGL +Y",
    "DirectX -Y", "SurfaceAppearance", "WCAG", "CWV",
  ];
  assert.deepEqual(rules("probe.ts", standards.map((name) => `// WHY(spec): ${name} requires this mapping`)), []);
});

test("WHY(platform) and measured WHY(perf) accept each documented target", () => {
  const targets = [
    "WebGPU", "WebGL2", "Chromium", "RTX 5080", "Blender 5.2",
    "UE5", "Unity 6", "Godot 4", "Roblox",
  ];
  assert.deepEqual(rules("probe.py", targets.flatMap((name) => [
    `# WHY(platform): ${name} requires this layout`,
    `# WHY(perf): The pass takes 12 ms on ${name}`,
  ])), []);
});

test("lookalikes, wrong categories and unmeasured performance remain invalid", () => {
  const invalid = {
    spec: ["MikkTSpaces", "NotSurfaceAppearance", "Khronos", "OpenGL +Yellow", "DirectX -Yellow", "Roblox"],
    platform: [
      "SurfaceAppearance", "SuperUE5", "UE50", "Robloxian",
      "Blender 5x2", "RTX 50800", "Unity 60", "Godot 40",
    ],
    perf: ["faster on UE5", "10 ms on the machine"],
  };
  const lines = Object.entries(invalid).flatMap(([kind, examples]) =>
    examples.map((example) => `// WHY(${kind}): ${example}`),
  );
  assert.deepEqual(
    rules("probe.ts", lines),
    lines.map((_, index) => [index + 1, "no-unanchored-why"]),
  );
  assert.deepEqual(rules("probe.ts", [
    "// WHY(platform): UE5 probably needs a separate buffer",
    "// WHY(spec): MikkTSpace workaround",
  ]), [[1, "no-hedged-why"], [2, "no-excuse-comment"]]);
});

test("C# interpolation resumes the right literal after nested and repeated expressions", () => {
  assert.deepEqual(rules("probe.cs", [
    'var a = $"x={new { v = $@"{n} // hidden" }} // hidden { /* a */ n }"; // end',
    'var b = @$"{n} // hidden { /* b */ n }";',
    'var c = $$"""literal { // hidden {{n}} // hidden {{ /* c */ n }}""";',
    'var d = $@"{{ // hidden }} {n} /* hidden */"; // end',
    'var e = $"{{ // hidden }}"; /* end */',
    'var f = $"""// unfinished',
  ]), [
    [1, "no-block-comment"], [1, "no-line-comment"], [2, "no-block-comment"],
    [3, "no-block-comment"], [4, "no-line-comment"], [5, "no-block-comment"],
  ]);
});

test("C# regular backslash escapes and verbatim doubled quotes stay distinct", () => {
  assert.deepEqual(rules("probe.cs", [
    'var a = $"escaped \\" // hidden"; /* end */',
    'var b = $@"C:\\dir\\"; // end',
    'var c = @$"x "" // hidden "" {n} "" /* hidden */ """; // end',
    'var d = $@"{n} C:\\dir\\"; /* end */',
    'var e = $@"x "" { /* inner */ n } "" end";',
  ]), [
    [1, "no-block-comment"], [2, "no-line-comment"],
    [3, "no-line-comment"], [4, "no-block-comment"], [5, "no-block-comment"],
  ]);
});

test("Python quotes and one- and two-letter prefixes retain string and docstring boundaries", () => {
  assert.deepEqual(rules("probe.py", [
    '"""module""" # outside',
    'r"""raw"""',
    "Fr'''interpolated'''",
    'x = "# hidden" # outside',
    "y = '# hidden' # outside",
    'z = br"# hidden" # outside',
    'w = (R"""# hidden""")',
    "unfinished = 'text # hidden",
    "# outside",
    "fr",
  ]), [
    [1, "no-docstring"], [1, "no-line-comment"], [2, "no-docstring"],
    [3, "no-docstring"], [4, "no-line-comment"], [5, "no-line-comment"],
    [6, "no-line-comment"], [9, "no-line-comment"],
  ]);
});
