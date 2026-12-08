// The level lines behind the first pages: a slow field of contour lines, drawn
// with WebGL, that rises where the pointer is and rings out where it clicks.
// Contour lines are lines of one level, as in Highlevel's mark. With reduced
// motion asked for, the field is drawn once and keeps still; without WebGL,
// the page is drawn without it.
'use strict';

const Field = (() => {
  const reduce = window.matchMedia ? matchMedia('(prefers-reduced-motion: reduce)') : { matches: false };
  let canvas = null;
  let gl = null;
  let failed = false;
  let program = null;
  let u = {};
  let raf = 0;
  let on = false;
  let last = 0;
  let clock = 0;
  let dpr = 1;
  let colors = null;
  const pointer = { x: -1e4, y: -1e4, tx: -1e4, ty: -1e4, pull: 0, tpull: 0 };
  let ripple = [0, 0, -99, 0];
  let opts = { strength: 1, mode: 0 };
  // The colour the field glows in, eased towards what it is asked for.
  let tint = null;
  let tintTo = null;
  let strength = 0;

  const VERTEX1 = 'attribute vec2 a; void main() { gl_Position = vec4(a, 0.0, 1.0); }';
  const VERTEX2 = '#version 300 es\nin vec2 a; void main() { gl_Position = vec4(a, 0.0, 1.0); }';
  const HEAD1 = '#extension GL_OES_standard_derivatives : enable\nprecision highp float;\n#define OUT gl_FragColor\n';
  const HEAD2 = '#version 300 es\nprecision highp float;\nout vec4 fragColor;\n#define OUT fragColor\n';
  const BODY = `
uniform vec2 uRes;
uniform float uTime;
uniform vec2 uPointer;
uniform float uPull;
uniform vec4 uRipple;
uniform vec3 uInk;
uniform vec3 uTint;
uniform float uStrength;
uniform float uMode;

vec2 grad(vec2 p) {
  p = vec2(dot(p, vec2(127.1, 311.7)), dot(p, vec2(269.5, 183.3)));
  return -1.0 + 2.0 * fract(sin(p) * 43758.5453123);
}

float noise(vec2 p) {
  vec2 i = floor(p);
  vec2 f = fract(p);
  vec2 s = f * f * (3.0 - 2.0 * f);
  return mix(mix(dot(grad(i), f), dot(grad(i + vec2(1.0, 0.0)), f - vec2(1.0, 0.0)), s.x),
             mix(dot(grad(i + vec2(0.0, 1.0)), f - vec2(0.0, 1.0)), dot(grad(i + vec2(1.0, 1.0)), f - vec2(1.0, 1.0)), s.x), s.y);
}

float fbm(vec2 p) {
  float v = 0.0;
  float a = 0.5;
  mat2 turn = mat2(0.8, 0.6, -0.6, 0.8);
  for (int i = 0; i < 4; i++) {
    v += a * noise(p);
    p = turn * p * 2.03;
    a *= 0.5;
  }
  return v;
}

void main() {
  vec2 frag = gl_FragCoord.xy;
  vec2 uv = frag / uRes;
  float size = max(uRes.x, uRes.y);
  vec2 p = frag / size;
  vec2 at = uPointer / size;
  float t = uTime;

  // The land: noise, folded over itself, drifting slowly.
  vec2 q = p * 2.1;
  vec2 warp = vec2(fbm(q + vec2(0.0, t * 0.021)), fbm(q + vec2(4.7, -t * 0.017)));
  float level = fbm(q + 1.4 * warp + vec2(t * 0.013, 0.0));

  // The pointer raises a hill under it.
  float d = length(p - at);
  float hill = exp(-d * d / 0.012);
  level += uPull * 0.2 * hill;

  // A click rings out from where it was.
  float age = t - uRipple.z;
  float ring = 0.0;
  if (age > 0.0 && age < 2.8) {
    float rd = length(p - uRipple.xy / size);
    float r = rd - age * 0.3;
    ring = exp(-r * r / 0.0012) * (1.0 - age / 2.8) * uRipple.w;
    level += 0.05 * ring;
  }

  // The lines: one for each level, and every fifth a stronger one, as on a map.
  float n = level * 32.0;
  float fw = max(fwidth(n), 1e-4);
  float dist = abs(fract(n + 0.5) - 0.5) / fw;
  float index = 1.0 - step(0.5, mod(floor(n + 0.5), 5.0));
  float line = 1.0 - smoothstep(mix(0.45, 0.8, index), mix(1.35, 1.9, index), dist);
  // Where they crowd closer than a pixel or two, they fade rather than shimmer.
  line *= 1.0 - smoothstep(0.3, 0.75, fw);

  float glow = clamp(exp(-d * d / 0.035) * uPull * 1.2 + ring, 0.0, 1.0);
  vec3 colour = mix(uInk, uTint, glow);
  float alpha = line * (mix(0.09, 0.22, index) + glow * 0.55);

  // Quieter under the words, so that they read first.
  float mask = uMode < 0.5
    ? mix(0.32, 1.0, smoothstep(0.28, 0.72, uv.x))
    : mix(0.22, 1.0, smoothstep(0.16, 0.44, abs(uv.x - 0.5)));
  mask *= smoothstep(0.0, 0.18, uv.y) * smoothstep(0.0, 0.1, 1.0 - uv.y);
  alpha *= mask * uStrength;

  // And a light under the pointer, in the colour of the glow.
  float light = exp(-d * d / 0.07) * uPull * 0.075 * uStrength;
  OUT = vec4(colour * alpha + uTint * light, clamp(alpha + light, 0.0, 1.0));
}
`;

  function compile(type, source) {
    const s = gl.createShader(type);
    gl.shaderSource(s, source);
    gl.compileShader(s);
    if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s) || 'shader');
    return s;
  }

  function build(two) {
    program = gl.createProgram();
    gl.attachShader(program, compile(gl.VERTEX_SHADER, two ? VERTEX2 : VERTEX1));
    gl.attachShader(program, compile(gl.FRAGMENT_SHADER, (two ? HEAD2 : HEAD1) + BODY));
    gl.bindAttribLocation(program, 0, 'a');
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(program) || 'link');
    gl.useProgram(program);
    // One triangle larger than the screen covers it.
    const buffer = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
    u = {};
    for (const name of ['uRes', 'uTime', 'uPointer', 'uPull', 'uRipple', 'uInk', 'uTint', 'uStrength', 'uMode']) u[name] = gl.getUniformLocation(program, name);
  }

  function setup() {
    if (gl) return true;
    if (failed) return false;
    canvas = document.createElement('canvas');
    canvas.className = 'field';
    canvas.setAttribute('aria-hidden', 'true');
    const want = { alpha: true, premultipliedAlpha: true, antialias: false, depth: false, stencil: false, powerPreference: 'low-power' };
    let two = true;
    try {
      gl = canvas.getContext('webgl2', want);
      if (!gl) {
        two = false;
        gl = canvas.getContext('webgl', want);
        if (gl && !gl.getExtension('OES_standard_derivatives')) gl = null;
      }
      if (gl) build(two);
    } catch (e) {
      gl = null;
    }
    if (!gl) { failed = true; canvas = null; return false; }
    canvas.addEventListener('webglcontextlost', (e) => { e.preventDefault(); cancelAnimationFrame(raf); raf = 0; });
    canvas.addEventListener('webglcontextrestored', () => { try { build(two); wake(); } catch (e) { failed = true; } });
    document.body.prepend(canvas);
    return true;
  }

  function parse(value) {
    const v = String(value || '').trim();
    let m = v.match(/^#([0-9a-f]{3})$/i);
    if (m) return m[1].split('').map((c) => parseInt(c + c, 16) / 255);
    m = v.match(/^#([0-9a-f]{6})$/i);
    if (m) return [0, 2, 4].map((i) => parseInt(m[1].slice(i, i + 2), 16) / 255);
    m = v.match(/^rgba?\(([^)]+)\)$/i);
    if (m) return m[1].split(/[\s,/]+/).slice(0, 3).map((x) => Number(x) / 255);
    return null;
  }

  function readColors() {
    const style = getComputedStyle(document.documentElement);
    colors = { ink: parse(style.getPropertyValue('--ink')) || [0.1, 0.1, 0.12], accent: parse(style.getPropertyValue('--accent')) || [0.17, 0.36, 0.88] };
    if (!tint) tint = (tintTo || colors.accent).slice();
  }

  function resize() {
    dpr = Math.min(window.devicePixelRatio || 1, 1.5);
    const w = Math.max(1, Math.round(innerWidth * dpr));
    const h = Math.max(1, Math.round(innerHeight * dpr));
    if (canvas.width !== w || canvas.height !== h) { canvas.width = w; canvas.height = h; }
    gl.viewport(0, 0, w, h);
  }

  function draw() {
    resize();
    gl.uniform2f(u.uRes, canvas.width, canvas.height);
    gl.uniform1f(u.uTime, clock + 40);
    gl.uniform2f(u.uPointer, pointer.x, pointer.y);
    gl.uniform1f(u.uPull, pointer.pull);
    gl.uniform4f(u.uRipple, ripple[0], ripple[1], ripple[2] + 40, ripple[3]);
    gl.uniform3fv(u.uInk, colors.ink);
    gl.uniform3fv(u.uTint, tint);
    gl.uniform1f(u.uStrength, strength);
    gl.uniform1f(u.uMode, opts.mode);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  }

  function frame(now) {
    raf = 0;
    if (!on || document.hidden || !gl || gl.isContextLost()) return;
    const dt = Math.min(0.05, Math.max(0, (now - (last || now)) / 1000));
    last = now;
    const still = reduce.matches;
    if (!still) clock += dt;
    const k = 1 - Math.exp(-dt * 6);
    pointer.x += (pointer.tx - pointer.x) * k;
    pointer.y += (pointer.ty - pointer.y) * k;
    pointer.pull += (pointer.tpull - pointer.pull) * (1 - Math.exp(-dt * 2.5));
    strength += (opts.strength - strength) * (still ? 1 : 1 - Math.exp(-dt * 1.6));
    const goal = tintTo || colors.accent;
    for (let i = 0; i < 3; i++) tint[i] += (goal[i] - tint[i]) * (still ? 1 : 1 - Math.exp(-dt * 3));
    draw();
    if (!still) raf = requestAnimationFrame(frame);
  }

  function wake() {
    if (on && !raf && gl) { last = performance.now(); raf = requestAnimationFrame(frame); }
  }

  window.addEventListener('pointermove', (e) => {
    if (!on || reduce.matches || e.pointerType === 'touch') return;
    pointer.tx = e.clientX * dpr;
    pointer.ty = (innerHeight - e.clientY) * dpr;
    if (pointer.x < -1e3) { pointer.x = pointer.tx; pointer.y = pointer.ty; }
    pointer.tpull = 1;
    wake();
  }, { passive: true });
  document.documentElement.addEventListener('mouseleave', () => { pointer.tpull = 0; });
  window.addEventListener('blur', () => { pointer.tpull = 0; });
  window.addEventListener('pointerdown', (e) => { if (on && e.button === 0) ring(e.clientX, e.clientY, 1); }, { passive: true });
  window.addEventListener('resize', () => { if (on && gl) { if (reduce.matches) draw(); else wake(); } });
  document.addEventListener('visibilitychange', () => { if (!document.hidden) wake(); });
  if (window.matchMedia) matchMedia('(prefers-color-scheme: dark)').addEventListener('change', () => { if (on && gl) { readColors(); draw(); } });

  /// Show the field: `strength` from 0 to 1, `mode` 0 with the words at the
  /// left, 1 with them in the middle, and `tint` the colour it glows in.
  function show(next) {
    opts = { ...opts, ...(next || {}) };
    if (!setup()) return;
    readColors();
    tintTo = next && 'tint' in next ? (next.tint ? parse(next.tint) : null) : tintTo;
    if (!on) {
      on = true;
      canvas.hidden = false;
      requestAnimationFrame(() => canvas && canvas.classList.add('on'));
    }
    if (reduce.matches) { strength = opts.strength; tint = (tintTo || colors.accent).slice(); draw(); }
    wake();
  }

  function hide() {
    if (!on) return;
    on = false;
    if (canvas) { canvas.classList.remove('on'); canvas.hidden = true; }
    strength = 0;
    cancelAnimationFrame(raf);
    raf = 0;
  }

  /// A ring from a point of the page, as a click makes.
  function ring(x, y, power) {
    if (!on || reduce.matches) return;
    ripple = [x * dpr, (innerHeight - y) * dpr, clock, power || 1];
    wake();
  }

  /// Glow in another colour from now: a hex colour, or null for the accent.
  function tintWith(hex) {
    tintTo = hex ? parse(hex) : null;
    wake();
  }

  return { show, hide, ring, tint: tintWith };
})();
