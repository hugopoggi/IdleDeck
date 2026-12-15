import fs from 'node:fs';
import path from 'node:path';
import { execSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const rootDir = path.resolve(__dirname, '..');

const args = process.argv.slice(2);
const shouldCommitAndTag = args.includes('--tag');
const bumpArg = args.find((a) => !a.startsWith('--'));

if (!bumpArg) {
  console.error('Uso: node scripts/bump-version.mjs <patch|minor|major|X.Y.Z> [--tag]');
  process.exit(1);
}

const pkgPath = path.join(rootDir, 'package.json');
const tauriConfPath = path.join(rootDir, 'src-tauri', 'tauri.conf.json');
const cargoTomlPath = path.join(rootDir, 'src-tauri', 'Cargo.toml');
const changelogPath = path.join(rootDir, 'CHANGELOG.md');

const pkg = JSON.parse(fs.readFileSync(pkgPath, 'utf8'));
const currentVersion = pkg.version;

function computeNextVersion(current, target) {
  if (/^\d+\.\d+\.\d+$/.test(target)) {
    return target;
  }
  const parts = current.split('.').map(Number);
  if (parts.length !== 3 || parts.some(Number.isNaN)) {
    throw new Error(`Versão atual inválida: ${current}`);
  }
  const [major, minor, patch] = parts;
  switch (target) {
    case 'major':
      return `${major + 1}.0.0`;
    case 'minor':
      return `${major}.${minor + 1}.0`;
    case 'patch':
      return `${major}.${minor}.${patch + 1}`;
    default:
      throw new Error(`Argumento inválido "${target}". Use patch, minor, major ou X.Y.Z.`);
  }
}

const nextVersion = computeNextVersion(currentVersion, bumpArg);
if (nextVersion === currentVersion) {
  console.error(`A versão já é ${nextVersion}.`);
  process.exit(1);
}

// 1. package.json
pkg.version = nextVersion;
fs.writeFileSync(pkgPath, JSON.stringify(pkg, null, 2) + '\n', 'utf8');

// 2. src-tauri/tauri.conf.json
const tauriConf = JSON.parse(fs.readFileSync(tauriConfPath, 'utf8'));
tauriConf.version = nextVersion;
fs.writeFileSync(tauriConfPath, JSON.stringify(tauriConf, null, 2) + '\n', 'utf8');

// 3. src-tauri/Cargo.toml (apenas a versão do [package])
const cargoToml = fs.readFileSync(cargoTomlPath, 'utf8');
const updatedCargoToml = cargoToml.replace(
  /^(\[package\][\s\S]*?^version\s*=\s*")[^"]+(")/m,
  `$1${nextVersion}$2`
);
if (cargoToml === updatedCargoToml) {
  throw new Error('Não foi possível atualizar a versão em src-tauri/Cargo.toml');
}
fs.writeFileSync(cargoTomlPath, updatedCargoToml, 'utf8');

// 4. CHANGELOG.md (promove [Unreleased] se existir)
if (fs.existsSync(changelogPath)) {
  const today = new Date().toISOString().slice(0, 10);
  const changelog = fs.readFileSync(changelogPath, 'utf8');
  if (changelog.includes('## [Unreleased]')) {
    const updatedChangelog = changelog.replace(
      '## [Unreleased]',
      `## [Unreleased]\n\n## [${nextVersion}] - ${today}`
    );
    fs.writeFileSync(changelogPath, updatedChangelog, 'utf8');
  }
}

console.log(`Versão atualizada: ${currentVersion} -> ${nextVersion}`);
console.log('Arquivos atualizados: package.json, src-tauri/tauri.conf.json, src-tauri/Cargo.toml, CHANGELOG.md');

if (shouldCommitAndTag) {
  execSync('git add package.json src-tauri/tauri.conf.json src-tauri/Cargo.toml CHANGELOG.md', {
    cwd: rootDir,
    stdio: 'inherit',
  });
  execSync(`git commit -m "chore(release): v${nextVersion}"`, {
    cwd: rootDir,
    stdio: 'inherit',
  });
  execSync(`git tag -a v${nextVersion} -m "Release v${nextVersion}"`, {
    cwd: rootDir,
    stdio: 'inherit',
  });
  console.log(`\nTag v${nextVersion} criada! Para publicar no GitHub, rode:\n  git push origin main --follow-tags`);
} else {
  console.log(`\nPróximos passos sugeridos:\n  git add package.json src-tauri/tauri.conf.json src-tauri/Cargo.toml CHANGELOG.md\n  git commit -m "chore(release): v${nextVersion}"\n  git tag -a v${nextVersion} -m "Release v${nextVersion}"\n  git push origin main --follow-tags`);
}
