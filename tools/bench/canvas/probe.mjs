// Runs in the WebView2 renderer. The app and its IPC are left running on detach.
export async function installProbe(selector) {
  const ipc = window.__TAURI_INTERNALS__;
  const gl = WebGL2RenderingContext.prototype;
  const methods = { clear: gl.clear, texImage2D: gl.texImage2D, texSubImage2D: gl.texSubImage2D, drawArrays: gl.drawArrays };
  const fetch = window.fetch;
  const set = Uint8Array.prototype.set;
  const frames = new Map();
  const copies = new WeakMap();
  const textures = new WeakMap();
  const draws = [];
  const calls = [];
  const keys = [];
  let copy;
  let drawBatch;
  const key = (event) => keys.push({ code: event.code, type: event.type, at: event.timeStamp });
  const callback = ipc.transformCallback(({ payload }) => frames.set(`${payload.sessionId}:${payload.gen}`, payload));
  let eventId;
  try {
    eventId = await ipc.invoke("plugin:event|listen", {
      event: "dev://preview-frame", target: { kind: "Any" }, handler: callback,
    });
  } catch (error) {
    ipc.unregisterCallback(callback);
    throw error;
  }

  Uint8Array.prototype.set = function (source, offset) {
    const at = performance.now();
    set.call(this, source, offset);
    // FrameHolder copies the packed RGBA payload synchronously before acknowledging it.
    if (source instanceof Uint8Array && source.length === this.length && !offset)
      copy = { bytes: this, at, copyMs: performance.now() - at };
  };
  window.fetch = function (url, init) {
    if (typeof url === "string" && /^https?:\/\/ipc\.localhost\//.test(url) && typeof init?.body === "string") {
      const name = url.split("/").at(-1);
      if (name === "dev_frame_consumed") {
        const { sessionId, generation } = JSON.parse(init.body);
        const id = `${sessionId}:${generation}`;
        if (copy) copies.set(copy.bytes, { ...copy, id });
        copy = undefined;
      } else if (["dev_set_viewport", "dev_compare_set", "dev_set_params"].includes(name)) {
        calls.push({ name, at: performance.now(), args: JSON.parse(init.body) });
      }
    }
    return fetch.call(this, url, init);
  };
  const active = (context) => context.canvas instanceof HTMLCanvasElement && context.canvas.matches(selector);

  for (const name of ["texImage2D", "texSubImage2D"]) {
    gl[name] = function (...args) {
      Reflect.apply(methods[name], this, args);
      if (!active(this)) return;
      const texture = this.getParameter(this.TEXTURE_BINDING_2D);
      const data = copies.get(args[8]);
      if (texture) {
        if (data) textures.set(texture, data);
        else textures.delete(texture);
      }
      if (data && drawBatch) drawBatch.uploaded.add(data);
    };
  }
  gl.clear = function (mask) {
    if (active(this) && !drawBatch) {
      drawBatch = { at: performance.now(), layers: [], uploaded: new Set() };
      queueMicrotask(() => {
        const { layers, at } = drawBatch;
        const submitMs = performance.now() - at;
        draws.push({ at, layers: layers.map(({ frame, copyMs }) => ({ ...frame, uiMs: copyMs + submitMs })) });
        drawBatch = undefined;
      });
    }
    methods.clear.call(this, mask);
  };
  gl.drawArrays = function (...args) {
    Reflect.apply(methods.drawArrays, this, args);
    if (!drawBatch || !active(this)) return;
    const data = textures.get(this.getParameter(this.TEXTURE_BINDING_2D));
    if (data) {
      const drawnAt = performance.now();
      drawBatch.layers.push({
        frame: { id: data.id, drawnAt, receiveToDrawMs: drawnAt - data.at },
        copyMs: drawBatch.uploaded.has(data) ? data.copyMs : 0,
      });
    }
  };

  for (const type of ["keydown", "keyup"]) window.addEventListener(type, key, true);
  window.canvasBench = {
    read: () => ({
      calls, keys, draws,
      frames: [...frames.entries()],
    }),
    async stop() {
      window.fetch = fetch;
      Uint8Array.prototype.set = set;
      Object.assign(gl, methods);
      for (const type of ["keydown", "keyup"]) window.removeEventListener(type, key, true);
      delete window.canvasBench;
      try {
        await ipc.invoke("plugin:event|unlisten", { event: "dev://preview-frame", eventId });
      } finally {
        ipc.unregisterCallback(callback);
      }
    },
  };
}
