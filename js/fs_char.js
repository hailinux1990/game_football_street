// ============================================================
// FSChar — loader + decoder cho js/fs_char.wasm (Rust -> WASM).
// Cung cấp window.FSChar.buildPlayer(...) và .buildCrowd(...).
// Yêu cầu: nạp sau khi có window, trước js/player_model.js.
// ============================================================
(function () {
    const FSChar = {
        ready: false,
        instance: null,
        memory: null,
        wasmUrl: 'js/fs_char.wasm',
        _initPromise: null,

        // Bắt đầu tải + khởi tạo WASM (async, resolve khi sẵn sàng).
        init(url) {
            if (this._initPromise) return this._initPromise;
            if (url) this.wasmUrl = url;
            this._initPromise = fetch(this.wasmUrl)
                .then(r => { if (!r.ok) throw new Error('FSChar: fetch ' + this.wasmUrl + ' -> ' + r.status); return r.arrayBuffer(); })
                .then(bytes => WebAssembly.instantiate(bytes, {}))
                .then(result => {
                    this.instance = result.instance;
                    this.memory = this.instance.exports.memory;
                    this.ready = true;
                    return this;
                })
                .catch(err => {
                    console.error('FSChar: failed to load WASM', err);
                    this._initPromise = null; // cho phép thử lại
                    throw err;
                });
            return this._initPromise;
        },

        // Đọc buffer kết quả hiện tại từ linear memory của WASM.
        _readResult() {
            const ex = this.instance.exports;
            const len = ex.fs_result_len();
            const ptr = ex.fs_result_ptr();
            return new Uint8Array(this.memory.buffer, ptr, len);
        },

        // team: 0=red, 1=blue, 2=ref
        buildPlayer(team, num, seed, hair, role) {
            const ex = this.instance.exports;
            ex.fs_build_player(team, num, seed, hair, role);
            return this._decodePlayer(this._readResult());
        },

        buildCrowd(index) {
            const ex = this.instance.exports;
            ex.fs_build_crowd(index);
            const b = this._readResult();
            const dv = new DataView(b.buffer, b.byteOffset, b.byteLength);
            return {
                bodyColor: dv.getUint32(0, true),
                skinColor: dv.getUint32(4, true),
                hairColor: dv.getUint32(8, true),
                headScale: dv.getFloat32(12, true),
                bodyScale: dv.getFloat32(16, true),
                bodyW: dv.getFloat32(20, true),
                bodyH: dv.getFloat32(24, true)
            };
        },

        // Bầu trời ban ngày kiểu Football Story (RGBA), copy khỏi bộ nhớ WASM.
        buildSky() {
            const ex = this.instance.exports;
            ex.fs_sky();
            const w = ex.fs_sky_w(), h = ex.fs_sky_h();
            const b = this._readResult();
            const data = new Uint8ClampedArray(w * h * 4);
            data.set(b.subarray(0, data.length));
            return { width: w, height: h, data };
        },

        // Vật lý bóng (Rust): nhận trạng thái + tham số, trả trạng thái mới + events.
        physicsStep(input) {
            const ex = this.instance.exports;
            ex.fs_physics_step(
                input.x, input.y, input.vx, input.vy,
                input.height, input.heightVel, input.radius, input.dt,
                input.fx, input.fy, input.fw, input.fh,
                input.goalHalf, input.barH, input.netDepth, input.postR,
                input.barHitCd, input.goalBlockTimer
            );
            const b = new Uint8Array(this.memory.buffer, ex.fs_result_ptr(), ex.fs_result_len());
            const dv = new DataView(b.buffer, b.byteOffset, b.byteLength);
            return {
                x: dv.getFloat64(0, true),
                y: dv.getFloat64(8, true),
                vx: dv.getFloat64(16, true),
                vy: dv.getFloat64(24, true),
                height: dv.getFloat64(32, true),
                heightVel: dv.getFloat64(40, true),
                barHitCd: dv.getFloat64(48, true),
                goalBlockTimer: dv.getFloat64(56, true),
                events: dv.getUint32(64, true)
            };
        },

        _decodePlayer(b) {
            const dv = new DataView(b.buffer, b.byteOffset, b.byteLength);
            const magic = dv.getUint32(0, true);
            if (magic !== 0x46534348) throw new Error('FSChar: bad magic');
            const boxCount = dv.getUint32(4, true);
            const faceW = dv.getUint32(8, true);
            const faceH = dv.getUint32(12, true);
            const faceLen = dv.getUint32(16, true);
            const BOX = 44;
            const boxes = new Array(boxCount);
            let off = 20;
            for (let i = 0; i < boxCount; i++) {
                boxes[i] = {
                    joint: b[off],
                    flags: b[off + 1],
                    sx: dv.getFloat32(off + 4, true),
                    sy: dv.getFloat32(off + 8, true),
                    sz: dv.getFloat32(off + 12, true),
                    ox: dv.getFloat32(off + 16, true),
                    oy: dv.getFloat32(off + 20, true),
                    oz: dv.getFloat32(off + 24, true),
                    rx: dv.getFloat32(off + 28, true),
                    ry: dv.getFloat32(off + 32, true),
                    rz: dv.getFloat32(off + 36, true),
                    color: dv.getUint32(off + 40, true) & 0xffffff
                };
                off += BOX;
            }
            // copy face bytes out of WASM memory (buffer sẽ bị ghi đè ở lần gọi sau)
            let face = null;
            if (faceLen > 0 && faceW > 0 && faceH > 0) {
                face = new Uint8ClampedArray(faceLen);
                face.set(b.subarray(off, off + faceLen));
            }
            return { boxCount, faceW, faceH, face, boxes };
        }
    };

    window.FSChar = FSChar;
})();
