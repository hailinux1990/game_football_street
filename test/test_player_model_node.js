// ============================================================
// TEST PlayerModel (Rust/WASM spec -> three.js) — không cần trình duyệt.
// Nạp fs_char.wasm thật + fs_char.js + player_model.js với stub THREE.
// Kiểm tra: nhân vật dựng đủ khớp (hông/thân/đầu/2 tay/2 chân),
// đủ nhiều bộ phận (>25), có khuôn mặt pixel, trọng tài dùng kit riêng.
//   node test/test_player_model_node.js
// ============================================================
const fs = require('fs');
const path = require('path');

const ROOT = path.join(__dirname, '..');

// ---------- Stub THREE ----------
class Vec3 {
    constructor() { this.x = 0; this.y = 0; this.z = 0; }
    set(x, y, z) { this.x = x; this.y = y; this.z = z; return this; }
}
class Obj {
    constructor() { this.children = []; this.position = new Vec3(); this.rotation = new Vec3(); this.userData = {}; this.visible = true; }
    add(c) { this.children.push(c); c.parent = this; return c; }
    traverse(cb) { cb(this); for (const c of this.children) c.traverse(cb); }
}
class Mesh extends Obj {
    constructor(geometry, material) { super(); this.isMesh = true; this.geometry = geometry; this.material = material; this.castShadow = false; this.receiveShadow = false; }
}
class Geo { constructor(...args) { this.args = args; } dispose() {} }
class Mat { constructor(opts) { Object.assign(this, opts || {}); } dispose() {} }

const THREE = {
    Group: Obj, Mesh,
    BoxGeometry: Geo, PlaneGeometry: Geo, SphereGeometry: Geo, CylinderGeometry: Geo,
    ConeGeometry: Geo, CapsuleGeometry: Geo, RingGeometry: Geo,
    MeshLambertMaterial: Mat, MeshBasicMaterial: Mat, MeshStandardMaterial: Mat,
    DataTexture: class { constructor(data, w, h, f) { this.data = data; this.w = w; this.h = h; this.format = f; this.minFilter = null; this.magFilter = null; this.colorSpace = null; this.needsUpdate = false; } },
    CanvasTexture: class { constructor(c) { this.canvas = c; this.colorSpace = null; this.anisotropy = 1; } },
    Color: class { constructor(c) { this.c = c; } set(c) { this.c = c; return this; } multiplyScalar() { return this; } },
    RGBAFormat: 'RGBA', NearestFilter: 'Nearest', SRGBColorSpace: 'srgb',
    RepeatWrapping: 'repeat', DoubleSide: 'double', BackSide: 'back'
};

// ---------- Stub document + fetch ----------
const fake2d = new Proxy({}, {
    get(t, p) {
        if (!(p in t)) t[p] = (typeof p === 'string') ? (() => {}) : undefined;
        return t[p];
    },
    set(t, p, v) { t[p] = v; return true; }
});
const fakeCanvas = { width: 0, height: 0, getContext() { return fake2d; } };

global.document = { createElement() { return fakeCanvas; } };
global.window = global;

const wasmBytes = fs.readFileSync(path.join(ROOT, 'js', 'fs_char.wasm'));
const wasmAb = new Uint8Array(wasmBytes).buffer;
global.fetch = () => Promise.resolve({ ok: true, status: 200, arrayBuffer: () => Promise.resolve(wasmAb) });

// ---------- Load thật fs_char.js + player_model.js ----------
global.THREE = THREE;
eval(fs.readFileSync(path.join(ROOT, 'js', 'fs_char.js'), 'utf8'));
eval(fs.readFileSync(path.join(ROOT, 'js', 'player_model.js'), 'utf8'));

const results = [];
function check(name, ok, detail) {
    results.push({ name, ok });
    console.log((ok ? '✅ PASS' : '❌ FAIL') + ' · ' + name + (detail ? '  → ' + detail : ''));
    return ok;
}

function meshCount(m) {
    let n = 0;
    m.group.traverse(o => { if (o.isMesh) n++; });
    return n;
}

(async () => {
    await global.FSChar.init();
    check('FSChar (WASM) sẵn sàng', global.FSChar.ready);

    const PlayerModel = global.PlayerModel;
    check('PlayerModel được định nghĩa', typeof PlayerModel === 'function');

    // ---- cầu thủ đội ĐỎ ----
    const p = { team: 'red', playerNum: 9, hairStyle: 0, role: 'forward', pos: { x: 100, y: 100 }, action: null, actionT: 0, actionDur: 0, hasBall: false };
    const m = new PlayerModel(p, { game: null });
    const meshes = meshCount(m);
    check('Cầu thủ đỏ: đủ nhiều bộ phận (>25)', meshes > 25, meshes + ' mesh');
    check('Cầu thủ đỏ: có khuôn mặt pixel', !!m.faceTexture, 'face=' + (m.faceTexture ? m.faceTexture.w + 'x' + m.faceTexture.h : 'null'));
    check('Cầu thủ đỏ: đủ 2 tay (khuỷu)', !!(m.armL && m.armR && m.armL.userData.elbow && m.armR.userData.elbow));
    check('Cầu thủ đỏ: đủ 2 chân (gối + cổ chân)', !!(m.legL && m.legR && m.legL.userData.knee && m.legL.userData.ankle && m.legR.userData.knee && m.legR.userData.ankle));

    // ---- trọng tài ----
    const ref = { team: 'ref', playerNum: 0, hairStyle: 1, role: 'mid', pos: { x: 200, y: 200 }, action: null, actionT: 0, actionDur: 0, hasBall: false };
    const mr = new PlayerModel(ref, { game: null });
    check('Trọng tài: dựng được', meshCount(mr) > 20, meshCount(mr) + ' mesh');
    check('Trọng tài: không có số áo (num=0)', (() => { let n = 0; mr.torso.traverse(o => { if (o.isMesh && o.material && o.material.map && o.material.map.canvas) n++; }); return n === 0; })());

    // ---- cầu thủ đội XANH ----
    const pb = { team: 'blue', playerNum: 4, hairStyle: 2, role: 'defender', pos: { x: 300, y: 300 }, action: null, actionT: 0, actionDur: 0, hasBall: false };
    const mb = new PlayerModel(pb, { game: null });
    check('Cầu thủ xanh: dựng được', meshCount(mb) > 25, meshCount(mb) + ' mesh');

    // ---- chạy 1 frame update để chắc update() không lỗi ----
    try {
        m.prevX = 100; m.prevY = 100; m.dirAngle = 0; m.smoothDir = 0;
        m.update(1 / 60);
        check('update() chạy không lỗi', true);
    } catch (e) {
        check('update() chạy không lỗi', false, String(e));
    }

    const failed = results.filter(r => !r.ok).length;
    console.log('\n' + (failed === 0 ? '✅ TẤT CẢ ' + results.length + ' KIỂM TRA ĐẠT' : '❌ ' + failed + '/' + results.length + ' THẤT BẠI'));
    process.exit(failed === 0 ? 0 : 1);
})().catch(e => { console.error('❌ Lỗi:', e); process.exit(1); });
