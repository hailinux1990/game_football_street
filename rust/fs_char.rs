// ============================================================================
// fs_char.rs — Football Story-style chunky voxel character generator
//
// Rust -> WebAssembly module. Generates the geometry spec (list of boxes
// attached to a fixed skeleton), a pixel-art face texture, and crowd
// appearance data. The browser (three.js) consumes the binary spec and builds
// meshes; gameplay / controls / AI stay in JavaScript and are untouched.
//
// Compile (no cargo needed):
//   rustc --target wasm32-unknown-unknown -O --crate-type=cdylib \
//         -C link-arg=--export=memory rust/fs_char.rs -o js/fs_char.wasm
//
// WASM ABI (all extern "C"):
//   fs_build_player(team:u32, num:u32, seed:u32, hair:u32, role:u32) -> u32 (bytes)
//   fs_build_crowd(index:u32) -> u32 (bytes)
//   fs_result_ptr() -> u32
//   fs_result_len() -> u32
// ============================================================================

const MAGIC: u32 = 0x46534348; // "FSCH"

// ---- joint ids (must match the skeleton in js/player_model.js) ----
const J_HIPS: u8 = 0;
const J_TORSO: u8 = 1;
const J_HEAD: u8 = 2;
const J_ARML: u8 = 3;
const J_ARML_E: u8 = 4;
const J_ARMR: u8 = 5;
const J_ARMR_E: u8 = 6;
const J_LEGL: u8 = 7;
const J_LEGL_K: u8 = 8;
const J_LEGL_A: u8 = 9;
const J_LEGR: u8 = 10;
const J_LEGR_K: u8 = 11;
const J_LEGR_A: u8 = 12;

// ---- box flags ----
const F_SHADOW: u8 = 1; // cast shadow
const F_RECV: u8 = 2;   // receive shadow
const F_FACE: u8 = 4;   // textured face plane (unlit, transparent)

// ---- global result buffer (single-threaded WASM, safe in practice) ----
// 1 MiB: đủ cho texture sky 256x512x4 (512 KiB) + spec nhân vật (~3 KiB).
const BUF_LEN: usize = 1048576;
static mut BUF: [u8; BUF_LEN] = [0u8; BUF_LEN];
static mut LEN: usize = 0;

// ---------------------------------------------------------------------------
// little helpers
// ---------------------------------------------------------------------------
#[inline]
fn push_u8(v: &mut Vec<u8>, x: u8) {
    v.push(x);
}
#[inline]
fn push_u32(v: &mut Vec<u8>, x: u32) {
    v.extend_from_slice(&x.to_le_bytes());
}
#[inline]
fn push_f32(v: &mut Vec<u8>, x: f32) {
    v.extend_from_slice(&x.to_le_bytes());
}
#[inline]
fn push_f64(v: &mut Vec<u8>, x: f64) {
    v.extend_from_slice(&x.to_le_bytes());
}

#[allow(clippy::too_many_arguments)]
fn push_box(
    v: &mut Vec<u8>,
    joint: u8,
    flags: u8,
    sx: f32,
    sy: f32,
    sz: f32,
    ox: f32,
    oy: f32,
    oz: f32,
    rx: f32,
    ry: f32,
    rz: f32,
    color: u32,
) {
    push_u8(v, joint);
    push_u8(v, flags);
    push_u8(v, 0);
    push_u8(v, 0);
    push_f32(v, sx);
    push_f32(v, sy);
    push_f32(v, sz);
    push_f32(v, ox);
    push_f32(v, oy);
    push_f32(v, oz);
    push_f32(v, rx);
    push_f32(v, ry);
    push_f32(v, rz);
    push_u32(v, color & 0x00ff_ffff);
}

// deterministic xorshift32 PRNG
struct Rng(u32);
impl Rng {
    fn new(seed: u32) -> Self {
        Rng(seed.wrapping_mul(0x9E3779B9).wrapping_add(0x7F4A7C15))
    }
    fn next(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }
    fn below(&mut self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        self.next() % n
    }
}

