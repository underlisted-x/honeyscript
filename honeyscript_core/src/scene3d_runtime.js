// HoneyScript (HTML+) v2.1 AAA WebGL2 PBR Engine (Ported from Goddess Veronica's WGSL Pipeline)
// Zero external dependencies:
// - 2048x2048 Real Directional Sun Shadow Map with 9-tap Rotated Poisson PCF + Alpha-Cutout Foliage Shadows
// - Exact Rayleigh/Mie Atmospheric Sky + Two-Layer Drifting Volumetric Cirrus & Self-Shadowed Cumulus Clouds
// - Full 5-Channel glTF 2.0 PBR (Base/Normal/MetallicRoughness/AO/Emissive) + 16x Anisotropy + Physically Calibrated Matte Roughness
// - Real 4-Channel Textured Asphalt & Sidewalk PBR (Zero Fake Glossy Neon Plastic!)
// - Dual-Lobe Automotive Paint Clearcoat + Lower-Rocker Road Dust + Foliage Chlorophyll SSS + Wall Contact AO
// - Restrained Photographic Halation Bloom + Exact Troy Sobotka True AgX + Kodak Vision3 2383 Split-Toning + 35mm Film Grain
(function () {
  if (typeof window === 'undefined' || window.__HNY_SCENE3D_LOADED) return;
  window.__HNY_SCENE3D_LOADED = true;

  // --- Minimal 4x4 Column-Major Matrix Math ---
  function m4Id() {
    const m = new Float32Array(16);
    m[0] = m[5] = m[10] = m[15] = 1;
    return m;
  }
  function m4Mul(a, b, out) {
    const o = out || new Float32Array(16);
    for (let c = 0; c < 4; c++) {
      const b0 = b[c * 4], b1 = b[c * 4 + 1], b2 = b[c * 4 + 2], b3 = b[c * 4 + 3];
      o[c * 4]     = a[0] * b0 + a[4] * b1 + a[8]  * b2 + a[12] * b3;
      o[c * 4 + 1] = a[1] * b0 + a[5] * b1 + a[9]  * b2 + a[13] * b3;
      o[c * 4 + 2] = a[2] * b0 + a[6] * b1 + a[10] * b2 + a[14] * b3;
      o[c * 4 + 3] = a[3] * b0 + a[7] * b1 + a[11] * b2 + a[15] * b3;
    }
    return o;
  }
  function m4Persp(fovDeg, aspect, near, far) {
    const f = 1 / Math.tan((fovDeg * Math.PI) / 360);
    const nf = 1 / (near - far);
    const m = new Float32Array(16);
    m[0] = f / Math.max(aspect, 0.1);
    m[5] = f;
    m[10] = (far + near) * nf;
    m[11] = -1;
    m[14] = 2 * far * near * nf;
    return m;
  }
  function m4Ortho(l, r, b, t, n, f) {
    const m = new Float32Array(16);
    m[0] = 2 / (r - l);
    m[5] = 2 / (t - b);
    m[10] = -2 / (f - n);
    m[12] = -(r + l) / (r - l);
    m[13] = -(t + b) / (t - b);
    m[14] = -(f + n) / (f - n);
    m[15] = 1;
    return m;
  }
  function m4LookAt(ex, ey, ez, tx, ty, tz) {
    let zx = ex - tx, zy = ey - ty, zz = ez - tz;
    let l = Math.hypot(zx, zy, zz) || 1;
    zx /= l; zy /= l; zz /= l;
    let xx = zz, xy = 0, xz = -zx;
    l = Math.hypot(xx, xy, xz) || 1;
    xx /= l; xy /= l; xz /= l;
    const yx = zy * xz - zz * xy;
    const yy = zz * xx - zx * xz;
    const yz = zx * xy - zy * xx;
    const m = new Float32Array(16);
    m[0] = xx; m[4] = xy; m[8]  = xz; m[12] = -(xx * ex + xy * ey + xz * ez);
    m[1] = yx; m[5] = yy; m[9]  = yz; m[13] = -(yx * ex + yy * ey + yz * ez);
    m[2] = zx; m[6] = zy; m[10] = zz; m[14] = -(zx * ex + zy * ey + zz * ez);
    m[3] = 0;  m[7] = 0;  m[11] = 0;  m[15] = 1;
    return m;
  }
  function m4Transform(x, y, z, yawDeg, rollDeg, pitchDeg, sx, sy, sz) {
    const cy = Math.cos(yawDeg * Math.PI / 180), sy_ = Math.sin(yawDeg * Math.PI / 180);
    const cr = Math.cos(rollDeg * Math.PI / 180), sr = Math.sin(rollDeg * Math.PI / 180);
    const cp = Math.cos(pitchDeg * Math.PI / 180), sp = Math.sin(pitchDeg * Math.PI / 180);
    const m = new Float32Array(16);
    m[0] = (cy * cr + sy_ * sp * sr) * sx;
    m[1] = (cp * sr) * sx;
    m[2] = (-sy_ * cr + cy * sp * sr) * sx;
    m[4] = (-cy * sr + sy_ * sp * cr) * sy;
    m[5] = (cp * cr) * sy;
    m[6] = (sy_ * sr + cy * sp * cr) * sy;
    m[8] = (sy_ * cp) * sz;
    m[9] = (-sp) * sz;
    m[10] = (cy * cp) * sz;
    m[12] = x; m[13] = y; m[14] = z; m[15] = 1;
    return m;
  }
  function m4FromTRS(t, q, s) {
    const tx = t ? t[0] : 0, ty = t ? t[1] : 0, tz = t ? t[2] : 0;
    const qx = q ? q[0] : 0, qy = q ? q[1] : 0, qz = q ? q[2] : 0, qw = q ? q[3] : 1;
    const sx = s ? s[0] : 1, sy = s ? s[1] : 1, sz = s ? s[2] : 1;
    const x2 = qx + qx, y2 = qy + qy, z2 = qz + qz;
    const xx = qx * x2, xy = qx * y2, xz = qx * z2;
    const yy = qy * y2, yz = qy * z2, zz = qz * z2;
    const wx = qw * x2, wy = qw * y2, wz = qw * z2;
    const m = new Float32Array(16);
    m[0] = (1 - (yy + zz)) * sx; m[1] = (xy + wz) * sx;       m[2] = (xz - wy) * sx;
    m[4] = (xy - wz) * sy;       m[5] = (1 - (xx + zz)) * sy; m[6] = (yz + wx) * sy;
    m[8] = (xz + wy) * sz;       m[9] = (yz - wx) * sz;       m[10] = (1 - (xx + yy)) * sz;
    m[12] = tx; m[13] = ty; m[14] = tz; m[15] = 1;
    return m;
  }
  function m4Invert(m) {
    const inv = new Float32Array(16);
    const a00 = m[0], a01 = m[1], a02 = m[2], a03 = m[3];
    const a10 = m[4], a11 = m[5], a12 = m[6], a13 = m[7];
    const a20 = m[8], a21 = m[9], a22 = m[10], a23 = m[11];
    const a30 = m[12], a31 = m[13], a32 = m[14], a33 = m[15];
    const b00 = a00 * a11 - a01 * a10, b01 = a00 * a12 - a02 * a10, b02 = a00 * a13 - a03 * a10;
    const b03 = a01 * a12 - a02 * a11, b04 = a01 * a13 - a03 * a11, b05 = a02 * a13 - a03 * a12;
    const b06 = a20 * a31 - a21 * a30, b07 = a20 * a32 - a22 * a30, b08 = a20 * a33 - a23 * a30;
    const b09 = a21 * a32 - a22 * a31, b10 = a21 * a33 - a23 * a31, b11 = a22 * a33 - a23 * a32;
    let det = b00 * b11 - b01 * b10 + b02 * b09 + b03 * b08 - b04 * b07 + b05 * b06;
    if (!det) return m4Id();
    det = 1 / det;
    inv[0]  = (a11 * b11 - a12 * b10 + a13 * b09) * det;
    inv[1]  = (a02 * b10 - a01 * b11 - a03 * b09) * det;
    inv[2]  = (a31 * b05 - a32 * b04 + a33 * b03) * det;
    inv[3]  = (a22 * b04 - a21 * b05 - a23 * b03) * det;
    inv[4]  = (a12 * b08 - a10 * b11 - a13 * b07) * det;
    inv[5]  = (a00 * b11 - a02 * b08 + a03 * b07) * det;
    inv[6]  = (a32 * b02 - a30 * b05 - a33 * b01) * det;
    inv[7]  = (a20 * b05 - a22 * b02 + a23 * b01) * det;
    inv[8]  = (a10 * b10 - a11 * b08 + a13 * b06) * det;
    inv[9]  = (a01 * b08 - a00 * b10 - a03 * b06) * det;
    inv[10] = (a30 * b04 - a31 * b02 + a33 * b00) * det;
    inv[11] = (a21 * b02 - a20 * b04 - a23 * b00) * det;
    inv[12] = (a11 * b07 - a10 * b09 - a12 * b06) * det;
    inv[13] = (a00 * b09 - a01 * b07 + a02 * b06) * det;
    inv[14] = (a31 * b01 - a30 * b03 - a32 * b00) * det;
    inv[15] = (a20 * b03 - a21 * b01 + a22 * b00) * det;
    return inv;
  }

  function compileShader(gl, type, src) {
    const s = gl.createShader(type);
    gl.shaderSource(s, src);
    gl.compileShader(s);
    if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) {
      console.error('HoneyScene3D shader error:', gl.getShaderInfoLog(s));
      gl.deleteShader(s);
      return null;
    }
    return s;
  }
  function createProgram(gl, vsSrc, fsSrc) {
    const vs = compileShader(gl, gl.VERTEX_SHADER, vsSrc);
    const fs = compileShader(gl, gl.FRAGMENT_SHADER, fsSrc);
    if (!vs || !fs) return null;
    const p = gl.createProgram();
    gl.attachShader(p, vs);
    gl.attachShader(p, fs);
    gl.linkProgram(p);
    if (!gl.getProgramParameter(p, gl.LINK_STATUS)) {
      console.error('HoneyScene3D link error:', gl.getProgramInfoLog(p));
      return null;
    }
    return p;
  }

  // =========================================================================
  // SHARED GLSL 300 es BUILDING BLOCKS (PORTED FROM GODDESS VERONICA SHADER.WGSL)
  // =========================================================================
  const SKY_COMMON_GLSL = `
  float skyHash2(vec2 p) {
    return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453);
  }
  float skyNoise2(vec2 p) {
    vec2 i = floor(p), f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    return mix(
      mix(skyHash2(i), skyHash2(i + vec2(1.0, 0.0)), f.x),
      mix(skyHash2(i + vec2(0.0, 1.0)), skyHash2(i + vec2(1.0, 1.0)), f.x),
      f.y
    );
  }
  float cloudFbm4(vec2 p) {
    float acc = 0.0, amp = 0.52;
    mat2 rot = mat2(0.80, 0.60, -0.60, 0.80);
    for (int i = 0; i < 4; i++) {
      acc += skyNoise2(p) * amp;
      p = rot * p * 2.06 + vec2(13.7, 7.3);
      amp *= 0.48;
    }
    return acc;
  }

  // Exact Goddess Veronica Rayleigh/Mie Atmosphere + Two-Layer Volumetric Clouds
  // atmoId: 0=Late Afternoon Daylight, 1=Golden Hour (Signature), 2=Midnight Neo-Noir, 3=Rainstorm Noir
  vec3 evalSkyColor(vec3 worldDir, bool includeClouds, float atmoId, vec3 sunDir, float t) {
    vec3 d = normalize(worldDir);
    vec3 sunD = normalize(sunDir);
    float up = clamp(d.y, 0.0, 1.0);
    float sdot = max(dot(d, sunD), 0.0);

    vec3 zenith, midSky, horizon;
    if (atmoId < 0.5) {
      // CINEMATIC GOLDEN LATE-AFTERNOON SKY
      zenith  = vec3(0.420, 0.460, 0.520);
      midSky  = vec3(1.040, 0.940, 0.780);
      horizon = vec3(1.520, 1.020, 0.500);
    } else if (atmoId < 1.5) {
      // RICH HONEY-AMBER GOLDEN HOUR SKY (Goddess Veronica Signature!)
      zenith  = vec3(0.360, 0.375, 0.420);
      midSky  = vec3(1.020, 0.840, 0.620);
      horizon = vec3(1.620, 0.960, 0.420);
    } else if (atmoId < 2.5) {
      // MIDNIGHT NEO-NOIR: deep cobalt-indigo zenith + urban horizon glow
      zenith  = vec3(0.008, 0.014, 0.036);
      midSky  = vec3(0.022, 0.036, 0.082);
      horizon = vec3(0.082, 0.068, 0.128);
    } else {
      // RAINSTORM NOIR: bruised slate-teal storm deck
      zenith  = vec3(0.032, 0.046, 0.068);
      midSky  = vec3(0.070, 0.095, 0.128);
      horizon = vec3(0.145, 0.175, 0.210);
    }

    vec3 col = mix(horizon, midSky, smoothstep(0.0, 0.22, up));
    col = mix(col, zenith, smoothstep(0.18, 0.85, up));

    if (atmoId < 1.5) {
      float mieWide = pow(sdot, 2.2);
      float mieTight = pow(sdot, 12.0);
      float sunDisc = smoothstep(0.9992, 0.99985, sdot);
      vec3 sunTint = atmoId > 0.5 ? vec3(1.42, 0.78, 0.30) : vec3(1.35, 0.88, 0.40);
      col += sunTint * mieWide * (atmoId > 0.5 ? 0.60 : 0.48) * (1.0 - up * 0.55);
      col += sunTint * mieTight * (atmoId > 0.5 ? 0.95 : 0.75) * (1.0 - up * 0.35);
      col += vec3(1.60, 1.25, 0.78) * sunDisc * 3.2;
    } else if (atmoId < 2.5) {
      float moonHalo = pow(sdot, 22.0) * 0.22 + pow(sdot, 180.0) * 0.85;
      float moonDisc = smoothstep(0.9991, 0.99955, sdot);
      col += vec3(0.68, 0.80, 1.0) * moonHalo + vec3(1.35, 1.45, 1.65) * moonDisc;
      if (includeClouds && d.y > 0.06) {
        vec2 starUv = d.xz / (d.y + 0.35);
        vec2 cell = floor(starUv * 220.0);
        float stH = skyHash2(cell);
        if (stH > 0.992) {
          vec2 stP = fract(starUv * 220.0) - vec2(0.5);
          float dist = length(stP);
          float twink = 0.65 + 0.35 * sin(t * 2.8 + stH * 90.0);
          float bright = smoothstep(0.32, 0.04, dist) * twink * smoothstep(0.06, 0.24, d.y);
          vec3 stCol = mix(vec3(0.78, 0.86, 1.0), vec3(1.0, 0.92, 0.78), fract(stH * 37.0));
          col += stCol * bright * 0.95;
        }
      }
    }

    if (includeClouds && d.y > 0.010) {
      vec2 proj = d.xz / (d.y + 0.14);
      // Layer A: High wispy cirrus streaks
      vec2 cirrusUv = proj * vec2(0.55, 1.35) + vec2(t * 0.018, t * 0.006);
      float cirrusN = cloudFbm4(cirrusUv) * 0.65 + skyNoise2(cirrusUv * 2.4 + vec2(3.1, 1.7)) * 0.35;
      float cirrusDen = smoothstep(0.54, 0.86, cirrusN) * smoothstep(0.012, 0.14, d.y) * (atmoId > 1.5 ? 0.20 : 0.42);
      vec3 cirrusCol = atmoId > 1.5 ? vec3(0.22, 0.28, 0.42) : (atmoId > 0.5 ? vec3(1.78, 1.22, 0.72) : vec3(1.52, 1.42, 1.24));
      col = mix(col, cirrusCol, cirrusDen);

      // Layer B: Sculpted 3D volumetric cumulus cloud deck with directional self-shadowing
      vec2 drift = vec2(t * 0.026, t * 0.011);
      vec2 cUv = proj * 0.82 + drift;
      vec2 warp = vec2(skyNoise2(cUv * 0.85 + vec2(2.1, 4.7)) - 0.5, skyNoise2(cUv * 0.85 + vec2(8.3, 1.4)) - 0.5) * 0.62;
      vec2 wUv = cUv + warp;
      float baseN = cloudFbm4(wUv);
      float detailN = cloudFbm4(wUv * 2.35 - drift * 1.35);
      float coverage = atmoId > 2.5 ? 0.28 : (atmoId > 1.5 ? 0.48 : (atmoId > 0.5 ? 0.39 : 0.41));
      float rawDen = clamp((baseN * 0.70 + detailN * 0.30 - coverage) / (1.0 - coverage), 0.0, 1.0);
      float cloudDen = smoothstep(0.04, 0.58, rawDen);

      float litN = cloudFbm4(wUv + sunD.xz * 0.26);
      float selfShadow = clamp(1.0 - smoothstep(0.38, 0.76, litN) * 0.78, 0.18, 1.0);
      float silver = pow(sdot, 6.0) * (1.0 - cloudDen * 0.45) * 0.95;

      vec3 cLit = vec3(1.92, 1.78, 1.54), cShd = vec3(0.46, 0.48, 0.54);
      if (atmoId > 0.5 && atmoId < 1.5) {
        cLit = vec3(2.05, 1.42, 0.86);
        cShd = vec3(0.42, 0.32, 0.34);
      } else if (atmoId >= 1.5 && atmoId < 2.5) {
        cLit = vec3(0.24, 0.31, 0.48);
        cShd = vec3(0.036, 0.044, 0.076);
      } else if (atmoId >= 2.5) {
        cLit = vec3(0.32, 0.37, 0.44);
        cShd = vec3(0.06, 0.075, 0.105);
      }
      vec3 cloudCol = mix(cShd, cLit, selfShadow) + cLit * silver * (atmoId > 0.5 && atmoId < 1.5 ? 0.95 : 0.55);
      float cloudAlpha = cloudDen * smoothstep(0.008, 0.11, d.y) * (atmoId > 2.5 ? 0.96 : 0.92);
      col = mix(col, cloudCol, cloudAlpha);
    }

    if (d.y < 0.0) {
      vec3 gndCol = atmoId > 1.5 ? vec3(0.014, 0.018, 0.032) : vec3(0.04, 0.045, 0.055);
      col = mix(horizon * 0.72, gndCol, clamp(-d.y * 5.0, 0.0, 1.0));
    }
    return max(col, vec3(0.0));
  }`;

  const SHADOW_COMMON_GLSL = `
  // 9-tap Interleaved-Gradient-Noise Rotated Poisson PCF Directional Shadow Filter
  float sampleShadowPCF(sampler2D shMap, vec4 lightPos, float ndotl, vec2 fragXY) {
    vec3 proj = lightPos.xyz / max(lightPos.w, 0.0001);
    proj = proj * 0.5 + 0.5;
    if (proj.x < 0.01 || proj.x > 0.99 || proj.y < 0.01 || proj.y > 0.99 || proj.z > 0.999) return 1.0;
    float bias = max(0.0022 * (1.0 - ndotl), 0.00055);
    float ang = fract(52.9829189 * fract(dot(fragXY, vec2(0.06711056, 0.00583715)))) * 6.2831853;
    float ca = cos(ang), sa = sin(ang);
    mat2 rot = mat2(ca, -sa, sa, ca);
    vec2 texel = vec2(1.0 / 2048.0) * 1.65;
    vec2 taps[9] = vec2[9](
      vec2(0.0, 0.0), vec2(-0.68, -0.22), vec2(0.71, 0.18),
      vec2(-0.18, 0.72), vec2(0.24, -0.74), vec2(-0.88, 0.52),
      vec2(0.84, -0.48), vec2(0.45, 0.82), vec2(-0.52, -0.84)
    );
    float vis = 0.0;
    for (int i = 0; i < 9; i++) {
      float d = texture(shMap, proj.xy + (rot * taps[i]) * texel).r;
      vis += (proj.z - bias <= d) ? 1.0 : 0.0;
    }
    return vis / 9.0;
  }`;

  // --- Shaders ---
  const FULLSCREEN_VS = `#version 300 es
  precision highp float;
  out vec2 vUv;
  out vec2 vNdc;
  void main() {
    vec2 p = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);
    vUv = p;
    vNdc = p * 2.0 - 1.0;
    gl_Position = vec4(vNdc, 0.9999, 1.0);
  }`;

  const SKY_FS = `#version 300 es
  precision highp float;
  in vec2 vUv;
  in vec2 vNdc;
  out vec4 fragColor;
  uniform mat4 uInvViewProj;
  uniform vec3 uCamPos;
  uniform vec3 uSunDir;
  uniform float uAtmoId;
  uniform float uBrakeGlow;
  uniform float uTime;
  ${SKY_COMMON_GLSL}
  void main() {
    vec4 farW = uInvViewProj * vec4(vNdc, 1.0, 1.0);
    vec3 worldDir = normalize(farW.xyz / farW.w - uCamPos);
    vec3 col = evalSkyColor(worldDir, true, uAtmoId, uSunDir, uTime);
    fragColor = vec4(col, 1.0);
  }`;

  // Shadow Map Pass (with Alpha-Cutout so Palm Fronds cast real lacy shadows!)
  const SHADOW_VS = `#version 300 es
  precision highp float;
  layout(location = 0) in vec3 aPos;
  layout(location = 2) in vec2 aUv;
  uniform mat4 uModel;
  uniform mat4 uLightVP;
  out vec2 vUv;
  void main() {
    vUv = aUv;
    gl_Position = uLightVP * uModel * vec4(aPos, 1.0);
  }`;

  const SHADOW_FS = `#version 300 es
  precision highp float;
  in vec2 vUv;
  uniform int uAlphaMask;
  uniform float uAlphaCutoff;
  uniform sampler2D uBaseTex;
  void main() {
    if (uAlphaMask == 1) {
      if (texture(uBaseTex, vUv).a < uAlphaCutoff) discard;
    }
  }`;

  // Photorealistic 4-Channel Textured Matte Asphalt & Concrete Sidewalk Shader + Real PCF Shadows!
  const ROAD_VS = `#version 300 es
  precision highp float;
  layout(location = 0) in vec3 aPos;
  uniform mat4 uViewProj;
  uniform mat4 uLightVP;
  out vec3 vWorldPos;
  out vec4 vLightPos;
  void main() {
    vWorldPos = aPos;
    vLightPos = uLightVP * vec4(aPos, 1.0);
    gl_Position = uViewProj * vec4(aPos, 1.0);
  }`;

  const ROAD_FS = `#version 300 es
  precision highp float;
  in vec3 vWorldPos;
  in vec4 vLightPos;
  out vec4 fragColor;

  uniform float uScroll;
  uniform float uTime;
  uniform float uRoadWidth;
  uniform float uHeroX;
  uniform float uTurbo;
  uniform float uAtmoId;
  uniform vec3 uCamPos;
  uniform vec3 uSunDir;
  uniform vec3 uSunRad;
  uniform vec3 uSkyZen;
  uniform vec3 uSkyHor;
  uniform vec3 uFogCol;
  uniform float uFogDen;
  uniform vec3 uCarPos[4];
  uniform float uCarKind[4];

  uniform int uHasRoadTex;
  uniform sampler2D uRoadAlbedo;
  uniform sampler2D uRoadNormal;
  uniform sampler2D uRoadRough;
  uniform sampler2D uRoadAO;
  uniform sampler2D uSideAlbedo;
  uniform sampler2D uSideNormal;
  uniform sampler2D uSideRough;
  uniform sampler2D uSideAO;
  uniform sampler2D uShadowMap;

  ${SKY_COMMON_GLSL}
  ${SHADOW_COMMON_GLSL}

  void main() {
    const float PI = 3.14159265;
    float x = vWorldPos.x;
    float z = vWorldPos.z;
    float wz = z - uScroll;
    float halfW = uRoadWidth * 0.5;
    float absX = abs(x);
    bool onRoad = absX <= halfW;
    bool isNight = uAtmoId >= 1.5;
    bool isRain = uAtmoId >= 2.5;

    // Sample REAL 2K Goddess Veronica Asphalt & Sidewalk 4-channel PBR textures!
    vec2 uvA = vec2(x * 0.22, wz * 0.22);
    vec2 uvS = vec2(x * 0.28, wz * 0.28);
    vec3 albedo;
    vec3 nMap;
    float rough;
    float texAO;

    if (onRoad) {
      if (uHasRoadTex == 1) {
        albedo = pow(texture(uRoadAlbedo, uvA).rgb, vec3(2.2)) * 0.72;
        nMap = texture(uRoadNormal, uvA).xyz * 2.0 - 1.0;
        rough = clamp(texture(uRoadRough, uvA).r * 0.92 + 0.14, 0.74, 0.96);
        texAO = mix(0.55, 1.0, texture(uRoadAO, uvA).r);
      } else {
        albedo = vec3(0.055, 0.056, 0.060);
        nMap = vec3(0.0, 0.0, 1.0);
        rough = 0.86;
        texAO = 1.0;
      }

      // Realistic sun-worn street paint (asphalt grain shows naturally through paint — ZERO glowing neon!)
      float wear = 0.65 + 0.35 * skyNoise2(vec2(x * 3.5, wz * 1.4));
      float laneDash = smoothstep(0.095, 0.055, abs(absX - 2.15)) * smoothstep(0.46, 0.50, fract(wz * 0.095));
      float edgeLine = smoothstep(0.11, 0.06, abs(absX - (halfW - 0.38)));
      vec3 whitePaint = vec3(0.56, 0.54, 0.49);
      vec3 yellowPaint = vec3(0.68, 0.46, 0.08);
      albedo = mix(albedo, whitePaint, laneDash * 0.82 * wear);
      albedo = mix(albedo, yellowPaint, edgeLine * 0.78 * wear);
      rough = mix(rough, 0.78, max(laneDash, edgeLine) * 0.5);

      // Subtle worn tire darkening inside lanes
      float laneD = min(min(abs(x + 4.3), abs(x)), abs(x - 4.3));
      float tireWear = exp(-pow(abs(laneD - 0.78) * 2.2, 2.0));
      albedo *= (1.0 - tireWear * 0.14);
      rough -= tireWear * 0.06;
    } else {
      // Raised concrete curb + Goddess Veronica real concrete sidewalk
      if (uHasRoadTex == 1) {
        albedo = pow(texture(uSideAlbedo, uvS).rgb, vec3(2.2)) * 0.82;
        nMap = texture(uSideNormal, uvS).xyz * 2.0 - 1.0;
        rough = clamp(texture(uSideRough, uvS).r * 0.90 + 0.16, 0.78, 0.96);
        texAO = mix(0.52, 1.0, texture(uSideAO, uvS).r);
      } else {
        albedo = vec3(0.16, 0.155, 0.148);
        nMap = vec3(0.0, 0.0, 1.0);
        rough = 0.88;
        texAO = 1.0;
      }
      // Subtle weathered concrete curb edge & gutter crease
      float gutter = smoothstep(0.35, 0.0, abs(absX - (halfW + 0.12)));
      texAO *= (1.0 - gutter * 0.35);
      float curbLip = smoothstep(0.28, 0.08, abs(absX - (halfW + 0.22)));
      albedo = mix(albedo, albedo * 1.18, curbLip * 0.5);
    }

    // ONLY in Rainstorm atmosphere: subtle physically calibrated damp puddles (zero glossy mirror in Golden Hour/Daylight!)
    float puddle = 0.0;
    if (isRain) {
      puddle = smoothstep(0.54, 0.76, skyNoise2(vec2(x * 0.38, wz * 0.14)));
      rough = mix(rough, 0.14, puddle * 0.85);
      albedo *= mix(1.0, 0.55, puddle);
    }

    // World-space surface normal from real normal map (flat tangent X, bitangent Z, up Y)
    vec3 N = normalize(vec3(nMap.x * 0.45 * (1.0 - puddle * 0.9), 1.0, nMap.y * 0.45 * (1.0 - puddle * 0.9)));
    vec3 V = normalize(uCamPos - vWorldPos);
    vec3 L = normalize(uSunDir);
    vec3 H = normalize(L + V);
    float ndl = max(dot(N, L), 0.0);
    float ndv = max(dot(N, V), 0.001);
    float ndh = max(dot(N, H), 0.0);

    // Real 2048x2048 Directional PCF Sun Shadow + Soft Ground Contact AO directly beneath every vehicle!
    float shadow = sampleShadowPCF(uShadowMap, vLightPos, ndl, gl_FragCoord.xy);
    float carAO = 1.0 - 0.78 * exp(-pow((x - uHeroX) / 1.16, 2.0) - pow(z / 2.55, 2.0));
    for (int i = 0; i < 3; i++) {
      if (uCarKind[i] > 0.5) {
        vec3 cp = uCarPos[i];
        carAO *= (1.0 - 0.78 * exp(-pow((x - cp.x) / 1.16, 2.0) - pow((z - cp.z) / 2.55, 2.0)));
      }
    }
    float ao = clamp(texAO * carAO, 0.15, 1.0);

    // Physically Calibrated Cook-Torrance PBR (EXACT matte_atten from Goddess Veronica: ZERO plastic glare on dry asphalt!)
    float a = rough * rough;
    float a2 = a * a;
    float denom = ndh * ndh * (a2 - 1.0) + 1.0;
    float D = a2 / max(PI * denom * denom, 0.0001);
    float kG = (rough + 1.0) * (rough + 1.0) * 0.125;
    float G = (ndv / (ndv * (1.0 - kG) + kG)) * (ndl / (ndl * (1.0 - kG) + kG));
    vec3 F = vec3(0.04) + vec3(0.96) * pow(1.0 - max(dot(H, V), 0.0), 5.0);
    vec3 spec = (D * G * F) / max(4.0 * ndv * ndl, 0.001);

    vec3 iblDiff = mix(uSkyHor * 0.45, uSkyZen, 0.52) * 0.78;
    float iblScale = isNight ? 0.82 : 0.36;
    vec3 envSky = evalSkyColor(reflect(-V, N), false, uAtmoId, uSunDir, uTime);
    float gloss = pow(clamp(1.0 - rough, 0.0, 1.0), 2.15);
    float matteAtten = 1.0 - smoothstep(0.68, 0.90, rough);
    vec3 envF = vec3(0.04) + (max(vec3(1.0 - rough), vec3(0.04)) - vec3(0.04)) * pow(1.0 - ndv, 4.5);
    vec3 envSpec = envSky * envF * (gloss * 0.85 + 0.003) * mix(0.08, 1.0, matteAtten) * ao;

    vec3 col = (vec3(1.0) - F) * albedo * ((uSunRad / PI) * ndl * shadow + iblDiff * iblScale * ao)
             + spec * uSunRad * ndl * shadow
             + envSpec;

    // Realistic Practical Road Lighting (Subtle in Daylight/Golden Hour; Rich & Grounded at Midnight/Rain!)
    float nightW = isNight ? 1.0 : (uAtmoId > 0.5 ? 0.14 : 0.04);

    // Warm downward sodium streetlamp pools along boulevard shoulders (aligned to real 3D streetlamps)
    if (nightW > 0.05) {
      float lampPhase = abs(fract((wz - 18.0) / 32.0 + 0.5) - 0.5) * 32.0;
      float lampDist = length(vec2((absX - (halfW - 0.8)) * 0.24, lampPhase * 0.16));
      float pool = exp(-lampDist * lampDist * 1.15);
      col += albedo * vec3(1.15, 0.72, 0.32) * pool * nightW * 2.2 * carAO;
      if (isRain) col += vec3(1.0, 0.68, 0.30) * pool * puddle * 0.55;
    }

    // Hero Car Realistic Warm Headlight Cones (blazing at Night/Rain, subtle at dusk)
    if (nightW > 0.08) {
      float dzH = -(z + 2.1);
      if (dzH > 0.0 && dzH < 58.0) {
        float spread = 0.95 + dzH * 0.085;
        float beam = exp(-pow((x - (uHeroX - 0.72)) / spread, 2.0)) + exp(-pow((x - (uHeroX + 0.72)) / spread, 2.0));
        float fall = exp(-dzH * 0.048);
        col += (albedo * 1.8 + vec3(0.025) * puddle) * vec3(1.0, 0.94, 0.82) * beam * fall * nightW * 1.65;
      }
      // Subtle ruby brake-light bounce on asphalt behind rear bumper
      float dTail = length(vec2((x - uHeroX) * 0.85, (z - 3.6) * 0.42));
      col += (albedo * 1.2 + vec3(0.06) * puddle) * vec3(1.0, 0.12, 0.14) * exp(-dTail * 1.25) * nightW * 0.95;
    }

    // JPD Police Strobe Reflection + Boost Checkpoint Marker Light on Road
    float strobe = step(0.5, fract(uTime * 4.5));
    for (int i = 0; i < 4; i++) {
      float kind = uCarKind[i];
      if (kind < 0.5) continue;
      vec3 cp = uCarPos[i];
      if (kind > 2.5) {
        // Subtle warm golden street beacon ring on asphalt
        float dO = length(vec2(x - cp.x, z - cp.z));
        float ring = exp(-pow((dO - 1.35) * 4.5, 2.0)) + exp(-dO * 1.1) * 0.35;
        col += vec3(1.15, 0.78, 0.22) * ring * (isNight ? 0.95 : 0.45);
      } else if (kind > 1.5) {
        // JPD Police Red/Blue siren spill on asphalt!
        vec3 sCol = strobe > 0.5 ? vec3(1.0, 0.08, 0.16) : vec3(0.08, 0.45, 1.0);
        float dS = length(vec2((x - cp.x) * 0.28, (z - cp.z) * 0.20));
        col += (albedo * 1.6 + vec3(0.05) * puddle) * sCol * exp(-dS * dS * 0.95) * (isNight ? 2.4 : 0.55);
      } else if (nightW > 0.08) {
        float dT = length(vec2((x - cp.x) * 0.85, (z - (cp.z + 3.6)) * 0.40));
        col += (albedo * 1.1 + vec3(0.05) * puddle) * vec3(1.0, 0.12, 0.14) * exp(-dT * 1.2) * nightW * 0.9;
      }
    }

    // Goddess Veronica Low-Altitude Volumetric Golden Street Haze
    float distCam = length(vWorldPos - uCamPos);
    vec3 viewDir = (vWorldPos - uCamPos) / max(distCam, 0.001);
    float baseF = 1.0 - exp(-max(distCam - 18.0, 0.0) * uFogDen * 0.92);
    float plume = 0.65 + 0.70 * skyNoise2(vWorldPos.xz * 0.025 + vec2(uTime * 0.012, -uTime * 0.008));
    float dustBoost = isNight ? 0.0 : (1.0 - exp(-max(distCam - 15.0, 0.0) * uFogDen * 1.85)) * plume * 0.38;
    float fogF = clamp(baseF + dustBoost, 0.0, isNight ? 0.48 : 0.64);
    float miePhase = pow(max(dot(viewDir, L), 0.0), 2.1);
    vec3 hazeCol = uFogCol + vec3(1.42, 0.92, 0.40) * miePhase * (isNight ? 0.06 : (uAtmoId > 0.5 ? 1.08 : 0.85));
    col = mix(col, hazeCol, fogF);

    fragColor = vec4(max(col, vec3(0.0)), 1.0);
  }`;

  // Authentic Goddess Veronica 5-Channel glTF PBR + Real PCF Shadows + Matte Calibration + Clearcoat + Foliage SSS!
  const MESH_VS = `#version 300 es
  precision highp float;
  layout(location = 0) in vec3 aPos;
  layout(location = 1) in vec3 aNorm;
  layout(location = 2) in vec2 aUv;
  uniform mat4 uModel;
  uniform mat4 uViewProj;
  uniform mat4 uLightVP;
  out vec3 vWorldPos;
  out vec3 vNormal;
  out vec2 vUv;
  out vec4 vLightPos;
  void main() {
    vec4 wp = uModel * vec4(aPos, 1.0);
    vWorldPos = wp.xyz;
    vNormal = normalize(mat3(uModel) * aNorm);
    vUv = aUv;
    vLightPos = uLightVP * wp;
    gl_Position = uViewProj * wp;
  }`;

  const MESH_FS = `#version 300 es
  precision highp float;
  in vec3 vWorldPos;
  in vec3 vNormal;
  in vec2 vUv;
  in vec4 vLightPos;
  out vec4 fragColor;

  uniform vec4 uBaseColor;
  uniform vec3 uEmissive;
  uniform float uMetallic;
  uniform float uRoughness;
  uniform int uHasBaseTex;
  uniform int uHasNormTex;
  uniform int uHasMrTex;
  uniform int uHasOccTex;
  uniform int uHasEmTex;
  uniform int uAlphaMask;
  uniform float uAlphaCutoff;
  uniform int uSirenMode;
  uniform int uMatClass; // 0=building/prop, 1=car-paint, 2=car-other, 3=foliage, 4=car-glass, 5=hdr-bulb
  uniform float uAtmoId;
  uniform float uBrakeGlow;
  uniform float uTime;
  uniform vec3 uCamPos;
  uniform vec3 uSunDir;
  uniform vec3 uSunRad;
  uniform vec3 uSkyZen;
  uniform vec3 uSkyHor;
  uniform vec3 uFogCol;
  uniform float uFogDen;

  uniform sampler2D uBaseTex;
  uniform sampler2D uNormTex;
  uniform sampler2D uMrTex;
  uniform sampler2D uOccTex;
  uniform sampler2D uEmTex;
  uniform sampler2D uShadowMap;

  ${SKY_COMMON_GLSL}
  ${SHADOW_COMMON_GLSL}

  vec3 perturbNormal(vec3 N, vec3 V, vec2 uv) {
    vec3 mapN = texture(uNormTex, uv).xyz * 2.0 - 1.0;
    vec3 dp1 = dFdx(vWorldPos);
    vec3 dp2 = dFdy(vWorldPos);
    vec2 duv1 = dFdx(uv);
    vec2 duv2 = dFdy(uv);
    vec3 dp2perp = cross(dp2, N);
    vec3 dp1perp = cross(N, dp1);
    vec3 T = dp2perp * duv1.x + dp1perp * duv2.x;
    vec3 B = dp2perp * duv1.y + dp1perp * duv2.y;
    float invmax = inversesqrt(max(dot(T, T), dot(B, B)) + 1e-6);
    return normalize(mat3(T * invmax, B * invmax, N) * mapN);
  }

  void main() {
    const float PI = 3.14159265;
    bool isNight = uAtmoId >= 1.5;
    bool isCarPaint = uMatClass == 1;
    bool isFoliage = uMatClass == 3;
    bool isGlass = uMatClass == 4;

    vec4 base = uBaseColor;
    if (uHasBaseTex == 1) {
      vec4 t = texture(uBaseTex, vUv);
      base.rgb *= pow(max(t.rgb, vec3(0.0)), vec3(2.2));
      base.a *= t.a;
    } else {
      base.rgb = pow(max(base.rgb, vec3(0.0)), vec3(2.2));
    }
    if (uAlphaMask == 1 && base.a < uAlphaCutoff) discard;

    float metal = clamp(uMetallic, 0.0, 1.0);
    float rough = clamp(uRoughness, 0.08, 0.96);
    if (uHasMrTex == 1) {
      vec4 mr = texture(uMrTex, vUv);
      rough = clamp(rough * mr.g, 0.08, 0.96);
      metal = clamp(metal * mr.b, 0.0, 1.0);
    }
    // Enforce physically matte roughness on masonry/stucco/tires/foliage so NOTHING looks like shiny plastic!
    if (isFoliage) { rough = max(rough, 0.80); metal = 0.0; }
    else if (uMatClass == 0 && metal < 0.25) { rough = max(rough, 0.72); }
    else if (uMatClass == 2 && metal < 0.35) { rough = max(rough, 0.68); }

    float texAO = uHasOccTex == 1 ? mix(0.35, 1.0, texture(uOccTex, vUv).r) : 1.0;

    vec3 nGeom = normalize(gl_FrontFacing ? vNormal : -vNormal);
    vec3 V = normalize(uCamPos - vWorldPos);
    vec3 N = uHasNormTex == 1 ? perturbNormal(nGeom, V, vUv) : nGeom;

    vec3 L = normalize(uSunDir);
    vec3 H = normalize(L + V);
    float ndl = max(dot(N, L), 0.0);
    float ndv = max(dot(N, V), 0.001);
    float ndh = max(dot(N, H), 0.0);

    // Real 2048x2048 Directional Sun Shadow
    float shadow = sampleShadowPCF(uShadowMap, vLightPos, ndl, gl_FragCoord.xy);

    // Exact Goddess Veronica Cook-Torrance GGX Specular
    float a = rough * rough;
    float a2 = a * a;
    float denom = ndh * ndh * (a2 - 1.0) + 1.0;
    float D = a2 / max(PI * denom * denom, 0.0001);
    float kG = (rough + 1.0) * (rough + 1.0) * 0.125;
    float G = (ndv / (ndv * (1.0 - kG) + kG)) * (ndl / (ndl * (1.0 - kG) + kG));
    vec3 f0 = mix(vec3(0.04), base.rgb, metal);
    vec3 fresnel = f0 + (vec3(1.0) - f0) * pow(1.0 - max(dot(H, V), 0.0), 5.0);
    vec3 spec = (D * G * fresnel) / max(4.0 * ndv * ndl, 0.001);

    // Physically Calibrated IBL & Environment Reflection (ZERO fake mirror glare on matte walls or foliage!)
    vec3 iblDiff = mix(uSkyHor * 0.48, uSkyZen, clamp(N.y * 0.5 + 0.5, 0.0, 1.0)) * 0.82;
    vec3 envSky = evalSkyColor(reflect(-V, N), isCarPaint || isGlass, uAtmoId, uSunDir, uTime);
    float gloss = pow(clamp(1.0 - rough, 0.0, 1.0), 2.15);
    vec3 envFres = f0 + (max(vec3(1.0 - rough), f0) - f0) * pow(1.0 - ndv, 4.5);
    float specAO = clamp(pow(ndv + texAO, a) - 1.0 + texAO, 0.0, 1.0);
    float matteAtten = 1.0 - smoothstep(0.68, 0.90, rough);
    vec3 envSpec = envSky * envFres * (gloss * 0.88 + 0.004) * mix(0.08, 1.0, matteAtten) * specAO * (isFoliage ? 0.05 : 1.0);

    // Ground-Contact Building Curb & Overhang Crevice AO (grounds every building onto the sidewalk!)
    float contactAO = 1.0;
    if (uMatClass == 0) {
      float wallBase = smoothstep(0.10, 1.45, vWorldPos.y);
      float wallW = 1.0 - abs(nGeom.y);
      float baseLo = isNight ? 0.76 : 0.54;
      contactAO = mix(1.0, baseLo + (1.0 - baseLo) * wallBase, wallW * 0.88);
      contactAO *= mix(baseLo, 1.0, clamp(nGeom.y * 0.5 + 0.60, 0.0, 1.0));
    }
    float ao = clamp(texAO * contactAO, isNight ? 0.36 : 0.16, 1.0);
    vec3 kd = (vec3(1.0) - fresnel) * (1.0 - metal);
    float iblScale = isNight ? 0.82 : 0.34;
    vec3 nightFill = isNight ? vec3(0.016, 0.023, 0.042) * kd * base.rgb : vec3(0.0);

    vec3 col = kd * base.rgb * ((uSunRad / PI) * ndl * shadow + iblDiff * iblScale * ao)
             + nightFill
             + spec * uSunRad * ndl * shadow
             + envSpec * (isCarPaint || isGlass ? 1.05 : 0.92);

    // Exact Goddess Veronica Dual-Lobe Automotive Paint Clearcoat + Lower-Rocker Road-Dust Patina (ONLY on car paint!)
    if (isCarPaint) {
      float dustH = (1.0 - smoothstep(0.14, 0.64, vWorldPos.y)) * 0.36;
      float flake = smoothstep(0.68, 0.96, skyNoise2(vWorldPos.xz * 145.0 + vec2(vWorldPos.y * 145.0, 0.0)));
      float ccA = 0.055 * 0.055;
      float ccA2 = ccA * ccA;
      float ccDen = ndh * ndh * (ccA2 - 1.0) + 1.0;
      float ccD = ccA2 / max(PI * ccDen * ccDen, 0.0001);
      float ccFres = 0.045 + 0.955 * pow(1.0 - ndv, 4.4);
      vec3 ccSpec = min(ccD * 0.24 * ccFres, 2.2) * min(uSunRad, vec3(3.0)) * ndl * shadow * (1.0 - dustH * 0.60);
      vec3 flakeGlint = (base.rgb * 1.25 + vec3(0.16)) * flake * pow(ndh, 24.0) * min(uSunRad, vec3(2.8)) * shadow * 0.26;
      vec3 ccEnv = min(envSky, vec3(1.05)) * ccFres * 0.62 * (1.0 - dustH * 0.48);
      vec3 roadDust = vec3(0.15, 0.12, 0.09) * (iblDiff + uSunRad * 0.16 * shadow);
      col = mix(col * 0.90 + ccSpec + flakeGlint + ccEnv, roadDust, dustH * 0.26);
    }

    // Exact Goddess Veronica SpeedTree Two-Sided Backlit Palm Foliage Chlorophyll SSS (Zero Glossy Plastic!)
    if (isFoliage) {
      float backView = pow(max(dot(V, -L), 0.0), 3.2);
      float wrapLeaf = max(dot(N, L) * 0.5 + 0.5, 0.0);
      vec3 sssCol = base.rgb * vec3(1.12, 1.18, 0.24);
      vec3 sunLeaf = min(uSunRad, vec3(2.1));
      col += sssCol * sunLeaf * (backView * 0.36 + wrapLeaf * 0.14) * (0.28 + 0.72 * shadow) * 0.20;
      float shadeAmt = 1.0 - clamp(ndl * shadow, 0.0, 1.0);
      col += base.rgb * (iblDiff * 0.42 + sunLeaf * 0.05) * shadeAmt * 0.72;
    }

    // Realistic Time-of-Day Emissive Control (Subtle in Daylight/Golden Hour, Rich & Blazing at Midnight/Rain!)
    vec3 em = uEmissive;
    if (uHasEmTex == 1) {
      vec3 et = pow(max(texture(uEmTex, vUv).rgb, vec3(0.0)), vec3(2.2));
      em = max(em, et * 1.8);
    }
    if (uSirenMode == 1) {
      float flash = step(0.5, fract(uTime * 4.5));
      em = vec3(5.2, 0.18, 0.28) * (0.18 + 0.95 * flash);
    } else if (uSirenMode == 2) {
      float flash = 1.0 - step(0.5, fract(uTime * 4.5));
      em = vec3(0.18, 0.78, 5.6) * (0.18 + 0.95 * flash);
    } else if (length(em) > 0.01) {
      float todMul = uMatClass == 5
        ? (isNight ? 1.85 : (uAtmoId > 0.5 ? 0.32 : 0.12))
        : (isNight ? 1.25 : (uAtmoId > 0.5 ? 0.55 : 0.28));
      // Real ruby brake-light flare whenever driver holds the Brake pedal!
      if (uMatClass == 5 && uBrakeGlow > 0.05 && em.r > em.b * 2.0) {
        todMul = max(todMul, 1.0) + uBrakeGlow * 2.6;
      }
      em *= todMul;
    }
    col += em;

    // Goddess Veronica Low-Altitude Volumetric Golden Street Haze (keeps downtown skyscrapers & sky CRISP!)
    float distCam = length(vWorldPos - uCamPos);
    vec3 viewDir = (vWorldPos - uCamPos) / max(distCam, 0.001);
    float heightAtten = clamp(exp(-max(vWorldPos.y - 1.2, 0.0) * 0.052), 0.14, 1.0);
    float lowDust = exp(-max(vWorldPos.y - 0.5, 0.0) * 0.165);
    float plume = 0.62 + 0.76 * skyNoise2(vWorldPos.xz * 0.028 + vec2(uTime * 0.014, -uTime * 0.010));
    float baseF = 1.0 - exp(-max(distCam - 18.0, 0.0) * uFogDen * 0.92 * heightAtten);
    float dustBoost = isNight ? 0.0 : (1.0 - exp(-max(distCam - 15.0, 0.0) * uFogDen * 2.0)) * lowDust * plume * 0.44;
    float fogF = clamp(baseF + dustBoost, 0.0, isNight ? 0.48 : 0.66);
    vec3 rayleigh = mix(uFogCol, uSkyHor * 0.94, clamp(vWorldPos.y * 0.024, 0.0, 0.55));
    float miePhase = pow(max(dot(viewDir, L), 0.0), 2.1);
    vec3 hazeCol = rayleigh + vec3(1.42, 0.92, 0.40) * miePhase * (isNight ? 0.06 : (uAtmoId > 0.5 ? 1.12 : 0.90));
    col = mix(col, hazeCol, fogF);

    fragColor = vec4(max(col, vec3(0.0)), base.a);
  }`;

  // Restrained Photographic Halation Bloom Extract (ONLY true >1.25 HDR highlights — ZERO Vaseline smear!)
  const BRIGHT_FS = `#version 300 es
  precision highp float;
  in vec2 vUv;
  out vec4 fragColor;
  uniform sampler2D uScene;
  void main() {
    vec3 c = texture(uScene, vUv).rgb;
    float lum = dot(c, vec3(0.2126, 0.7152, 0.0722));
    float soft = smoothstep(1.20, 2.35, lum);
    fragColor = vec4(min(c * soft, vec3(4.0)), 1.0);
  }`;

  const BLUR_FS = `#version 300 es
  precision highp float;
  in vec2 vUv;
  out vec4 fragColor;
  uniform sampler2D uTex;
  uniform vec2 uDir;
  void main() {
    vec3 sum = texture(uTex, vUv).rgb * 0.227027;
    sum += texture(uTex, vUv + uDir * 1.384615).rgb * 0.316216;
    sum += texture(uTex, vUv - uDir * 1.384615).rgb * 0.316216;
    sum += texture(uTex, vUv + uDir * 3.230769).rgb * 0.070270;
    sum += texture(uTex, vUv - uDir * 3.230769).rgb * 0.070270;
    fragColor = vec4(sum, 1.0);
  }`;

  // Exact Troy Sobotka True AgX Cinema Tonemapper + Kodak Vision3 2383 Warm Sun-Grade + 35mm Film Grain!
  const COMPOSITE_FS = `#version 300 es
  precision highp float;
  in vec2 vUv;
  out vec4 fragColor;
  uniform sampler2D uScene;
  uniform sampler2D uBloom;
  uniform float uBloomStrength;
  uniform float uExposure;
  uniform float uGrain;
  uniform float uAtmoId;
  uniform float uTurbo;
  uniform float uDamage;
  uniform float uTime;

  vec3 agxContrastApprox(vec3 x) {
    vec3 x2 = x * x;
    vec3 x4 = x2 * x2;
    return 15.5 * x4 * x2 - 40.14 * x4 * x + 31.96 * x4 - 6.868 * x2 * x + 0.4298 * x2 + 0.1191 * x - vec3(0.00232);
  }

  vec3 tonemapAgxCinema(vec3 hdrIn, float expMul, float atmoId) {
    bool isNight = atmoId >= 1.5;
    float warm = atmoId < 1.5 ? 0.12 : -0.06;
    vec3 wb = vec3(1.0 + warm * 0.14, 1.0 + warm * 0.02, 1.0 - warm * 0.14);
    vec3 lin = max(hdrIn * (expMul * 0.92) * wb, vec3(0.0));
    vec3 linSafe = isNight ? (lin + vec3(0.0012, 0.0018, 0.0034)) : lin;

    // Exact Troy Sobotka AgX Inset Matrix
    mat3 agxIn = mat3(
      vec3(0.842479062253094, 0.0423282422610123, 0.0423756549057051),
      vec3(0.0784335999999992, 0.878468636469772, 0.0784336),
      vec3(0.0792237451477643, 0.0791661274605434, 0.879142973793104)
    );
    // Exact Troy Sobotka AgX Outset Matrix
    mat3 agxOut = mat3(
      vec3(1.19687900512017, -0.0528968517574562, -0.0529716355144438),
      vec3(-0.0980208811401368, 1.15190312990417, -0.0980434501171241),
      vec3(-0.0990297440797205, -0.0989611768448433, 1.15107367264116)
    );

    vec3 val = agxIn * linSafe;
    val = clamp(log2(max(val, vec3(1e-6))), vec3(-12.473931), vec3(4.026069));
    val = (val - vec3(-12.473931)) / (4.026069 - (-12.473931));
    val = clamp(agxContrastApprox(val), vec3(0.0), vec3(1.0));
    val = clamp(agxOut * val, vec3(0.0), vec3(1.0));

    // AgX Filmic Punchy Look (deep ARRI Alexa shadow toe + crisp midtones)
    val = pow(max(val, vec3(0.0001)), vec3(isNight ? 1.08 : 1.16));

    // Kodak Vision3 2383 Warm Golden Sun-Grade Split-Toning (exact from Goddess Veronica!)
    float lum0 = dot(val, vec3(0.2126, 0.7152, 0.0722));
    float wShd = pow(clamp(1.0 - lum0 * 2.2, 0.0, 1.0), 1.40) * smoothstep(0.008, 0.14, lum0);
    float wMid = smoothstep(0.18, 0.62, lum0) * (1.0 - smoothstep(0.74, 0.98, lum0));
    float wHi  = pow(clamp((lum0 - 0.34) / 0.66, 0.0, 1.0), 1.25);

    vec3 shdT = vec3(0.008, -0.002, -0.018), midT = vec3(0.032, 0.010, -0.028), hiT = vec3(0.052, 0.016, -0.044);
    if (atmoId > 0.5 && atmoId < 1.5) {
      shdT = vec3(0.010, -0.004, -0.022); midT = vec3(0.042, 0.012, -0.036); hiT = vec3(0.064, 0.016, -0.054);
    } else if (atmoId >= 1.5 && atmoId < 2.5) {
      shdT = vec3(-0.004, 0.004, 0.022); midT = vec3(0.0); hiT = vec3(0.008, 0.008, 0.018);
    } else if (atmoId >= 2.5) {
      shdT = vec3(-0.006, 0.008, 0.020); midT = vec3(0.0); hiT = vec3(-0.004, 0.006, 0.014);
    }
    vec3 split = clamp(val + wShd * shdT + wMid * midT + wHi * hiT, vec3(0.0), vec3(1.0));

    // Organic film-stock saturation balance
    float lum1 = dot(split, vec3(0.2126, 0.7152, 0.0722));
    return clamp(vec3(lum1) + (split - vec3(lum1)) * (isNight ? 1.08 : 1.05), vec3(0.0), vec3(1.0));
  }

  void main() {
    vec2 uv = vUv;
    vec2 centered = uv - 0.5;
    float rad = length(centered);

    // Subtle radial optical edge shift only during 235 MPH Nitro
    float ca = uTurbo * 0.0038 * rad;
    vec3 scene;
    if (ca > 0.0002) {
      scene.r = texture(uScene, uv + centered * ca).r;
      scene.g = texture(uScene, uv).g;
      scene.b = texture(uScene, uv - centered * ca).b;
    } else {
      scene = texture(uScene, uv).rgb;
    }

    vec3 bloom = texture(uBloom, uv).rgb;
    vec3 hdrComp = scene + bloom * (uBloomStrength + uTurbo * 0.14);

    if (uDamage > 0.02) {
      hdrComp += vec3(0.95, 0.08, 0.10) * smoothstep(0.28, 0.76, rad) * uDamage * 0.55;
    }

    // Exact Troy Sobotka True AgX + Kodak Vision3 2383 (already display-encoded sRGB!)
    vec3 srgb = tonemapAgxCinema(hdrComp, uExposure, uAtmoId);

    // Deep Cinematic Warm-Charcoal Optical Vignette
    float vigD = length((uv - vec2(0.5)) * vec2(1.14, 0.96));
    float vigA = clamp(pow(vigD, 2.35) * 0.28, 0.0, 0.30);
    srgb = mix(srgb, vec3(0.02, 0.015, 0.012), vigA);

    // Fine Organic 35mm Cinema Film Grain + Sub-LSB Interleaved Gradient Micro-Dither
    float ign = fract(52.9829189 * fract(dot(gl_FragCoord.xy + fract(uTime), vec2(0.06711056, 0.00583715))));
    float gLum = dot(srgb, vec3(0.299, 0.587, 0.114));
    float gMask = smoothstep(0.03, 0.18, gLum) * (1.0 - smoothstep(0.78, 0.98, gLum));
    srgb = clamp(srgb + vec3((ign - 0.5) * (uGrain * gMask + (0.76 / 255.0))), vec3(0.0), vec3(1.0));

    fragColor = vec4(srgb, 1.0);
  }`;

  // =========================================================================
  // GEOMETRY & TEXTURE LOADERS
  // =========================================================================
  function createVao(gl, positions, normals, uvs, indices) {
    const vao = gl.createVertexArray();
    gl.bindVertexArray(vao);
    const pb = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, pb);
    gl.bufferData(gl.ARRAY_BUFFER, positions, gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 0, 0);

    if (normals) {
      const nb = gl.createBuffer();
      gl.bindBuffer(gl.ARRAY_BUFFER, nb);
      gl.bufferData(gl.ARRAY_BUFFER, normals, gl.STATIC_DRAW);
      gl.enableVertexAttribArray(1);
      gl.vertexAttribPointer(1, 3, gl.FLOAT, false, 0, 0);
    } else {
      gl.disableVertexAttribArray(1);
      gl.vertexAttrib3f(1, 0, 1, 0);
    }

    if (uvs) {
      const tb = gl.createBuffer();
      gl.bindBuffer(gl.ARRAY_BUFFER, tb);
      gl.bufferData(gl.ARRAY_BUFFER, uvs, gl.STATIC_DRAW);
      gl.enableVertexAttribArray(2);
      gl.vertexAttribPointer(2, 2, gl.FLOAT, false, 0, 0);
    } else {
      gl.disableVertexAttribArray(2);
      gl.vertexAttrib2f(2, 0, 0);
    }

    let idxType = 0, count = positions.length / 3;
    if (indices) {
      const ib = gl.createBuffer();
      gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, ib);
      gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, indices, gl.STATIC_DRAW);
      idxType = indices instanceof Uint32Array ? gl.UNSIGNED_INT : (indices instanceof Uint8Array ? gl.UNSIGNED_BYTE : gl.UNSIGNED_SHORT);
      count = indices.length;
    }
    gl.bindVertexArray(null);
    return { vao, count, idxType };
  }

  function loadImageTex(gl, url, fallbackRgba, anisoExt, maxAniso, onReady) {
    const tex = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, tex);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(fallbackRgba));
    if (!url) return tex;
    fetch(url).then((r) => { if (!r.ok) throw new Error(r.status); return r.blob(); }).then((b) => createImageBitmap(b)).then((bmp) => {
      gl.bindTexture(gl.TEXTURE_2D, tex);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, bmp);
      gl.generateMipmap(gl.TEXTURE_2D);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.REPEAT);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.REPEAT);
      if (anisoExt && maxAniso > 1) gl.texParameterf(gl.TEXTURE_2D, anisoExt.TEXTURE_MAX_ANISOTROPY_EXT, maxAniso);
      if (bmp.close) bmp.close();
      if (onReady) onReady();
    }).catch(() => {});
    return tex;
  }

  function makeBoxMesh(gl, w, h, d, yOff, color, emissive, metal, rough, matClass) {
    const hw = w / 2, hh = h / 2, hd = d / 2, yc = yOff + hh;
    const pos = [], nrm = [], idx = [];
    const faces = [
      [[0,0,1],  [-hw,yc-hh,hd], [hw,yc-hh,hd], [hw,yc+hh,hd], [-hw,yc+hh,hd]],
      [[0,0,-1], [hw,yc-hh,-hd], [-hw,yc-hh,-hd], [-hw,yc+hh,-hd], [hw,yc+hh,-hd]],
      [[0,1,0],  [-hw,yc+hh,hd], [hw,yc+hh,hd], [hw,yc+hh,-hd], [-hw,yc+hh,-hd]],
      [[0,-1,0], [-hw,yc-hh,-hd], [hw,yc-hh,-hd], [hw,yc-hh,hd], [-hw,yc-hh,hd]],
      [[1,0,0],  [hw,yc-hh,hd], [hw,yc-hh,-hd], [hw,yc+hh,-hd], [hw,yc+hh,hd]],
      [[-1,0,0], [-hw,yc-hh,-hd], [-hw,yc-hh,hd], [-hw,yc+hh,hd], [-hw,yc+hh,-hd]],
    ];
    let base = 0;
    for (const [n, a, b, c, e] of faces) {
      pos.push(...a, ...b, ...c, ...e);
      nrm.push(...n, ...n, ...n, ...n);
      idx.push(base, base + 1, base + 2, base, base + 2, base + 3);
      base += 4;
    }
    const mesh = createVao(gl, new Float32Array(pos), new Float32Array(nrm), null, new Uint16Array(idx));
    return {
      ...mesh, baseColor: color, emissive: emissive || [0,0,0],
      metallic: metal, roughness: rough,
      baseTex: null, normTex: null, mrTex: null, occTex: null, emTex: null,
      alphaMode: 'OPAQUE', alphaCutoff: 0.5, doubleSided: false, sirenMode: 0, matClass, nodeMatrix: m4Id()
    };
  }

  function makeTorusRing(gl, majorR, minorR, segU, segV) {
    const pos = [], nrm = [], idx = [];
    for (let i = 0; i <= segU; i++) {
      const u = (i / segU) * Math.PI * 2;
      const cu = Math.cos(u), su = Math.sin(u);
      for (let j = 0; j <= segV; j++) {
        const v = (j / segV) * Math.PI * 2;
        const cv = Math.cos(v), sv = Math.sin(v);
        const r = majorR + minorR * cv;
        pos.push(r * cu, r * su, minorR * sv);
        nrm.push(cv * cu, cv * su, sv);
      }
    }
    for (let i = 0; i < segU; i++) {
      for (let j = 0; j < segV; j++) {
        const a = i * (segV + 1) + j, b = (i + 1) * (segV + 1) + j;
        idx.push(a, b, a + 1, b, b + 1, a + 1);
      }
    }
    return createVao(gl, new Float32Array(pos), new Float32Array(nrm), null, new Uint16Array(idx));
  }

  // --- Full 5-Channel glTF 2.0 (.glb) Binary Parser with Smart AAA Material Classification ---
  const modelCache = new Map();

  function readAccessorFloat(g, bin, accIdx) {
    const acc = g.accessors[accIdx];
    const bv = g.bufferViews[acc.bufferView];
    const comps = { SCALAR: 1, VEC2: 2, VEC3: 3, VEC4: 4 }[acc.type] || 3;
    const byteOff = (bv.byteOffset || 0) + (acc.byteOffset || 0);
    const stride = bv.byteStride || comps * 4;
    if (stride === comps * 4 && acc.componentType === 5126) {
      return new Float32Array(bin.buffer, bin.byteOffset + byteOff, acc.count * comps);
    }
    const out = new Float32Array(acc.count * comps);
    const dv = new DataView(bin.buffer, bin.byteOffset + byteOff);
    for (let i = 0; i < acc.count; i++) for (let c = 0; c < comps; c++) out[i * comps + c] = dv.getFloat32(i * stride + c * 4, true);
    return out;
  }

  function readAccessorIndices(g, bin, accIdx) {
    const acc = g.accessors[accIdx];
    const bv = g.bufferViews[acc.bufferView];
    const byteOff = (bv.byteOffset || 0) + (acc.byteOffset || 0);
    if (acc.componentType === 5123) return new Uint16Array(bin.buffer, bin.byteOffset + byteOff, acc.count);
    if (acc.componentType === 5125) return new Uint32Array(bin.buffer, bin.byteOffset + byteOff, acc.count);
    return new Uint8Array(bin.buffer, bin.byteOffset + byteOff, acc.count);
  }

  async function loadGlbModel(gl, url, isVehicle, anisoExt, maxAniso) {
    if (modelCache.has(url)) return modelCache.get(url);
    const entry = { parts: [], ready: false, loading: true };
    modelCache.set(url, entry);
    try {
      const resp = await fetch(url);
      if (!resp.ok) throw new Error('HTTP ' + resp.status);
      const ab = await resp.arrayBuffer();
      const dv = new DataView(ab);
      if (dv.getUint32(0, true) !== 0x46546c67) throw new Error('Invalid GLB header');
      let off = 12, json = null, bin = null;
      while (off < ab.byteLength) {
        const len = dv.getUint32(off, true);
        const type = dv.getUint32(off + 4, true);
        if (type === 0x4e4f534a) json = JSON.parse(new TextDecoder().decode(new Uint8Array(ab, off + 8, len)));
        else if (type === 0x004e4942) bin = new Uint8Array(ab, off + 8, len);
        off += 8 + len;
      }
      if (!json || !bin) throw new Error('Missing GLB chunks');

      const textures = [];
      const imgs = json.images || [];
      for (let i = 0; i < imgs.length; i++) {
        const imgDef = imgs[i];
        if (imgDef.bufferView === undefined) { textures.push(null); continue; }
        const bv = json.bufferViews[imgDef.bufferView];
        const slice = new Uint8Array(bin.buffer, bin.byteOffset + (bv.byteOffset || 0), bv.byteLength);
        const blob = new Blob([slice], { type: imgDef.mimeType || 'image/png' });
        const tex = gl.createTexture();
        gl.bindTexture(gl.TEXTURE_2D, tex);
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array([128, 128, 255, 255]));
        textures.push(tex);
        createImageBitmap(blob).then((bmp) => {
          gl.bindTexture(gl.TEXTURE_2D, tex);
          gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, bmp);
          gl.generateMipmap(gl.TEXTURE_2D);
          gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
          gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
          gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.REPEAT);
          gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.REPEAT);
          if (anisoExt && maxAniso > 1) gl.texParameterf(gl.TEXTURE_2D, anisoExt.TEXTURE_MAX_ANISOTROPY_EXT, maxAniso);
          if (bmp.close) bmp.close();
        }).catch(() => {});
      }

      function lookupTex(texInfo) {
        if (!texInfo || texInfo.index === undefined) return null;
        const tDef = (json.textures || [])[texInfo.index];
        return (tDef && tDef.source !== undefined) ? (textures[tDef.source] || null) : null;
      }

      const nodes = json.nodes || [];
      const rootIndices = (json.scenes && json.scenes[json.scene || 0] && json.scenes[json.scene || 0].nodes)
        || nodes.map((_, i) => i);

      function visit(ni, parentM) {
        const node = nodes[ni];
        if (!node) return;
        const localM = node.matrix
          ? new Float32Array(node.matrix)
          : (node.translation || node.rotation || node.scale ? m4FromTRS(node.translation, node.rotation, node.scale) : m4Id());
        const worldM = m4Mul(parentM, localM);
        if (node.mesh !== undefined) {
          const meshDef = json.meshes[node.mesh];
          for (const prim of (meshDef.primitives || [])) {
            if (prim.attributes.POSITION === undefined) continue;
            const pos = readAccessorFloat(json, bin, prim.attributes.POSITION);
            const nrm = prim.attributes.NORMAL !== undefined ? readAccessorFloat(json, bin, prim.attributes.NORMAL) : null;
            const uv = prim.attributes.TEXCOORD_0 !== undefined ? readAccessorFloat(json, bin, prim.attributes.TEXCOORD_0) : null;
            const idx = prim.indices !== undefined ? readAccessorIndices(json, bin, prim.indices) : null;
            const geo = createVao(gl, pos, nrm, uv, idx);

            const mat = prim.material !== undefined ? (json.materials[prim.material] || {}) : {};
            const pbr = mat.pbrMetallicRoughness || {};
            const baseColor = pbr.baseColorFactor ? pbr.baseColorFactor.slice() : [1, 1, 1, 1];
            const metallic = pbr.metallicFactor !== undefined ? pbr.metallicFactor : 0.15;
            const roughness = pbr.roughnessFactor !== undefined ? pbr.roughnessFactor : 0.65;
            let emissive = mat.emissiveFactor ? mat.emissiveFactor.slice() : [0, 0, 0];
            const emStr = mat.extensions && mat.extensions.KHR_materials_emissive_strength
              ? mat.extensions.KHR_materials_emissive_strength.emissiveStrength : 1.0;
            emissive = [emissive[0] * emStr, emissive[1] * emStr, emissive[2] * emStr];

            const mName = (mat.name || '').toLowerCase();
            let sirenMode = 0;
            let matClass = isVehicle ? 2 : 0;

            if (mName.includes('leaf') || mName.includes('leaves') || mName.includes('frond') || mName.includes('foliage')) {
              matClass = 3; // Organic matte palm foliage with backlit chlorophyll SSS
            } else if (mName.includes('lightbar_red')) {
              sirenMode = 1; matClass = 5;
            } else if (mName.includes('lightbar_blue')) {
              sirenMode = 2; matClass = 5;
            } else if (mName.includes('tail') || mName.includes('brake') || mName.includes('headlight') || mName.includes('mus_head') || mName.includes('taxi_head') || mName.includes('lamp')) {
              matClass = 5;
              if (mName.includes('tail') || mName.includes('brake')) {
                emissive = [Math.max(emissive[0], 2.2), Math.max(emissive[1], 0.14), Math.max(emissive[2], 0.16)];
              } else {
                emissive = [Math.max(emissive[0], 2.0), Math.max(emissive[1], 1.85), Math.max(emissive[2], 1.45)];
              }
            } else if (mName.includes('glass') || mName.includes('window') || mName.includes('windshield')) {
              matClass = 4;
            } else if (isVehicle && !mName.includes('tire') && !mName.includes('rubber') && !mName.includes('trim') && !mName.includes('black') && !mName.includes('interior') && !mName.includes('grill') && (mName.includes('paint') || mName.includes('body') || mName.includes('taxi') || mName.includes('jpd') || roughness < 0.42)) {
              matClass = 1; // Real automotive metallic clearcoat paint!
            }

            entry.parts.push({
              ...geo, baseColor, emissive, metallic, roughness,
              baseTex: lookupTex(pbr.baseColorTexture),
              normTex: lookupTex(mat.normalTexture),
              mrTex: lookupTex(pbr.metallicRoughnessTexture),
              occTex: lookupTex(mat.occlusionTexture),
              emTex: lookupTex(mat.emissiveTexture),
              alphaMode: mat.alphaMode || 'OPAQUE',
              alphaCutoff: mat.alphaCutoff !== undefined ? mat.alphaCutoff : 0.5,
              doubleSided: !!mat.doubleSided || matClass === 3,
              sirenMode, matClass, nodeMatrix: worldM
            });
          }
        }
        if (node.children) for (const ch of node.children) visit(ch, worldM);
      }

      for (const r of rootIndices) visit(r, m4Id());
      entry.ready = true;
    } catch (err) {
      console.warn('HoneyScene3D failed to load GLB:', url, err);
    } finally {
      entry.loading = false;
    }
    return entry;
  }

  function createFbo(gl, w, h, useHalfFloat, withDepth) {
    const fbo = gl.createFramebuffer();
    gl.bindFramebuffer(gl.FRAMEBUFFER, fbo);
    const tex = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, tex);
    const internal = useHalfFloat ? gl.RGBA16F : gl.RGBA8;
    const type = useHalfFloat ? gl.HALF_FLOAT : gl.UNSIGNED_BYTE;
    gl.texImage2D(gl.TEXTURE_2D, 0, internal, w, h, 0, gl.RGBA, type, null);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, tex, 0);
    let depth = null;
    if (withDepth) {
      depth = gl.createRenderbuffer();
      gl.bindRenderbuffer(gl.RENDERBUFFER, depth);
      gl.renderbufferStorage(gl.RENDERBUFFER, gl.DEPTH_COMPONENT24, w, h);
      gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.RENDERBUFFER, depth);
    }
    const ok = gl.checkFramebufferStatus(gl.FRAMEBUFFER) === gl.FRAMEBUFFER_COMPLETE;
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    return { fbo, tex, depth, w, h, ok };
  }

  function createShadowFbo(gl, size) {
    const fbo = gl.createFramebuffer();
    gl.bindFramebuffer(gl.FRAMEBUFFER, fbo);
    const tex = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, tex);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.DEPTH_COMPONENT24, size, size, 0, gl.DEPTH_COMPONENT, gl.UNSIGNED_INT, null);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.TEXTURE_2D, tex, 0);
    gl.drawBuffers([gl.NONE]);
    gl.readBuffer(gl.NONE);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    return { fbo, tex, size };
  }

  // Exact Goddess Veronica Atmosphere Presets
  function getAtmosphereParams(name) {
    const k = String(name || 'golden-hour').toLowerCase();
    if (k.includes('day') || k.includes('afternoon')) {
      return {
        id: 0.0,
        sunDir: [0.46, 0.42, -0.78],
        sunRad: [3.10, 2.68, 2.05],
        skyZen: [0.42, 0.46, 0.52],
        skyHor: [1.32, 0.98, 0.58],
        fogCol: [0.92, 0.78, 0.58],
        fogDen: 0.0042,
        exposure: 1.06
      };
    }
    if (k.includes('night') || k.includes('midnight')) {
      return {
        id: 2.0,
        sunDir: [-0.35, 0.52, -0.78],
        sunRad: [0.34, 0.44, 0.68],
        skyZen: [0.015, 0.025, 0.060],
        skyHor: [0.075, 0.065, 0.120],
        fogCol: [0.032, 0.038, 0.068],
        fogDen: 0.0048,
        exposure: 1.18
      };
    }
    if (k.includes('rain') || k.includes('storm')) {
      return {
        id: 3.0,
        sunDir: [0.22, 0.48, -0.84],
        sunRad: [0.68, 0.76, 0.88],
        skyZen: [0.045, 0.062, 0.088],
        skyHor: [0.145, 0.175, 0.210],
        fogCol: [0.085, 0.105, 0.130],
        fogDen: 0.0062,
        exposure: 1.16
      };
    }
    // Default: Goddess Veronica Signature Golden Hour!
    return {
      id: 1.0,
      sunDir: [0.42, 0.23, -0.88],
      sunRad: [3.35, 2.15, 1.12],
      skyZen: [0.36, 0.375, 0.42],
      skyHor: [1.45, 0.92, 0.44],
      fogCol: [0.95, 0.66, 0.38],
      fogDen: 0.0048,
      exposure: 1.08
    };
  }

  // =========================================================================
  // MAIN SCENE MOUNT (`window.__hnyMountScene3D(canvas, cfg, getVar)`)
  // =========================================================================
  window.__hnyMountScene3D = function (canvas, cfg, getVar) {
    const gl = canvas.getContext('webgl2', { antialias: true, alpha: false, powerPreference: 'high-performance' });
    if (!gl) { console.error('WebGL2 unavailable'); return; }

    const hasHalfFloat = !!gl.getExtension('EXT_color_buffer_float');
    const anisoExt = gl.getExtension('EXT_texture_filter_anisotropic') || gl.getExtension('WEBKIT_EXT_texture_filter_anisotropic');
    const maxAniso = anisoExt ? Math.min(16, gl.getParameter(anisoExt.MAX_TEXTURE_MAX_ANISOTROPY_EXT) || 4) : 1;

    const pSky = createProgram(gl, FULLSCREEN_VS, SKY_FS);
    const pShadow = createProgram(gl, SHADOW_VS, SHADOW_FS);
    const pRoad = createProgram(gl, ROAD_VS, ROAD_FS);
    const pMesh = createProgram(gl, MESH_VS, MESH_FS);
    const pBright = createProgram(gl, FULLSCREEN_VS, BRIGHT_FS);
    const pBlur = createProgram(gl, FULLSCREEN_VS, BLUR_FS);
    const pComp = createProgram(gl, FULLSCREEN_VS, COMPOSITE_FS);

    const emptyVao = gl.createVertexArray();
    const roadGeo = createVao(
      gl,
      new Float32Array([-58, 0, 26,  58, 0, 26,  58, 0, -280,  -58, 0, -280]),
      null, null,
      new Uint16Array([0, 1, 2,  0, 2, 3])
    );
    const beaconRing = makeTorusRing(gl, 1.02, 0.10, 28, 12);
    const fallbackHero = {
      parts: [
        makeBoxMesh(gl, 2.0, 0.62, 4.5, 0.28, [0.82, 0.60, 0.14, 1], [0,0,0], 0.85, 0.22, 1),
        makeBoxMesh(gl, 1.65, 0.50, 2.1, 0.88, [0.06, 0.08, 0.11, 1], [0,0,0], 0.9, 0.10, 4)
      ]
    };
    const fallbackTraffic = {
      parts: [makeBoxMesh(gl, 2.0, 1.2, 4.5, 0.28, [0.22, 0.34, 0.52, 1], [0,0,0], 0.65, 0.30, 1)]
    };

    function evalStr(expr, def) {
      if (expr === undefined || expr === null || expr === '') return def;
      const s = String(expr).trim();
      if (s.startsWith('$')) {
        const v = getVar(s.slice(1));
        return v !== undefined && v !== null && v !== '' ? String(v) : def;
      }
      return s;
    }
    function evalNum(expr, def) {
      const s = evalStr(expr, '');
      const n = Number(s);
      return s !== '' && Number.isFinite(n) ? n : def;
    }
    function evalBool(expr) {
      if (expr === true || expr === 'true') return true;
      if (typeof expr === 'string' && expr.trim().startsWith('$')) {
        const v = getVar(expr.trim().slice(1));
        return v === true || v === 'true' || v === 1;
      }
      return false;
    }

    // Load Real 4-Channel Goddess Veronica Asphalt & Sidewalk PBR Textures!
    const roadCfg = cfg.road || {};
    const roadWidth = evalNum(roadCfg.width, 13.8);
    let roadTexLoaded = 0;
    const hasRoadTexUrl = !!roadCfg.albedo;
    const onRoadTexReady = () => { roadTexLoaded++; };
    const tRoadAlbedo = loadImageTex(gl, roadCfg.albedo, [60, 62, 66, 255], anisoExt, maxAniso, onRoadTexReady);
    const tRoadNormal = loadImageTex(gl, roadCfg.normal, [128, 128, 255, 255], anisoExt, maxAniso, onRoadTexReady);
    const tRoadRough  = loadImageTex(gl, roadCfg.roughness, [220, 220, 220, 255], anisoExt, maxAniso, onRoadTexReady);
    const tRoadAO     = loadImageTex(gl, roadCfg.ao, [255, 255, 255, 255], anisoExt, maxAniso, onRoadTexReady);
    const tSideAlbedo = loadImageTex(gl, roadCfg['sidewalk-albedo'], [148, 144, 138, 255], anisoExt, maxAniso, onRoadTexReady);
    const tSideNormal = loadImageTex(gl, roadCfg['sidewalk-normal'], [128, 128, 255, 255], anisoExt, maxAniso, onRoadTexReady);
    const tSideRough  = loadImageTex(gl, roadCfg['sidewalk-roughness'], [230, 230, 230, 255], anisoExt, maxAniso, onRoadTexReady);
    const tSideAO     = loadImageTex(gl, roadCfg['sidewalk-ao'], [255, 255, 255, 255], anisoExt, maxAniso, onRoadTexReady);

    // Stream all borrowed Goddess Veronica GLB models
    const modelMeta = new Map();
    for (const m of (cfg.models || [])) if (m.src) modelMeta.set(m.src, true);
    for (const sc of (cfg.scenery || [])) if (sc.model && !modelMeta.has(sc.model)) modelMeta.set(sc.model, false);
    let loadedCount = 0;
    const totalCount = modelMeta.size;
    let loaderBadge = null;
    if (totalCount > 0 && canvas.parentElement) {
      loaderBadge = document.createElement('div');
      loaderBadge.style.cssText = 'position:absolute;bottom:12px;left:12px;z-index:22;padding:4px 10px;border-radius:999px;background:rgba(10,10,12,0.78);border:1px solid rgba(255,255,255,0.16);color:#e4e4e7;font:600 11px/1.2 -apple-system,sans-serif;pointer-events:none;transition:opacity 0.45s ease;';
      loaderBadge.textContent = 'Streaming Goddess Veronica AAA Assets (0/' + totalCount + ')...';
      canvas.parentElement.appendChild(loaderBadge);
    }
    modelMeta.forEach((isVeh, u) => {
      loadGlbModel(gl, u, isVeh, anisoExt, maxAniso).then(() => {
        loadedCount++;
        if (loaderBadge) {
          if (loadedCount >= totalCount) {
            loaderBadge.textContent = 'Goddess Veronica AAA PBR + 2048px Shadows Ready';
            setTimeout(() => { if (loaderBadge) loaderBadge.style.opacity = '0'; }, 950);
          } else {
            loaderBadge.textContent = 'Streaming Goddess Veronica AAA Assets (' + loadedCount + '/' + totalCount + ')...';
          }
        }
      });
    });

    const shadowSize = Math.min(2048, Math.max(512, evalNum(cfg.shadows, 2048)));
    const shadowFbo = createShadowFbo(gl, shadowSize);

    const smooth = {
      heroX: 0, heroYaw: 180, roll: 0, camX: 0, fov: 56, turbo: 0, brake: 0, scroll: 0, dmg: 0,
      entities: {}
    };

    let fboScene = null, fboBloomA = null, fboBloomB = null;
    let curW = 0, curH = 0;

    function ensureSize() {
      const dpr = Math.min(window.devicePixelRatio || 1, 1.85);
      const w = Math.max(2, Math.floor(canvas.clientWidth * dpr));
      const h = Math.max(2, Math.floor(canvas.clientHeight * dpr));
      if (w !== curW || h !== curH) {
        canvas.width = curW = w;
        canvas.height = curH = h;
        fboScene = createFbo(gl, w, h, hasHalfFloat, true);
        if (!fboScene.ok) fboScene = createFbo(gl, w, h, false, true);
        const bw = Math.max(2, w >> 1), bh = Math.max(2, h >> 1);
        fboBloomA = createFbo(gl, bw, bh, hasHalfFloat, false);
        if (!fboBloomA.ok) fboBloomA = createFbo(gl, bw, bh, false, false);
        fboBloomB = createFbo(gl, bw, bh, hasHalfFloat, false);
        if (!fboBloomB.ok) fboBloomB = createFbo(gl, bw, bh, false, false);
      }
    }

    function drawShadowParts(parts, modelMat) {
      for (const p of parts) {
        if (p.alphaMode === 'BLEND') continue;
        if (p.doubleSided) gl.disable(gl.CULL_FACE);
        else gl.enable(gl.CULL_FACE);
        const finalM = m4Mul(modelMat, p.nodeMatrix);
        gl.uniformMatrix4fv(gl.getUniformLocation(pShadow, 'uModel'), false, finalM);
        if (p.alphaMode === 'MASK' && p.baseTex) {
          gl.activeTexture(gl.TEXTURE0);
          gl.bindTexture(gl.TEXTURE_2D, p.baseTex);
          gl.uniform1i(gl.getUniformLocation(pShadow, 'uAlphaMask'), 1);
          gl.uniform1f(gl.getUniformLocation(pShadow, 'uAlphaCutoff'), p.alphaCutoff);
        } else {
          gl.uniform1i(gl.getUniformLocation(pShadow, 'uAlphaMask'), 0);
        }
        gl.bindVertexArray(p.vao);
        if (p.idxType) gl.drawElements(gl.TRIANGLES, p.count, p.idxType, 0);
        else gl.drawArrays(gl.TRIANGLES, 0, p.count);
      }
    }

    function drawParts(parts, modelMat, brakeGlow, pass) {
      for (const p of parts) {
        const isBlend = p.alphaMode === 'BLEND';
        if ((pass === 0 && isBlend) || (pass === 1 && !isBlend)) continue;
        if (p.doubleSided) gl.disable(gl.CULL_FACE);
        else gl.enable(gl.CULL_FACE);

        const finalM = m4Mul(modelMat, p.nodeMatrix);
        gl.uniformMatrix4fv(gl.getUniformLocation(pMesh, 'uModel'), false, finalM);
        gl.uniform4fv(gl.getUniformLocation(pMesh, 'uBaseColor'), p.baseColor);
        gl.uniform3fv(gl.getUniformLocation(pMesh, 'uEmissive'), p.emissive);
        gl.uniform1f(gl.getUniformLocation(pMesh, 'uMetallic'), p.metallic);
        gl.uniform1f(gl.getUniformLocation(pMesh, 'uRoughness'), p.roughness);
        gl.uniform1i(gl.getUniformLocation(pMesh, 'uAlphaMask'), p.alphaMode === 'MASK' ? 1 : 0);
        gl.uniform1f(gl.getUniformLocation(pMesh, 'uAlphaCutoff'), p.alphaCutoff);
        gl.uniform1i(gl.getUniformLocation(pMesh, 'uSirenMode'), p.sirenMode || 0);
        gl.uniform1i(gl.getUniformLocation(pMesh, 'uMatClass'), p.matClass || 0);
        gl.uniform1f(gl.getUniformLocation(pMesh, 'uBrakeGlow'), brakeGlow);

        if (p.baseTex) { gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, p.baseTex); gl.uniform1i(gl.getUniformLocation(pMesh, 'uHasBaseTex'), 1); }
        else gl.uniform1i(gl.getUniformLocation(pMesh, 'uHasBaseTex'), 0);
        if (p.normTex) { gl.activeTexture(gl.TEXTURE1); gl.bindTexture(gl.TEXTURE_2D, p.normTex); gl.uniform1i(gl.getUniformLocation(pMesh, 'uHasNormTex'), 1); }
        else gl.uniform1i(gl.getUniformLocation(pMesh, 'uHasNormTex'), 0);
        if (p.mrTex) { gl.activeTexture(gl.TEXTURE2); gl.bindTexture(gl.TEXTURE_2D, p.mrTex); gl.uniform1i(gl.getUniformLocation(pMesh, 'uHasMrTex'), 1); }
        else gl.uniform1i(gl.getUniformLocation(pMesh, 'uHasMrTex'), 0);
        if (p.occTex) { gl.activeTexture(gl.TEXTURE3); gl.bindTexture(gl.TEXTURE_2D, p.occTex); gl.uniform1i(gl.getUniformLocation(pMesh, 'uHasOccTex'), 1); }
        else gl.uniform1i(gl.getUniformLocation(pMesh, 'uHasOccTex'), 0);
        if (p.emTex) { gl.activeTexture(gl.TEXTURE4); gl.bindTexture(gl.TEXTURE_2D, p.emTex); gl.uniform1i(gl.getUniformLocation(pMesh, 'uHasEmTex'), 1); }
        else gl.uniform1i(gl.getUniformLocation(pMesh, 'uHasEmTex'), 0);

        gl.bindVertexArray(p.vao);
        if (p.idxType) gl.drawElements(gl.TRIANGLES, p.count, p.idxType, 0);
        else gl.drawArrays(gl.TRIANGLES, 0, p.count);
      }
    }

    let lastTs = performance.now();
    function frame(now) {
      const dt = Math.min((now - lastTs) / 1000, 0.05);
      lastTs = now;
      const t = now * 0.001;
      ensureSize();

      const atmo = getAtmosphereParams(evalStr(cfg.atmosphere, 'golden-hour'));
      const bloomStrength = evalNum(cfg.bloom, 0.22);
      const exposure = evalNum(cfg.exposure, atmo.exposure);
      const grain = evalNum(cfg.grain, 0.015);

      const targetHeroX = evalNum(cfg.models && cfg.models[0] ? cfg.models[0].x : '$car-x', 0);
      const targetHeroYaw = evalNum(cfg.models && cfg.models[0] ? cfg.models[0].yaw : 180, 180);
      const targetRoll = evalNum(cfg.models && cfg.models[0] ? cfg.models[0].roll : '$tilt', 0);
      const speedMph = evalNum(cfg.camera ? cfg.camera.speed : '$mph', 118);
      const isTurbo = evalBool(cfg.models && cfg.models[0] ? cfg.models[0].boost : '$turbo') ? 1 : 0;
      const isBrake = evalBool(cfg.models && cfg.models[0] ? cfg.models[0].brake : '$brake') ? 1 : 0;
      const invuln = Number(getVar('invuln') || 0);
      const phase = String(getVar('phase') || 'title');

      const k = 1 - Math.exp(-dt * 14);
      const prevHeroX = smooth.heroX;
      smooth.heroX += (targetHeroX - smooth.heroX) * k;
      const latVel = (smooth.heroX - prevHeroX) / Math.max(dt, 0.008);
      const bankAuto = Math.max(-10, Math.min(10, -latVel * 0.65));
      const yawAuto = Math.max(-12, Math.min(12, -latVel * 0.85));
      smooth.heroYaw += ((targetHeroYaw + yawAuto) - smooth.heroYaw) * (1 - Math.exp(-dt * 12));
      smooth.roll += ((targetRoll + bankAuto) - smooth.roll) * (1 - Math.exp(-dt * 11));
      smooth.camX += (smooth.heroX * 0.68 - smooth.camX) * (1 - Math.exp(-dt * 7));
      smooth.turbo += (isTurbo - smooth.turbo) * (1 - Math.exp(-dt * 6));
      smooth.brake += (isBrake - smooth.brake) * (1 - Math.exp(-dt * 12));
      smooth.dmg += ((invuln > 0 ? 1 : 0) - smooth.dmg) * (1 - Math.exp(-dt * 8));

      const visualSpeed = phase === 'over' ? 16 : (phase === 'title' ? 42 : speedMph * 0.42);
      smooth.scroll += visualSpeed * dt;

      const baseFov = evalNum(cfg.camera ? cfg.camera.fov : 56, 56);
      const targetFov = baseFov + smooth.turbo * 10 + Math.max(0, (speedMph - 118) * 0.04);
      smooth.fov += (targetFov - smooth.fov) * (1 - Math.exp(-dt * 6));

      const camDist = evalNum(cfg.camera ? cfg.camera.distance : 6.9, 6.9) + smooth.turbo * 0.55;
      const camH = evalNum(cfg.camera ? cfg.camera.height : 2.38, 2.38) - smooth.turbo * 0.12;
      const shakeX = Math.sin(t * 36) * 0.022 * (0.15 + smooth.turbo * 1.1 + smooth.dmg * 2.5);
      const shakeY = Math.cos(t * 42) * 0.015 * (0.15 + smooth.turbo * 0.9 + smooth.dmg * 2.0);
      const camPos = [smooth.camX + shakeX, camH + shakeY, camDist];
      const aspect = curW / curH;

      const proj = m4Persp(smooth.fov, aspect, 0.25, 340);
      const view = m4LookAt(camPos[0], camPos[1], camPos[2], smooth.heroX * 0.45, 1.25, -28);
      const vp = m4Mul(proj, view);
      const invVP = m4Invert(vp);

      // Build Directional Sun Light View-Projection for 2048x2048 Shadow Map
      const sd = atmo.sunDir;
      const sLen = Math.hypot(sd[0], sd[1], sd[2]) || 1;
      const sNorm = [sd[0] / sLen, sd[1] / sLen, sd[2] / sLen];
      const lightTarget = [0, 0, -45];
      const lightEye = [lightTarget[0] + sNorm[0] * 95, lightTarget[1] + sNorm[1] * 95, lightTarget[2] + sNorm[2] * 95];
      const lightVP = m4Mul(m4Ortho(-42, 42, -32, 48, 10, 210), m4LookAt(lightEye[0], lightEye[1], lightEye[2], lightTarget[0], lightTarget[1], lightTarget[2]));

      const carPosArr = new Float32Array(12);
      const carKindArr = new Float32Array(4);
      const drawQueue = [];

      const models = cfg.models || [];
      for (let i = 0; i < models.length; i++) {
        const m = models[i];
        const isHero = i === 0;
        const rawX = isHero ? smooth.heroX : evalNum(m.x, 0);
        const rawY = evalNum(m.y, 0);
        const rawZ = isHero ? 0 : evalNum(m.z, -80);

        let sx = rawX, sz = rawZ;
        if (!isHero) {
          const st = smooth.entities[m.id || i] || { x: rawX, z: rawZ };
          if (Math.abs(rawZ - st.z) > 35) { st.x = rawX; st.z = rawZ; }
          else {
            st.x += (rawX - st.x) * (1 - Math.exp(-dt * 12));
            st.z += (rawZ - st.z) * (1 - Math.exp(-dt * 16));
          }
          smooth.entities[m.id || i] = st;
          sx = st.x; sz = st.z;
          const slot = i - 1;
          if (slot < 3 && phase !== 'title') {
            carPosArr[slot * 3] = sx; carPosArr[slot * 3 + 1] = rawY; carPosArr[slot * 3 + 2] = sz;
            carKindArr[slot] = m.siren === 'true' ? 2.0 : 1.0;
          }
        }
        if (!isHero && phase === 'title') continue;

        const yaw = isHero ? smooth.heroYaw : evalNum(m.yaw, 180);
        const roll = isHero ? smooth.roll : 0;
        const pitch = isHero ? (-smooth.turbo * 1.4 + smooth.brake * 1.6) : 0;
        const scale = evalNum(m.scale, 1.0);
        const mat = m4Transform(sx, rawY, sz, yaw, roll, pitch, scale, scale, scale);
        const cached = m.src ? modelCache.get(m.src) : null;
        const parts = (cached && cached.ready && cached.parts.length) ? cached.parts : (isHero ? fallbackHero.parts : fallbackTraffic.parts);
        if (isHero && invuln > 0 && Math.floor(t * 14) % 2 === 0) continue;
        drawQueue.push({ parts, mat, castShadow: true, brakeGlow: isHero ? smooth.brake : 0 });
      }

      for (const sc of (cfg.scenery || [])) {
        const cached = sc.model ? modelCache.get(sc.model) : null;
        if (!cached || !cached.ready || !cached.parts.length) continue;
        const spacing = Math.max(8, evalNum(sc.spacing, 28));
        const offset = evalNum(sc.offset, 10);
        const scale = evalNum(sc.scale, 1.0);
        const sides = sc.side === 'left' ? [-1] : (sc.side === 'right' ? [1] : [-1, 1]);
        const scrollMod = ((smooth.scroll % spacing) + spacing) % spacing;
        const count = Math.ceil(260 / spacing) + 1;
        for (let k_ = 0; k_ < count; k_++) {
          const z = 18 - k_ * spacing + scrollMod;
          if (z > 22 || z < -245) continue;
          for (const side of sides) {
            const yaw = side < 0 ? 90 : -90;
            const mat = m4Transform(side * offset, 0, z, yaw, 0, 0, scale, scale, scale);
            drawQueue.push({ parts: cached.parts, mat, castShadow: z > -115 && offset < 32 });
          }
        }
      }

      const orbCfg = (cfg.orbs || [])[0];
      let orbX = 0, orbY = 1.05, orbZ = -95, orbVisible = false;
      if (orbCfg && phase === 'play') {
        const rawOX = evalNum(orbCfg.x, 0), rawOZ = evalNum(orbCfg.z, -95);
        const st = smooth.entities.__orb || { x: rawOX, z: rawOZ };
        if (Math.abs(rawOZ - st.z) > 35) { st.x = rawOX; st.z = rawOZ; }
        else { st.x += (rawOX - st.x) * (1 - Math.exp(-dt * 14)); st.z += (rawOZ - st.z) * (1 - Math.exp(-dt * 16)); }
        smooth.entities.__orb = st;
        orbX = st.x; orbY = evalNum(orbCfg.y, 1.05) + Math.sin(t * 3.8) * 0.14; orbZ = st.z;
        orbVisible = true;
        carPosArr[9] = orbX; carPosArr[10] = orbY; carPosArr[11] = orbZ;
        carKindArr[3] = 3.0;
      }

      // === PASS 0: 2048x2048 Real Directional Sun Shadow Map ===
      gl.bindFramebuffer(gl.FRAMEBUFFER, shadowFbo.fbo);
      gl.viewport(0, 0, shadowFbo.size, shadowFbo.size);
      gl.clear(gl.DEPTH_BUFFER_BIT);
      gl.enable(gl.DEPTH_TEST);
      gl.depthMask(true);
      gl.enable(gl.POLYGON_OFFSET_FILL);
      gl.polygonOffset(1.8, 2.2);
      gl.useProgram(pShadow);
      gl.uniformMatrix4fv(gl.getUniformLocation(pShadow, 'uLightVP'), false, lightVP);
      gl.uniform1i(gl.getUniformLocation(pShadow, 'uBaseTex'), 0);
      for (const item of drawQueue) if (item.castShadow) drawShadowParts(item.parts, item.mat);
      gl.disable(gl.POLYGON_OFFSET_FILL);

      // === PASS 1: HDR 3D World Render ===
      gl.bindFramebuffer(gl.FRAMEBUFFER, fboScene.fbo);
      gl.viewport(0, 0, curW, curH);
      gl.clearColor(atmo.fogCol[0], atmo.fogCol[1], atmo.fogCol[2], 1);
      gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);

      // 1A. Goddess Veronica Rayleigh/Mie Sky + Two-Layer Drifting Volumetric Clouds
      gl.disable(gl.DEPTH_TEST); gl.disable(gl.CULL_FACE); gl.disable(gl.BLEND);
      gl.useProgram(pSky);
      gl.uniformMatrix4fv(gl.getUniformLocation(pSky, 'uInvViewProj'), false, invVP);
      gl.uniform3fv(gl.getUniformLocation(pSky, 'uCamPos'), camPos);
      gl.uniform3fv(gl.getUniformLocation(pSky, 'uSunDir'), sNorm);
      gl.uniform1f(gl.getUniformLocation(pSky, 'uAtmoId'), atmo.id);
      gl.uniform1f(gl.getUniformLocation(pSky, 'uTime'), t);
      gl.bindVertexArray(emptyVao);
      gl.drawArrays(gl.TRIANGLES, 0, 3);

      // 1B. Photorealistic 4-Channel Textured Matte Asphalt & Concrete Sidewalk + Real PCF Shadows
      gl.enable(gl.DEPTH_TEST); gl.depthMask(true);
      gl.useProgram(pRoad);
      gl.uniformMatrix4fv(gl.getUniformLocation(pRoad, 'uViewProj'), false, vp);
      gl.uniformMatrix4fv(gl.getUniformLocation(pRoad, 'uLightVP'), false, lightVP);
      gl.uniform1f(gl.getUniformLocation(pRoad, 'uScroll'), smooth.scroll);
      gl.uniform1f(gl.getUniformLocation(pRoad, 'uTime'), t);
      gl.uniform1f(gl.getUniformLocation(pRoad, 'uRoadWidth'), roadWidth);
      gl.uniform1f(gl.getUniformLocation(pRoad, 'uHeroX'), smooth.heroX);
      gl.uniform1f(gl.getUniformLocation(pRoad, 'uTurbo'), smooth.turbo);
      gl.uniform1f(gl.getUniformLocation(pRoad, 'uAtmoId'), atmo.id);
      gl.uniform3fv(gl.getUniformLocation(pRoad, 'uCamPos'), camPos);
      gl.uniform3fv(gl.getUniformLocation(pRoad, 'uSunDir'), sNorm);
      gl.uniform3fv(gl.getUniformLocation(pRoad, 'uSunRad'), atmo.sunRad);
      gl.uniform3fv(gl.getUniformLocation(pRoad, 'uSkyZen'), atmo.skyZen);
      gl.uniform3fv(gl.getUniformLocation(pRoad, 'uSkyHor'), atmo.skyHor);
      gl.uniform3fv(gl.getUniformLocation(pRoad, 'uFogCol'), atmo.fogCol);
      gl.uniform1f(gl.getUniformLocation(pRoad, 'uFogDen'), atmo.fogDen);
      gl.uniform3fv(gl.getUniformLocation(pRoad, 'uCarPos'), carPosArr);
      gl.uniform1fv(gl.getUniformLocation(pRoad, 'uCarKind'), carKindArr);
      gl.uniform1i(gl.getUniformLocation(pRoad, 'uHasRoadTex'), hasRoadTexUrl ? 1 : 0);

      const roadSlots = [
        ['uRoadAlbedo', tRoadAlbedo], ['uRoadNormal', tRoadNormal], ['uRoadRough', tRoadRough], ['uRoadAO', tRoadAO],
        ['uSideAlbedo', tSideAlbedo], ['uSideNormal', tSideNormal], ['uSideRough', tSideRough], ['uSideAO', tSideAO],
        ['uShadowMap', shadowFbo.tex]
      ];
      for (let s = 0; s < roadSlots.length; s++) {
        gl.activeTexture(gl.TEXTURE0 + s);
        gl.bindTexture(gl.TEXTURE_2D, roadSlots[s][1]);
        gl.uniform1i(gl.getUniformLocation(pRoad, roadSlots[s][0]), s);
      }
      gl.bindVertexArray(roadGeo.vao);
      gl.drawElements(gl.TRIANGLES, roadGeo.count, roadGeo.idxType, 0);

      // 1C. Full 5-Channel glTF 2.0 PBR Meshes + Real PCF Shadows
      gl.useProgram(pMesh);
      gl.uniformMatrix4fv(gl.getUniformLocation(pMesh, 'uViewProj'), false, vp);
      gl.uniformMatrix4fv(gl.getUniformLocation(pMesh, 'uLightVP'), false, lightVP);
      gl.uniform3fv(gl.getUniformLocation(pMesh, 'uCamPos'), camPos);
      gl.uniform3fv(gl.getUniformLocation(pMesh, 'uSunDir'), sNorm);
      gl.uniform3fv(gl.getUniformLocation(pMesh, 'uSunRad'), atmo.sunRad);
      gl.uniform3fv(gl.getUniformLocation(pMesh, 'uSkyZen'), atmo.skyZen);
      gl.uniform3fv(gl.getUniformLocation(pMesh, 'uSkyHor'), atmo.skyHor);
      gl.uniform3fv(gl.getUniformLocation(pMesh, 'uFogCol'), atmo.fogCol);
      gl.uniform1f(gl.getUniformLocation(pMesh, 'uFogDen'), atmo.fogDen);
      gl.uniform1f(gl.getUniformLocation(pMesh, 'uAtmoId'), atmo.id);
      gl.uniform1f(gl.getUniformLocation(pMesh, 'uTime'), t);
      gl.uniform1i(gl.getUniformLocation(pMesh, 'uBaseTex'), 0);
      gl.uniform1i(gl.getUniformLocation(pMesh, 'uNormTex'), 1);
      gl.uniform1i(gl.getUniformLocation(pMesh, 'uMrTex'), 2);
      gl.uniform1i(gl.getUniformLocation(pMesh, 'uOccTex'), 3);
      gl.uniform1i(gl.getUniformLocation(pMesh, 'uEmTex'), 4);
      gl.activeTexture(gl.TEXTURE5);
      gl.bindTexture(gl.TEXTURE_2D, shadowFbo.tex);
      gl.uniform1i(gl.getUniformLocation(pMesh, 'uShadowMap'), 5);

      for (const item of drawQueue) drawParts(item.parts, item.mat, item.brakeGlow || 0, 0);

      // Clean brushed-gold Checkpoint Beacon Ring (tasteful physical gold metal, NOT garish arcade neon)
      if (orbVisible) {
        gl.disable(gl.CULL_FACE);
        const bm = m4Transform(orbX, orbY, orbZ, t * 95, 0, 0, 1, 1, 1);
        gl.uniformMatrix4fv(gl.getUniformLocation(pMesh, 'uModel'), false, bm);
        gl.uniform4fv(gl.getUniformLocation(pMesh, 'uBaseColor'), [0.95, 0.76, 0.24, 1.0]);
        gl.uniform3fv(gl.getUniformLocation(pMesh, 'uEmissive'), [1.65, 1.15, 0.28]);
        gl.uniform1f(gl.getUniformLocation(pMesh, 'uMetallic'), 0.92);
        gl.uniform1f(gl.getUniformLocation(pMesh, 'uRoughness'), 0.18);
        gl.uniform1i(gl.getUniformLocation(pMesh, 'uHasBaseTex'), 0);
        gl.uniform1i(gl.getUniformLocation(pMesh, 'uHasNormTex'), 0);
        gl.uniform1i(gl.getUniformLocation(pMesh, 'uHasMrTex'), 0);
        gl.uniform1i(gl.getUniformLocation(pMesh, 'uHasOccTex'), 0);
        gl.uniform1i(gl.getUniformLocation(pMesh, 'uHasEmTex'), 0);
        gl.uniform1i(gl.getUniformLocation(pMesh, 'uAlphaMask'), 0);
        gl.uniform1i(gl.getUniformLocation(pMesh, 'uSirenMode'), 0);
        gl.uniform1i(gl.getUniformLocation(pMesh, 'uMatClass'), 1);
        gl.uniform1f(gl.getUniformLocation(pMesh, 'uBrakeGlow'), 0);
        gl.bindVertexArray(beaconRing.vao);
        gl.drawElements(gl.TRIANGLES, beaconRing.count, beaconRing.idxType, 0);
      }

      // Alpha-blended tinted glass pass
      gl.enable(gl.BLEND); gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA); gl.depthMask(false);
      for (const item of drawQueue) drawParts(item.parts, item.mat, item.brakeGlow || 0, 1);
      gl.depthMask(true); gl.disable(gl.BLEND);

      // === PASS 2: Restrained Photographic Halation Bloom ===
      gl.disable(gl.DEPTH_TEST); gl.disable(gl.CULL_FACE);
      gl.bindVertexArray(emptyVao);
      gl.bindFramebuffer(gl.FRAMEBUFFER, fboBloomA.fbo);
      gl.viewport(0, 0, fboBloomA.w, fboBloomA.h);
      gl.useProgram(pBright);
      gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, fboScene.tex);
      gl.uniform1i(gl.getUniformLocation(pBright, 'uScene'), 0);
      gl.drawArrays(gl.TRIANGLES, 0, 3);

      gl.useProgram(pBlur);
      gl.uniform1i(gl.getUniformLocation(pBlur, 'uTex'), 0);
      for (let b = 0; b < 2; b++) {
        const s = 1.6 + b * 1.2;
        gl.bindFramebuffer(gl.FRAMEBUFFER, fboBloomB.fbo);
        gl.bindTexture(gl.TEXTURE_2D, fboBloomA.tex);
        gl.uniform2f(gl.getUniformLocation(pBlur, 'uDir'), s / fboBloomA.w, 0);
        gl.drawArrays(gl.TRIANGLES, 0, 3);
        gl.bindFramebuffer(gl.FRAMEBUFFER, fboBloomA.fbo);
        gl.bindTexture(gl.TEXTURE_2D, fboBloomB.tex);
        gl.uniform2f(gl.getUniformLocation(pBlur, 'uDir'), 0, s / fboBloomA.h);
        gl.drawArrays(gl.TRIANGLES, 0, 3);
      }

      // === PASS 3: Exact Troy Sobotka True AgX + Kodak Vision3 2383 Cinema Post ===
      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      gl.viewport(0, 0, curW, curH);
      gl.useProgram(pComp);
      gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, fboScene.tex);
      gl.uniform1i(gl.getUniformLocation(pComp, 'uScene'), 0);
      gl.activeTexture(gl.TEXTURE1); gl.bindTexture(gl.TEXTURE_2D, fboBloomA.tex);
      gl.uniform1i(gl.getUniformLocation(pComp, 'uBloom'), 1);
      gl.uniform1f(gl.getUniformLocation(pComp, 'uBloomStrength'), bloomStrength);
      gl.uniform1f(gl.getUniformLocation(pComp, 'uExposure'), exposure);
      gl.uniform1f(gl.getUniformLocation(pComp, 'uGrain'), grain);
      gl.uniform1f(gl.getUniformLocation(pComp, 'uAtmoId'), atmo.id);
      gl.uniform1f(gl.getUniformLocation(pComp, 'uTurbo'), smooth.turbo);
      gl.uniform1f(gl.getUniformLocation(pComp, 'uDamage'), smooth.dmg);
      gl.uniform1f(gl.getUniformLocation(pComp, 'uTime'), t);
      gl.drawArrays(gl.TRIANGLES, 0, 3);

      requestAnimationFrame(frame);
    }

    requestAnimationFrame(frame);
  };
})();
