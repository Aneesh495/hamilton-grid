// High-throughput WebGL2 GPU renderer with viewport culling, macro subpixel
// priority aggregation (zero aliasing on 1000x1000 zoom-out), and micro cell shaders.

import { ThemePalette } from "./palette.js";

const VERT_SRC = `#version 300 es
in vec2 a_pos;
out vec2 v_uv;
void main() {
  v_uv = vec2((a_pos.x + 1.0) * 0.5, (1.0 - a_pos.y) * 0.5);
  gl_Position = vec4(a_pos, 0.0, 1.0);
}`;

const FRAG_SRC = `#version 300 es
precision highp float;
precision highp usampler2D;

in vec2 v_uv;
out vec4 outColor;

uniform usampler2D u_kinds;
uniform usampler2D u_heat;
uniform vec2 u_gridSize;
uniform vec2 u_texSize;
uniform vec2 u_texOrigin;
uniform vec2 u_viewMin;
uniform vec2 u_viewMax;
uniform vec2 u_canvasSize;
uniform float u_showHeatmap;
uniform float u_time;

uniform vec3 u_bg;
uniform vec3 u_grid;
uniform vec3 u_body;
uniform vec3 u_head;
uniform vec3 u_tail;
uniform vec3 u_food;
uniform vec3 u_obstacle;
uniform vec3 u_pickup;
uniform vec3 u_hazard;

vec3 heatRamp(float t) {
  vec3 c0 = vec3(0.08, 0.12, 0.24);
  vec3 c1 = vec3(0.18, 0.45, 0.68);
  vec3 c2 = vec3(0.95, 0.55, 0.14);
  vec3 c3 = vec3(0.99, 0.92, 0.45);
  if (t < 0.35) return mix(c0, c1, t / 0.35);
  if (t < 0.72) return mix(c1, c2, (t - 0.35) / 0.37);
  return mix(c2, c3, (t - 0.72) / 0.28);
}

int sampleKind(ivec2 cell) {
  ivec2 tc = cell - ivec2(u_texOrigin);
  if (tc.x < 0 || tc.y < 0 || tc.x >= int(u_texSize.x) || tc.y >= int(u_texSize.y)) {
    return 0;
  }
  return int(texelFetch(u_kinds, tc, 0).r);
}

float sampleHeat(ivec2 cell) {
  ivec2 tc = cell - ivec2(u_texOrigin);
  if (tc.x < 0 || tc.y < 0 || tc.x >= int(u_texSize.x) || tc.y >= int(u_texSize.y)) {
    return 0.0;
  }
  return float(texelFetch(u_heat, tc, 0).r) / 255.0;
}

int priorityOf(int k) {
  if (k == 2) return 7; // Head
  if (k == 4) return 6; // Food
  if (k == 6) return 5; // Pickup
  if (k == 7) return 4; // Hazard
  if (k == 3) return 3; // Tail
  if (k == 1) return 2; // Body
  if (k == 5) return 1; // Obstacle
  return 0;
}

vec3 colorForKind(int k, vec2 local, float heatVal, float cellPx) {
  vec3 base = u_bg;
  if (u_showHeatmap > 0.5 && heatVal > 0.01) {
    base = mix(u_bg, heatRamp(heatVal), 0.72);
  }
  if (cellPx >= 7.0) {
    float edge = min(min(local.x, 1.0 - local.x), min(local.y, 1.0 - local.y));
    if (edge < 0.055) base = mix(base, u_grid, 0.55);
  }

  vec2 d = abs(local - vec2(0.5));
  if (k == 0) return base;
  if (k == 5) {
    float bevel = smoothstep(0.48, 0.36, max(d.x, d.y));
    return mix(u_grid, u_obstacle, 0.4 + 0.6 * bevel);
  }
  if (k == 1 || k == 3) {
    vec3 col = (k == 3) ? u_tail : u_body;
    if (cellPx >= 5.0) {
      float m = smoothstep(0.47, 0.34, max(d.x, d.y));
      return mix(base, col, m);
    }
    return col;
  }
  if (k == 2) {
    if (cellPx >= 5.0) {
      float m = smoothstep(0.49, 0.32, length(local - vec2(0.5)) * 1.15);
      return mix(base, u_head, m);
    }
    return u_head;
  }
  if (k == 4) {
    float pulse = 0.30 + 0.06 * sin(u_time * 5.0);
    float dist = (cellPx >= 5.0) ? (d.x + d.y) : max(d.x, d.y);
    float m = (cellPx >= 5.0) ? smoothstep(pulse + 0.14, pulse, dist) : 1.0;
    return mix(base, u_food, m);
  }
  if (k == 6) {
    float r = length(local - vec2(0.5));
    float ring = (cellPx >= 5.0) ? smoothstep(0.12, 0.04, abs(r - 0.28)) : 1.0;
    return mix(base, u_pickup, ring);
  }
  if (k == 7) {
    float crossD = min(abs(d.x - d.y), max(d.x, d.y));
    float m = (cellPx >= 5.0) ? smoothstep(0.14, 0.05, abs(d.x - d.y)) * step(max(d.x, d.y), 0.4) : 1.0;
    return mix(base, u_hazard, max(m, (cellPx < 5.0) ? 1.0 : 0.25));
  }
  return base;
}

void main() {
  vec2 worldPos = mix(u_viewMin, u_viewMax, v_uv);
  if (u_gridSize.x > 0.5 && (worldPos.x < 0.0 || worldPos.y < 0.0 || worldPos.x >= u_gridSize.x || worldPos.y >= u_gridSize.y)) {
    outColor = vec4(u_bg * 0.65, 1.0);
    return;
  }

  vec2 viewSpan = u_viewMax - u_viewMin;
  float cellPx = min(u_canvasSize.x / max(viewSpan.x, 1.0), u_canvasSize.y / max(viewSpan.y, 1.0));
  ivec2 icell = ivec2(floor(worldPos));
  vec2 local = fract(worldPos);

  if (cellPx >= 1.25) {
    int k = sampleKind(icell);
    float h = sampleHeat(icell);
    outColor = vec4(colorForKind(k, local, h, cellPx), 1.0);
    return;
  }

  // Subpixel macro aggregation: sample footprint across pixel span so 1000x1000 overview never loses thin paths!
  int span = clamp(int(ceil(1.0 / max(cellPx, 0.08))), 1, 4);
  int bestK = 0;
  int bestP = 0;
  float maxH = 0.0;
  int bodyCount = 0;
  int totalSamples = 0;
  for (int dy = 0; dy < span; dy++) {
    for (int dx = 0; dx < span; dx++) {
      ivec2 c = icell + ivec2(dx, dy);
      int k = sampleKind(c);
      int p = priorityOf(k);
      if (k == 1 || k == 3) bodyCount += 1;
      totalSamples += 1;
      if (p > bestP) {
        bestP = p;
        bestK = k;
      }
      maxH = max(maxH, sampleHeat(c));
    }
  }
  vec3 col = colorForKind(bestK, vec2(0.5), maxH, cellPx);
  if (bestK == 1 && totalSamples > 1) {
    float density = float(bodyCount) / float(totalSamples);
    col = mix(u_bg, u_body, 0.45 + 0.55 * density);
  }
  outColor = vec4(col, 1.0);
}`;