// ---------------------------------------------------------------------------
// palette (vibrant "cozy pixel" colours, Football Story mood)
// ---------------------------------------------------------------------------
const SKIN: [u32; 6] = [0xffd9b3, 0xeab68f, 0xd29a68, 0xb87d4f, 0x96603c, 0xf7dcc0];
const HAIR: [u32; 6] = [0x2b1a12, 0x3c2415, 0x5a3a1f, 0x14100e, 0x6d4a26, 0x8a5a2a];
const BOOT: [u32; 6] = [0x101418, 0xf5f5f5, 0xe8e01f, 0xff5a1f, 0x2b7bff, 0x23d18b];
const CROWD_SHIRT: [u32; 8] = [0xef476f, 0x4ecdc4, 0xffd166, 0xa06cd5, 0x06d6a0, 0xffffff, 0xff8b3d, 0x3d7bff];

struct Kit {
    shirt: u32,
    dark: u32,
    trim: u32,
    shorts: u32,
    socks: u32,
}

fn kit(team: u32) -> Kit {
    match team {
        1 => Kit {
            shirt: 0x2f9ce8,
            dark: 0x1a6aa8,
            trim: 0xffd166,
            shorts: 0x1f2a44,
            socks: 0x2f9ce8,
        },
        2 => Kit {
            // referee: dark shirt, gold trim
            shirt: 0x1f2330,
            dark: 0x12151d,
            trim: 0xffd24a,
            shorts: 0x15181f,
            socks: 0x15181f,
        },
        _ => Kit {
            shirt: 0xef476f,
            dark: 0xb52b4d,
            trim: 0xffd166,
            shorts: 0x2b1e3a,
            socks: 0xef476f,
        },
    }
}

// ---------------------------------------------------------------------------
// pixel-art face (16x16 RGBA)
// ---------------------------------------------------------------------------
const FACE_W: u32 = 16;
const FACE_H: u32 = 16;

fn face_rgba(seed: u32, hair_color: u32) -> Vec<u8> {
    let mut rng = Rng::new(seed.wrapping_add(77));
    let skin = SKIN[(rng.below(SKIN.len() as u32)) as usize];
    let eye = 0x1a1410u32;
    let mouth = 0x7a3a34u32;
    let brow = hair_color;

    let mut px = vec![0u8; (FACE_W * FACE_H * 4) as usize];
    let mut put = |x: i32, y: i32, c: u32, a: u8| {
        if x < 0 || y < 0 || x >= FACE_W as i32 || y >= FACE_H as i32 {
            return;
        }
        let i = ((y as usize * FACE_W as usize) + x as usize) * 4;
        px[i] = ((c >> 16) & 0xff) as u8;
        px[i + 1] = ((c >> 8) & 0xff) as u8;
        px[i + 2] = (c & 0xff) as u8;
        px[i + 3] = a;
    };

    let mut fill = |x0: i32, y0: i32, w: i32, h: i32, c: u32, a: u8| {
        for y in y0..y0 + h {
            for x in x0..x0 + w {
                put(x, y, c, a);
            }
        }
    };

    // faint skin base so the face reads even without a head box behind it
    fill(2, 2, 12, 12, skin, 255);
    // eyebrows
    fill(2, 4, 4, 1, brow, 255);
    fill(10, 4, 4, 1, brow, 255);
    // eyes (chunky 3x3)
    fill(2, 6, 3, 3, eye, 255);
    fill(11, 6, 3, 3, eye, 255);
    // mouth
    fill(6, 11, 4, 2, mouth, 255);
    // eye highlights (1px, after all fills)
    put(2, 6, 0xffffff, 255);
    put(11, 6, 0xffffff, 255);

    px
}

