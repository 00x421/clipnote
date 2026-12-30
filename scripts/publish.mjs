#!/usr/bin/env node
// SPDX-License-Identifier: GPL-3.0-or-later
// Publish a signed ClipNote release as a GitHub Release on this repository.
// The release carries the installer, its signature, SHA256SUMS and latest.json,
// which the Tauri updater fetches from /releases/latest/download/latest.json.
//
// Usage:
//   npm run publish -- "release notes text"
//   node scripts/publish.mjs --skip-build "release notes text"
//   node scripts/publish.mjs --check
//
// Prereqs:
//   - .env contains TAURI_SIGNING_PRIVATE_KEY + TAURI_SIGNING_PRIVATE_KEY_PASSWORD
//   - GitHub CLI (gh) is installed and logged in (gh auth login)
//   - the release tag v<version> exists locally and is pushed

import { createHash, verify } from 'node:crypto';
import { execSync } from 'node:child_process';
import { existsSync, readFileSync, writeFileSync, readdirSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = dirname(fileURLToPath(import.meta.url));
const ROOT = join(__dirname, '..');
const REPO = '00x421/clipnote';
const RELEASES_URL = `https://github.com/${REPO}/releases`;
const UPDATE_ENDPOINT = `${RELEASES_URL}/latest/download/latest.json`;

const argv = process.argv.slice(2);
const flags = new Set(argv.filter(arg => arg.startsWith('--')));
for (const flag of flags) {
  if (flag !== '--check' && flag !== '--skip-build') throw new Error(`未知发布参数: ${flag}`);
}
const checkOnly = flags.has('--check');
const skipBuild = flags.has('--skip-build');
const notes = argv.filter(arg => !arg.startsWith('--')).join(' ') || 'ClipNote release';

// 1. Read version from package.json
const pkg = JSON.parse(readFileSync(join(ROOT, 'package.json'), 'utf8'));
const version = pkg.version;
const config = JSON.parse(readFileSync(join(ROOT, 'src-tauri/tauri.conf.json'), 'utf8'));
const cargo = readFileSync(join(ROOT, 'src-tauri/Cargo.toml'), 'utf8');
const cargoVersion = cargo.split('[package]')[1]?.split(/^\[/m)[0].match(/^version\s*=\s*"([^"]+)"/m)?.[1];
if (!version || config.version !== version || cargoVersion !== version) {
  throw new Error('版本不一致，请核对 package.json、tauri.conf.json、Cargo.toml');
}
if (!config.plugins.updater.endpoints.includes(UPDATE_ENDPOINT)) {
  throw new Error('更新地址与发布地址不匹配');
}
if (execSync('git status --porcelain', { cwd: ROOT, encoding: 'utf8' }).trim()) {
  console.warn('工作区有未提交改动，已有安装包不能证明包含当前改动。');
}
console.log(checkOnly ? '检查现有安装包' : skipBuild ? '跳过构建并发布' : '构建并发布', version);

// 2. Build signed artifacts (loads .env via dotenv-cli)
if (!checkOnly && !skipBuild) {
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

const tag = `v${version}`;

// 5. Write latest.json, release notes and SHA256SUMS next to the artifacts.
// Tauri updater does NOT resolve relative URLs (the `url` crate rejects them
// with "relative URL without a base"), so emit the full absolute release URL.
const manifest = {
  version,
  notes,
  pub_date: new Date().toISOString(),
  platforms: {
    'windows-x86_64': {
      signature: sig,
      url: `${RELEASES_URL}/download/${tag}/${setupExeName}`,
    },
  },
};
const latestJsonPath = join(bundleDir, 'latest.json');
const checksumPath = join(bundleDir, 'SHA256SUMS');
const notesPath = join(bundleDir, 'release-notes.md');
writeFileSync(latestJsonPath, `${JSON.stringify(manifest, null, 2)}\n`);
writeFileSync(checksumPath, checksum);
writeFileSync(notesPath, `${notes}\n`);
console.log('==> latest.json:');
console.log(JSON.stringify(manifest, null, 2));

// 6. Publish the GitHub Release with the authenticated gh CLI.
// The repo has immutable releases enabled, so published assets can never be
// changed. Assets are uploaded to a draft first and the release is published
// only after every upload succeeded; a published release must not be touched.
try {
  execSync('gh auth status', { stdio: 'ignore' });
} catch {
  throw new Error('需要已登录的 GitHub CLI（gh auth login）才能发布');
}
try {
  execSync(`git rev-parse --verify refs/tags/${tag}`, { cwd: ROOT, stdio: 'pipe' });
} catch {
  throw new Error(`缺少标签 ${tag}，请先创建并推送：git tag ${tag} && git push origin ${tag}`);
}
let releaseDraft = null;
try {
  const raw = execSync(`gh release view ${tag} --repo ${REPO} --json isDraft`, {
    cwd: ROOT,
    encoding: 'utf8',
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  releaseDraft = JSON.parse(raw).isDraft;
} catch {
  releaseDraft = null;
}
if (releaseDraft === false) {
  throw new Error(`Release ${tag} 已发布且不可修改（仓库启用了不可变发布）；请提升版本号，或先手动删除该 Release 再重试`);
}
if (releaseDraft === true) {
  console.log(`==> Updating draft release ${tag}...`);
  execSync(`gh release edit ${tag} --repo ${REPO} --title "${tag}" --notes-file "${notesPath}"`, { stdio: 'inherit' });
} else {
  console.log(`==> Creating draft release ${tag}...`);
  execSync(`gh release create ${tag} --repo ${REPO} --draft --title "${tag}" --notes-file "${notesPath}"`, { stdio: 'inherit' });
}
console.log('==> Uploading artifacts...');
const assets = [join(bundleDir, setupExeName), join(bundleDir, setupSigName), latestJsonPath, checksumPath]
  .map(p => `"${p}"`)
  .join(' ');
execSync(`gh release upload ${tag} --repo ${REPO} --clobber ${assets}`, { stdio: 'inherit' });
console.log('==> Publishing release...');
execSync(`gh release edit ${tag} --repo ${REPO} --draft=false --latest`, { stdio: 'inherit' });

console.log('');
console.log('==> Done.');
console.log(`==> Release:  ${RELEASES_URL}/tag/${tag}`);
console.log(`==> Manifest: ${UPDATE_ENDPOINT}`);
console.log('==> Open the app and click "检查更新" to verify.');
