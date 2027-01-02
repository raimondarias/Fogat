// Builds the small Linux where a Mac runs Mojang's Bedrock server: a kernel of
// Alpine Linux, the C library of Ubuntu and crates/fogat-guest, nothing else.
//
//   node scripts/build-guest.mjs <x64|arm64> <folder>
//
// Needs `rustup target add x86_64-unknown-linux-musl aarch64-unknown-linux-musl`.
// It leaves there fogat-linux-<arch>.zip, which goes in the folder
// `bedrock-linux-<version>` of catalog.xero.lol/files; its hash goes in crates/fogat-core/src/small_linux.rs.
// Everything downloaded is checked against the hashes below. What is needed to
// build those programs again is in the links of the README written beside it.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, rmSync, utimesSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { gunzipSync, gzipSync } from 'node:zlib';

const ALPINE = 'https://dl-cdn.alpinelinux.org/alpine/v3.25/main';
const KERNEL = '7.3.11';
const FILES = {
  kernelX64: [`${ALPINE}/x86_64/linux-virt-${KERNEL}-r0.apk`, 'f74b08817b02fba8ec093c3c56f637b40bc6e059fc4543b404e67883f63654b6'],
  kernelArm64: [`${ALPINE}/aarch64/linux-virt-${KERNEL}-r0.apk`, '4562d3208109d16b778cc01842be2c3372d4b7a9d57c34b410e130fd27ac74ee'],
  certificates: [`${ALPINE}/x86_64/ca-certificates-bundle-20261020-r0.apk`, '71e9b0df65600594dd5d68b623990ac5fee3612d586baefbe77bdd71e9f91248'],
  // The server is always of 64-bit Intel, also on Apple chips.
  ubuntu: ['https://cdimage.ubuntu.com/ubuntu-base/releases/24.04/release/ubuntu-base-24.04.5-base-amd64.tar.gz', 'e77b6f10c2590cef872b33ee9f635a0e3fd1f57fb074c0e52b5c7f56147a0c86'],
};
const MODULES = ['rng-core', 'virtio-rng', 'fuse', 'virtiofs', 'vsock', 'vmw_vsock_virtio_transport_common', 'vmw_vsock_virtio_transport', 'dummy'];
const LIBRARIES = ['libc.so.6', 'libm.so.6', 'libdl.so.2', 'libpthread.so.0', 'librt.so.1', 'libresolv.so.2', 'libnss_dns.so.2', 'libnss_files.so.2', 'libgcc_s.so.1',
  // For Endstone: its Python and its plugins in C++.
  'libutil.so.1', 'libstdc++.so.6'];

const [arch, folder] = process.argv.slice(2);
if (!['x64', 'arm64'].includes(arch) || !folder) throw new Error('node scripts/build-guest.mjs <x64|arm64> <folder>');
const root = fileURLToPath(new URL('..', import.meta.url));
const cache = join(homedir(), '.cache', 'fogat-guest');
mkdirSync(cache, { recursive: true });

async function get([url, wanted]) {
  const file = join(cache, url.split('/').at(-1).replace(/^/, url.includes('aarch64') ? 'arm64-' : ''));
  if (!existsSync(file)) {
    const answer = await fetch(url);
    if (!answer.ok) throw new Error(`${url}: ${answer.status}`);
    writeFileSync(file, Buffer.from(await answer.arrayBuffer()));
  }
  const hash = createHash('sha256').update(readFileSync(file)).digest('hex');
  if (hash !== wanted) throw new Error(`${file}: ${hash}`);
  return file;
}

