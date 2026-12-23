import {
  Color,
  DoubleSide,
  DynamicDrawUsage,
  InstancedBufferAttribute,
  InstancedBufferGeometry,
  BufferAttribute,
  Mesh,
  ShaderMaterial,
  Vector2,
} from 'three';

/** How a relation is drawn. The pattern tells the kinds apart without colour. */
export type Pattern = 'solid' | 'dots' | 'dashes' | 'double' | 'beads' | 'strokes';

const PATTERNS: Record<Pattern, number> = { solid: 0, dots: 1, dashes: 2, double: 3, beads: 4, strokes: 5 };

export interface Thread {
  from: readonly [number, number, number];
  to: readonly [number, number, number];
  /** Height of the middle above the higher end. */
  lift: number;
  /** Pixels at the start; the far end is thinner, which shows direction. */
  width: number;
  color: string;
  alpha: number;
  pattern: Pattern;
}

const SEGMENTS = 28;

/** All threads in one draw. */
export class Threads {
  readonly mesh: Mesh;
  private readonly geometry = new InstancedBufferGeometry();
  private readonly material: ShaderMaterial;
  private capacity = 0;
  private attributes: Record<string, InstancedBufferAttribute> = {};
  private readonly color = new Color();

  constructor() {
    const strip = new Float32Array((SEGMENTS + 1) * 2 * 3);
    const index: number[] = [];
    for (let at = 0; at <= SEGMENTS; at += 1) {
      strip.set([at / SEGMENTS, -1, 0, at / SEGMENTS, 1, 0], at * 6);
      if (at < SEGMENTS) index.push(at * 2, at * 2 + 1, at * 2 + 2, at * 2 + 1, at * 2 + 3, at * 2 + 2);
    }
    this.geometry.setAttribute('position', new BufferAttribute(strip, 3));
    this.geometry.setIndex(index);
    this.material = new ShaderMaterial({
      transparent: true,
      depthWrite: false,
      side: DoubleSide,
      uniforms: { view: { value: new Vector2(1, 1) }, time: { value: 0 } },
      vertexShader: VERTEX,
      fragmentShader: FRAGMENT,
    });
    this.mesh = new Mesh(this.geometry, this.material);
    this.mesh.frustumCulled = false;
    this.mesh.renderOrder = 2;
  }

  size(width: number, height: number): void {
    (this.material.uniforms.view?.value as Vector2).set(width, height);
  }

  /** Moves the beads of the `beads` pattern. */
  set time(value: number) {
    if (this.material.uniforms.time) this.material.uniforms.time.value = value;
  }

  draw(threads: readonly Thread[]): void {
    if (threads.length > this.capacity) this.grow(threads.length);
    const { a, b, tint, about } = this.attributes;
    if (a && b && tint && about) {
      threads.forEach((thread, at) => {
        a.setXYZW(at, ...thread.from, thread.lift);
        b.setXYZW(at, ...thread.to, thread.width);
        this.color.set(thread.color);
        tint.setXYZW(at, this.color.r, this.color.g, this.color.b, thread.alpha);
        about.setX(at, PATTERNS[thread.pattern]);
      });
      for (const attribute of [a, b, tint, about]) attribute.needsUpdate = true;
    }
    this.geometry.instanceCount = threads.length;
    this.mesh.visible = threads.length > 0;
  }

  dispose(): void {
    this.geometry.dispose();
    this.material.dispose();
  }

  private grow(wanted: number): void {
    this.capacity = Math.max(256, 2 ** Math.ceil(Math.log2(wanted)));
    const make = (name: string, size: number) => {
      const attribute = new InstancedBufferAttribute(new Float32Array(this.capacity * size), size);
      attribute.setUsage(DynamicDrawUsage);
      this.geometry.setAttribute(name, attribute);
      return attribute;
    };
    // Buffers of the old size have to go before new ones take their names.
    this.geometry.dispose();
    this.attributes = { a: make('a', 4), b: make('b', 4), tint: make('tint', 4), about: make('about', 1) };
  }
}