// ---------------------------------------------------------------------------
// chunky player body
// ---------------------------------------------------------------------------
#[allow(clippy::too_many_arguments)]
fn build_player_spec(team: u32, _num: u32, seed: u32, hair: u32, _role: u32) -> Vec<u8> {
    let mut rng = Rng::new(seed.wrapping_mul(31).wrapping_add(team.wrapping_mul(7)).wrapping_add(1));
    let k = kit(team);
    let skin = SKIN[(rng.below(SKIN.len() as u32)) as usize];
    let hair_color = HAIR[(rng.below(HAIR.len() as u32)) as usize];
    let boot = BOOT[(rng.below(BOOT.len() as u32)) as usize];
    let dark = 0x14161c; // outline/sole dark
    let face = face_rgba(seed, hair_color);

    let mut v: Vec<u8> = Vec::with_capacity(4096);
    push_u32(&mut v, MAGIC);
    push_u32(&mut v, 0); // box_count placeholder
    push_u32(&mut v, FACE_W);
    push_u32(&mut v, FACE_H);
    push_u32(&mut v, face.len() as u32);

    let mut count: u32 = 0;

    // Box helpers as macros (no closures => no shared mutable borrow issues).
    macro_rules! b {
        ($joint:expr, $flags:expr, $sx:expr, $sy:expr, $sz:expr, $ox:expr, $oy:expr, $oz:expr, $color:expr) => {
            push_box(&mut v, $joint, $flags, $sx, $sy, $sz, $ox, $oy, $oz, 0.0, 0.0, 0.0, $color);
            count += 1;
        };
    }
    macro_rules! br {
        ($joint:expr, $flags:expr, $sx:expr, $sy:expr, $sz:expr, $ox:expr, $oy:expr, $oz:expr, $rx:expr, $ry:expr, $rz:expr, $color:expr) => {
            push_box(&mut v, $joint, $flags, $sx, $sy, $sz, $ox, $oy, $oz, $rx, $ry, $rz, $color);
            count += 1;
        };
    }

    // ===== HIPS / SHORTS =====
    b!(J_HIPS, F_SHADOW | F_RECV, 10.2, 4.4, 6.8, 0.0, 2.0, 0.0, k.shorts);
    b!(J_HIPS, F_SHADOW, 10.5, 0.9, 7.0, 0.0, 4.0, 0.0, k.trim);

    // ===== TORSO / SHIRT (chunky, wide) =====
    b!(J_TORSO, F_SHADOW | F_RECV, 10.4, 9.2, 7.2, 0.0, 3.8, 0.0, k.shirt);
    b!(J_TORSO, F_SHADOW, 10.7, 0.8, 7.4, 0.0, 6.4, 0.0, k.trim);
    // shoulders
    b!(J_TORSO, F_SHADOW, 11.2, 1.6, 7.4, 0.0, 7.6, 0.0, k.dark);
    // collar
    b!(J_TORSO, F_SHADOW, 4.8, 1.2, 4.8, 0.0, 8.5, 0.0, k.dark);

    // ===== HEAD (big chunky box) =====
    b!(J_HEAD, F_SHADOW | F_RECV, 8.8, 7.4, 8.4, 0.0, 3.4, 0.0, skin);
    // neck
    b!(J_HEAD, F_SHADOW, 3.0, 1.8, 3.0, 0.0, -0.2, 0.0, skin);
    // ears
    b!(J_HEAD, F_SHADOW, 1.6, 2.0, 1.2, -4.5, 3.2, 0.2, skin);
    b!(J_HEAD, F_SHADOW, 1.6, 2.0, 1.2, 4.5, 3.2, 0.2, skin);

    // hair (style 0=spiky, 1=bowl, 2=flat, else cap)
    let style = hair % 3;
    if style == 0 {
        b!(J_HEAD, F_SHADOW, 9.0, 2.6, 8.6, 0.0, 6.2, 0.0, hair_color);
        for i in 0..5u32 {
            let a = (i as f32 / 5.0) * 3.14159 * 2.0;
            let x = (a.cos() * 2.4) as f32;
            let z = (a.sin() * 2.0) as f32;
            br!(J_HEAD, F_SHADOW, 1.5, 3.4, 1.5, x, 7.4, z, a.cos() * 0.45, 0.0, -a.sin() * 0.45, hair_color);
        }
    } else if style == 1 {
        // bowl: wide fringe
        b!(J_HEAD, F_SHADOW, 9.4, 3.2, 8.8, 0.0, 5.6, 0.2, hair_color);
        b!(J_HEAD, F_SHADOW, 9.4, 1.6, 4.6, 0.0, 5.0, 3.4, hair_color);
    } else {
        b!(J_HEAD, F_SHADOW, 9.0, 2.0, 8.6, 0.0, 6.6, 0.0, hair_color);
    }

    // face plane (unlit, textured) on the front of the head
    push_box(&mut v, J_HEAD, F_FACE, 7.2, 6.4, 1.0, 0.0, 3.5, 4.3, 0.0, 0.0, 0.0, 0xffffff);
    count += 1;

    // ===== ARMS (chunky) =====
    // left upper arm + sleeve
    b!(J_ARML, F_SHADOW, 2.8, 5.2, 3.0, 0.0, -2.9, 0.0, skin);
    b!(J_ARML, F_SHADOW, 3.2, 2.6, 3.4, 0.0, -0.6, 0.0, k.shirt);
    // right upper arm + sleeve
    b!(J_ARMR, F_SHADOW, 2.8, 5.2, 3.0, 0.0, -2.9, 0.0, skin);
    b!(J_ARMR, F_SHADOW, 3.2, 2.6, 3.4, 0.0, -0.6, 0.0, k.shirt);
    // forearms + hands
    b!(J_ARML_E, F_SHADOW, 2.4, 4.6, 2.7, 0.0, -2.3, 0.0, skin);
    b!(J_ARML_E, F_SHADOW, 2.7, 2.2, 2.9, 0.0, -5.3, 0.0, skin);
    b!(J_ARMR_E, F_SHADOW, 2.4, 4.6, 2.7, 0.0, -2.3, 0.0, skin);
    b!(J_ARMR_E, F_SHADOW, 2.7, 2.2, 2.9, 0.0, -5.3, 0.0, skin);

    // ===== LEGS (short & thick) =====
    // thighs (shorts colour top -> keep simple: shorts colour)
    b!(J_LEGL, F_SHADOW, 3.6, 6.6, 4.4, 0.0, -3.25, 0.0, k.shorts);
    b!(J_LEGR, F_SHADOW, 3.6, 6.6, 4.4, 0.0, -3.25, 0.0, k.shorts);
    // socks (lower leg)
    b!(J_LEGL_K, F_SHADOW, 3.1, 5.0, 3.9, 0.0, -2.4, 0.0, k.socks);
    b!(J_LEGL_K, F_SHADOW, 3.4, 0.8, 4.1, 0.0, -0.1, 0.0, k.trim);
    b!(J_LEGR_K, F_SHADOW, 3.1, 5.0, 3.9, 0.0, -2.4, 0.0, k.socks);
    b!(J_LEGR_K, F_SHADOW, 3.4, 0.8, 4.1, 0.0, -0.1, 0.0, k.trim);
    // boots
    b!(J_LEGL_A, F_SHADOW, 3.5, 2.3, 6.4, 0.0, -0.8, 0.9, boot);
    b!(J_LEGL_A, F_SHADOW, 3.5, 0.6, 6.8, 0.0, -1.5, 0.9, dark);
    b!(J_LEGR_A, F_SHADOW, 3.5, 2.3, 6.4, 0.0, -0.8, 0.9, boot);
    b!(J_LEGR_A, F_SHADOW, 3.5, 0.6, 6.8, 0.0, -1.5, 0.9, dark);

    // back number hint (a light panel on the back of the shirt)
    b!(J_TORSO, F_SHADOW | F_RECV, 4.6, 4.6, 0.4, 0.0, 3.8, -3.7, 0xf2f2f4);

    // patch header box_count
    v[4..8].copy_from_slice(&count.to_le_bytes());

    // append face texture
    v.extend_from_slice(&face);
    v
}