/** The files of a .tar.gz, or of an .apk, which is several of them in a row. */
function unpack(file) {
  const data = gunzipSync(readFileSync(file), { maxOutputLength: 2 ** 30 });
  const found = new Map();
  let longName = '';
  for (let at = 0; at + 512 <= data.length; ) {
    const text = (from, to) => data.toString('latin1', at + from, at + to).split('\0')[0];
    const size = parseInt(text(124, 136), 8) || 0;
    const kind = String.fromCharCode(data[at + 156]);
    const body = data.subarray(at + 512, at + 512 + size);
    const name = longName || [text(345, 500), text(0, 100)].filter(Boolean).join('/');
    if (kind === 'x') longName = /\d+ path=([^\n]+)\n/.exec(body.toString())?.[1] ?? '';
    else {
      if (kind === '0' || kind === '\0') found.set(name.replace(/^\.\//, ''), body);
      if (kind === '2') found.set(name.replace(/^\.\//, ''), text(157, 257));
      longName = '';
    }
    at += 512 + Math.ceil(size / 512) * 512;
  }
  return found;
}

const [kernelApk, certificatesApk, ubuntuTar] = await Promise.all([get(arch === 'x64' ? FILES.kernelX64 : FILES.kernelArm64), get(FILES.certificates), get(FILES.ubuntu)]);
const kernelFiles = unpack(kernelApk);
const ubuntu = unpack(ubuntuTar);
const bytes = (files, ends) => {
  const [, body] = [...files].find(([name, content]) => name.endsWith(ends) && typeof content !== 'string') ?? [];
  if (!body?.length) throw new Error(`There is no ${ends}`);
  return body;
};

const target = `${arch === 'x64' ? 'x86_64' : 'aarch64'}-unknown-linux-musl`;
const targets = resolve(root, process.env.CARGO_TARGET_DIR ?? 'target');
execFileSync('cargo', ['build', '--release', '--locked', '-p', 'fogat-guest', '--target', target], {
  cwd: root,
  stdio: 'inherit',
  env: { ...process.env, [`CARGO_TARGET_${target.replaceAll('-', '_').toUpperCase()}_LINKER`]: 'rust-lld', RUSTFLAGS: '-C strip=symbols' },
});

// ---- The files it starts with, in the format of the kernel (cpio) ----
const parts = [];
let count = 0;
function add(name, mode, body = Buffer.alloc(0)) {
  const title = Buffer.from(`${name}\0`);
  const fields = [++count, mode, 0, 0, 1, 0, body.length, 0, 0, 0, 0, title.length, 0];
  const head = Buffer.concat([Buffer.from(`070701${fields.map((n) => n.toString(16).padStart(8, '0')).join('')}`), title]);
  const pad = (length) => Buffer.alloc((4 - (length % 4)) % 4);
  parts.push(head, pad(head.length), body, pad(body.length));
}
for (const name of ['dev', 'etc', 'etc/ssl', 'etc/ssl/certs', 'lib64', 'lib', 'lib/x86_64-linux-gnu', 'modules', 'proc', 'rosetta', 'server', 'sys', 'tmp']) add(name, 0o040755);
// So that something can be said before anything is ready.
{
  const title = Buffer.from('dev/console\0');
  const fields = [++count, 0o020600, 0, 0, 1, 0, 0, 0, 0, 5, 1, title.length, 0];
  const head = Buffer.concat([Buffer.from(`070701${fields.map((n) => n.toString(16).padStart(8, '0')).join('')}`), title]);
  parts.push(head, Buffer.alloc((4 - (head.length % 4)) % 4));
}
add('init', 0o100755, readFileSync(join(targets, target, 'release', 'fogat-guest')));
for (const name of LIBRARIES) {
  let content = [...ubuntu].find(([path]) => path === `usr/lib/x86_64-linux-gnu/${name}`)?.[1];
  if (typeof content === 'string') content = ubuntu.get(`usr/lib/x86_64-linux-gnu/${content}`);
  if (!content?.length) throw new Error(`There is no ${name}`);
  add(`lib/x86_64-linux-gnu/${name}`, 0o100755, content);
}
add('lib64/ld-linux-x86-64.so.2', 0o100755, bytes(ubuntu, 'x86_64-linux-gnu/ld-linux-x86-64.so.2'));
const modules = arch === 'arm64' ? [...MODULES, 'binfmt_misc'] : MODULES;
for (const name of modules) add(`modules/${name}`, 0o100644, gunzipSync(bytes(kernelFiles, `/${name}.ko.gz`)));
add('modules/list', 0o100644, Buffer.from(modules.join('\n')));
add('etc/nsswitch.conf', 0o100644, Buffer.from('hosts: files dns\n'));
add('etc/hosts', 0o100644, Buffer.from('127.0.0.1 localhost\n'));
add('etc/resolv.conf', 0o100644, Buffer.from('nameserver 127.0.0.1\n'));
add('etc/passwd', 0o100644, Buffer.from('root:x:0:0::/:/\n'));
add('etc/ssl/certs/ca-certificates.crt', 0o100644, bytes(unpack(certificatesApk), 'ca-certificates.crt'));
add('TRAILER!!!', 0);

/** On Apple chips the kernel cannot be compressed: it comes inside a program. */
function plainKernel(file) {
  if (arch === 'x64') return file;
  if (file.toString('latin1', 4, 8) === 'zimg') {
    const [from, length] = [file.readUInt32LE(8), file.readUInt32LE(12)];
    return gunzipSync(file.subarray(from, from + length));
  }
  return file[0] === 0x1f ? gunzipSync(file) : file;
}
const kernel = plainKernel(bytes(kernelFiles, 'boot/vmlinuz-virt'));
if (arch === 'arm64' && kernel.toString('latin1', 56, 60) !== 'ARM\x64') throw new Error('That is not a kernel');

mkdirSync(folder, { recursive: true });
writeFileSync(join(folder, 'kernel'), kernel);
writeFileSync(join(folder, 'start.gz'), gzipSync(Buffer.concat(parts), { level: 9 }));
writeFileSync(
  join(folder, 'README.txt'),
  `The small Linux where Fogat runs Mojang's Bedrock server on a Mac (${arch}).
It has nothing of Mojang's. Made by scripts/build-guest.mjs of Fogat.

Linux ${KERNEL}, GPL-2.0, as Alpine Linux builds it:
  https://cdn.kernel.org/pub/linux/kernel/v7.x/linux-${KERNEL}.tar.xz
  https://gitlab.alpinelinux.org/alpine/aports/-/tree/3.25-stable/main/linux-lts
GNU C Library, LGPL-2.1, and libgcc, GPL-3.0 with its runtime exception, of Ubuntu 24.04:
  https://launchpad.net/ubuntu/noble/+source/glibc
  https://launchpad.net/ubuntu/noble/+source/gcc-14
Certificates of Mozilla, MPL-2.0:
  https://pkgs.alpinelinux.org/package/v3.25/main/x86_64/ca-certificates-bundle
fogat-guest, GPL-3.0, crates/fogat-guest:
  https://github.com/raimondarias/Fogat
`,
);
// Always the same file for the same content, so its hash can be repeated.
const names = ['README.txt', 'kernel', 'start.gz'];
for (const name of names) utimesSync(join(folder, name), 1.7e9, 1.7e9);
const zip = resolve(folder, `fogat-linux-${arch}.zip`);
rmSync(zip, { force: true });
execFileSync('zip', ['-q', '-X', zip, ...names], { cwd: folder, env: { ...process.env, TZ: 'UTC' } });
console.log(`sha256 ${createHash('sha256').update(readFileSync(zip)).digest('hex')}`);
console.log(`${arch}: ${Math.round(kernel.length / 1024)} KB and ${Math.round(readFileSync(join(folder, 'start.gz')).length / 1024)} KB`);
