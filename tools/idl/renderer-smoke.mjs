import { execFileSync } from 'node:child_process';
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { renderVisitor as renderJavaScript } from '@codama/renderers-js';
import { renderVisitor as renderRust } from '@codama/renderers-rust';
import { createFromJson } from 'codama';

const root = resolve(import.meta.dirname, '../..');
const fixtures = join(import.meta.dirname, 'renderer-fixtures');
const target = join(root, 'target');
mkdirSync(target, { recursive: true });
const temporary = mkdtempSync(join(target, 'idl-render-'));
const js = join(temporary, 'js');
const rust = join(temporary, 'rust');
const codama = createFromJson(readFileSync(join(root, 'codama/ambient_auction_v2.json'), 'utf8'));

try {
  mkdirSync(js);
  await codama.accept(renderJavaScript(js, { formatCode: false }));
  const output = join(js, 'dist');
  execFileSync('pnpm', [
    'exec', 'tsc', '--outDir', output, '--target', 'ES2022', '--module', 'CommonJS',
    '--moduleResolution', 'Node', '--types', 'node', '--skipLibCheck', '--esModuleInterop',
    join(js, 'src/generated/index.ts'),
  ], { cwd: root, stdio: 'inherit' });
  for (const script of ['select-accounts.cjs', 'removals.mjs', 'anchors.mjs']) {
    execFileSync(process.execPath, [join(fixtures, script), join(output, 'index.js')], { stdio: 'inherit' });
  }

  cpSync(join(fixtures, 'rust'), rust, { recursive: true });
  await codama.accept(renderRust(rust, { anchorTraits: false, formatCode: false, syncCargoToml: true }));
  execFileSync('cargo', ['test', '--locked', '--test', 'pages', '--test', 'removals', '--test', 'anchors'], { cwd: rust, stdio: 'inherit' });
} catch (error) {
  console.error('Generated clients retained at', temporary);
  throw error;
}
rmSync(temporary, { recursive: true, force: true });