// ---------------------------------------------------------------------------
// crowd person appearance (compact record for InstancedMesh)
// ---------------------------------------------------------------------------
fn build_crowd(index: u32) -> Vec<u8> {
    let mut rng = Rng::new(index.wrapping_mul(0x5BD1E995).wrapping_add(0x11));
    let body = CROWD_SHIRT[(rng.below(CROWD_SHIRT.len() as u32)) as usize];
    let skin = SKIN[(rng.below(SKIN.len() as u32)) as usize];
    let hair = HAIR[(rng.below(HAIR.len() as u32)) as usize];
    let head_scale = 0.82 + (rng.next() % 50) as f32 / 100.0; // 0.82..1.31
    let body_scale = 0.85 + (rng.next() % 45) as f32 / 100.0; // 0.85..1.29
    let body_w = 4.0 + (rng.next() % 16) as f32 / 10.0; // 4.0..5.5
    let body_h = 8.0 + (rng.next() % 20) as f32 / 10.0; // 8.0..9.9

    let mut v: Vec<u8> = Vec::with_capacity(28);
    push_u32(&mut v, body);
    push_u32(&mut v, skin);
    push_u32(&mut v, hair);
    push_f32(&mut v, head_scale);
    push_f32(&mut v, body_scale);
    push_f32(&mut v, body_w);
    push_f32(&mut v, body_h);
    v
}

