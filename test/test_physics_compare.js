// So sánh vật lý bóng: Rust/WASM vs JS fallback — phải cho kết quả GIỐNG HỆT.
const { createSandbox } = require('./harness.js');
const sandbox = createSandbox();

const code = `
const canvas = { width: 1000, height: 650, getContext: () => new Proxy({}, { get: () => () => {} }) };
const g = new Game(canvas);
g.startMatch();
g.state = 'playing';

function setBall(x, y, vx, vy, height, heightVel) {
    g.ball.pos = new Vector2(x, y);
    g.ball.vel = new Vector2(vx, vy);
    g.ball.height = height; g.ball.heightVel = heightVel;
    g.ball.owner = null; g.ball.hasPhysics = true;
    g._barHitCd = 0; g._goalBlockTimer = 0;
}
function snapshot() {
    return [g.ball.pos.x, g.ball.pos.y, g.ball.vel.x, g.ball.vel.y,
        g.ball.height, g.ball.heightVel, g._barHitCd, g._goalBlockTimer];
}

let mismatch = 0, total = 0;
function compare(x, y, vx, vy, height, heightVel, dt) {
    setBall(x, y, vx, vy, height, heightVel);
    const evJS = g._stepBallPhysicsJS(g.ball, dt);
    const jsState = snapshot();

    setBall(x, y, vx, vy, height, heightVel);
    const evRust = g._stepBallPhysics(g.ball, dt);
    const rustState = snapshot();

    total++;
    const eps = 1e-6;
    let same = evJS === evRust;
    if (same) {
        for (let i = 0; i < jsState.length; i++) {
            if (Math.abs(jsState[i] - rustState[i]) > eps) { same = false; break; }
        }
    }
    if (!same) {
        mismatch++;
        if (mismatch <= 5) {
            console.log('MISMATCH in=(' + [x.toFixed(1), y.toFixed(1), vx.toFixed(2), vy.toFixed(2), height.toFixed(2), heightVel.toFixed(2), dt].join(',') + ')');
            console.log('  JS  : ' + jsState.map(v => +v.toFixed(4)).join(',') + ' ev=' + evJS);
            console.log('  RUST: ' + rustState.map(v => +v.toFixed(4)).join(',') + ' ev=' + evRust);
        }
    }
}

const f = g.field;
const cz = f.y + f.height / 2;
const cases = [];
for (let i = 0; i < 800; i++) {
    cases.push([
        f.x + Math.random() * f.width,
        f.y + Math.random() * f.height,
        (Math.random() - 0.5) * 40,
        (Math.random() - 0.5) * 40,
        Math.random() * 140,
        (Math.random() - 0.5) * 20,
        1 / 60
    ]);
}
// edge cases: cột / xà / vào gôn / vượt xà / góc tường / biên
cases.push([f.x + f.width - 10, cz - g.goalHeight / 2, 18, 0, 0, 0, 1 / 60]);
cases.push([f.x + f.width - 6, cz, 20, 0, (g.goalBarHeight - g.ball.radius) / 0.8, 0, 1 / 60]);
cases.push([f.x + f.width - 6, cz + 10, 22, 0, 0, 0, 1 / 60]);
cases.push([f.x + f.width - 20, cz, 30, 0, 90, 0, 1 / 60]);
cases.push([f.x + 5, f.y + 5, -10, -10, 0, 0, 1 / 60]);
cases.push([f.x + f.width - 5, cz, 40, 0, 0, 0, 1 / 60]);
cases.push([f.x + 5, cz, -40, 0, 0, 0, 1 / 60]);

for (const c of cases) compare(c[0], c[1], c[2], c[3], c[4], c[5], c[6]);

console.log('\\n--- so sánh Rust vs JS fallback: ' + total + ' ca, ' + mismatch + ' lệch ---');
console.log(mismatch === 0 ? 'PASS: GIỐNG HỆT' : 'FAIL: ' + mismatch + ' ca lệch');
`;

require('vm').runInContext(code, sandbox, { filename: 'physics-compare' });
