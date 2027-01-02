// Chụp nhanh khung cảnh Football Story ban ngày (headless Chrome) + kiểm tra lỗi JS.
const fs = require('fs');
const path = require('path');
const puppeteer = require('puppeteer-core');

const CHROME = process.env.CHROME_PATH || 'C:\\Users\\hailinux\\AppData\\Local\\Google\\Chrome\\Application\\chrome.exe';
const URL = 'http://127.0.0.1:8080/';
const OUT = path.join(__dirname, 'screenshots', 'football_story_day.png');

(async () => {
    const browser = await puppeteer.launch({
        executablePath: CHROME, headless: true,
        args: ['--no-sandbox', '--disable-dev-shm-usage', '--enable-unsafe-swiftshader',
            '--use-gl=angle', '--use-angle=gl-egl',
            '--disable-background-timer-throttling', '--disable-backgrounding-occluded-windows',
            '--disable-renderer-backgrounding']
    });
    const page = await browser.newPage();
    await page.setViewport({ width: 1280, height: 720, deviceScaleFactor: 1 });
    const errors = [];
    page.on('console', m => { if (m.type() === 'error') errors.push(m.text()); });
    page.on('pageerror', e => errors.push('pageerror: ' + e.message));

    await page.goto(URL, { waitUntil: 'domcontentloaded', timeout: 30000 });
    await page.waitForFunction('window.game && window.game.renderer3d', { timeout: 30000 });
    await new Promise(r => setTimeout(r, 600));

    await page.evaluate(() => {
        document.getElementById('btn-play').click();
        const g = window.game;
        for (let i = 0; i < 200 && g.state !== 'playing'; i++) g.update(0.016);
        g.cameraMode = 'wide';
        g.renderer3d.setCameraMode('wide');
        for (let i = 0; i < 30; i++) g.renderer3d.frame(1 / 60);
    });
    await new Promise(r => setTimeout(r, 700));
    await page.screenshot({ path: OUT });

    const px = await page.evaluate(() => {
        const r = window.game.renderer3d;
        const gl = r.renderer.getContext();
        r.renderer.render(r.scene, r.camera);
        const W = gl.drawingBufferWidth, H = gl.drawingBufferHeight;
        const buf = new Uint8Array(W * H * 4);
        gl.readPixels(0, 0, W, H, gl.RGBA, gl.UNSIGNED_BYTE, buf);
        let sr = 0, sg = 0, sb = 0, n = 0;
        for (let i = 0; i < buf.length; i += 4 * 13) { sr += buf[i]; sg += buf[i + 1]; sb += buf[i + 2]; n++; }
        return { avg: [Math.round(sr / n), Math.round(sg / n), Math.round(sb / n)], state: window.game.state };
    });
    console.log('state=', px.state, '| avgRGB=', px.avg.join(','), '| errors=', errors.length);
    errors.slice(0, 6).forEach(e => console.log('  ERR:', e.slice(0, 160)));
    await browser.close();
})().catch(e => { console.error('FAILED:', e); process.exit(1); });
