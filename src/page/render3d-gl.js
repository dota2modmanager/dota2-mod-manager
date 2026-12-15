/* The hero drawn by Dota's own shaders, in WebGL 2 (main draws it through Vulkan in Rust,
 * src-tauri/src/render3d.rs). tools/gen-preload.mjs puts this file into preload.js, where it
 * answers the window's render3d:* calls before they reach the main process:
 *
 * - render3d:open asks the main process for the hero's scene (src/ipc-render3d.ts): buffers,
 *   pictures, samplers, and each draw's shaders already written as GLSL (src/render3d-glsl.ts).
 *   The scene goes onto the GPU here and the window gets main's answer without it.
 * - render3d:frame asks for the bones and the camera of the moment (render3d:pose), draws, and
 *   hands the pixels back as main does: RGBA rows from the top, made ready for a canvas.
 * - render3d:close lets the scene go here and there; render3d:status also asks for WebGL 2. A
 *   compressed format without its extension here is decoded by the main process (render3d:open's
 *   third argument), and a program that will not compile leaves its draws out (render3d:report).
 *
 * What the GLSL expects of the bindings is in src/render3d-glsl.ts. */
// eslint-disable-next-line no-unused-vars -- used in preload.js, which takes this file whole
function makeRender3d(invoke) {
  const SAMPLES = 4;
  // the extensions each compressed format needs
  const COMPRESSED = {
    BC1_RGBA_UNORM_BLOCK: ['WEBGL_compressed_texture_s3tc', 'COMPRESSED_RGBA_S3TC_DXT1_EXT'],
    BC1_RGBA_SRGB_BLOCK: ['WEBGL_compressed_texture_s3tc_srgb', 'COMPRESSED_SRGB_ALPHA_S3TC_DXT1_EXT'],
    BC3_UNORM_BLOCK: ['WEBGL_compressed_texture_s3tc', 'COMPRESSED_RGBA_S3TC_DXT5_EXT'],
    BC3_SRGB_BLOCK: ['WEBGL_compressed_texture_s3tc_srgb', 'COMPRESSED_SRGB_ALPHA_S3TC_DXT5_EXT'],
    BC4_UNORM_BLOCK: ['EXT_texture_compression_rgtc', 'COMPRESSED_RED_RGTC1_EXT'],
    BC5_UNORM_BLOCK: ['EXT_texture_compression_rgtc', 'COMPRESSED_RED_GREEN_RGTC2_EXT'],
    BC6H_UFLOAT_BLOCK: ['EXT_texture_compression_bptc', 'COMPRESSED_RGB_BPTC_UNSIGNED_FLOAT_EXT'],
    BC7_UNORM_BLOCK: ['EXT_texture_compression_bptc', 'COMPRESSED_RGBA_BPTC_UNORM_EXT'],
    BC7_SRGB_BLOCK: ['EXT_texture_compression_bptc', 'COMPRESSED_SRGB_ALPHA_BPTC_UNORM_EXT'],
  };
  // a vertex field's format: components, GL type, normalized, read as integers
  const FIELDS = {
    R32G32B32A32_SFLOAT: [4, 'FLOAT', false, false], R32G32B32_SFLOAT: [3, 'FLOAT', false, false], R32G32_SFLOAT: [2, 'FLOAT', false, false],
    R32_SFLOAT: [1, 'FLOAT', false, false], R32_UINT: [1, 'UNSIGNED_INT', false, true],
    R16G16B16A16_SFLOAT: [4, 'HALF_FLOAT', false, false], R16G16B16A16_UNORM: [4, 'UNSIGNED_SHORT', true, false],
    R16G16B16A16_UINT: [4, 'UNSIGNED_SHORT', false, true], R16G16B16A16_SNORM: [4, 'SHORT', true, false], R16G16B16A16_SINT: [4, 'SHORT', false, true],
    R16G16_SFLOAT: [2, 'HALF_FLOAT', false, false], R16G16_UNORM: [2, 'UNSIGNED_SHORT', true, false], R16G16_SNORM: [2, 'SHORT', true, false],
    R8G8B8A8_UNORM: [4, 'UNSIGNED_BYTE', true, false], R8G8B8A8_UINT: [4, 'UNSIGNED_BYTE', false, true], R8G8B8A8_SNORM: [4, 'BYTE', true, false],
  };

  let gl = null;
  let target = null;
  const scenes = new Map();

  function context() {
    if (gl && !gl.isContextLost()) return gl;
    const canvas = document.createElement('canvas');
    gl = canvas.getContext('webgl2', { antialias: false, depth: false, alpha: true, premultipliedAlpha: false, preserveDrawingBuffer: false, powerPreference: 'high-performance' });
    if (!gl) throw new Error('no WebGL 2 here');
    for (const e of [...new Set(Object.values(COMPRESSED).map((c) => c[0])), 'EXT_texture_filter_anisotropic', 'OES_texture_float_linear']) gl.getExtension(e);
    target = null;
    scenes.clear();
    return gl;
  }

  function usable() {
    try { return !!context(); } catch { return false; }
  }

  // the compressed formats this WebGL cannot take, which the main process decodes
  const undrawable = () => Object.keys(COMPRESSED).filter((f) => !context().getExtension(COMPRESSED[f][0]));

  // ---- the target: four samples, resolved into one for reading ----

  function targetFor(width, height) {
    if (target && target.width === width && target.height === height) return target;
    if (target) for (const x of [target.msColor, target.msDepth, target.color]) gl.deleteRenderbuffer(x);
    if (target) for (const x of [target.ms, target.resolved]) gl.deleteFramebuffer(x);
    const buffer = (samples, format) => {
      const r = gl.createRenderbuffer();
      gl.bindRenderbuffer(gl.RENDERBUFFER, r);
      if (samples > 1) gl.renderbufferStorageMultisample(gl.RENDERBUFFER, samples, format, width, height);
      else gl.renderbufferStorage(gl.RENDERBUFFER, format, width, height);
      return r;
    };
    const samples = Math.min(SAMPLES, gl.getParameter(gl.MAX_SAMPLES));
    const t = { width, height, msColor: buffer(samples, gl.SRGB8_ALPHA8), msDepth: buffer(samples, gl.DEPTH_COMPONENT32F), color: buffer(1, gl.SRGB8_ALPHA8) };
    t.ms = gl.createFramebuffer();
    gl.bindFramebuffer(gl.FRAMEBUFFER, t.ms);
    gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.RENDERBUFFER, t.msColor);
    gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.RENDERBUFFER, t.msDepth);
    t.resolved = gl.createFramebuffer();
    gl.bindFramebuffer(gl.FRAMEBUFFER, t.resolved);
    gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.RENDERBUFFER, t.color);
    target = t;
    return t;
  }

  // ---- the scene onto the GPU ----

  function storageTexture(bytes, old) {
    const words = Math.max(4, Math.ceil(bytes.byteLength / 4));
    const rows = Math.max(1, Math.ceil(words / 4096));
    const padded = new Uint32Array(rows * 4096);
    padded.set(new Uint32Array(bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + (bytes.byteLength & ~3))));
    let t = old;
    if (!t || t.rows !== rows) {
      if (t) gl.deleteTexture(t.texture);
      t = { texture: gl.createTexture(), rows };
      gl.bindTexture(gl.TEXTURE_2D, t.texture);
      gl.texStorage2D(gl.TEXTURE_2D, 1, gl.RGBA32UI, 1024, rows);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    }
    gl.bindTexture(gl.TEXTURE_2D, t.texture);
    gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, 1024, rows, gl.RGBA_INTEGER, gl.UNSIGNED_INT, padded);
    return t;
  }

  function bgraToRgba(bytes) {
    const out = new Uint8Array(bytes.byteLength);
    for (let i = 0; i + 3 < bytes.byteLength; i += 4) { out[i] = bytes[i + 2]; out[i + 1] = bytes[i + 1]; out[i + 2] = bytes[i]; out[i + 3] = bytes[i + 3]; }
    return out;
  }

  const halves = (bytes) => new Uint16Array(bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength));

  function texture(image) {
    const t = gl.createTexture();
    const kind = image.shape.kind;
    const bind = kind === 'cube' ? gl.TEXTURE_CUBE_MAP : kind === 'volume' ? gl.TEXTURE_3D : gl.TEXTURE_2D;
    gl.bindTexture(bind, t);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
    const levels = image.mips.length;
    const compressed = COMPRESSED[image.format];
    const plain = {
      R8_UNORM: [gl.R8, gl.RED, gl.UNSIGNED_BYTE, (b) => b], R8G8_UNORM: [gl.RG8, gl.RG, gl.UNSIGNED_BYTE, (b) => b],
      R8G8B8A8_UNORM: [gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, (b) => b],
      R8G8B8A8_SRGB: [gl.SRGB8_ALPHA8, gl.RGBA, gl.UNSIGNED_BYTE, (b) => b],
      B8G8R8A8_UNORM: [gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, bgraToRgba],
      B8G8R8A8_SRGB: [gl.SRGB8_ALPHA8, gl.RGBA, gl.UNSIGNED_BYTE, bgraToRgba],
      R16G16B16A16_SFLOAT: [gl.RGBA16F, gl.RGBA, gl.HALF_FLOAT, halves],
      // a depth of one, all light: 24 bits filter with a comparison where 32-bit floats do not
      D32_SFLOAT: [gl.DEPTH_COMPONENT24, gl.DEPTH_COMPONENT, gl.UNSIGNED_INT, () => new Uint32Array([0xffffffff, 0xffffffff, 0xffffffff, 0xffffffff, 0xffffffff, 0xffffffff])],
    }[image.format];
    if (!compressed && !plain) throw new Error(`a picture in ${image.format}`);
    const ext = compressed && gl.getExtension(compressed[0]);
    if (compressed && !ext) throw new Error(`no ${compressed[0]} here`);
    const format = compressed ? ext[compressed[1]] : plain[0];
    for (let level = 0; level < levels; level++) {
      const w = Math.max(1, image.width >> level), h = Math.max(1, image.height >> level);
      const data = plain ? plain[3](image.mips[level]) : image.mips[level];
      if (kind === 'cube') {
        const face = data.byteLength / 6;
        for (let f = 0; f < 6; f++) {
          const part = data.subarray(f * (face / (data.BYTES_PER_ELEMENT || 1)), (f + 1) * (face / (data.BYTES_PER_ELEMENT || 1)));
          if (compressed) gl.compressedTexImage2D(gl.TEXTURE_CUBE_MAP_POSITIVE_X + f, level, format, w, h, 0, part);
          else gl.texImage2D(gl.TEXTURE_CUBE_MAP_POSITIVE_X + f, level, format, w, h, 0, plain[1], plain[2], image.format === 'D32_SFLOAT' ? new Uint32Array([0xffffffff]) : part);
        }
      } else if (kind === 'volume') {
        const d = Math.max(1, image.shape.slices >> level);
        if (compressed) gl.compressedTexImage3D(gl.TEXTURE_3D, level, format, w, h, d, 0, data);
        else gl.texImage3D(gl.TEXTURE_3D, level, format, w, h, d, 0, plain[1], plain[2], data);
      } else if (compressed) gl.compressedTexImage2D(gl.TEXTURE_2D, level, format, w, h, 0, data);
      else gl.texImage2D(gl.TEXTURE_2D, level, format, w, h, 0, plain[1], plain[2], image.format === 'D32_SFLOAT' ? new Uint32Array([0xffffffff]) : data);
    }
    gl.texParameteri(bind, gl.TEXTURE_MAX_LEVEL, levels - 1);
    return { texture: t, bind, format: image.format };
  }

  function sampler(s) {
    const x = gl.createSampler();
    const wrap = (a) => (a === 'repeat' ? gl.REPEAT : a === 'mirror' ? gl.MIRRORED_REPEAT : gl.CLAMP_TO_EDGE);
    const mip = s.mipFilter === 'linear' ? (s.filter === 'linear' ? gl.LINEAR_MIPMAP_LINEAR : gl.NEAREST_MIPMAP_LINEAR) : (s.filter === 'linear' ? gl.LINEAR_MIPMAP_NEAREST : gl.NEAREST_MIPMAP_NEAREST);
    gl.samplerParameteri(x, gl.TEXTURE_MIN_FILTER, mip);
    gl.samplerParameteri(x, gl.TEXTURE_MAG_FILTER, s.filter === 'linear' ? gl.LINEAR : gl.NEAREST);
    gl.samplerParameteri(x, gl.TEXTURE_WRAP_S, wrap(s.address[0]));
    gl.samplerParameteri(x, gl.TEXTURE_WRAP_T, wrap(s.address[1]));
    gl.samplerParameteri(x, gl.TEXTURE_WRAP_R, wrap(s.address[2]));
    const aniso = gl.getExtension('EXT_texture_filter_anisotropic');
    if (aniso && s.anisotropy > 0) gl.samplerParameterf(x, aniso.TEXTURE_MAX_ANISOTROPY_EXT, Math.min(s.anisotropy, gl.getParameter(aniso.MAX_TEXTURE_MAX_ANISOTROPY_EXT)));
    if (s.compare) {
      gl.samplerParameteri(x, gl.TEXTURE_COMPARE_MODE, gl.COMPARE_REF_TO_TEXTURE);
      gl.samplerParameteri(x, gl.TEXTURE_COMPARE_FUNC, gl.LEQUAL);
    }
    return x;
  }

  function compile(stage, source) {
    const s = gl.createShader(stage);
    gl.shaderSource(s, source);
    gl.compileShader(s);
    if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(`a shader of the game did not compile: ${gl.getShaderInfoLog(s)}`);
    return s;
  }

  function program(pair) {
    const p = gl.createProgram();
    const vs = compile(gl.VERTEX_SHADER, pair.vertex.source), fs = compile(gl.FRAGMENT_SHADER, pair.fragment.source);
    gl.attachShader(p, vs); gl.attachShader(p, fs);
    gl.linkProgram(p);
    gl.deleteShader(vs); gl.deleteShader(fs);
    if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(`a shader of the game did not link: ${gl.getProgramInfoLog(p)}`);
    gl.useProgram(p);
    // pictures first, then the storage buffers' words, a unit each
    const units = [];
    for (const s of [...pair.vertex.samplers, ...pair.fragment.samplers]) {
      const at = gl.getUniformLocation(p, s.name);
      if (at === null) continue;
      gl.uniform1i(at, units.length);
      units.push({ ...s, kind: 'image' });
    }
    for (const s of [...pair.vertex.storage, ...pair.fragment.storage]) {
      const at = gl.getUniformLocation(p, s.name);
      if (at === null) continue;
      gl.uniform1i(at, units.length);
      units.push({ ...s, kind: 'storage' });
    }
    const blocks = [];
    for (const u of [...pair.vertex.uniforms, ...pair.fragment.uniforms]) {
      const index = gl.getUniformBlockIndex(p, u.name);
      if (index === gl.INVALID_INDEX) continue;
      gl.uniformBlockBinding(p, index, blocks.length);
      blocks.push(u);
    }
    const base = [gl.getUniformLocation(p, 'mm_baseVertex'), gl.getUniformLocation(p, 'mm_baseInstance')];
    if (units.length > gl.getParameter(gl.MAX_COMBINED_TEXTURE_IMAGE_UNITS)) throw new Error('a shader of the game reads more pictures than this GPU binds');
    return { program: p, units, blocks, base };
  }

  function upload(scene) {
    const g = context();
    const s = { buffers: [], uniforms: new Map(), storage: new Map(), images: [], samplers: [], programs: [], draws: [], vaos: [] };
    // how many bytes each uniform buffer must hold for the blocks that read it
    const need = new Map();
    for (const d of scene.draws) {
      const pair = scene.programs[d.program];
      for (const u of [...pair.vertex.uniforms, ...pair.fragment.uniforms]) {
        const b = d.bindings.find((x) => x.set === u.set && x.binding === u.binding);
        if (b?.resource.kind === 'uniform') need.set(b.resource.buffer, Math.max(need.get(b.resource.buffer) ?? 0, u.bytes));
      }
      for (const st of [...pair.vertex.storage, ...pair.fragment.storage]) {
        const b = d.bindings.find((x) => x.set === st.set && x.binding === st.binding);
        if (b?.resource.kind === 'storage' && !s.storage.has(b.resource.buffer)) s.storage.set(b.resource.buffer, storageTexture(scene.buffers[b.resource.buffer]));
      }
    }
    for (const [i, bytes] of need) {
      const size = Math.max(bytes, Math.ceil(scene.buffers[i].byteLength / 16) * 16);
      const padded = new Uint8Array(size);
      padded.set(scene.buffers[i].subarray(0, size));
      const b = g.createBuffer(); g.bindBuffer(g.UNIFORM_BUFFER, b); g.bufferData(g.UNIFORM_BUFFER, padded, g.DYNAMIC_DRAW);
      s.uniforms.set(i, { buffer: b, size });
    }
    s.images = scene.images.map(texture);
    s.samplers = scene.samplers.map(sampler);
    s.defaultSampler = sampler({ filter: 'linear', mipFilter: 'linear', address: ['repeat', 'repeat', 'repeat'], anisotropy: 0, compare: null });
    // a shadow sampler compares whatever the material says of it, or WebGL reads nothing defined
    s.shadowSampler = sampler({ filter: 'linear', mipFilter: 'nearest', address: ['clamp', 'clamp', 'clamp'], anisotropy: 0, compare: 'lequal' });
    // a depth picture read as a plain one filters only to the nearest texel here (Vulkan filters it)
    s.depthSampler = sampler({ filter: 'nearest', mipFilter: 'nearest', address: ['clamp', 'clamp', 'clamp'], anisotropy: 0, compare: null });
    // a program this GPU will not compile leaves its draws out, and is named in the log
    s.failed = [];
    s.programs = scene.programs.map((pair, i) => { try { return program(pair); } catch (e) { s.failed.push({ program: i, log: String(e?.message || e) }); return null; } });
    const vertexBuffer = (i) => {
      if (!s.buffers[i]) { s.buffers[i] = g.createBuffer(); g.bindBuffer(g.ARRAY_BUFFER, s.buffers[i]); g.bufferData(g.ARRAY_BUFFER, scene.buffers[i], g.STATIC_DRAW); }
      return s.buffers[i];
    };
    for (const d of scene.draws.filter((x) => s.programs[x.program])) {
      const vao = g.createVertexArray();
      g.bindVertexArray(vao);
      const inputs = scene.programs[d.program].vertex.inputs;
      for (const a of d.attributes) {
        const stream = d.streams.find((x) => x.binding === a.binding);
        let f = FIELDS[a.format];
        if (!stream || !f) throw new Error(`a vertex field in ${a.format}`);
        // main gives a field the mesh lacks as float zeros, which Vulkan lets an integer input
        // read; WebGL wants the types to agree, so the same bytes are read as integers
        if (inputs.find((x) => x.location === a.location)?.integer && !f[3] && f[1] === 'FLOAT') f = [f[0], 'UNSIGNED_INT', false, true];
        g.bindBuffer(g.ARRAY_BUFFER, vertexBuffer(stream.buffer));
        g.enableVertexAttribArray(a.location);
        if (f[3]) g.vertexAttribIPointer(a.location, f[0], g[f[1]], stream.stride, a.offset);
        else g.vertexAttribPointer(a.location, f[0], g[f[1]], f[2], stream.stride, a.offset);
        g.vertexAttribDivisor(a.location, stream.perInstance ? 1 : 0);
      }
      const index = g.createBuffer(); g.bindBuffer(g.ELEMENT_ARRAY_BUFFER, index); g.bufferData(g.ELEMENT_ARRAY_BUFFER, scene.buffers[d.indexBuffer], g.STATIC_DRAW);
      g.bindVertexArray(null);
      s.vaos.push(vao, index);
      s.draws.push({ ...d, vao });
    }
    s.scene = scene;
    return s;
  }

  function release(s) {
    if (!gl || gl.isContextLost()) return;
    for (const b of s.buffers) if (b) gl.deleteBuffer(b);
    for (const u of s.uniforms.values()) gl.deleteBuffer(u.buffer);
    for (const t of s.storage.values()) gl.deleteTexture(t.texture);
    for (const i of s.images) gl.deleteTexture(i.texture);
    for (const x of [...s.samplers, s.defaultSampler, s.shadowSampler, s.depthSampler]) gl.deleteSampler(x);
    for (const p of s.programs) if (p) gl.deleteProgram(p.program);
    for (let i = 0; i < s.vaos.length; i += 2) { gl.deleteVertexArray(s.vaos[i]); gl.deleteBuffer(s.vaos[i + 1]); }
  }

  // ---- one frame ----

  const BLEND = { ONE: 'ONE', SRC_ALPHA: 'SRC_ALPHA', ONE_MINUS_SRC_ALPHA: 'ONE_MINUS_SRC_ALPHA', ZERO: 'ZERO' };

  function draw(s, width, height) {
    const g = gl;
    const t = targetFor(width, height);
    g.bindFramebuffer(g.FRAMEBUFFER, t.ms);
    g.viewport(0, 0, width, height);
    g.disable(g.SCISSOR_TEST);
    g.colorMask(true, true, true, true);
    g.depthMask(true);
    g.clearColor(0, 0, 0, 0);
    g.clearDepth(1);
    g.clear(g.COLOR_BUFFER_BIT | g.DEPTH_BUFFER_BIT);
    g.enable(g.DEPTH_TEST);
    g.depthFunc(g.LEQUAL);
    // the same rows as Vulkan's, but GL counts winding with y up where Vulkan counts it down: its
    // counter-clockwise front is clockwise here
    g.frontFace(g.CW);
    for (const d of s.draws) {
      const p = s.programs[d.program];
      g.useProgram(p.program);
      if (p.base[0]) g.uniform1i(p.base[0], 0);
      if (p.base[1]) g.uniform1i(p.base[1], 0);
      p.blocks.forEach((u, point) => {
        const b = d.bindings.find((x) => x.set === u.set && x.binding === u.binding);
        const buffer = b?.resource.kind === 'uniform' ? s.uniforms.get(b.resource.buffer) : null;
        if (buffer) g.bindBufferRange(g.UNIFORM_BUFFER, point, buffer.buffer, 0, u.bytes);
      });
      p.units.forEach((u, unit) => {
        g.activeTexture(g.TEXTURE0 + unit);
        const b = d.bindings.find((x) => x.set === u.set && x.binding === u.binding)
          ?? d.bindings.find((x) => u.image && x.set === u.image[0] && x.binding === u.image[1]);
        if (u.kind === 'storage') {
          const st = b?.resource.kind === 'storage' ? s.storage.get(b.resource.buffer) : null;
          g.bindTexture(g.TEXTURE_2D, st ? st.texture : null);
          g.bindSampler(unit, null);
          return;
        }
        const img = b?.resource.kind === 'image' ? s.images[b.resource.image] : null;
        if (img) g.bindTexture(img.bind, img.texture);
        const sb = u.sampler && d.bindings.find((x) => x.set === u.sampler[0] && x.binding === u.sampler[1]);
        const given = sb?.resource.kind === 'sampler' ? s.scene.samplers[sb.resource.sampler] : null;
        if (u.shadow && !given?.compare) g.bindSampler(unit, s.shadowSampler);
        else if (!u.shadow && img?.format === 'D32_SFLOAT') g.bindSampler(unit, s.depthSampler);
        else g.bindSampler(unit, given ? s.samplers[sb.resource.sampler] : s.defaultSampler);
      });
      const st = d.state;
      if (st.cullBack) { g.enable(g.CULL_FACE); g.cullFace(g.BACK); } else g.disable(g.CULL_FACE);
      g.depthMask(st.depthWrite);
      if (st.blend) {
        g.enable(g.BLEND);
        g.blendFuncSeparate(g[BLEND[st.blend.color[0]]], g[BLEND[st.blend.color[1]]], g[BLEND[st.blend.alpha[0]]], g[BLEND[st.blend.alpha[1]]]);
      } else g.disable(g.BLEND);
      g.bindVertexArray(d.vao);
      g.drawElementsInstanced(g.TRIANGLES, d.indexCount, d.indexWidth === 4 ? g.UNSIGNED_INT : g.UNSIGNED_SHORT, 0, d.instances);
    }
    g.bindVertexArray(null);
    g.disable(g.BLEND);
    g.bindFramebuffer(g.READ_FRAMEBUFFER, t.ms);
    g.bindFramebuffer(g.DRAW_FRAMEBUFFER, t.resolved);
    g.blitFramebuffer(0, 0, width, height, 0, 0, width, height, g.COLOR_BUFFER_BIT, g.NEAREST);
    g.bindFramebuffer(g.FRAMEBUFFER, t.resolved);
    const pixels = new Uint8Array(width * height * 4);
    // GL's first row is the bottom one, and so was Vulkan's y=-1: the rows come out from the top
    g.readPixels(0, 0, width, height, g.RGBA, g.UNSIGNED_BYTE, pixels);
    forCanvas(pixels);
    return pixels;
  }

  /** A canvas takes colour not yet multiplied by alpha. It was multiplied in linear light, so the
   *  sRGB value is divided by alpha's root. Only the edges are neither clear nor solid. */
  function forCanvas(pixels) {
    for (let i = 0; i < pixels.length; i += 4) {
      const a = pixels[i + 3];
      if (a === 0 || a === 255) continue;
      const by = Math.pow(a / 255, -1 / 2.2);
      for (let c = 0; c < 3; c++) pixels[i + c] = Math.min(255, Math.trunc(pixels[i + c] * by));
    }
  }

  function setBuffer(s, i, bytes) {
    const u = s.uniforms.get(i);
    if (u) {
      gl.bindBuffer(gl.UNIFORM_BUFFER, u.buffer);
      gl.bufferSubData(gl.UNIFORM_BUFFER, 0, bytes.subarray(0, Math.min(bytes.byteLength, u.size)));
    }
    if (s.storage.has(i)) s.storage.set(i, storageTexture(bytes, s.storage.get(i)));
  }

  function setFaces(s, faces) {
    const img = s.images[faces.image];
    const old = s.scene.images[faces.image];
    if (old.width === faces.width && old.height === faces.height) {
      gl.bindTexture(gl.TEXTURE_2D, img.texture);
      gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, faces.width, faces.height, gl.RGBA, gl.HALF_FLOAT, halves(faces.data));
    } else {
      gl.deleteTexture(img.texture);
      const next = { ...old, width: faces.width, height: faces.height, mips: [faces.data] };
      s.scene.images[faces.image] = next;
      s.images[faces.image] = texture(next);
    }
  }

  return async function render3d(channel, args) {
    if (channel === 'render3d:status') {
      const status = await invoke(channel);
      return status?.ready && !usable() ? { ready: false, missing: 'webgl', fix: null } : status;
    }
    if (channel === 'render3d:open') {
      const opened = await invoke('render3d:open', args[0], args[1], usable() ? undrawable() : []);
      if (!opened?.ok) return opened;
      const { scene, ...answer } = opened;
      try {
        const s = upload(scene);
        if (s.failed.length) void invoke('render3d:report', opened.id, s.failed);
        if (!s.draws.length && scene.draws.length) { release(s); throw new Error(`no shader of the hero compiled here: ${s.failed[0]?.log}`); }
        scenes.set(opened.id, s);
      } catch (e) {
        void invoke('render3d:close', opened.id);
        return { ok: false, error: String(e?.message || e) };
      }
      return answer;
    }
    if (channel === 'render3d:frame') {
      const [id, shot] = args;
      const s = scenes.get(id);
      if (!s || !gl || gl.isContextLost()) throw new Error('closed');
      const width = Math.max(1, Math.round(shot.width)), height = Math.max(1, Math.round(shot.height));
      const now = await invoke('render3d:pose', id, { ...shot, width, height });
      if (!scenes.has(id)) throw new Error('closed');
      setBuffer(s, now.viewBuffer, now.view);
      setBuffer(s, now.bonesBuffer, now.bones);
      if (now.faces) setFaces(s, now.faces);
      return draw(s, width, height);
    }
    if (channel === 'render3d:close') {
      const [id] = args;
      const s = scenes.get(id);
      if (s) { scenes.delete(id); release(s); }
      return invoke(channel, ...args);
    }
    return invoke(channel, ...args);
  };
}
