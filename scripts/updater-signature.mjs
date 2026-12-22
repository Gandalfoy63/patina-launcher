// Puts a new updater signature in latest.json for the platform entries that
// download the given installer. Used after SignPath signs the Windows
// installer, which changes its bytes and so its updater signature.
//
//   node scripts/updater-signature.mjs <latest.json> <installer file name> <signature file>
import { readFileSync, writeFileSync } from "node:fs";

const [manifestPath, installer, signaturePath] = process.argv.slice(2);
if (!manifestPath || !installer || !signaturePath) {
  console.error("usage: updater-signature.mjs <latest.json> <installer file name> <signature file>");
  process.exit(2);
}

const manifest = JSON.parse(readFileSync(manifestPath, "utf8"));
const signature = readFileSync(signaturePath, "utf8").trim();
let updated = 0;
for (const entry of Object.values(manifest.platforms ?? {})) {
  const file = decodeURIComponent(new URL(entry.url).pathname.split("/").pop() ?? "");
  if (file === installer) {
    entry.signature = signature;
    updated += 1;
  }
}
if (updated === 0) {
  console.error(`No platform in ${manifestPath} downloads ${installer}`);
  process.exit(1);
}
writeFileSync(manifestPath, `${JSON.stringify(manifest, null, 2)}\n`);
console.log(`Updated ${updated} platform entries for ${installer}`);
