import fs from "node:fs";
import ts from "typescript";

const appPath = "src/App.tsx";
const source = fs.readFileSync(appPath, "utf8");
const sourceFile = ts.createSourceFile(appPath, source, ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
const messages = fs.readFileSync("src/i18n.ts", "utf8");
const messageCount = (messages.match(/^\s+"ui_\d+":/gm) ?? []).length;
const cjk = /[\u3400-\u9fff]/;
const findings = [];

function visit(node) {
  if ((ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node)) && cjk.test(node.text)) {
    const line = sourceFile.getLineAndCharacterOfPosition(node.getStart(sourceFile)).line + 1;
    findings.push(`literal at ${appPath}:${line}: ${JSON.stringify(node.text.slice(0, 60))}`);
  } else if (ts.isJsxText(node) && cjk.test(node.text)) {
    const line = sourceFile.getLineAndCharacterOfPosition(node.getStart(sourceFile)).line + 1;
    findings.push(`JSX text at ${appPath}:${line}: ${JSON.stringify(node.text.trim().slice(0, 60))}`);
  } else if (ts.isTemplateExpression(node) && cjk.test(node.head.text + node.templateSpans.map((span) => span.literal.text).join(""))) {
    const line = sourceFile.getLineAndCharacterOfPosition(node.getStart(sourceFile)).line + 1;
    findings.push(`template at ${appPath}:${line}`);
  }
  ts.forEachChild(node, visit);
}

visit(sourceFile);
if (messageCount < 300) {
  findings.push(`zh-CN catalog has only ${messageCount} messages`);
}
if (findings.length > 0) {
  console.error("i18n-check failed:\n" + findings.join("\n"));
  process.exit(1);
}
console.log(`i18n-check passed: 0 hard-coded CJK literals in App.tsx; zh-CN catalog has ${messageCount} messages.`);