// ---------------------------------------------------------------------------
// cozy day sky (256x512 RGBA): blue->white gradient + cartoon sun + fluffy clouds
// ---------------------------------------------------------------------------
const SKY_W: usize = 256;
const SKY_H: usize = 512;

fn sky_put(px: &mut [u8], x: usize, y: usize, c: u32, a: u8) {
    if x >= SKY_W || y >= SKY_H {
        return;
    }
    let i = (y * SKY_W + x) * 4;
    px[i] = ((c >> 16) & 0xff) as u8;
    px[i + 1] = ((c >> 8) & 0xff) as u8;
    px[i + 2] = (c & 0xff) as u8;
    px[i + 3] = a;
}

fn lerp_color(a: u32, b: u32, t: f32) -> u32 {
    let t = if t < 0.0 {
        0.0
    } else if t > 1.0 {
        1.0
    } else {
        t
    };
    let ar = ((a >> 16) & 0xff) as f32;
    let ag = ((a >> 8) & 0xff) as f32;
    let ab = (a & 0xff) as f32;
    let br = ((b >> 16) & 0xff) as f32;
    let bg = ((b >> 8) & 0xff) as f32;
    let bb = (b & 0xff) as f32;
    let r = (ar + (br - ar) * t) as u8;
    let g = (ag + (bg - ag) * t) as u8;
    let bl = (ab + (bb - ab) * t) as u8;
    ((r as u32) << 16) | ((g as u32) << 8) | (bl as u32)
}

fn sky_rgba() -> Vec<u8> {
    let mut px = vec![0u8; SKY_W * SKY_H * 4];

    // vertical gradient: zenith blue -> horizon near-white
    let last = (SKY_H - 1) as f32;
    for y in 0..SKY_H {
        let t = y as f32 / last;
        let c = if t < 0.5 {
            lerp_color(0x3d9be9, 0x9fd8ff, t / 0.5)
        } else {
            lerp_color(0x9fd8ff, 0xeaf6ff, (t - 0.5) / 0.5)
        };
        for x in 0..SKY_W {
            sky_put(&mut px, x, y, c, 255);
        }
    }

    // cartoon sun (warm, near horizon)
    let (sx, sy, sr) = (200.0f32, 168.0f32, 34.0f32);
    for y in 0..SKY_H {
        for x in 0..SKY_W {
            let dx = x as f32 - sx;
            let dy = y as f32 - sy;
            if dx * dx + dy * dy < sr * sr {
                sky_put(&mut px, x, y, 0xfff3b0, 255);
            }
        }
    }

    // fluffy clouds
    let clouds: [(f32, f32, f32, f32); 6] = [
        (36.0, 130.0, 40.0, 15.0),
        (108.0, 205.0, 52.0, 19.0),
        (178.0, 120.0, 34.0, 14.0),
        (236.0, 270.0, 46.0, 17.0),
        (66.0, 330.0, 58.0, 21.0),
        (160.0, 400.0, 42.0, 16.0),
    ];
    for (cx, cy, rx, ry) in clouds {
        for y in 0..SKY_H {
            for x in 0..SKY_W {
                let dx = (x as f32 - cx) / rx;
                let dy = (y as f32 - cy) / ry;
                if dx * dx + dy * dy < 1.0 {
                    sky_put(&mut px, x, y, 0xffffff, 255);
                }
            }
        }
    }

    px
}