const UNIFORM_NAMES = [
  "u_kinds",
  "u_heat",
  "u_gridSize",
  "u_texSize",
  "u_texOrigin",
  "u_viewMin",
  "u_viewMax",
  "u_canvasSize",
  "u_showHeatmap",
  "u_time",
  "u_bg",
  "u_grid",
  "u_body",
  "u_head",
  "u_tail",
  "u_food",
  "u_obstacle",
  "u_pickup",
  "u_hazard",
] as const;
type UniformName = typeof UNIFORM_NAMES[number];

export class WebGL2GridRenderer {
  private readonly gl: WebGL2RenderingContext;
  private readonly program: WebGLProgram;
  private readonly vao: WebGLVertexArrayObject;
  private readonly kindTex: WebGLTexture;
  private readonly heatTex: WebGLTexture;
  private readonly uniforms: Record<UniformName, WebGLUniformLocation | null>;
  private texW = 0;
  private texH = 0;

  private constructor(
    gl: WebGL2RenderingContext,
    program: WebGLProgram,
    vao: WebGLVertexArrayObject,
    kindTex: WebGLTexture,
    heatTex: WebGLTexture,
  ) {
    this.gl = gl;
    this.program = program;
    this.vao = vao;
    this.kindTex = kindTex;
    this.heatTex = heatTex;
    // Locations remain stable for the lifetime of this linked program.
    this.uniforms = Object.fromEntries(UNIFORM_NAMES.map(name => [name, gl.getUniformLocation(program, name)])) as Record<UniformName, WebGLUniformLocation | null>;
  }

  static create(canvas: HTMLCanvasElement): WebGL2GridRenderer | null {
    const gl = canvas.getContext("webgl2", { antialias: false, alpha: false });
    if (!gl) return null;

    const vs = compileShader(gl, gl.VERTEX_SHADER, VERT_SRC);
    const fs = compileShader(gl, gl.FRAGMENT_SHADER, FRAG_SRC);
    if (!vs || !fs) return null;

    const program = gl.createProgram();
    if (!program) return null;
    gl.attachShader(program, vs);
    gl.attachShader(program, fs);
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
      return null;
    }

