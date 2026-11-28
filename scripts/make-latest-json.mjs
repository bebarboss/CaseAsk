// Builds latest.json for tauri-plugin-updater from the signed NSIS installer.
// Usage: node scripts/make-latest-json.mjs <baseUrl> ["release notes"]
//   baseUrl = where you will upload the installer, e.g. https://files.example.internal/caseask
//   Notes may also come from env CASEASK_RELEASE_NOTES (safer for Thai text from PowerShell 5.1).
import { readFileSync, writeFileSync, existsSync, mkdirSync, copyFileSync } from "node:fs";
import { join } from "node:path";

const [, , baseUrlArg, notesArg] = process.argv;
if (!baseUrlArg || !baseUrlArg.startsWith("https://")) {
  console.error("usage: node scripts/make-latest-json.mjs https://<server>/<folder> [\"notes\"]");
  process.exit(1);
}
const baseUrl = baseUrlArg.replace(/\/+$/, "");
const version = JSON.parse(readFileSync("package.json", "utf8")).version;
const file = join("src-tauri", "target", "release", "bundle", "nsis", `CaseAsk_${version}_x64-setup.exe`);
const sig = `${file}.sig`;
if (!existsSync(file) || !existsSync(sig)) {
  console.error(`missing ${file} or its .sig — build with the signing key set (see README)`);
  process.exit(1);
}
const out = join("release", version);
mkdirSync(out, { recursive: true });
const name = file.split(/[\/]/).pop();
copyFileSync(file, join(out, name));
const entry = { signature: readFileSync(sig, "utf8").trim(), url: `${baseUrl}/${encodeURIComponent(name)}` };

const latest = {
  version,
  notes: process.env.CASEASK_RELEASE_NOTES || notesArg || `CaseAsk ${version}`,
  pub_date: new Date().toISOString(),
  platforms: { "windows-x86_64": entry, "windows-x86_64-nsis": entry },
};
writeFileSync(join(out, "latest.json"), JSON.stringify(latest, null, 2));
console.log(`release/${version}/ ready — upload everything in it to ${baseUrl}/`);
console.log(`clients must be built with CASEASK_UPDATE_URL=${baseUrl}/latest.json`);
