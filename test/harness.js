// Test harness for game logic
const fs = require('fs');
const vm = require('vm');
const path = require('path');
const GAME_DIR = path.join(__dirname, '..', 'js');

// Nạp Rust/WASM (fs_char.wasm) để Node test dùng đúng vật lý Rust, không phải fallback JS.
function loadFSChar() {
    try {
        const bytes = fs.readFileSync(path.join(GAME_DIR, 'fs_char.wasm'));
        const mod = new WebAssembly.Module(bytes);
        const inst = new WebAssembly.Instance(mod, {});
        const ex = inst.exports;
        return {
            ready: true,
            physicsStep(input) {
                ex.fs_physics_step(
                    input.x, input.y, input.vx, input.vy,
                    input.height, input.heightVel, input.radius, input.dt,
                    input.fx, input.fy, input.fw, input.fh,
                    input.goalHalf, input.barH, input.netDepth, input.postR,
                    input.barHitCd, input.goalBlockTimer
                );
                const b = new Uint8Array(ex.memory.buffer, ex.fs_result_ptr(), ex.fs_result_len());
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
            }
        };
    } catch (e) {
        console.error('[harness] Không nạp được fs_char.wasm:', e.message);
        return null;
    }
}

const elementMock = () => ({
    classList: { add: () => {}, remove: () => {} },
    style: {},
    textContent: '', value: '', onclick: null, onchange: null, width: 0, height: 0,
    getContext: () => new Proxy({}, { get: () => (prop) => {
        if (prop === 'createLinearGradient') return () => ({ addColorStop: () => {} });
        if (prop === 'getContext') return () => ({});
        return () => {};
    }})
});

function createSandbox() {
    const sandbox = {
        window: { addEventListener: () => {}, AudioContext: function() {
            const param = () => ({
                value: 0,
                exponentialRampToValueAtTime: () => {},
                linearRampToValueAtTime: () => {},
                setValueAtTime: () => {},
                cancelScheduledValues: () => {}
            });
            const node = () => ({ connect: () => {}, disconnect: () => {}, gain: param(),
                frequency: param(), Q: param(), type: '', buffer: null,
                start: () => {}, stop: () => {}, loop: false, loopStart: 0, loopEnd: 0 });
            this.sampleRate = 44100;
            this.createGain = node;
            this.createBiquadFilter = node;
            this.createBufferSource = node;
            this.createBuffer = (ch, len) => ({ getChannelData: () => new Float32Array(len), length: len, numberOfChannels: ch });
            this.createOscillator = node;
            this.destination = {};
            this.currentTime = 0;
        }},
        document: { readyState: 'loading', addEventListener: () => {}, getElementById: elementMock, createElement: () => ({}) },
        requestAnimationFrame: () => {}, addEventListener: () => {},
        navigator: { getGamepads: () => [] },
        localStorage: (() => {
            let store = {};
            return {
                getItem: (k) => store[k] !== undefined ? store[k] : null,
                setItem: (k, v) => { store[k] = String(v); },
                removeItem: (k) => { delete store[k]; },
                clear: () => { store = {}; }
            };
        })(),
        console, Math, JSON, Date, setTimeout, clearTimeout, setInterval, clearInterval,
        performance: { now: () => Date.now() }
    };
    sandbox.globalThis = sandbox;
    sandbox.FSChar = loadFSChar();
    sandbox.window.FSChar = sandbox.FSChar;
    vm.createContext(sandbox);
    for (const s of ['game.js', 'entities.js', 'field.js', 'ai.js', 'ui.js', 'main.js']) {
        vm.runInContext(fs.readFileSync(path.join(GAME_DIR, s), 'utf8'), sandbox, { filename: s });
    }
    return sandbox;
}

function createCanvas() {
    return {
        width: 1000, height: 650,
        getContext: () => new Proxy({}, { get: () => (prop) => {
            if (prop === 'createLinearGradient') return () => ({ addColorStop: () => {} });
            return () => {};
        }})
    };
}

module.exports = { createSandbox, createCanvas };
