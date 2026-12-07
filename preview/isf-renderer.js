// Self-contained WebGL2 / WebGL1 ISF 2.0 renderer for local shader preview.
// Zero external dependencies and zero eval()/Function()/mathjs calls.
(function (root, factory) {
  if (typeof module === 'object' && module.exports) {
    module.exports = factory();
  } else {
    root.interactiveShaderFormat = factory();
  }
})(typeof self !== 'undefined' ? self : this, function () {
  'use strict';

  const MAX_ISF_DIM = 16384;
  const MAX_EXPR_LEN = 256;

  // Recursive-descent arithmetic evaluator for ISF PASSES WIDTH / HEIGHT.
  // Allows numeric literals, $WIDTH / $HEIGHT, (), unary +/-, + - * /, and min/max/floor/ceil.
  function evalIsfDim(expr, width, height) {
    if (!(width > 0 && height > 0)) {
      throw new Error('Base dimensions must be positive');
    }
    if (typeof expr === 'boolean') {
      throw new Error('Boolean is not a valid ISF dimension');
    }
    if (typeof expr === 'number') {
      if (!Number.isFinite(expr)) throw new Error('Non-finite ISF dimension');
      const n = Math.trunc(expr);
      if (n < 1 || n > MAX_ISF_DIM) throw new Error('ISF dimension out of range');
      return n;
    }

    const raw = String(expr ?? '').trim();
    if (!raw || raw.length > MAX_EXPR_LEN) {
      throw new Error('Invalid ISF dimension expression');
    }

    const tokens = [];
    let idx = 0;
    while (idx < raw.length) {
      const ch = raw[idx];
      if (ch === ' ' || ch === '\t' || ch === '\n' || ch === '\r') {
        idx++;
        continue;
      }
      if ('+-*/(),'.includes(ch)) {
        if (ch === '/' && raw[idx + 1] === '/') {
          tokens.push({ type: 'op', value: '//' });
          idx += 2;
        } else {
          tokens.push({ type: 'punct', value: ch });
          idx++;
        }
        continue;
      }
      if ((ch >= '0' && ch <= '9') || ch === '.') {
        let end = idx;
        let dots = 0;
        while (end < raw.length && ((raw[end] >= '0' && raw[end] <= '9') || raw[end] === '.')) {
          if (raw[end] === '.') dots++;
          end++;
        }
        if (dots > 1) throw new Error('Invalid numeric literal in ISF dimension');
        const num = Number(raw.slice(idx, end));
        if (!Number.isFinite(num)) throw new Error('Invalid number in ISF dimension');
        tokens.push({ type: 'num', value: num });
        idx = end;
        continue;
      }
      if (ch === '$' || (ch >= 'A' && ch <= 'Z') || (ch >= 'a' && ch <= 'z') || ch === '_') {
        let end = idx + 1;
        while (
          end < raw.length &&
          ((raw[end] >= 'A' && raw[end] <= 'Z') ||
            (raw[end] >= 'a' && raw[end] <= 'z') ||
            (raw[end] >= '0' && raw[end] <= '9') ||
            raw[end] === '_')
        ) {
          end++;
        }
        tokens.push({ type: 'ident', value: raw.slice(idx, end) });
        idx = end;
        continue;
      }
      throw new Error(`Unexpected character '${ch}' in ISF dimension`);
    }

    let pos = 0;
    function peek() {
      return tokens[pos] || null;
    }
    function consume() {
      return tokens[pos++] || null;
    }

    function parseExpr() {
      let val = parseTerm();
      while (peek() && peek().type === 'punct' && (peek().value === '+' || peek().value === '-')) {
        const op = consume().value;
        const rhs = parseTerm();
        val = op === '+' ? val + rhs : val - rhs;
      }
      return val;
    }

    function parseTerm() {
      let val = parseUnary();
      while (
        peek() &&
        ((peek().type === 'punct' && (peek().value === '*' || peek().value === '/')) ||
          (peek().type === 'op' && peek().value === '//'))
      ) {
        const tok = consume();
        const rhs = parseUnary();
        if (tok.value === '*') {
          val = val * rhs;
        } else {
          if (rhs === 0) throw new Error('Division by zero in ISF dimension');
          val = tok.value === '//' ? Math.floor(val / rhs) : val / rhs;
        }
      }
      return val;
    }

    function parseUnary() {
      if (peek() && peek().type === 'punct' && (peek().value === '+' || peek().value === '-')) {
        const op = consume().value;
        const v = parseUnary();
        return op === '-' ? -v : v;
      }
      return parsePrimary();
    }

    function parsePrimary() {
      const tok = consume();
      if (!tok) throw new Error('Unexpected end of ISF dimension expression');
      if (tok.type === 'num') return tok.value;
      if (tok.type === 'punct' && tok.value === '(') {
        const inner = parseExpr();
        const close = consume();
        if (!close || close.type !== 'punct' || close.value !== ')') {
          throw new Error('Unclosed parenthesis in ISF dimension');
        }
        return inner;
      }
      if (tok.type === 'ident') {
        if (tok.value === '$WIDTH' || tok.value === 'WIDTH') return width;
        if (tok.value === '$HEIGHT' || tok.value === 'HEIGHT') return height;
        if (['min', 'max', 'floor', 'ceil'].includes(tok.value)) {
          const open = consume();
          if (!open || open.type !== 'punct' || open.value !== '(') {
            throw new Error(`Expected '(' after ${tok.value}`);
          }
          const args = [parseExpr()];
          while (peek() && peek().type === 'punct' && peek().value === ',') {
            consume();
            if (args.length >= 8) throw new Error('Too many arguments in ISF dimension');
            args.push(parseExpr());
          }
          const close = consume();
          if (!close || close.type !== 'punct' || close.value !== ')') {
            throw new Error(`Expected ')' after ${tok.value} arguments`);
          }
          if (tok.value === 'floor' || tok.value === 'ceil') {
            if (args.length !== 1) throw new Error(`${tok.value}() takes 1 argument`);
            return tok.value === 'floor' ? Math.floor(args[0]) : Math.ceil(args[0]);
          }
          return tok.value === 'min' ? Math.min(...args) : Math.max(...args);
        }
        throw new Error(`Unsupported identifier '${tok.value}' in ISF dimension`);
      }
      throw new Error('Unexpected token in ISF dimension');
    }

    const out = parseExpr();
    if (pos !== tokens.length) {
      throw new Error('Trailing tokens in ISF dimension expression');
    }
    if (!Number.isFinite(out)) {
      throw new Error('Non-finite ISF dimension result');
    }
    const result = Math.trunc(out);
    if (result < 1 || result > MAX_ISF_DIM) {
      throw new Error(`ISF dimension ${result} out of bounds [1, ${MAX_ISF_DIM}]`);
    }
    return result;
  }

  const IDENT_RE = /^[A-Za-z_][A-Za-z0-9_]*$/;
  const TYPE_MAP = {
    float: 'float',
    long: 'int',
    bool: 'bool',
    event: 'bool',
    color: 'vec4',
    point2D: 'vec2',
    image: 'sampler2D',
  };

  function stripGlEsPreamble(body) {
    const lines = body.split('\n');
    const out = [];
    let inEsBlock = false;
    for (const line of lines) {
      const s = line.trim();
      if (s === '#ifdef GL_ES') {
        inEsBlock = true;
        continue;
      }
      if (inEsBlock && s === '#endif') {
        inEsBlock = false;
        continue;
      }
      if (inEsBlock && (s.startsWith('#extension ') || s.startsWith('precision '))) {
        continue;
      }
      if (s.startsWith('#extension ')) {
        continue;
      }
      out.push(line);
    }
    return out.join('\n');
  }

  class Renderer {
    constructor(gl) {
      this.gl = gl;
      this.isWebGL2 =
        typeof WebGL2RenderingContext !== 'undefined' && gl instanceof WebGL2RenderingContext;
      if (this.isWebGL2) {
        this.extColorFloat = gl.getExtension('EXT_color_buffer_float');
        this.extFloatLinear = gl.getExtension('OES_texture_float_linear');
      } else {
        this.extDerivatives = gl.getExtension('OES_standard_derivatives');
        this.extTexFloat = gl.getExtension('OES_texture_float');
        this.extFloatLinear = gl.getExtension('OES_texture_float_linear');
        this.extColorFloat = gl.getExtension('WEBGL_color_buffer_float');
      }

      this.valid = false;
      this.error = null;
      this.program = null;
      this.meta = null;
      this.inputs = [];
      this.passes = [{}];
      this.values = Object.create(null);
      this.pendingEvents = new Set();
      this.targets = Object.create(null);
      this.uniformLocs = Object.create(null);
      this.startTime = performance.now();
      this.lastDrawTime = null;
      this.frameIndex = 0;
      this.lastSize = [0, 0];

      this.quadBuf = gl.createBuffer();
      gl.bindBuffer(gl.ARRAY_BUFFER, this.quadBuf);
      gl.bufferData(
        gl.ARRAY_BUFFER,
        new Float32Array([-1, -1, 1, -1, -1, 1, -1, 1, 1, -1, 1, 1]),
        gl.STATIC_DRAW
      );

      this.defaultTex = gl.createTexture();
      gl.bindTexture(gl.TEXTURE_2D, this.defaultTex);
      gl.texImage2D(
        gl.TEXTURE_2D,
        0,
        gl.RGBA,
        1,
        1,
        0,
        gl.RGBA,
        gl.UNSIGNED_BYTE,
        new Uint8Array([0, 0, 0, 255])
      );
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    }

    _disposeTargets() {
      const gl = this.gl;
      for (const key of Object.keys(this.targets)) {
        const t = this.targets[key];
        for (const tex of t.textures) gl.deleteTexture(tex);
        for (const fbo of t.fbos) gl.deleteFramebuffer(fbo);
      }
      this.targets = Object.create(null);
    }

    loadSource(src) {
      const gl = this.gl;
      this.valid = false;
      this.error = null;

      try {
        const match = src.match(/\/\*\s*(\{[\s\S]*?\})\s*\*\//);
        if (!match) {
          throw new Error('Missing ISF JSON metadata block /*{ ... }*/');
        }
        const meta = JSON.parse(match[1]);
        const rawBody = src.slice(match.index + match[0].length);
        const inputs = Array.isArray(meta.INPUTS) ? meta.INPUTS : [];
        const passes = Array.isArray(meta.PASSES) && meta.PASSES.length > 0 ? meta.PASSES : [{}];

        const decls = [];
        for (const inp of inputs) {
          if (!IDENT_RE.test(inp.NAME || '')) {
            throw new Error(`Invalid INPUTS NAME: ${inp.NAME}`);
          }
          const glslType = TYPE_MAP[inp.TYPE];
          if (!glslType) {
            throw new Error(`Unsupported INPUTS TYPE: ${inp.TYPE}`);
          }
          decls.push(`uniform ${glslType} ${inp.NAME};`);
          if (inp.TYPE === 'image') {
            decls.push(`uniform vec2 _isf_size_${inp.NAME};`);
          }
        }
        for (const p of passes) {
          if (p.TARGET) {
            if (!IDENT_RE.test(p.TARGET)) {
              throw new Error(`Invalid PASSES TARGET: ${p.TARGET}`);
            }
            if (p.WIDTH !== undefined) evalIsfDim(p.WIDTH, 1920, 1080);
            if (p.HEIGHT !== undefined) evalIsfDim(p.HEIGHT, 1920, 1080);
            decls.push(`uniform sampler2D ${p.TARGET};`);
            decls.push(`uniform vec2 _isf_size_${p.TARGET};`);
          }
        }

        const cleanBody = stripGlEsPreamble(rawBody);
        let vertSrc;
        let fragSrc;
        if (this.isWebGL2) {
          vertSrc = [
            '#version 300 es',
            'in vec2 a_pos;',
            'out vec2 isf_FragNormCoord;',
            'void main() {',
            '  isf_FragNormCoord = a_pos * 0.5 + 0.5;',
            '  gl_Position = vec4(a_pos, 0.0, 1.0);',
            '}',
          ].join('\n');
          fragSrc = [
            '#version 300 es',
            'precision highp float;',
            'precision highp int;',
            'uniform float TIME;',
            'uniform float TIMEDELTA;',
            'uniform int PASSINDEX;',
            'uniform int FRAMEINDEX;',
            'uniform vec2 RENDERSIZE;',
            'in vec2 isf_FragNormCoord;',
            'out vec4 _isf_FragColor;',
            '#define gl_FragColor _isf_FragColor',
            '#define texture2D texture',
            '#define IMG_NORM_PIXEL(img, uv) texture(img, uv)',
            '#define IMG_THIS_NORM_PIXEL(img) texture(img, isf_FragNormCoord)',
            '#define IMG_THIS_PIXEL(img) texture(img, isf_FragNormCoord)',
            '#define IMG_SIZE(img) _isf_size_##img',
            '#define IMG_PIXEL(img, coord) texture(img, (coord) / max(_isf_size_##img, vec2(1.0)))',
            ...decls,
            cleanBody,
          ].join('\n');
        } else {
          vertSrc = [
            'attribute vec2 a_pos;',
            'varying vec2 isf_FragNormCoord;',
            'void main() {',
            '  isf_FragNormCoord = a_pos * 0.5 + 0.5;',
            '  gl_Position = vec4(a_pos, 0.0, 1.0);',
            '}',
          ].join('\n');
          fragSrc = [
            this.extDerivatives ? '#extension GL_OES_standard_derivatives : enable' : '',
            'precision highp float;',
            'precision highp int;',
            'uniform float TIME;',
            'uniform float TIMEDELTA;',
            'uniform int PASSINDEX;',
            'uniform int FRAMEINDEX;',
            'uniform vec2 RENDERSIZE;',
            'varying vec2 isf_FragNormCoord;',
            '#define IMG_NORM_PIXEL(img, uv) texture2D(img, uv)',
            '#define IMG_THIS_NORM_PIXEL(img) texture2D(img, isf_FragNormCoord)',
            '#define IMG_THIS_PIXEL(img) texture2D(img, isf_FragNormCoord)',
            '#define IMG_SIZE(img) _isf_size_##img',
            '#define IMG_PIXEL(img, coord) texture2D(img, (coord) / max(_isf_size_##img, vec2(1.0)))',
            ...decls,
            cleanBody,
          ].join('\n');
        }

        const prog = this._buildProgram(vertSrc, fragSrc);
        if (this.program) gl.deleteProgram(this.program);
        this._disposeTargets();

        this.program = prog;
        this.meta = meta;
        this.inputs = inputs;
        this.passes = passes;
        this.uniformLocs = Object.create(null);
        this.frameIndex = 0;
        this.lastSize = [0, 0];

        for (const inp of inputs) {
          if (inp.TYPE !== 'image' && this.values[inp.NAME] === undefined) {
            if (inp.DEFAULT !== undefined) {
              this.values[inp.NAME] = inp.DEFAULT;
            } else if (inp.TYPE === 'color') {
              this.values[inp.NAME] = [1, 1, 1, 1];
            } else if (inp.TYPE === 'point2D') {
              this.values[inp.NAME] = [0.5, 0.5];
            } else {
              this.values[inp.NAME] = 0;
            }
          }
        }

        this.valid = true;
      } catch (err) {
        this.valid = false;
        this.error = err && err.message ? err.message : String(err);
      }
    }

    _buildProgram(vertSrc, fragSrc) {
      const gl = this.gl;
      const vs = gl.createShader(gl.VERTEX_SHADER);
      gl.shaderSource(vs, vertSrc);
      gl.compileShader(vs);
      if (!gl.getShaderParameter(vs, gl.COMPILE_STATUS)) {
        const log = gl.getShaderInfoLog(vs) || 'Vertex shader compile error';
        gl.deleteShader(vs);
        throw new Error(log);
      }

      const fs = gl.createShader(gl.FRAGMENT_SHADER);
      gl.shaderSource(fs, fragSrc);
      gl.compileShader(fs);
      if (!gl.getShaderParameter(fs, gl.COMPILE_STATUS)) {
        const log = gl.getShaderInfoLog(fs) || 'Fragment shader compile error';
        gl.deleteShader(vs);
        gl.deleteShader(fs);
        throw new Error(log);
      }

      const prog = gl.createProgram();
      gl.attachShader(prog, vs);
      gl.attachShader(prog, fs);
      gl.linkProgram(prog);
      gl.deleteShader(vs);
      gl.deleteShader(fs);
      if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) {
        const log = gl.getProgramInfoLog(prog) || 'Program link error';
        gl.deleteProgram(prog);
        throw new Error(log);
      }
      return prog;
    }

    _loc(name) {
      if (!(name in this.uniformLocs)) {
        this.uniformLocs[name] = this.gl.getUniformLocation(this.program, name);
      }
      return this.uniformLocs[name];
    }

    setValue(name, val) {
      this.values[name] = val;
    }

    triggerEvent(name) {
      this.values[name] = true;
      this.pendingEvents.add(name);
    }

    _ensureTargets(width, height) {
      if (this.lastSize[0] === width && this.lastSize[1] === height) {
        const hasAll = this.passes.every((p) => !p.TARGET || this.targets[p.TARGET]);
        if (hasAll) return;
      }
      this._disposeTargets();
      this.lastSize = [width, height];

      const gl = this.gl;
      for (const p of this.passes) {
        if (!p.TARGET) continue;
        const tw = evalIsfDim(p.WIDTH ?? width, width, height);
        const th = evalIsfDim(p.HEIGHT ?? height, width, height);
        const pair = this._createDoubleTarget(tw, th, Boolean(p.FLOAT));
        this.targets[p.TARGET] = pair;
      }
      this.frameIndex = 0;
    }

    _createDoubleTarget(w, h, wantFloat) {
      const gl = this.gl;
      const candidates = [];
      if (wantFloat && this.isWebGL2 && this.extColorFloat) {
        if (this.extFloatLinear) {
          candidates.push({
            internalFormat: gl.RGBA32F,
            format: gl.RGBA,
            type: gl.FLOAT,
            filter: gl.LINEAR,
          });
        }
        candidates.push({
          internalFormat: gl.RGBA16F,
          format: gl.RGBA,
          type: gl.HALF_FLOAT,
          filter: gl.LINEAR,
        });
      } else if (wantFloat && !this.isWebGL2 && this.extTexFloat) {
        candidates.push({
          internalFormat: gl.RGBA,
          format: gl.RGBA,
          type: gl.FLOAT,
          filter: this.extFloatLinear ? gl.LINEAR : gl.NEAREST,
        });
      }
      candidates.push({
        internalFormat: gl.RGBA,
        format: gl.RGBA,
        type: gl.UNSIGNED_BYTE,
        filter: gl.LINEAR,
      });

      for (const spec of candidates) {
        const textures = [];
        const fbos = [];
        let ok = true;
        for (let i = 0; i < 2; i++) {
          const tex = gl.createTexture();
          gl.bindTexture(gl.TEXTURE_2D, tex);
          gl.texImage2D(gl.TEXTURE_2D, 0, spec.internalFormat, w, h, 0, spec.format, spec.type, null);
          gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, spec.filter);
          gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, spec.filter);
          gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
          gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);

          const fbo = gl.createFramebuffer();
          gl.bindFramebuffer(gl.FRAMEBUFFER, fbo);
          gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, tex, 0);
          if (gl.checkFramebufferStatus(gl.FRAMEBUFFER) !== gl.FRAMEBUFFER_COMPLETE) {
            ok = false;
            textures.push(tex);
            fbos.push(fbo);
            break;
          }
          gl.viewport(0, 0, w, h);
          gl.clearColor(0, 0, 0, 0);
          gl.clear(gl.COLOR_BUFFER_BIT);
          textures.push(tex);
          fbos.push(fbo);
        }
        gl.bindFramebuffer(gl.FRAMEBUFFER, null);
        if (ok) {
          return { width: w, height: h, textures, fbos, front: 0 };
        }
        for (const t of textures) gl.deleteTexture(t);
        for (const f of fbos) gl.deleteFramebuffer(f);
      }
      throw new Error(`Failed to allocate render target (${w}x${h})`);
    }

    draw(canvas) {
      if (!this.valid || !this.program) return;
      const gl = this.gl;
      const w = canvas.width;
      const h = canvas.height;
      if (w <= 0 || h <= 0) return;

      this._ensureTargets(w, h);

      const now = performance.now();
      const timeSec = (now - this.startTime) / 1000;
      const dt = this.lastDrawTime === null ? 0 : Math.min((now - this.lastDrawTime) / 1000, 0.25);
      this.lastDrawTime = now;

      gl.useProgram(this.program);
      gl.bindBuffer(gl.ARRAY_BUFFER, this.quadBuf);
      const posLoc = gl.getAttribLocation(this.program, 'a_pos');
      if (posLoc >= 0) {
        gl.enableVertexAttribArray(posLoc);
        gl.vertexAttribPointer(posLoc, 2, gl.FLOAT, false, 0, 0);
      }

      const tLoc = this._loc('TIME');
      if (tLoc) gl.uniform1f(tLoc, timeSec);
      const dtLoc = this._loc('TIMEDELTA');
      if (dtLoc) gl.uniform1f(dtLoc, dt);
      const fiLoc = this._loc('FRAMEINDEX');
      if (fiLoc) gl.uniform1i(fiLoc, this.frameIndex);

      for (const inp of this.inputs) {
        if (inp.TYPE === 'image') continue;
        const loc = this._loc(inp.NAME);
        if (!loc) continue;
        const val = this.values[inp.NAME];
        if (inp.TYPE === 'float') {
          gl.uniform1f(loc, Number(val) || 0);
        } else if (inp.TYPE === 'long') {
          gl.uniform1i(loc, Math.trunc(Number(val) || 0));
        } else if (inp.TYPE === 'bool' || inp.TYPE === 'event') {
          gl.uniform1i(loc, val ? 1 : 0);
        } else if (inp.TYPE === 'color' && Array.isArray(val)) {
          gl.uniform4f(loc, val[0] ?? 1, val[1] ?? 1, val[2] ?? 1, val[3] ?? 1);
        } else if (inp.TYPE === 'point2D' && Array.isArray(val)) {
          gl.uniform2f(loc, val[0] ?? 0, val[1] ?? 0);
        }
      }

      const targetNames = Object.keys(this.targets);
      const imageInputs = this.inputs.filter((inp) => inp.TYPE === 'image');

      for (let passIdx = 0; passIdx < this.passes.length; passIdx++) {
        const p = this.passes[passIdx];
        const piLoc = this._loc('PASSINDEX');
        if (piLoc) gl.uniform1i(piLoc, passIdx);

        let unit = 0;
        for (const tName of targetNames) {
          const tg = this.targets[tName];
          gl.activeTexture(gl.TEXTURE0 + unit);
          gl.bindTexture(gl.TEXTURE_2D, tg.textures[tg.front]);
          const sLoc = this._loc(tName);
          if (sLoc) gl.uniform1i(sLoc, unit);
          const szLoc = this._loc(`_isf_size_${tName}`);
          if (szLoc) gl.uniform2f(szLoc, tg.width, tg.height);
          unit++;
        }

        for (const imgInp of imageInputs) {
          gl.activeTexture(gl.TEXTURE0 + unit);
          gl.bindTexture(gl.TEXTURE_2D, this.defaultTex);
          const sLoc = this._loc(imgInp.NAME);
          if (sLoc) gl.uniform1i(sLoc, unit);
          const szLoc = this._loc(`_isf_size_${imgInp.NAME}`);
          if (szLoc) gl.uniform2f(szLoc, 1, 1);
          unit++;
        }

        const destTarget = p.TARGET ? this.targets[p.TARGET] : null;
        if (destTarget) {
          const writeIdx = 1 - destTarget.front;
          gl.bindFramebuffer(gl.FRAMEBUFFER, destTarget.fbos[writeIdx]);
          gl.viewport(0, 0, destTarget.width, destTarget.height);
          const rsLoc = this._loc('RENDERSIZE');
          if (rsLoc) gl.uniform2f(rsLoc, destTarget.width, destTarget.height);
          gl.drawArrays(gl.TRIANGLES, 0, 6);
          destTarget.front = writeIdx;
        } else {
          gl.bindFramebuffer(gl.FRAMEBUFFER, null);
          gl.viewport(0, 0, w, h);
          const rsLoc = this._loc('RENDERSIZE');
          if (rsLoc) gl.uniform2f(rsLoc, w, h);
          gl.drawArrays(gl.TRIANGLES, 0, 6);
        }
      }

      if (this.pendingEvents.size > 0) {
        for (const evName of this.pendingEvents) {
          this.values[evName] = false;
        }
        this.pendingEvents.clear();
      }

      this.frameIndex++;
    }
  }

  return { Renderer, evalIsfDim };
});
