// Quick ABI check for js/fs_char.wasm (run with Node, no browser needed).
const fs = require('fs');
const path = require('path');

const bytes = fs.readFileSync(path.join(__dirname, '..', 'js', 'fs_char.wasm'));

(async () => {
    const { instance } = await WebAssembly.instantiate(bytes, {});
    const ex = instance.exports;
    const mem = ex.memory;
    console.log('exports:', Object.keys(ex).sort().join(', '));

    function readResult() {
        const len = ex.fs_result_len();
        const ptr = ex.fs_result_ptr();
        return new Uint8Array(mem.buffer, ptr, len);
    }

    // ---- player ----
    const len = ex.fs_build_player(0, 9, 12345, 0, 0); // red, num 9, seed, hair 0, role 0
    const b = readResult();
    const dv = new DataView(b.buffer, b.byteOffset, b.byteLength);
    console.log('player bytes:', len);
    console.log('magic:', '0x' + dv.getUint32(0, true).toString(16));
    const boxCount = dv.getUint32(4, true);
    const faceW = dv.getUint32(8, true);
    const faceH = dv.getUint32(12, true);
    const faceLen = dv.getUint32(16, true);
    console.log('boxCount:', boxCount, '| face:', faceW + 'x' + faceH, '| faceLen:', faceLen);
    for (let i = 0; i < Math.min(4, boxCount); i++) {
        const off = 20 + i * 44;
        const joint = b[off], flags = b[off + 1];
        const sx = dv.getFloat32(off + 4, true), sy = dv.getFloat32(off + 8, true), sz = dv.getFloat32(off + 12, true);
        const color = '#' + dv.getUint32(off + 40, true).toString(16).padStart(6, '0');
        console.log(`  box[${i}] joint=${joint} flags=${flags} size=${sx.toFixed(1)},${sy.toFixed(1)},${sz.toFixed(1)} color=${color}`);
    }
    const expected = 20 + boxCount * 44 + faceLen;
    console.log('size check:', expected === len ? 'OK' : ('MISMATCH expected=' + expected));

    // face texture has some non-zero pixels?
    const faceStart = 20 + boxCount * 44;
    let opaque = 0;
    for (let i = faceStart; i < faceStart + faceLen; i += 4) if (b[i + 3] > 0) opaque++;
    console.log('face opaque pixels:', opaque);

    // ---- crowd ----
    ex.fs_build_crowd(0);
    const cb = readResult();
    const cdv = new DataView(cb.buffer, cb.byteOffset, cb.byteLength);
    console.log('crowd[0]: body=#' + cdv.getUint32(0, true).toString(16).padStart(6, '0') +
        ' skin=#' + cdv.getUint32(4, true).toString(16).padStart(6, '0') +
        ' hair=#' + cdv.getUint32(8, true).toString(16).padStart(6, '0') +
        ' headScale=' + cdv.getFloat32(12, true).toFixed(2) +
        ' bodyScale=' + cdv.getFloat32(16, true).toFixed(2) +
        ' bodyW=' + cdv.getFloat32(20, true).toFixed(2) +
        ' bodyH=' + cdv.getFloat32(24, true).toFixed(2));
    ex.fs_build_crowd(7);
    const cb7 = readResult();
    const cdv7 = new DataView(cb7.buffer, cb7.byteOffset, cb7.byteLength);
    console.log('crowd[7]: body=#' + cdv7.getUint32(0, true).toString(16).padStart(6, '0') +
        ' headScale=' + cdv7.getFloat32(12, true).toFixed(2));
    console.log('DONE');
})().catch(e => { console.error('FAILED:', e); process.exit(1); });
