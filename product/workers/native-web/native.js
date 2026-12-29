(() => {
  const BLEND = {
    color: { srcFactor: "src-alpha", dstFactor: "one-minus-src-alpha" },
    alpha: { srcFactor: "one", dstFactor: "one-minus-src-alpha" },
  };
  const BLIT = `
@vertex fn vertex(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
  let p = array<vec2f,3>(vec2f(-1,-1), vec2f(3,-1), vec2f(-1,3));
  return vec4f(p[i], 0, 1);
}
@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var filterTex: sampler;
@fragment fn mip(@builtin(position) p: vec4f) -> @location(0) vec4f {
  let size = max(vec2u(1), textureDimensions(src) / 2u);
  return textureSampleLevel(src, filterTex, p.xy / vec2f(size), 0);
}
@fragment fn display(@builtin(position) p: vec4f) -> @location(0) vec4f {
  let c = textureLoad(src, vec2i(p.xy), 0);
  let s = select(1.055 * pow(max(c.rgb, vec3f(0)), vec3f(0.41666)) - 0.055, 12.92 * c.rgb, c.rgb <= vec3f(0.0031308));
  return vec4f(s, c.a);
}`;
  const ANIMATE = `
struct Key { rows: vec4u, f: f32, mode: u32, count: u32 }
@group(0) @binding(0) var<storage, read> data: array<f32>;
@group(0) @binding(1) var<storage, read_write> result: array<f32>;
@group(0) @binding(2) var<uniform> key: Key;
fn sampleChannel(i: u32) -> f32 {
  let rows = key.rows * key.count + vec4u(i);
  let b = data[rows.y]; let c = data[rows.z]; let f = key.f;
  if (key.mode != 1) { return b + (c - b) * f; }
  let a = data[rows.x]; let d = data[rows.w];
  return b + 0.5*f * (c-a + f * (2*a - 5*b + 4*c - d + f * (3*(b-c) + d-a)));
}
@compute @workgroup_size(128) fn animate(@builtin(global_invocation_id) tid: vec3u) {
  if (key.mode == 2) {
    let i = 3u * tid.x;
    if (i >= key.count) { return; }
    let v = vec3f(sampleChannel(i), sampleChannel(i+1), sampleChannel(i+2));
    let n = v * inverseSqrt(max(1e-20, dot(v,v)));
    result[i] = n.x; result[i+1] = n.y; result[i+2] = n.z;
  } else if (tid.x < key.count) { result[tid.x] = sampleChannel(tid.x); }
}`;

  function sampleKey(times, looped, seconds) {
    const last = times.length - 1, duration = times[last];
    if (!last || !duration) return { rows: [0, 0, 0, 0], f: 0 };
    const time = looped ? ((seconds % duration) + duration) % duration : Math.max(0, Math.min(seconds, duration));
    let k = 0;
    while (k < last - 1 && times[k + 1] <= time) k++;
    const a = k ? k - 1 : looped ? last - 1 : 0;
    const d = k + 2 > last ? looped ? 1 : last : k + 2;
    return { rows: [a, k, k + 1, d], f: (time - times[k]) / (times[k + 1] - times[k]) };
  }

  function transform(m, v) {
    return [0, 1, 2].map(r => m[r] * v[0] + m[r+4] * v[1] + m[r+8] * v[2] + m[r+12]);
  }

  function bounds(vertices, world) {
    const low = [Infinity, Infinity, Infinity], high = low.map(v => -v);
    for (let i = 0; i < vertices.length; i += 3) {
      const p = transform(world, vertices.subarray(i, i + 3));
      for (let axis = 0; axis < 3; axis++) {
        low[axis] = Math.min(low[axis], p[axis]);
        high[axis] = Math.max(high[axis], p[axis]);
      }
    }
    return { low, high, center: low.map((v, i) => (v + high[i]) / 2) };
  }

  function rotateCamera(view, center, orbit, offset) {
    const [yaw, pitch] = orbit, c = Math.cos(yaw), s = Math.sin(yaw), a = Math.cos(pitch), b = Math.sin(pitch);
    const base = transform(view, center);
    const translation = transform(view, offset);
    view.set(translation.map((v, i) => v - base[i]), 12);
    for (let j = 0; j < 16; j += 4) {
      const x = view[j], y = view[j + 1], z = view[j + 2], depth = z * c - x * s;
      view[j] = c * x + s * z;
      view[j + 1] = a * y - b * depth;
      view[j + 2] = b * y + a * depth;
    }
    for (let i = 0; i < 3; i++) view[12 + i] += base[i];
  }

  function uniformUpdater(device, buffer, frames, fields, component) {
    const output = frames[0].slice();
    const field = name => fields.find(v => v.name === name);
    const view = field("cameraViewMatrix"), projection = field("cameraProjectionMatrix"), eye = field("cameraPosition");
    return (key, settings) => {
      const [a, i, j, d] = key.rows, t = key.f;
      output.set(frames[1] ? frames[i] : frames[0]);
      if (frames[1] && t > 0) {
        for (let n = 0; n < output.length; n++) {
          const v = frames[i][n];
          output[n] = v + (frames[j][n] - v) * t;
        }
        for (const f of fields) if (f.size === 64 && f !== projection && f !== view) {
          const k = f.offset / 4;
          if (output[k + 15] !== 1 || output[k+3] || output[k+7] || output[k+11]) continue;
          for (let n = k + 12; n < k + 15; n++) {
            const x = frames[a][n], y = frames[i][n], z = frames[j][n], w = frames[d][n];
            output[n] = y + 0.5*t * (z-x + t*(2*x-5*y+4*z-w + t*(3*(y-z)+w-x)));
          }
        }
      }
      if (projection) {
        const m = output.subarray(projection.offset / 4);
        const ratio = Math.abs(m[5] / m[0]) / settings.aspect;
        m[0] *= settings.orbit[2] * Math.min(ratio, 1);
        m[5] *= settings.orbit[2] * Math.min(1 / ratio, 1);
      }
      if (view && (settings.orbit[0] || settings.orbit[1] || settings.spread)) {
        const matrix = output.subarray(view.offset / 4, view.offset / 4 + 16);
        rotateCamera(matrix, settings.center, settings.orbit, component.shift.map(x => x * settings.spread));
        if (eye) output.set([0, 4, 8].map(r => -matrix[r]*matrix[12] - matrix[r+1]*matrix[13] - matrix[r+2]*matrix[14]), eye.offset / 4);
      }
      device.queue.writeBuffer(buffer, 0, output);
    };
  }

  function blitPipeline(device, module, format, entryPoint) {
    return device.createRenderPipeline({
      layout: "auto", vertex: { module, entryPoint: "vertex" },
      fragment: { module, entryPoint, targets: [{ format }] },
    });
  }

  function texture(device, info, rgba, blit) {
    const { width, height, mipmap, min, mag } = info;
    if (info.format != null && (!["rg16float", "rgba16float"].includes(info.format) || info.srgb)) throw Error("Invalid texture format");
    const format = info.format ?? (info.srgb ? "rgba8unorm-srgb" : "rgba8unorm");
    const bytesPerRow = width * (format === "rgba16float" ? 8 : 4);
    if (rgba.byteLength !== bytesPerRow * height) throw Error("Invalid texture payload");
    const mipLevelCount = mipmap === "none" ? 1 : 1 + Math.floor(Math.log2(Math.max(width, height)));
    const size = [width, height];
    const gpu = device.createTexture({ size, format, mipLevelCount,
      usage: GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.COPY_DST });
    device.queue.writeTexture({ texture: gpu }, rgba, { bytesPerRow }, size);
    if (mipLevelCount > 1) {
      const pipeline = blitPipeline(device, blit, format, "mip"), cmd = device.createCommandEncoder();
      const sampler = device.createSampler({ minFilter: "linear", magFilter: "linear" });
      let view = gpu.createView({ baseMipLevel: 0, mipLevelCount: 1 });
      for (let i = 1; i < mipLevelCount; i++) {
        const group = device.createBindGroup({ layout: pipeline.getBindGroupLayout(0), entries: [
          { binding: 0, resource: view }, { binding: 1, resource: sampler },
        ] });
        view = gpu.createView({ baseMipLevel: i, mipLevelCount: 1 });
        const pass = cmd.beginRenderPass({ colorAttachments: [{ view, loadOp: "clear", storeOp: "store" }] });
        pass.setPipeline(pipeline); pass.setBindGroup(0, group); pass.draw(3); pass.end();
      }
      device.queue.submit([cmd.finish()]);
    }
    const linear = min === "linear" && mag === min && mipmap === min;
    return { texture: gpu.createView(), sampler: device.createSampler({
      magFilter: mag, minFilter: min, mipmapFilter: mipmap === "none" ? "nearest" : mipmap,
      maxAnisotropy: linear ? Math.min(16, Math.max(info.anisotropy || 1, 1)) : 1,
      addressModeU: info.wrapS, addressModeV: info.wrapT,
    }) };
  }

  function framebuffer(device, context, canvas, format, shader) {
    const pipeline = blitPipeline(device, shader, format, "display");
    let depth, color, resolve, group;
    return (cmd, matte) => {
      if (depth?.width !== canvas.width || depth.height !== canvas.height) {
        for (const t of [depth, color, resolve]) t?.destroy();
        const size = [canvas.width, canvas.height], usage = GPUTextureUsage.RENDER_ATTACHMENT;
        depth = device.createTexture({ size, usage, format: "depth24plus", sampleCount: 4 });
        color = device.createTexture({ size, usage, format: "rgba16float", sampleCount: 4 });
        resolve = device.createTexture({ size, usage: usage | GPUTextureUsage.TEXTURE_BINDING, format: "rgba16float" });
        group = device.createBindGroup({ layout: pipeline.getBindGroupLayout(0), entries: [{ binding: 0, resource: resolve.createView() }] });
      }
      const gray = 0.318546778;
      const pass = cmd.beginRenderPass({
        colorAttachments: [{ view: color.createView(), resolveTarget: resolve.createView(), loadOp: "clear", storeOp: "discard",
          clearValue: matte ? [0, 0, 0, 0] : [gray, gray, gray, 1] }],
        depthStencilAttachment: { view: depth.createView(), depthClearValue: 1, depthLoadOp: "clear", depthStoreOp: "discard" },
      });
      return { pass, finish() {
        pass.end();
        const display = cmd.beginRenderPass({ colorAttachments: [{ view: context.getCurrentTexture().createView(), loadOp: "clear", storeOp: "store" }] });
        display.setPipeline(pipeline); display.setBindGroup(0, group); display.draw(3); display.end();
      } };
    };
  }


  function vertexTrack(device, compute, frames, mode, animations) {
    const size = frames[0].byteLength;
    const usage = GPUBufferUsage.VERTEX | GPUBufferUsage.COPY_DST | GPUBufferUsage.STORAGE;
    const vertex = device.createBuffer({ size, usage });
    if (frames.length === 1) {
      device.queue.writeBuffer(vertex, 0, frames[0]);
      return vertex;
    }
    if (size * frames.length > device.limits.maxStorageBufferBindingSize) throw Error("Track exceeds GPU storage capacity");
    const source = device.createBuffer({ size: size * frames.length, usage: GPUBufferUsage.STORAGE | GPUBufferUsage.COPY_DST });
    frames.forEach((data, i) => device.queue.writeBuffer(source, i * size, data));
    const params = device.createBuffer({ size: 32, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST });
    const group = device.createBindGroup({ layout: compute.getBindGroupLayout(0),
      entries: [source, vertex, params].map((buffer, binding) => ({ binding, resource: { buffer } })) });
    const key = new Uint32Array(8), f = new Float32Array(key.buffer);
    key[5] = mode; key[6] = size / 4;
    animations.push((pass, sample) => {
      key.set(sample.rows); f[4] = sample.f;
      device.queue.writeBuffer(params, 0, key);
      pass.setBindGroup(0, group);
      pass.dispatchWorkgroups(Math.ceil(key[6] / (mode === 2 ? 384 : 128)));
    });
    return vertex;
  }

  function assemble(components) {
    const parts = [...components.values()];
    const lo = [0, 1, 2].map(i => Math.min(...parts.map(p => p.low[i])));
    const hi = [0, 1, 2].map(i => Math.max(...parts.map(p => p.high[i])));
    const center = lo.map((v, i) => (v + hi[i]) * 0.5);
    const radius = Math.hypot(...hi.map((v, i) => v - center[i]));
    for (const [i, part] of parts.entries()) {
      const axis = 2.39996323 * i;
      const jitter = [Math.sin(axis), Math.cos(axis), Math.sin(2 * axis)];
      part.shift = center.map((v, j) => part.center[j] - v + jitter[j] * radius * 0.26);
    }
    return { center, orbit: [0, 0, 1], spread: 0, solo: "" };
  }

  async function build(device, scene, read, progress) {
    const shader = device.createShaderModule({ code: BLIT });
    const compute = device.createComputePipeline({ layout: "auto", compute: { module: device.createShaderModule({ code: ANIMATE }) } });
    const modules = new Map(), textures = new Map(), vertices = new Map(), components = new Map();
    const animations = [], uniforms = [], draws = [];
    for (const t of scene.textures) {
      progress("Loading texture " + (textures.size + 1) + " of " + scene.textures.length);
      textures.set(t.id, texture(device, t, await read(t.data), shader));
    }
    async function module(path) {
      if (!modules.has(path)) modules.set(path, device.createShaderModule({ code: new TextDecoder().decode(await read(path)), label: path }));
      return modules.get(path);
    }
    async function track(paths, size) {
      if (paths.length !== 1 && paths.length !== scene.times.length) throw Error("Invalid sample count");
      const frames = await Promise.all(paths.map(read));
      if (!frames[0].length || frames.some(f => f.length !== (size ?? frames[0].length) || f.length % 4)) throw Error("Invalid frame size");
      return frames.map(f => new Float32Array(f.buffer, f.byteOffset, f.byteLength / 4));
    }
    for (const draw of scene.draws) {
      progress("Building draw " + (draws.length + 1) + " of " + scene.draws.length);
      const attributes = [], buffers = [];
      for (const a of draw.attributes) {
        const mode = a.name === "position" ? 1 : a.name === "normal" && a.width === 3 ? 2 : 0;
        const id = JSON.stringify([mode, a.width, draw.vertexCount, a.data]);
        if (!vertices.has(id)) {
          const frames = await track(a.data, draw.vertexCount * a.width * 4);
          const buffer = vertexTrack(device, compute, frames, mode, animations);
          vertices.set(id, { buffer, first: mode === 1 ? frames[0] : null });
        }
        const { buffer, first } = vertices.get(id);
        if (first && a.width === 3 && !components.has(draw.component)) {
          components.set(draw.component, { id: draw.component, name: draw.name, ...bounds(first, draw.world[0]) });
        }
        buffers.push(buffer);
        const format = a.width === 1 ? "float32" : "float32x" + a.width;
        attributes.push({ arrayStride: a.width * 4, attributes: [{ shaderLocation: a.location, offset: 0, format }] });
      }
      const part = components.get(draw.component);
      if (!part) throw Error("Missing XYZ positions in " + draw.id);
      const index = await read(draw.indices);
      if (!index.length || index.length % 12) throw Error("Invalid triangle indices");
      const indices = device.createBuffer({ size: index.byteLength, usage: GPUBufferUsage.INDEX | GPUBufferUsage.COPY_DST });
      device.queue.writeBuffer(indices, 0, index);
      const groups = [], bindGroupLayouts = [];
      const count = Math.max(-1, ...draw.bindings.map(b => b.group)) + 1;
      if (count > device.limits.maxBindGroups) throw Error("Too many bind groups");
      for (let i = 0; i < count; i++) {
        const entries = [], layoutEntries = [];
        for (const b of draw.bindings.filter(b => b.group === i)) {
          const { binding, visibility } = b;
          if (b.kind === "uniform") {
            const frames = await track(b.data);
            const buffer = device.createBuffer({ size: frames[0].byteLength, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST });
            uniforms.push(uniformUpdater(device, buffer, frames, b.fields, part));
            layoutEntries.push({ binding, visibility, buffer: {} });
            entries.push({ binding, resource: { buffer } });
          } else {
            const resource = textures.get(b.texture)?.[b.kind];
            if (!resource || !["texture", "sampler"].includes(b.kind)) throw Error("Unknown texture binding");
            entries.push({ binding, resource });
            layoutEntries.push({ binding, visibility, [b.kind]: {} });
          }
        }
        const layout = device.createBindGroupLayout({ entries: layoutEntries });
        groups.push(device.createBindGroup({ layout, entries }));
        bindGroupLayouts.push(layout);
      }
      const pipeline = await device.createRenderPipelineAsync({
        label: draw.id, layout: device.createPipelineLayout({ bindGroupLayouts }),
        vertex: { module: await module(draw.vs), buffers: attributes },
        fragment: { module: await module(draw.fs), targets: [{ format: "rgba16float", blend: draw.transparent ? BLEND : undefined }] },
        primitive: { frontFace: draw.frontFace, cullMode: draw.cull },
        depthStencil: { format: "depth24plus", depthWriteEnabled: draw.depthWrite, depthCompare: draw.depthTest ? "less-equal" : "always" },
        multisample: { count: 4 },
      });
      draws.push({ part, pipeline, groups, buffers, indices, count: index.byteLength / 4 });
    }
    return { draws, animations, uniforms, components, compute, shader };
  }

  window.createNativePlayer = async (canvas, scene, read, progress = () => {}, fail = console.error) => {
    if (scene.version !== 1 || !scene.times?.length || scene.times[0] !== 0 || !scene.draws?.length ||
      scene.times.some((v, i, a) => !Number.isFinite(v) || (i && v <= a[i-1]))) throw Error("Invalid native material manifest");
    const adapter = await navigator.gpu?.requestAdapter({ powerPreference: "high-performance" });
    if (!adapter) throw Error("Enable WebGPU and hardware acceleration in a recent Chrome or Edge browser");
    const { maxStorageBufferBindingSize, maxBufferSize, maxVertexBuffers } = adapter.limits;
    const device = await adapter.requestDevice({ requiredLimits: { maxStorageBufferBindingSize, maxBufferSize, maxVertexBuffers } });
    try {
      device.onuncapturederror = e => fail(e.error);
      device.lost.then(e => { if (e.reason !== "destroyed") fail(Error(e.message || "GPU device lost")); });
      device.pushErrorScope("validation");
      const { draws, animations, uniforms, components, compute, shader } = await build(device, scene, read, progress);
      if (scene.orders && scene.orders.length !== scene.times.length) throw Error("Invalid draw order sample count");
      const orders = scene.orders?.map(indices => {
        if (indices.length !== draws.length || new Set(indices).size !== draws.length ||
          !indices.every(i => Number.isInteger(i) && draws[i])) throw Error("Invalid draw order");
        return indices.map(i => draws[i]);
      });
      const settings = assemble(components), context = canvas.getContext("webgpu"), format = navigator.gpu.getPreferredCanvasFormat();
      context.configure({ device, format, alphaMode: "premultiplied" });
      const target = framebuffer(device, context, canvas, format, shader);
      const issue = await device.popErrorScope();
      if (issue) throw Error(issue.message);
      function render(seconds, matte = false) {
        const sample = sampleKey(scene.times, scene.looped, seconds);
        const cmd = device.createCommandEncoder();
        if (animations.length) {
          const pass = cmd.beginComputePass();
          pass.setPipeline(compute);
          for (const update of animations) update(pass, sample);
          pass.end();
        }
        settings.aspect = canvas.width / canvas.height;
        for (const update of uniforms) update(sample, settings);
        const { pass, finish } = target(cmd, matte);
        const order = orders?.[sample.rows[sample.f < 0.5 ? 1 : 2]] ?? draws;
        for (const d of order) if (!settings.solo || settings.solo === d.part.id) {
          pass.setPipeline(d.pipeline);
          d.groups.forEach((b, i) => pass.setBindGroup(i, b));
          d.buffers.forEach((b, i) => pass.setVertexBuffer(i, b));
          pass.setIndexBuffer(d.indices, "uint32");
          pass.drawIndexed(d.count);
        }
        finish();
        device.queue.submit([cmd.finish()]);
        return canvas;
      }
      return {
        render, settings, components: [...components.values()], duration: scene.times.at(-1), looped: scene.looped,
        vendor: adapter.info.vendor, triangles: draws.reduce((n, d) => n + d.count / 3, 0),
        orbit(yaw = 0, pitch = 0, zoom = 1) { settings.orbit = [yaw, pitch, zoom]; },
        explode(amount = 0) { settings.spread = amount; },
        component(id = "") { settings.solo = id; },
        destroy() { device.destroy(); },
      };
    } catch (error) {
      device.destroy();
      throw error;
    }
  };
})();
