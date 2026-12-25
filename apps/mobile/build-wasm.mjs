// Compiles the encryption (the same code the PC runs) into src/wasm.
// Needs the wasm32-unknown-unknown target and the wasm-bindgen of Cargo.lock:
// `cargo install wasm-bindgen-cli --version 0.2.131 --locked`
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../..', import.meta.url));
const run = (program, args) => execFileSync(program, args, { cwd: root, stdio: 'inherit' });
run('cargo', ['build', '--locked', '--release', '--target', 'wasm32-unknown-unknown', '-p', 'fogat-mobile-wasm']);
run('wasm-bindgen', [
  '--target', 'web', '--out-dir', 'apps/mobile/src/wasm', '--out-name', 'fogat',
  'target/wasm32-unknown-unknown/release/fogat_mobile_wasm.wasm',
]);
