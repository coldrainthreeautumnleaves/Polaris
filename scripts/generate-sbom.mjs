import fs from "node:fs";
import path from "node:path";
import process from "node:process";
import { spawnSync } from "node:child_process";

const root = process.cwd();
const output = process.argv[2] ?? path.join("docs", "sbom.cdx.json");
const rootPackage = JSON.parse(fs.readFileSync(path.join(root, "package.json"), "utf8"));

function run(command, args, options = {}) {
  const result = spawnSync(command, args, {
    cwd: root,
    encoding: "utf8",
    maxBuffer: 128 * 1024 * 1024,
    ...options,
  });
  if (result.error) throw result.error;
  if (result.status !== 0) {
    throw new Error(`${command} exited ${result.status}: ${(result.stderr || "").slice(-2000)}`);
  }
  return result.stdout;
}

const cargo = JSON.parse(
  run("cargo", ["metadata", "--format-version", "1", "--locked", "--manifest-path", "src-tauri/Cargo.toml"]),
);
const pnpm = JSON.parse(
  run(process.platform === "win32" ? "pnpm.cmd" : "pnpm", ["list", "--prod", "--depth", "Infinity", "--json"], {
    shell: process.platform === "win32",
  }),
);

const components = [];
const seen = new Set();
const missingLicenses = [];

function addComponent(ecosystem, name, version, license) {
  const ref = `pkg:${ecosystem}/${ecosystem === "npm" ? name.replace("@", "%40") : name}@${version}`;
  if (seen.has(ref)) return;
  seen.add(ref);
  const component = { type: "library", "bom-ref": ref, name, version, purl: ref };
  if (license) component.licenses = [{ license: { name: license } }];
  else missingLicenses.push(ref);
  components.push(component);
}

for (const pkg of cargo.packages) {
  if (!pkg.source) continue;
  addComponent("cargo", pkg.name, pkg.version, pkg.license ?? null);
}

function collectNpmDependencies(dependencies) {
  for (const [name, info] of Object.entries(dependencies ?? {})) {
    if (!info || typeof info.version !== "string") continue;
    let license = null;
    try {
      const pkg = JSON.parse(fs.readFileSync(path.join(info.path, "package.json"), "utf8"));
      license = typeof pkg.license === "string" ? pkg.license : null;
    } catch {
      // License metadata absent; keep the component without a license field.
    }
    addComponent("npm", name, info.version, license);
    collectNpmDependencies(info.dependencies);
  }
}
for (const project of pnpm) collectNpmDependencies(project.dependencies);

components.sort((a, b) => a["bom-ref"].localeCompare(b["bom-ref"]));
const timestamp = process.env.SOURCE_DATE_EPOCH
  ? new Date(Number(process.env.SOURCE_DATE_EPOCH) * 1000).toISOString()
  : new Date().toISOString();
const bom = {
  bomFormat: "CycloneDX",
  specVersion: "1.5",
  version: 1,
  metadata: {
    timestamp,
    tools: { components: [{ type: "application", name: "polaris-sbom", version: "1" }] },
    component: {
      type: "application",
      name: rootPackage.name,
      version: rootPackage.version,
    },
    properties: [
      { name: "polaris:notes", value: "Rust crates from cargo metadata (registry/git packages only) and npm production dependencies from pnpm list. Licenses are copied from package metadata; missing values are left absent." },
    ],
  },
  components,
};
fs.mkdirSync(path.dirname(output), { recursive: true });
fs.writeFileSync(output, `${JSON.stringify(bom, null, 2)}\n`, "utf8");
console.log(JSON.stringify({ output, components: components.length, missingLicenses: missingLicenses.length, timestamp }));
