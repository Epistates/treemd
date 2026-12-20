// Stage the captured TUI screens and real CLI output for HyperFrames.
import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const scene = process.argv[2];
const frames = JSON.parse(readFileSync(join(scene, "frames.json"), "utf8"));
const escape = text => text.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const quote = arg => /^[\w.-]+$/.test(arg) ? arg : "'" + arg + "'";

// Display the same argument lists we run. Pass piped output directly to stdin.
const section = ["-s", "Install", "README.md"];
const examples = [
  ["--query-help", "Explore tql, a full jq-like query language for Markdown", ["--query-help"]],
  ["--tree -n", "Map a large document before reading it", ["--tree", "-n", "README.md"]],
  ["-s", "Extract the Install section as Markdown", section],
  ["-q", "Select only the shell code inside Install", ["-q", '.h2["Install"] | .code[sh]', "README.md"]],
  ["stdin → JSON", "Pipe a section into a query for link targets", section,
    ["-q", ".link | url", "--query-output", "json-pretty"]],
];
const screens = frames.map(({src, source, line, file}, i) => {
  if (src) return `<img id="frame-${i}" src="${src}" alt="">`;
  // Preview the exact source passed to the editor, independent of $EDITOR.
  const rows = source.map((text, n) =>
    `<div><em>${line + n}</em>  ${escape(text)}</div>`).join("");
  return `<section class="shell editor" id="frame-${i}"><b>${escape(file)}    +${line}</b>${rows}</section>`;
});
function card(key, label, file, seconds, content) {
  screens.push(`<pre class="shell" id="frame-${frames.length}">${content}</pre>`);
  frames.push({key, label, file, seconds});
}
// Show example invocations only. Never contact a remote host during capture.
card("SSH", "Browse Markdown in a remote terminal", "Shell examples", 5.6,
`# On a server with treemd installed
<b>❯ ssh -t host treemd README.md</b>

# Open a repository’s README from your terminal
<b>❯ treemd github:Epistates/treemd</b>

# Read a remote Markdown file directly
<b>❯ treemd https://raw.githubusercontent.com/Epistates/treemd/main/README.md</b>`);
for (const [key, label, ...pipeline] of examples) {
  let output;
  const commands = pipeline.map(args => {
    output = execFileSync("cargo", ["run", "--quiet", "--locked", "--", ...args],
      {encoding: "utf8", input: output});
    if (!output.trim()) throw new Error("Empty demo output for " + args.join(" "));
    return "treemd " + args.map(quote).join(" ");
  });
  if (key === "stdin → JSON" && !JSON.parse(output).length) throw new Error("No link targets");
  if (key === "--query-help") {
    output = output.split("\n").slice(0, 15).join("\n");
    commands[0] += " | head -n 15";
  }
  const command = commands.map(escape).join(" |\n  ");
  const i = frames.length;
  const lines = output.trimEnd().split("\n");
  const compact = lines.length > 11 || lines.some(line => line.length > 68);
  screens.push(`<pre class="shell${compact ? " compact" : ""}" id="frame-${i}"><b>❯ ${command}</b>\n\n<span>${escape(output.trimEnd())}</span></pre>`);
  frames.push({key, label, file: "Shell", seconds: compact ? 4.2 : 3.6, shell: true});
}

card("LLM", "Save tokens on large Markdown files", "Coding agents", 6.5,
`<b>Try this prompt with your coding agent</b>

“Run treemd --query-help for the query cheat sheet.
Map the file with treemd --tree -n README.md.
Extract only the Install section with treemd -s Install README.md.
Which package managers does the project support?”

<b>Working in this repository?</b>
Give your agent the treemd skill in skills/treemd/SKILL.md.`);

const duration = frames.reduce((t, frame) => t + frame.seconds, 0);
const template = readFileSync(new URL("index.html", import.meta.url), "utf8");
writeFileSync(join(scene, "index.html"), template
  .replace("DURATION", duration.toFixed(3))
  .replace("<!-- SCREENS -->", () => screens.join("\n    "))
  .replace("/* FRAMES */", () => JSON.stringify(frames).replaceAll("<", "\\u003c")));