// ---------------------------------------------------------------------------
// ball physics (port of updateBall + checkGoalFrame trong main.js)
// events bitmask: 1=post, 2=bar, 4=wallX, 8=wallY
// ---------------------------------------------------------------------------
#[allow(clippy::too_many_arguments)]
fn physics_step(
    mut x: f64,
    mut y: f64,
    mut vx: f64,
    mut vy: f64,
    mut height: f64,
    mut height_vel: f64,
    b_r: f64,
    dt: f64,
    fx: f64,
    fy: f64,
    fw: f64,
    fh: f64,
    goal_half: f64,
    bar_h: f64,
    net_depth: f64,
    post_r: f64,
    mut bar_hit_cd: f64,
    mut goal_block_timer: f64,
) -> (f64, f64, f64, f64, f64, f64, f64, f64, u32) {
    let mut events: u32 = 0;

    // friction (2 phép nhân riêng để khớp JS từng ULP)
    vx *= 0.985;
    vy *= 0.985;
    vx *= 0.99;
    vy *= 0.99;

    // độ cao bóng bổng
    if height > 0.0 || height_vel > 0.0 {
        height += height_vel * dt * 60.0;
        height_vel -= 0.42 * dt * 60.0;
        if height <= 0.0 {
            height = 0.0;
            if height_vel < -2.5 {
                height_vel = -height_vel * 0.35;
            } else {
                height_vel = 0.0;
            }
            vx *= 0.92;
            vy *= 0.92;
        }
        if height > 130.0 {
            height = 130.0;
            height_vel = 0.0;
        }
    }

    // move
    x += vx * dt * 60.0;
    y += vy * dt * 60.0;

    // stop very slow balls
    if (vx * vx + vy * vy).sqrt() < 0.1 {
        vx = 0.0;
        vy = 0.0;
    }

    // ===== cột dọc & xà ngang =====
    bar_hit_cd = (bar_hit_cd - dt).max(0.0);
    goal_block_timer = (goal_block_timer - dt).max(0.0);
    if bar_hit_cd <= 0.0 {
        let cz = fy + fh / 2.0;
        let center_y3 = b_r + height * 0.8;
        let near_l = (x - fx).abs() < b_r + post_r + 4.0;
        let near_r = (x - (fx + fw)).abs() < b_r + post_r + 4.0;

        'gframe: {
            for gx in [fx, fx + fw] {
                for sgn in [-1.0f64, 1.0f64] {
                    let py = cz + sgn * goal_half;
                    let dx = x - gx;
                    let dy = y - py;
                    let d = (dx * dx + dy * dy).sqrt();
                    if d < b_r + post_r && center_y3 - b_r < bar_h {
                        let mut nx = if d > 0.001 {
                            dx / d
                        } else if gx < fx + 1.0 {
                            1.0
                        } else {
                            -1.0
                        };
                        let ny = if d > 0.001 { dy / d } else { 0.0 };
                        if gx < fx + 1.0 {
                            nx = nx.abs();
                            if nx == 0.0 {
                                nx = 1.0;
                            }
                        } else {
                            nx = -nx.abs();
                            if nx == 0.0 {
                                nx = -1.0;
                            }
                        }
                        x = gx + nx * (b_r + post_r + 0.6);
                        y = py + ny * (b_r + post_r + 0.6);
                        x = x.max(fx + 2.0).min(fx + fw - 2.0);
                        y = y.max(fy + 2.0).min(fy + fh - 2.0);
                        let vn = vx * nx + vy * ny;
                        vx = (vx - 2.0 * vn * nx) * 0.68;
                        vy = (vy - 2.0 * vn * ny) * 0.68;
                        bar_hit_cd = 0.22;
                        goal_block_timer = 0.3;
                        events |= 1;
                        break 'gframe;
                    }
                }
                let near_line = if gx < fx + 1.0 { near_l } else { near_r };
                if near_line
                    && (y - cz).abs() < goal_half + b_r
                    && (center_y3 - bar_h).abs() < b_r + post_r * 0.8
                {
                    let out_dir = if gx < fx + 1.0 { 1.0 } else { -1.0 };
                    x = gx + out_dir * (b_r + 10.0);
                    vx = -vx * 0.55;
                    vy = vy * 0.7;
                    height = 1.5f64.max(height * 0.55);
                    height_vel = -(2.2f64.max(height_vel.abs() * 0.5));
                    bar_hit_cd = 0.25;
                    goal_block_timer = 0.35;
                    events |= 2;
                    break 'gframe;
                }
            }
        }
    }

    // ===== va chạm tường bao =====
    let cz = fy + fh / 2.0;
    let in_goal_y = (y - cz).abs() < goal_half;
    let over_bar = height * 0.8 > bar_h - b_r * 0.5;
    let margin = 6.0;
    if x < fx + margin {
        if !in_goal_y || over_bar {
            x = fx + margin;
            events |= 4;
            vx *= -0.7;
        }
    }
    if x > fx + fw - margin {
        if !in_goal_y || over_bar {
            x = fx + fw - margin;
            events |= 4;
            vx *= -0.7;
        }
    }
    if y < fy + margin {
        y = fy + margin;
        events |= 8;
        vy *= -0.7;
    }
    if y > fy + fh - margin {
        y = fy + fh - margin;
        events |= 8;
        vy *= -0.7;
    }

    // ===== chốt an toàn (vào lưới + biên y) =====
    if x > fx + fw + net_depth {
        x = fx + fw + net_depth;
        if vx > 0.0 {
            vx *= -0.4;
        }
    }
    if x < fx - net_depth {
        x = fx - net_depth;
        if vx < 0.0 {
            vx *= -0.4;
        }
    }
    if y < fy {
        y = fy;
        if vy < 0.0 {
            vy *= -0.6;
        }
    }
    if y > fy + fh {
        y = fy + fh;
        if vy > 0.0 {
            vy *= -0.6;
        }
    }

    (
        x, y, vx, vy, height, height_vel, bar_hit_cd, goal_block_timer, events,
    )
}

