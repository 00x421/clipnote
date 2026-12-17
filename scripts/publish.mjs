#!/usr/bin/env node
// Publish a signed ClipNote release to the clipnote-release GitHub Pages repo.
//
// Usage:
//   npm run publish -- "release notes text"
//   node scripts/publish.mjs "release notes text"
//
// Prereqs:
//   - .env contains TAURI_SIGNING_PRIVATE_KEY + TAURI_SIGNING_PRIVATE_KEY_PASSWORD
//   - GitHub Pages enabled on https://github.com/00x421/clipnote-release (one-time setup)

import { createHash, verify } from 'node:crypto';
import { execSync } from 'node:child_process';
import { existsSync, readFileSync, writeFileSync, readdirSync, rmSync, copyFileSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = dirname(fileURLToPath(import.meta.url));
const ROOT = join(__dirname, '..');
const RELEASE_CLONE = join(ROOT, '.release-repo');
const RELEASE_REPO_URL = 'https://github.com/00x421/clipnote-release.git';
const PAGES_URL = 'https://00x421.github.io/clipnote-release/';

const notes = process.argv[2] || 'ClipNote release';

// 1. Read version from package.json
const pkg = JSON.parse(readFileSync(join(ROOT, 'package.json'), 'utf8'));
const version = pkg.version;
const checkOnly = process.argv[2] === '--check';
if (process.argv[2]?.startsWith('--') && !checkOnly) throw new Error('未知发布参数');
const config = JSON.parse(readFileSync(join(ROOT, 'src-tauri/tauri.conf.json'), 'utf8'));
const cargo = readFileSync(join(ROOT, 'src-tauri/Cargo.toml'), 'utf8');
const cargoVersion = cargo.split('[package]')[1]?.split(/^\[/m)[0].match(/^version\s*=\s*"([^"]+)"/m)?.[1];
if (!version || config.version !== version || cargoVersion !== version) {
  throw new Error('版本不一致，请核对 package.json、tauri.conf.json、Cargo.toml');
}
if (!config.plugins.updater.endpoints.includes(PAGES_URL + 'latest.json')) {
  throw new Error('更新地址与发布地址不匹配');
}
if (execSync('git status --porcelain', { cwd: ROOT, encoding: 'utf8' }).trim()) {
  console.warn('工作区有未提交改动，已有安装包不能证明包含当前改动。');
}
console.log(checkOnly ? '检查现有安装包' : '构建并发布', version);

// 2. Build signed artifacts (loads .env via dotenv-cli)
if (!checkOnly) {
  for (const command of ['npm test', 'cargo test --lib --manifest-path src-tauri/Cargo.toml', 'npm run build:signed']) {
    execSync(command, { cwd: ROOT, stdio: 'inherit' });
  }
}

// 3. Locate the artifacts tauri produces.
// Tauri 2 with `createUpdaterArtifacts: true` + NSIS target emits:
//   <productName>_<version>_x64-setup.exe       (NSIS installer — same file used for manual install + updater)
//   <productName>_<version>_x64-setup.exe.sig   (minisign signature for updater verification)
//
// Match by exact expected filename instead of globbing — otherwise stale
// binaries from previous builds (different version) in the bundle dir get
// picked up at random by readdirSync, producing a manifest whose `version`
// field doesn't match the actual binary it points to.
const bundleDir = join(ROOT, 'src-tauri/target/release/bundle/nsis');
const setupExeName = `ClipNote_${version}_x64-setup.exe`;
const setupSigName = `${setupExeName}.sig`;

if (!existsSync(join(bundleDir, setupExeName))) {
  console.error(`ERROR: Expected ${setupExeName} not found in ${bundleDir}`);
  console.error('  Found:', readdirSync(bundleDir));
  console.error('  Check that tauri.conf.json version matches package.json version.');
  process.exit(1);
}
if (!existsSync(join(bundleDir, setupSigName))) {
  console.error(`ERROR: Signature file ${setupSigName} not found.`);
  console.error('  Did you run `npm run build:signed`? Check that .env has TAURI_SIGNING_PRIVATE_KEY set.');
  process.exit(1);
}

// 4. Read signature (trim trailing newline/whitespace — Tauri writes a trailing \n)
const sig = readFileSync(join(bundleDir, setupSigName), 'utf8').trim();

// Tauri wraps minisign text in base64. ED signs a BLAKE2b-512 digest.
const packet = text => Buffer.from(Buffer.from(text, 'base64').toString().split(/\r?\n/)[1], 'base64');
const key = packet(config.plugins.updater.pubkey);
const signature = packet(sig);
if (key.length !== 42 || signature.length !== 74 ||
    signature.subarray(0, 2).toString() !== 'ED' ||
    !signature.subarray(2, 10).equals(key.subarray(2, 10))) {
  throw new Error('签名格式或密钥 ID 不匹配');
}
const installer = readFileSync(join(bundleDir, setupExeName));
const publicKey = Buffer.concat([Buffer.from('302a300506032b6570032100', 'hex'), key.subarray(10)]);
if (!verify(null, createHash('blake2b512').update(installer).digest(),
    { key: publicKey, format: 'der', type: 'spki' }, signature.subarray(10))) {
  throw new Error('安装包签名验证失败');
}
const [, , comment, globalSignature] = Buffer.from(sig, 'base64').toString().split(/\r?\n/);
const prefix = 'trusted comment: ';
if (!comment?.startsWith(prefix) || !comment.endsWith('\tfile:' + setupExeName) ||
    !verify(null, Buffer.concat([signature.subarray(10), Buffer.from(comment.slice(prefix.length))]),
      { key: publicKey, format: 'der', type: 'spki' }, Buffer.from(globalSignature, 'base64'))) {
  throw new Error('安装包签名中的文件名或附加签名无效');
}
const checksum = createHash('sha256').update(installer).digest('hex') + '  ' + setupExeName + '\n';
console.log('签名验证通过，SHA256', checksum.trim());
if (checkOnly) process.exit(0);

// 5. Clone or update the release repo locally
if (!existsSync(join(RELEASE_CLONE, '.git'))) {
  console.log('==> Cloning release repo...');
  execSync(`git clone ${RELEASE_REPO_URL} "${RELEASE_CLONE}"`, { stdio: 'inherit' });
}

// Always ensure we're on main (handles fresh clone of empty repo)
execSync('git checkout -B main', { cwd: RELEASE_CLONE, stdio: 'inherit' });

// Detect empty repo (no commits yet — happens on first publish to a repo
// that was created without an initial README)
let hasCommits = true;
try {
  execSync('git rev-parse HEAD', { cwd: RELEASE_CLONE, stdio: 'pipe' });
} catch {
  hasCommits = false;
}

if (hasCommits) {
  console.log('==> Pulling latest release repo...');
  try {
    execSync('git pull --ff-only', { cwd: RELEASE_CLONE, stdio: 'inherit' });
  } catch {
    // Pull fails if upstream isn't set yet (clone of empty repo with no push).
    // Safe to ignore — we'll push -u origin main below.
  }
}

// 6. Remove old artifacts (keeps the Pages repo small)
console.log('==> Replacing artifacts...');
const oldFiles = readdirSync(RELEASE_CLONE).filter(f =>
  (f.startsWith('ClipNote_') && (f.endsWith('.exe') || f.endsWith('.sig'))) ||
  f === 'latest.json'
);
for (const f of oldFiles) rmSync(join(RELEASE_CLONE, f));

// 7. Copy new artifacts (the .exe is both the manual installer AND the
// updater payload; the .sig is what the updater uses to verify it)
copyFileSync(join(bundleDir, setupExeName), join(RELEASE_CLONE, setupExeName));
copyFileSync(join(bundleDir, setupSigName), join(RELEASE_CLONE, setupSigName));

writeFileSync(join(RELEASE_CLONE, 'SHA256SUMS'), checksum);

// 8. Generate latest.json. Tauri updater does NOT resolve relative URLs
// (the `url` crate rejects them with "relative URL without a base"), so we
// must emit the full absolute URL. To move hosts later, update PAGES_URL
// here and republish.
const manifest = {
  version,
  notes,
  pub_date: new Date().toISOString(),
  platforms: {
    'windows-x86_64': {
      signature: sig,
      url: PAGES_URL + setupExeName,
    },
  },
};
writeFileSync(join(RELEASE_CLONE, 'latest.json'), `${JSON.stringify(manifest, null, 2)}\n`);

console.log('==> latest.json:');
console.log(JSON.stringify(manifest, null, 2));

// 9. Commit + push
execSync('git add .', { cwd: RELEASE_CLONE, stdio: 'inherit' });
execSync(`git commit -m "Release v${version}"`, { cwd: RELEASE_CLONE, stdio: 'inherit' });
if (hasCommits) {
  execSync('git push', { cwd: RELEASE_CLONE, stdio: 'inherit' });
} else {
  execSync('git push -u origin main', { cwd: RELEASE_CLONE, stdio: 'inherit' });
}

console.log('');
console.log('==> Done.');
console.log(`==> Files:  ${PAGES_URL}`);
console.log(`==> Check:  ${PAGES_URL}latest.json`);
console.log('==> Wait ~60s for GitHub Pages to propagate, then open the app and click "检查更新".');