const VERTEX = /* glsl */ `
attribute vec4 a;
attribute vec4 b;
attribute vec4 tint;
attribute float about;
uniform vec2 view;
varying vec4 vTint;
varying float vAcross;
varying float vAlong;
varying float vPixels;
varying float vWidth;
flat varying float vPattern;

vec3 at(float t) {
  vec3 middle = (a.xyz + b.xyz) * 0.5;
  middle.y = max(a.y, b.y) + a.w * 2.0;
  return mix(mix(a.xyz, middle, t), mix(middle, b.xyz, t), t);
}

void main() {
  float t = position.x;
  vec4 here = projectionMatrix * viewMatrix * vec4(at(t), 1.0);
  vec4 next = projectionMatrix * viewMatrix * vec4(at(min(t + 0.02, 1.0)), 1.0);
  vec4 last = projectionMatrix * viewMatrix * vec4(at(max(t - 0.02, 0.0)), 1.0);
  vec2 way = (next.xy / next.w - last.xy / last.w) * view;
  vec2 side = normalize(vec2(-way.y, way.x) + vec2(1e-6));
  float width = b.w * mix(1.15, 0.6, t);
  // Half of what is drawn, with room for soft edges, beads and the second rail.
  float reach = width * (about > 2.5 ? 1.3 : 0.5) + 1.5;
  here.xy += side * position.y * reach * 2.0 / view * here.w;
  gl_Position = here;
  vec4 start = projectionMatrix * viewMatrix * vec4(a.xyz, 1.0);
  vec4 end = projectionMatrix * viewMatrix * vec4(b.xyz, 1.0);
  vPixels = length((end.xy / end.w - start.xy / start.w) * view) * 0.5;
  vTint = tint;
  vAcross = position.y * reach;
  vAlong = t;
  vWidth = width;
  vPattern = about;
}
`;

const FRAGMENT = /* glsl */ `
uniform float time;
varying vec4 vTint;
varying float vAcross;
varying float vAlong;
varying float vPixels;
varying float vWidth;
flat varying float vPattern;

void main() {
  float off = abs(vAcross);
  float along = vAlong * vPixels;
  float alpha = 1.0 - smoothstep(vWidth * 0.5 - 0.5, vWidth * 0.5 + 0.7, off);
  if (vPattern > 0.5 && vPattern < 1.5) {
    float gap = max(5.0, vWidth * 2.6);
    float d = length(vec2(mod(along, gap) - gap * 0.5, vAcross));
    alpha = 1.0 - smoothstep(vWidth * 0.5, vWidth * 0.5 + 1.0, d);
  } else if (vPattern > 1.5 && vPattern < 2.5) {
    alpha *= smoothstep(0.0, 1.5, mod(along, 13.0)) * (1.0 - smoothstep(8.0, 9.5, mod(along, 13.0)));
  } else if (vPattern > 2.5 && vPattern < 3.5) {
    float rail = abs(off - vWidth * 0.8);
    alpha = 1.0 - smoothstep(vWidth * 0.22, vWidth * 0.22 + 0.9, rail);
  } else if (vPattern > 4.5) {
    // A stroke, then a dot, like something being written down.
    float gap = max(18.0, vWidth * 7.0);
    float at = mod(along, gap);
    float stroke = max(abs(at - gap * 0.32) - gap * 0.24, 0.0);
    float d = min(length(vec2(stroke, vAcross)), length(vec2(at - gap * 0.82, vAcross)));
    alpha = 1.0 - smoothstep(vWidth * 0.5, vWidth * 0.5 + 1.0, d);
  } else if (vPattern > 3.5) {
    float d = length(vec2(mod(along - time * 60.0, 26.0) - 13.0, vAcross));
    float bead = 1.0 - smoothstep(vWidth * 0.75, vWidth * 0.75 + 1.0, d);
    alpha = max(alpha * 0.45, bead);
  }
  alpha *= vTint.a;
  if (alpha < 0.004) discard;
  gl_FragColor = vec4(vTint.rgb, alpha);
  #include <colorspace_fragment>
}
`;