// ---------------------------------------------------------------------------
// WASM exports
// ---------------------------------------------------------------------------
fn set_result(v: Vec<u8>) -> u32 {
    unsafe {
        let n = v.len().min(BUF_LEN);
        let dst = std::ptr::addr_of_mut!(BUF) as *mut u8;
        std::ptr::copy_nonoverlapping(v.as_ptr(), dst, n);
        LEN = n;
        n as u32
    }
}

#[no_mangle]
pub extern "C" fn fs_build_player(team: u32, num: u32, seed: u32, hair: u32, role: u32) -> u32 {
    set_result(build_player_spec(team, num, seed, hair, role))
}

#[no_mangle]
pub extern "C" fn fs_build_crowd(index: u32) -> u32 {
    set_result(build_crowd(index))
}

#[no_mangle]
pub extern "C" fn fs_sky() -> u32 {
    set_result(sky_rgba())
}

#[no_mangle]
pub extern "C" fn fs_sky_w() -> u32 {
    SKY_W as u32
}

#[no_mangle]
pub extern "C" fn fs_sky_h() -> u32 {
    SKY_H as u32
}

#[allow(clippy::too_many_arguments)]
#[no_mangle]
pub extern "C" fn fs_physics_step(
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    height: f64,
    height_vel: f64,
    radius: f64,
    dt: f64,
    fx: f64,
    fy: f64,
    fw: f64,
    fh: f64,
    goal_half: f64,
    bar_h: f64,
    net_depth: f64,
    post_r: f64,
    bar_hit_cd: f64,
    goal_block_timer: f64,
) -> u32 {
    let (x, y, vx, vy, height, height_vel, bar_hit_cd, goal_block_timer, events) = physics_step(
        x, y, vx, vy, height, height_vel, radius, dt, fx, fy, fw, fh, goal_half, bar_h, net_depth,
        post_r, bar_hit_cd, goal_block_timer,
    );
    let mut v: Vec<u8> = Vec::with_capacity(68);
    push_f64(&mut v, x);
    push_f64(&mut v, y);
    push_f64(&mut v, vx);
    push_f64(&mut v, vy);
    push_f64(&mut v, height);
    push_f64(&mut v, height_vel);
    push_f64(&mut v, bar_hit_cd);
    push_f64(&mut v, goal_block_timer);
    push_u32(&mut v, events);
    set_result(v)
}

#[no_mangle]
pub extern "C" fn fs_result_ptr() -> u32 {
    std::ptr::addr_of!(BUF) as u32
}

#[no_mangle]
pub extern "C" fn fs_result_len() -> u32 {
    unsafe { LEN as u32 }
}
