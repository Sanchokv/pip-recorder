// Run the platform-independent Rust tests when no native Windows linker is installed.
const fs = require('node:fs');
const { WASI } = require('node:wasi');
const wasm = process.argv[2];
if (!wasm) throw new Error('Pass the path of a Rust WASI test module.');
const wasi = new WASI({version: 'preview1', args: [wasm, '--nocapture'], env: {}});
WebAssembly.instantiate(fs.readFileSync(wasm), {wasi_snapshot_preview1: wasi.wasiImport})
    .then(({instance}) => wasi.start(instance));