    const vao = gl.createVertexArray()!;
    gl.bindVertexArray(vao);
    const vbo = gl.createBuffer()!;
    gl.bindBuffer(gl.ARRAY_BUFFER, vbo);
    gl.bufferData(
      gl.ARRAY_BUFFER,
      new Float32Array([-1, -1, 1, -1, -1, 1, -1, 1, 1, -1, 1, 1]),
      gl.STATIC_DRAW,
    );
    const loc = gl.getAttribLocation(program, "a_pos");
    gl.enableVertexAttribArray(loc);
    gl.vertexAttribPointer(loc, 2, gl.FLOAT, false, 0, 0);

    const kindTex = gl.createTexture()!;
    gl.bindTexture(gl.TEXTURE_2D, kindTex);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);

    const heatTex = gl.createTexture()!;
    gl.bindTexture(gl.TEXTURE_2D, heatTex);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);

    return new WebGL2GridRenderer(gl, program, vao, kindTex, heatTex);
  }

  uploadGrid(w: number, h: number, kinds: Uint8Array, heat: Uint8Array): void {
    const gl = this.gl;
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);

    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, this.kindTex);
    if (w !== this.texW || h !== this.texH) {
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.R8UI, w, h, 0, gl.RED_INTEGER, gl.UNSIGNED_BYTE, kinds);
    } else {
      gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, w, h, gl.RED_INTEGER, gl.UNSIGNED_BYTE, kinds);
    }

    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, this.heatTex);
    if (w !== this.texW || h !== this.texH) {
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.R8UI, w, h, 0, gl.RED_INTEGER, gl.UNSIGNED_BYTE, heat);
      this.texW = w;
      this.texH = h;
    } else {
      gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, w, h, gl.RED_INTEGER, gl.UNSIGNED_BYTE, heat);
    }
  }

  render(
    canvasW: number,
    canvasH: number,
    gridW: number,
    gridH: number,
    texOriginX: number,
    texOriginY: number,
    viewMinX: number,
    viewMinY: number,
    viewMaxX: number,
    viewMaxY: number,
    showHeatmap: boolean,
    palette: ThemePalette,
    timeSec: number,
  ): void {
    const gl = this.gl;
    gl.viewport(0, 0, canvasW, canvasH);
    gl.useProgram(this.program);
    gl.bindVertexArray(this.vao);

    gl.uniform1i(this.uniforms.u_kinds, 0);
    gl.uniform1i(this.uniforms.u_heat, 1);
    gl.uniform2f(this.uniforms.u_gridSize, gridW, gridH);
    gl.uniform2f(this.uniforms.u_texSize, this.texW, this.texH);
    gl.uniform2f(this.uniforms.u_texOrigin, texOriginX, texOriginY);
    gl.uniform2f(this.uniforms.u_viewMin, viewMinX, viewMinY);
    gl.uniform2f(this.uniforms.u_viewMax, viewMaxX, viewMaxY);
    gl.uniform2f(this.uniforms.u_canvasSize, canvasW, canvasH);
    gl.uniform1f(this.uniforms.u_showHeatmap, showHeatmap ? 1.0 : 0.0);
    gl.uniform1f(this.uniforms.u_time, timeSec);

    gl.uniform3fv(this.uniforms.u_bg, palette.bgRgb);
    gl.uniform3fv(this.uniforms.u_grid, palette.gridRgb);
    gl.uniform3fv(this.uniforms.u_body, palette.bodyRgb);
    gl.uniform3fv(this.uniforms.u_head, palette.headRgb);
    gl.uniform3fv(this.uniforms.u_tail, palette.tailRgb);
    gl.uniform3fv(this.uniforms.u_food, palette.foodRgb);
    gl.uniform3fv(this.uniforms.u_obstacle, palette.obstacleRgb);
    gl.uniform3fv(this.uniforms.u_pickup, palette.pickupRgb);
    gl.uniform3fv(this.uniforms.u_hazard, palette.hazardRgb);

    gl.drawArrays(gl.TRIANGLES, 0, 6);
  }
}

function compileShader(
  gl: WebGL2RenderingContext,
  type: number,
  src: string,
): WebGLShader | null {
  const sh = gl.createShader(type);
  if (!sh) return null;
  gl.shaderSource(sh, src);
  gl.compileShader(sh);
  if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) {
    return null;
  }
  return sh;
}
