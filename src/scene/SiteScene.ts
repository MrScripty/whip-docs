import {
  AmbientLight,
  Color,
  DirectionalLight,
  DoubleSide,
  HemisphereLight,
  InstancedMesh,
  type Material,
  Matrix4,
  Mesh,
  MeshBasicMaterial,
  MeshLambertMaterial,
  PCFShadowMap,
  PerspectiveCamera,
  PlaneGeometry,
  Scene,
  ShadowMaterial,
  Vector3,
  WebGLRenderer,
  DynamicDrawUsage,
} from 'three';

import type { Node, Project } from '../project/Project.ts';
import type { EdgeKind } from '../wire/EdgeKind.ts';
import type { Kind } from '../wire/Kind.ts';
import type { Patch } from '../wire/Patch.ts';
import type { Step } from '../wire/Step.ts';
import type { StepKind } from '../wire/StepKind.ts';
import type { Trace } from '../wire/Trace.ts';
import { FIELD, between, eye, frame, meet, orbit, pan, ray, zoom, type Look, type Margins, type Place } from './camera.ts';
import { Labels, type Label } from './labels.ts';
import { Layout, arrange, type Pull, type Spot } from './layout.ts';
import { DARK, LIGHT, material, type Palette } from './palette.ts';
import { SHAPES, geometry, shapeOf, type Shape } from './shapes.ts';
import { Threads, type Pattern, type Thread } from './threads.ts';
import { Web, type Bundle, type Side } from './web.ts';

export interface SceneCallbacks {
  /** Something was chosen, or nothing by choosing the ground. */
  pick(id: number | null, more: boolean): void;
  /** One value inside the opened function was chosen. */
  pickValue(step: Step): void;
  hover(id: number | null): void;
  /** A note was chosen. */
  pickNote(id: string): void;
  /** A function is large enough to look into. */
  wantInside(id: number): void;
  /** A file that was left unread is near enough to show what is in it. */
  wantFile(id: number): void;
  /** Which edges of the view have work beyond them. */
  beyond(sides: Beyond): void;
}

/** Words that belong to some parts. */
export interface Pinned {
  id: string;
  text: string;
  on: readonly number[];
  /** Parts that were changed because of them. */
  changed: readonly number[];
}

/** An agent, and the part it works on. */
export interface Worker {
  id: string;
  on: number;
  changing: boolean;
}

export interface Beyond { left: number; right: number; top: number; bottom: number }

/** Where something was drawn, so that threads, names and the pointer can find it. */
/** Where a thread can end. */
interface End {
  id: number;
  x: number;
  /** Height of its top. */
  y: number;
  z: number;
  r: number;
  open: boolean;
  focus: number;
  depth: number;
}

type Span = Pick<Thread, 'from' | 'to' | 'lift'>;

/** Where threads to something out of view leave it, in pixels. */
interface Leaving {
  x: number;
  y: number;
  side: Side;
  ids: Set<number>;
  kinds: Set<EdgeKind>;
}

interface Drawn extends End {
  shape: Shape;
  base: number;
}

interface Inside {
  trace: Trace;
  spots: Map<number, Spot>;
  r: number;
  pulls: Pull[];
}

/** Places that hold so much that one kind of relation says little about them. */
const BROAD: ReadonlySet<Kind> = new Set<Kind>(['directory', 'file', 'module']);

/** More names than this beside a part that is pointed at would only be noise. */
const MOST_NAMED = 12;
/** Pixels between threads that join the same two parts. */
const LANE = 7;
const PATTERN: Record<EdgeKind, Pattern> = {
  call: 'solid',
  read: 'dots',
  write: 'strokes',
  type: 'dashes',
  import: 'dashes',
  inherit: 'double',
};

const STEP_SHAPE: Record<StepKind, Shape> = {
  parameter: 'cone',
  local: 'peg',
  call: 'dome',
  return: 'hex',
  memory: 'ring',
  value: 'peg',
};

/** How long something that is gone takes to leave, in milliseconds. */
const LEAVE = 650;
/** How long a touched part stays warm, in milliseconds. */
const WARM = 90_000;
const RESTING_THREADS = 260;
const SELECTED_THREADS = 420;
/** Shortest time between two groupings of the relations, in milliseconds. */
const REGROUP = 90;

/** The drawn model. Knows parts, relations and emphasis, and nothing about why. */
export class SiteScene {
  private readonly renderer: WebGLRenderer;
  private readonly scene = new Scene();
  private readonly camera = new PerspectiveCamera((FIELD * 180) / Math.PI, 1, 0.1, 10_000);
  private readonly sun = new DirectionalLight('#fffaf4', 1.95);
  private readonly sky = new HemisphereLight('#f4f9ff', '#b9c4cc', 1.05);
  private readonly fill = new AmbientLight('#ffffff', 0.3);
  private readonly floor: Mesh<PlaneGeometry, ShadowMaterial>;
  private readonly meshes = new Map<Shape, Pile>();
  private readonly threads = new Threads();
  private readonly labels: Labels;
  private readonly canvas: HTMLCanvasElement;
  private readonly callbacks: SceneCallbacks;
  private readonly stop: (() => void)[] = [];

  private project: Project | null = null;
  private layout = new Layout();
  /** Parts not yet where they belong; `null` when that has to be found out. */
  private underway: readonly number[] | null = null;
  /** Places on the ground, moving towards where the layout wants them. */
  private readonly places = new Map<number, Spot>();
  private settling = 0;
  /** What the view stays with while the ground around it is rearranged. */
  private held: number | null = null;
  private palette: Palette = LIGHT;
  private look: Look = { x: 0, y: 0, z: 0, distance: 100, pitch: 1.02, turn: 0 };
  private flight: { from: Look; to: Look; start: number; time: number } | null = null;
  private width = 1;
  private height = 1;
  private ratio = 1;
  private inset = 0;
  private readonly foot = 96;
  private frameWanted = 0;
  private lastFrame = 0;
  private still = false;

  private selected: number | null = null;
  private also: readonly number[] = [];
  private pinned = new Map<number, Pinned[]>();
  private notes: { id: string; x: number; y: number; r: number }[] = [];
  private reading: Pinned | null = null;
  private workers: readonly Worker[] = [];
  /** Where the bobs hang; they move from place to place. */
  private readonly bobs = new Map<string, Vector3>();
  /** Places at the present, kept while another moment is shown. */
  private home: Layout | null = null;
  private hovered: number | null = null;
  /** 0 for the background, 1 for what matters now. Eases towards its target. */
  private readonly focus = new Map<number, number>();
  private focusTarget: Map<number, number> | null = null;
  private readonly openness = new Map<number, number>();
  private readonly warm = new Map<number, number>();
  private leaving: (Drawn & { at: number })[] = [];
  private readonly changedInside = new Set<number>();
  private readonly insides = new Map<number, Inside>();
  private readonly asked = new Set<number>();
  private trace: Trace | null = null;
  private traceStart = 0;

  private web: Web | null = null;
  private grouped: { state: string; at: number; selected: number | null; bundles: Bundle[] } = { state: '', at: 0, selected: null, bundles: [] };
  private drawn = new Map<number, Drawn>();
  private drawnSum = 0;
  private values: { step: Step; x: number; y: number; z: number; r: number; within: number }[] = [];
  private names: Label[] = [];
  private readonly matrix = new Matrix4();
  private readonly turned = new Matrix4();
  private readonly color = new Color();
  private readonly mixed = new Color();
  private readonly point = new Vector3();

  constructor(canvas: HTMLCanvasElement, names: HTMLCanvasElement, callbacks: SceneCallbacks) {
    this.canvas = canvas;
    this.callbacks = callbacks;
    this.renderer = new WebGLRenderer({ canvas, antialias: true, powerPreference: 'high-performance' });
    this.renderer.shadowMap.enabled = true;
    this.renderer.shadowMap.type = PCFShadowMap;
    this.labels = new Labels(names);
    this.sun.castShadow = true;
    this.sun.shadow.mapSize.set(2048, 2048);
    this.sun.shadow.radius = 5;
    this.floor = new Mesh(new PlaneGeometry(1, 1).rotateX(-Math.PI / 2), new ShadowMaterial({ color: '#0d2230' }));
    this.floor.receiveShadow = true;
    for (const shape of SHAPES) {
      const pile = new Pile(shape);
      this.meshes.set(shape, pile);
      this.scene.add(pile.mesh);
    }
    this.scene.add(this.sun, this.sun.target, this.sky, this.fill, this.floor, this.threads.mesh);
    this.listen();
    this.setTheme(false);
    document.fonts.addEventListener('loadingdone', this.fontsCame);
  }

  // What to show ----------------------------------------------------------------

  open(project: Project): void {
    this.project = project;
    this.layout = new Layout();
    this.layout.update(project);
    this.underway = null;
    this.forgetRelations();
    for (const map of [this.places, this.openness, this.focus, this.warm, this.insides]) map.clear();
    this.asked.clear();
    this.selected = null;
    this.also = [];
    this.home = null;
    this.pinned = new Map();
    this.reading = null;
    this.hovered = null;
    this.trace = null;
    this.focusTarget = null;
    this.takePlaces(1);
    this.noteChanges();
    this.look = this.wholeLook();
    this.redraw();
  }

  /** The project was edited; `patch` has already been applied to it. */
  update(patch: Patch): void {
    if (!this.project) return;
    this.layout.update(this.project, patch);
    this.underway = null;
    if (!this.web?.outlasts(patch)) this.forgetRelations();
    this.leave(patch.gone);
    const now = performance.now();
    for (const id of patch.touched) this.warm.set(id, now);
    // What is inside a changed function may be different now.
    const files = new Set(patch.touched.map((id) => this.project?.nodes.get(id)?.key.split('#')[0]));
    for (const id of [...this.insides.keys()]) {
      if (files.has(this.project.nodes.get(id)?.key.split('#')[0])) {
        this.insides.delete(id);
        this.asked.delete(id);
      }
    }
    if (this.selected !== null && !this.project.nodes.has(this.selected)) this.select(null);
    this.held = this.selected ?? this.under(0, 0)?.id ?? null;
    this.settling = this.still ? 1 : 0;
    if (this.still) this.rearrange(1);
    this.noteChanges();
    this.aim();
    this.redraw();
  }

  /** Shows another moment. Everything keeps the place it has at the present. */
  travel(patch: Patch, home: boolean): void {
    if (!this.project) return;
    this.home ??= this.layout.copy();
    this.layout = this.home.copy();
    if (home) this.home = null;
    this.layout.update(this.project);
    this.underway = null;
    this.forgetRelations();
    this.leave(patch.gone);
    this.insides.clear();
    this.asked.clear();
    this.held = null;
    this.settling = 0;
    if (this.still) this.takePlaces(1);
    this.noteChanges();
    this.aim();
    this.redraw();
  }

  /** Pins words to the parts they are about. */
  pin(words: readonly Pinned[], reading: string | null): void {
    this.pinned = new Map();
    for (const word of words) for (const id of word.on) this.pinned.set(id, [...(this.pinned.get(id) ?? []), word]);
    this.reading = words.find(({ id }) => id === reading) ?? null;
    this.aim();
    this.redraw();
  }

  /** Hangs a plumb bob over what each agent works on, and goes along when asked. */
  showWorkers(workers: readonly Worker[], follow: boolean): void {
    const before = new Map(this.workers.map((worker) => [worker.id, worker]));
    this.workers = workers;
    for (const id of this.bobs.keys()) if (!workers.some((worker) => worker.id === id)) this.bobs.delete(id);
    const moved = workers.find((worker) => worker.changing && before.get(worker.id)?.on !== worker.on);
    if (follow && moved) this.flyTo(moved.on);
    this.redraw();
  }

  private hang(project: Project, share: number): boolean {
    let moving = false;
    for (const { id, on, changing } of this.workers) {
      const place = this.holder(project, on);
      if (!place) continue;
      const size = 17 / this.scaleAt(place.x, place.y, place.z);
      const want = new Vector3(place.x, place.y + size * (changing ? 0.15 : 1.1), place.z);
      const at = this.bobs.get(id) ?? want.clone().setY(want.y + size * 4);
      at.lerp(want, share);
      this.bobs.set(id, at);
      if (at.distanceTo(want) > size * 0.02) moving = true;
      else at.copy(want);
      const color = changing ? this.palette.red : this.palette.ink;
      this.turned.makeRotationX(Math.PI).scale(this.point.set(size * 0.62, size * 1.5, size * 0.62));
      this.turned.setPosition(at.x, at.y + size * 1.5, at.z);
      this.meshes.get('cone')?.add(this.turned, this.color.set(color));
      this.put('peg', at.x, at.y + size * 1.5, at.z, size * 0.07, size * 5, color);
    }
    return moving;
  }

  choose(also: readonly number[]): void {
    this.also = also;
    this.aim();
    this.redraw();
  }

  /** What is gone sinks into the ground in red, so that one sees it go. */
  private leave(gone: readonly number[]): void {
    const at = performance.now();
    for (const id of gone) {
      const drawn = this.drawn.get(id);
      if (drawn && !this.still) this.leaving.push({ ...drawn, at });
      for (const map of [this.places, this.focus, this.openness, this.warm]) map.delete(id);
    }
  }

  private sink(now: number): boolean {
    this.leaving = this.leaving.filter(({ at }) => now - at < LEAVE);
    for (const { shape, x, y, base, z, r, at } of this.leaving) {
      const left = 1 - (now - at) / LEAVE;
      this.put(shape, x, base, z, r * (0.6 + 0.4 * left), Math.max(0.02, (y - base) * left), this.palette.red);
    }
    return this.leaving.length > 0;
  }

  private readonly fontsCame = (): void => {
    this.labels.forget();
    this.redraw();
  };

  private forgetRelations(): void {
    this.web = null;
    this.pointed = { id: null, sum: 0, at: 0, bundles: [], ends: new Set() };
    this.grouped = { ...this.grouped, state: '', at: 0 };
  }

  select(id: number | null, options: { fly?: boolean } = {}): void {
    this.selected = id;
    this.aim();
    if (id !== null && options.fly !== false) this.flyTo(id);
    this.redraw();
  }

  /** Follows a value: its stops stand out and are joined in order. */
  showTrace(trace: Trace | null): void {
    this.trace = trace;
    this.traceStart = performance.now();
    this.aim();
    if (trace && trace.steps.length > 1) this.flyToTrace(trace);
    this.redraw();
  }

  showInside(id: number, trace: Trace): void {
    const pulls: Pull[] = trace.links.map(([from, to]) => [from, to, 1]);
    const items = trace.steps.map((step, at) => ({ id: at, r: step.kind === 'local' ? 0.75 : 1 }));
    const { spots, r } = arrange(items, pulls);
    this.insides.set(id, { trace, spots, r, pulls });
    this.redraw();
  }

  setTheme(dark: boolean): void {
    this.palette = dark ? DARK : LIGHT;
    this.scene.background = new Color(this.palette.ground);
    this.floor.material.opacity = this.palette.shadow;
    this.sky.groundColor.set(dark ? '#38464f' : '#b9c4cc');
    this.sky.intensity = dark ? 1.1 : 1.05;
    this.sun.shadow.intensity = this.palette.shadow * 1.6;
    this.redraw();
  }

  /** Jumps instead of moving, for people who asked their system for less motion. */
  setStill(still: boolean): void {
    this.still = still;
  }

  /** Share of the width covered by a panel at the right. */
  setInset(inset: number): void {
    this.inset = inset;
  }

  resize(width: number, height: number, ratio: number): void {
    const first = this.width === 1;
    this.width = Math.max(1, width);
    this.height = Math.max(1, height);
    this.ratio = Math.min(ratio, 2);
    this.renderer.setPixelRatio(this.ratio);
    this.renderer.setSize(this.width, this.height, false);
    this.threads.size(this.width, this.height);
    if (first && this.project) this.look = this.wholeLook();
    this.redraw();
  }

  flyTo(id: number): void {
    const place = this.absolute(id);
    if (!place) return;
    // Aimed at where it stands now; while it still moves, the view moves with it.
    Object.assign(place, this.standing(id));
    this.held = id;
    this.fly(frame(this.look, [{ ...place, r: Math.max(place.r * 1.6, 3.2) }], this.width / this.height, this.margins()));
  }

  whole(): void {
    this.held = null;
    this.fly(this.wholeLook());
  }

  private wholeLook(): Look {
    const look = { ...this.look, turn: 0, pitch: 1.02 };
    const project = this.project;
    const places = project?.children(project.top.id).flatMap((id) => this.absolute(id) ?? []) ?? [];
    return frame(look, places, this.width / this.height, this.margins());
  }

  private margins(): Margins {
    return { left: 0.03, right: this.inset + 0.03, top: 64 / this.height, bottom: this.foot / this.height };
  }

  nudge(x: number, z: number, factor: number): void {
    const step = this.look.distance * 0.12;
    const turned = { x: x * Math.cos(this.look.turn) + z * Math.sin(this.look.turn), z: z * Math.cos(this.look.turn) - x * Math.sin(this.look.turn) };
    const near = Math.min(this.look.distance, this.closest(0, 0));
    const distance = Math.max(near, this.clampDistance(this.look.distance * factor));
    this.fly({ ...this.look, x: this.look.x + turned.x * step, z: this.look.z + turned.z * step, distance }, 180);
  }

  /** The nearest sibling of the selection in a direction, as seen on the ground. */
  neighbour(right: number, down: number): number | null {
    const project = this.project;
    if (!project) return null;
    const own = this.selected === null ? undefined : project.nodes.get(this.selected);
    if (!own || own.parent === null) return this.firstInside();
    const at = this.layout.spots.get(own.id);
    if (!at) return null;
    const [c, s] = [Math.cos(this.look.turn), Math.sin(this.look.turn)];
    let best: { id: number; cost: number } | null = null;
    for (const id of project.children(own.parent)) {
      const spot = this.layout.spots.get(id);
      if (!spot || id === own.id) continue;
      const [dx, dz] = [spot.x - at.x, spot.z - at.z];
      const [x, y] = [dx * c - dz * s, dx * s + dz * c];
      const ahead = x * right + y * down;
      const aside = Math.abs(x * down) + Math.abs(y * right);
      if (ahead <= 0 || aside > ahead * 2.5) continue;
      const cost = ahead + aside * 1.6;
      if (!best || cost < best.cost) best = { id, cost };
    }
    return best?.id ?? null;
  }

  /** The largest part inside the selection, or inside the project. */
  firstInside(): number | null {
    const project = this.project;
    if (!project) return null;
    const size = (id: number) => this.layout.spots.get(id)?.r ?? 0;
    return [...project.children(this.selected ?? project.top.id)].sort((a, b) => size(b) - size(a))[0] ?? null;
  }

  dispose(): void {
    document.fonts.removeEventListener('loadingdone', this.fontsCame);
    cancelAnimationFrame(this.frameWanted);
    for (const stop of this.stop) stop();
    for (const pile of this.meshes.values()) pile.dispose();
    this.threads.dispose();
    this.floor.geometry.dispose();
    this.floor.material.dispose();
    this.renderer.dispose();
  }

  /** For measurements. */
  get counts(): { parts: number; threads: number; calls: number; frame: number } {
    return { parts: this.drawn.size, threads: this.threadCount, calls: this.renderer.info.render.calls, frame: this.lastCost };
  }

  // Moving ----------------------------------------------------------------------

  private fly(to: Look, time = 620): void {
    // The short way round.
    const turn = this.look.turn + ((to.turn - this.look.turn + Math.PI * 3) % (Math.PI * 2)) - Math.PI;
    const target = { ...to, turn, distance: this.clampDistance(to.distance) };
    if (this.still) {
      this.look = target;
      this.flight = null;
    } else {
      this.flight = { from: this.look, to: target, start: performance.now(), time };
    }
    this.redraw();
  }

  private flyToTrace(trace: Trace): void {
    const project = this.project;
    if (!project) return;
    const places = trace.steps
      .map((step) => project.find(step.target ?? step.within) ?? project.find(step.within))
      .flatMap((node) => (node ? [this.absolute(node.id)] : []))
      .filter((place) => place !== null);
    if (places.length === 0) return;
    this.fly(frame(this.look, places, this.width / this.height, this.margins()));
  }

  private clampDistance(distance: number): number {
    return Math.min(this.limits.far, Math.max(this.limits.near, distance));
  }

  private get limits(): { near: number; far: number } {
    const top = this.project ? this.layout.spots.get(this.project.top.id) : undefined;
    return { near: 3, far: (top?.r ?? 10) * 7 };
  }

  /** Where a part is to stand, on terraces as high as they are when it is in view. */
  private absolute(id: number): Place | null {
    const own = this.layout.spots.get(id);
    if (!own || !this.project) return null;
    let [x, y, z] = [0, 0, 0];
    for (const node of this.project.path(id)) {
      if (node.parent === null) continue;
      const spot = this.layout.spots.get(node.id);
      if (!spot) continue;
      x += spot.x;
      z += spot.z;
      if (node.id !== id) y += this.heightOf(node, spot.r, 1);
    }
    return { x, y, z, r: own.r };
  }

  /** Moves everything towards its place, and the view with the part that it is held by. */
  private rearrange(share: number): boolean {
    const before = this.standing(this.held);
    const moving = this.takePlaces(share);
    const after = this.standing(this.held);
    if (!before || !after) return moving;
    const [dx, dz] = [after.x - before.x, after.z - before.z];
    const along = (look: Look): Look => ({ ...look, x: look.x + dx, z: look.z + dz });
    this.look = along(this.look);
    if (this.flight) this.flight = { ...this.flight, from: along(this.flight.from), to: along(this.flight.to) };
    return moving;
  }

  /** Where a part stands at this moment. */
  private standing(id: number | null): { x: number; z: number } | null {
    if (id === null || !this.project?.nodes.has(id)) return null;
    const at = { x: 0, z: 0 };
    for (const node of this.project.path(id)) {
      if (node.parent === null) continue;
      const place = this.places.get(node.id);
      at.x += place?.x ?? 0;
      at.z += place?.z ?? 0;
    }
    return at;
  }

  /** Brings everything nearer to where it belongs. Returns whether there is way to go. */
  private takePlaces(share: number): boolean {
    const under: number[] = [];
    for (const id of this.underway ?? this.layout.spots.keys()) {
      const want = this.layout.spots.get(id);
      if (!want) continue;
      const place = this.places.get(id);
      if (!place) {
        this.places.set(id, { ...want, r: share === 1 ? want.r : want.r * 0.2 });
        under.push(id);
        continue;
      }
      const [dx, dz, dr] = [want.x - place.x, want.z - place.z, want.r - place.r];
      if (Math.abs(dx) + Math.abs(dz) + Math.abs(dr) < 0.002) {
        Object.assign(place, want);
        continue;
      }
      place.x += dx * share;
      place.z += dz * share;
      place.r += dr * share;
      under.push(id);
    }
    this.underway = under;
    return under.length > 0;
  }

  // Emphasis --------------------------------------------------------------------

  /** Decides what stands out: the selection, its path and what it is connected to. */
  private aim(): void {
    const project = this.project;
    if (!project || (this.selected === null && !this.trace)) {
      this.focusTarget = null;
      return;
    }
    const target = new Map<number, number>();
    const raise = (id: number, value: number) => {
      if ((target.get(id) ?? 0) < value) target.set(id, value);
    };
    if (this.trace) {
      for (const step of this.trace.steps) {
        for (const key of [step.within, step.target]) {
          const node = key ? project.find(key) : undefined;
          if (node) for (const around of project.path(node.id)) raise(around.id, around.id === node.id ? 1 : 0.55);
        }
      }
    } else if (this.selected !== null) {
      for (const id of [...this.also, ...(this.reading?.changed ?? [])]) {
        for (const around of project.path(id)) raise(around.id, 0.72);
        for (const inner of project.within(id)) raise(inner, 1);
      }
      for (const around of project.path(this.selected)) raise(around.id, 0.72);
      for (const inner of project.within(this.selected)) {
        raise(inner, 1);
        for (const edge of project.edgesOf(inner)) {
          const other = edge.from === inner ? edge.to : edge.from;
          if (project.contains(this.selected, other)) continue;
          raise(other, 0.85);
          for (const around of project.path(other)) raise(around.id, 0.4);
        }
      }
    }
    this.focusTarget = target;
  }

  private noteChanges(): void {
    this.changedInside.clear();
    if (!this.project) return;
    for (const node of this.project.nodes.values()) {
      if (!node.change) continue;
      for (const around of this.project.path(node.id)) if (around.id !== node.id) this.changedInside.add(around.id);
    }
  }

  // Drawing ---------------------------------------------------------------------

  redraw(): void {
    if (this.frameWanted) return;
    this.frameWanted = requestAnimationFrame((now) => {
      this.frameWanted = 0;
      this.frame(now);
    });
  }

  private lastCost = 0;
  private threadCount = 0;

  private frame(now: number): void {
    const project = this.project;
    const passed = this.lastFrame && now - this.lastFrame < 200 ? now - this.lastFrame : 16;
    this.lastFrame = now;
    const started = performance.now();
    let moving = false;
    if (this.flight) {
      const t = Math.min(1, (now - this.flight.start) / this.flight.time);
      const eased = t < 0.5 ? 4 * t ** 3 : 1 - (-2 * t + 2) ** 3 / 2;
      this.look = between(this.flight.from, this.flight.to, Math.max(0, eased));
      if (t >= 1) this.flight = null;
      moving = true;
    }
    const share = this.still ? 1 : 1 - Math.exp(-passed / 130);
    if (this.settling < 1) {
      if (this.rearrange(share)) moving = true;
      else this.settling = 1;
    }
    this.setCamera();
    for (const pile of this.meshes.values()) pile.clear();
    if (project && this.pointAt(project, now)) moving = true;
    this.drawn = new Map();
    this.drawnSum = 0;
    this.values = [];
    this.names = [];
    this.notes = [];
    if (project) {
      for (const id of project.children(project.top.id)) moving = this.stand(project, id, 0, 0, 0, 1, 1, share, this.palette.ground) || moving;
      moving = this.sink(now) || moving;
      moving = this.hang(project, share) || moving;
      moving = this.regroup(project, now) || moving;
      const threads = this.weave(project);
      this.threadCount = threads.length;
      this.threads.draw(threads);
      this.lookBeyond(now);
    } else {
      this.threads.draw([]);
    }
    for (const pile of this.meshes.values()) pile.commit();
    if (this.trace && !this.still && now - this.traceStart < 6000) {
      this.threads.time = (now - this.traceStart) / 1000;
      moving = true;
    }
    this.renderer.render(this.scene, this.camera);
    this.labels.draw(this.names, this.width, this.height, this.ratio);
    this.lastCost = performance.now() - started;
    if (moving) this.redraw();
    else this.coolLater(now);
  }

  private cooling = 0;

  /** Warm parts cool in slow steps; nothing else asks for frames at rest. */
  private coolLater(now: number): void {
    for (const [id, at] of this.warm) if (now - at > WARM) this.warm.delete(id);
    if (this.warm.size === 0 || this.cooling) return;
    this.cooling = window.setTimeout(() => {
      this.cooling = 0;
      this.redraw();
    }, 1500);
  }

  private setCamera(): void {
    const at = eye(this.look);
    this.camera.aspect = this.width / this.height;
    this.camera.near = Math.max(0.05, this.look.distance * 0.02);
    this.camera.far = this.look.distance * 6 + 200;
    this.camera.position.set(at.x, at.y, at.z);
    this.camera.lookAt(this.look.x, this.look.y, this.look.z);
    this.camera.updateProjectionMatrix();
    this.camera.updateMatrixWorld();
    // Shadows cover just what is in view, so they stay crisp at every distance.
    const reach = this.look.distance * 0.75 * Math.max(1, this.camera.aspect * 0.7);
    this.sun.target.position.set(this.look.x, this.look.y, this.look.z);
    this.sun.position.set(this.look.x - reach * 0.75, this.look.y + reach * 1.9, this.look.z - reach * 0.55);
    this.sun.target.updateMatrixWorld();
    const box = this.sun.shadow.camera;
    box.left = box.bottom = -reach;
    box.right = box.top = reach;
    box.near = reach * 0.1;
    box.far = reach * 4.5;
    box.updateProjectionMatrix();
    this.sun.shadow.normalBias = reach * 0.0012;
    this.sun.shadow.bias = -0.0004;
    const wide = this.look.distance * 14;
    this.floor.scale.set(wide, 1, wide);
    this.floor.position.set(this.look.x, 0, this.look.z);
  }

  private project2(x: number, y: number, z: number): { x: number; y: number; behind: boolean } {
    this.point.set(x, y, z).project(this.camera);
    return { x: ((this.point.x + 1) / 2) * this.width, y: ((1 - this.point.y) / 2) * this.height, behind: this.point.z > 1 };
  }

  /** Pixels that one unit covers at a place. */
  private scaleAt(x: number, y: number, z: number): number {
    const at = eye(this.look);
    const distance = Math.hypot(at.x - x, at.y - y, at.z - z);
    return this.height / (2 * Math.tan(FIELD / 2) * Math.max(distance, 0.01));
  }

  private focusOf(id: number, share: number): { value: number; moving: boolean } {
    const want = this.focusTarget ? (this.focusTarget.get(id) ?? 0) : 1;
    const now = this.focus.get(id) ?? 1;
    const next = Math.abs(want - now) < 0.004 ? want : now + (want - now) * share;
    this.focus.set(id, next);
    return { value: next, moving: next !== want };
  }

  /** Stands one part on `base` and, when there is room to see them, its own parts on it. */
  private stand(project: Project, id: number, cx: number, cz: number, base: number, depth: number, rise: number, share: number, under: string): boolean {
    const node = project.nodes.get(id);
    const place = this.places.get(id);
    if (!node || !place) return false;
    const x = cx + place.x;
    const z = cz + place.z;
    const r = place.r;
    const perUnit = this.scaleAt(x, base, z);
    const pixels = r * perUnit;
    if (pixels < 1.1 || !this.inView(x, base, z, r)) return false;
    const focus = this.focusOf(id, share);
    let moving = focus.moving;
    const children = project.children(id);
    const callable = node.kind === 'function' || node.kind === 'method';
    const want = this.wantsOpen(project, node, children.length, pixels);
    const before = this.openness.get(id) ?? want;
    const open = Math.abs(want - before) < 0.01 ? want : before + (want - before) * share;
    this.openness.set(id, open);
    moving ||= open !== want;

    // What is in the background lies flatter, but terraces keep their level.
    const height = this.heightOf(node, r, open) * rise * (children.length > 0 ? 1 : 0.32 + 0.68 * focus.value);
    const top = base + height;
    const body = this.bodyColor(node, depth, focus.value, open, under);
    const shape = open > 0.5 && callable ? 'plate' : shapeOf(node.kind);
    this.put(shape, x, base, z, r, height, body);
    this.rim(node, shape, x, base, z, r, height, perUnit, focus.value);
    this.drawnSum = (this.drawnSum * 31 + id) | 0;
    this.drawn.set(id, { id, shape, x, y: top, base, z, r, open: open > 0.45, focus: focus.value, depth });
    if (this.pinned.has(id)) this.stick(id, x, top, z, r, perUnit, focus.value);
    this.nameIt(node, x, top, z, r, pixels, open, focus.value, children.length, open > 0.45 || shape === 'plate' ? body : under);

    if (open > 0.03) {
      for (const child of children) moving = this.stand(project, child, x, z, top, depth + 1, rise * open, share, body) || moving;
      if (callable) this.fillIn(node, x, z, top, r, open * rise, focus.value);
    }
    return moving;
  }

  private wantsOpen(project: Project, node: Node, children: number, pixels: number): number {
    const callable = node.kind === 'function' || node.kind === 'method';
    if (node.unread === 'later' && pixels > 22 && !this.asked.has(node.id)) {
      this.asked.add(node.id);
      this.callbacks.wantFile(node.id);
    }
    if (children === 0 && !callable) return 0;
    const chosen = this.selected !== null && project.contains(node.id, this.selected);
    const ramp = (low: number, high: number) => Math.min(1, Math.max(0, (pixels - low) / (high - low)));
    if (callable) {
      const room = ramp(chosen ? 60 : 130, chosen ? 95 : 190);
      if (room > 0 && !this.asked.has(node.id)) {
        this.asked.add(node.id);
        this.callbacks.wantInside(node.id);
      }
      return this.insides.has(node.id) || children > 0 ? room : 0;
    }
    if (node.kind === 'directory') return ramp(9, 20);
    if (chosen) return ramp(16, 30);
    return node.kind === 'file' ? ramp(11, 22) : ramp(20, 36);
  }

  private heightOf(node: Node, r: number, open: number): number {
    switch (node.kind) {
      case 'directory':
        return 0.35 + r * 0.045;
      case 'file':
        return (0.35 + r * 0.16) * (1 - open * 0.55);
      case 'function':
      case 'method':
        return (0.3 + r * 0.55) * (1 - open * 0.72);
      case 'data':
        return 0.42;
      default:
        return (0.3 + r * 0.2) * (1 - open * 0.45);
    }
  }

  private bodyColor(node: Node, depth: number, focus: number, open: number, under: string): string {
    const palette = this.palette;
    this.color.set(material(palette, node.kind, depth));
    const callable = node.kind === 'function' || node.kind === 'method';
    // An opened function shows a lighter floor, so what is inside stands off it.
    if (callable && open > 0) this.color.lerp(this.mixed.set(palette.file), open * 0.62);
    // A closed file is part of the ground until something is known about it.
    if (node.unread) this.color.lerp(this.mixed.set(palette.ground), 0.55);
    const at = this.warm.get(node.id);
    if (at !== undefined) {
      const heat = Math.max(0, 1 - (performance.now() - at) / WARM);
      this.color.lerp(this.mixed.set(palette.red), heat ** 1.6 * (open > 0.5 ? 0.16 : 0.62));
    } else if (node.change && open < 0.5) {
      this.color.lerp(this.mixed.set(palette.changed), node.kind === 'data' ? 0.72 : 0.5);
    }
    if (focus < 1) this.color.lerp(this.mixed.set(under), (1 - focus) * 0.78);
    if (node.id === this.hovered) this.color.lerp(this.mixed.set(palette.ink), 0.07);
    return `#${this.color.getHexString()}`;
  }

  /** A line around a part: ink when chosen, red pencil when changed. */
  private rim(node: Node, shape: Shape, x: number, base: number, z: number, r: number, height: number, perUnit: number, focus: number): void {
    const chosen = node.id === this.selected || this.also.includes(node.id);
    // Around something entirely new one line is enough.
    const around = node.parent === null ? undefined : this.project?.nodes.get(node.parent);
    const change = around?.change === 'added' ? null : node.change;
    const within = this.changedInside.has(node.id) && !(this.openness.get(node.id) ?? 0);
    if (!chosen && !change && !within) return;
    const width = Math.min((chosen ? 3.2 : change ? 1.9 : 1.2) / perUnit, r * 0.4);
    this.color.set(chosen ? this.palette.ink : this.palette.red);
    if (!chosen) this.color.lerp(this.mixed.set(this.palette.ground), 1 - focus * (change ? 0.95 : 0.6));
    this.put(shape, x, base, z, r + width, height * 0.42, `#${this.color.getHexString()}`);
  }

  /** Words stand on a pin at the edge of what they are about, always large enough to notice. */
  private stick(id: number, x: number, top: number, z: number, r: number, perUnit: number, focus: number): void {
    const words = this.pinned.get(id) ?? [];
    const size = Math.min(Math.max(r * 0.2, 9 / perUnit), 17 / perUnit);
    const [c, s] = [Math.cos(this.look.turn), Math.sin(this.look.turn)];
    // To the right and a little to the front, as seen from here.
    const [px, pz] = [x + (c * 0.78 + s * 0.45) * r, z + (-s * 0.78 + c * 0.45) * r];
    const pin = size * 2.1;
    this.put('peg', px, top, pz, size * 0.09, pin + size, this.palette.pencil);
    const mix = (color: string) => `#${this.color.set(color).lerp(this.mixed.set(this.palette.ground), (1 - focus) * 0.6).getHexString()}`;
    const shown = words.slice(-4);
    shown.forEach((_, at) => {
      const back = (shown.length - 1 - at) * size * 0.34;
      this.turned.makeRotationY(this.look.turn).scale(this.point.set(size, size * 1.45, size));
      this.turned.setPosition(px + (c * 0.5 - s) * back, top + pin + back * 0.5, pz + (-s * 0.5 - c) * back);
      this.meshes.get('sheet')?.add(this.turned, this.color.set(mix(this.palette.paper)));
    });
    const screen = this.project2(px, top + pin + size * 0.7, pz);
    const last = words.at(-1);
    if (screen.behind || !last) return;
    const own = words.find((word) => word === this.reading) ?? last;
    this.notes.push({ id: own.id, x: screen.x, y: screen.y, r: Math.max(12, size * perUnit * 1.2) });
    // Read where one looks: on what is chosen, or once it fills enough of the view.
    if (own === this.reading || id === this.selected || (r * perUnit > 150 && focus > 0.6)) {
      this.names.push({
        text: own.text,
        x: Math.min(screen.x - size * perUnit, this.width * (1 - this.inset) - 245),
        y: screen.y - size * perUnit * 0.9,
        rank: 9_500 + (own === this.reading ? 1000 : 0),
        style: 'words',
        color: '#2b2508',
        halo: this.palette.ground,
        paper: this.palette.paper,
        alpha: 1,
      });
    }
  }

  private put(shape: Shape, x: number, y: number, z: number, r: number, height: number, color: string): void {
    this.matrix.makeScale(r, Math.max(height, 0.001), r).setPosition(x, y, z);
    this.meshes.get(shape)?.add(this.matrix, this.color.set(color));
  }

  /** What a function does with its values, on its own floor. */
  private fillIn(node: Node, x: number, z: number, top: number, r: number, rise: number, focus: number): void {
    const inside = this.insides.get(node.id);
    if (!inside || inside.spots.size === 0) return;
    const scale = (r * 0.86) / Math.max(inside.r, 4);
    const palette = this.palette;
    const traced = new Set(this.trace?.steps.map((step) => JSON.stringify(step.place)));
    inside.trace.steps.forEach((step, at) => {
      const spot = inside.spots.get(at);
      if (!spot) return;
      const own = { x: x + spot.x * scale, z: z + spot.z * scale, r: spot.r * scale * 0.72 };
      const height = own.r * (step.kind === 'parameter' ? 1.7 : step.kind === 'call' ? 0.9 : 0.7) * rise;
      const on = traced.has(JSON.stringify(step.place));
      const tone = step.kind === 'call' ? palette.wood : step.kind === 'return' || step.kind === 'memory' ? palette.type : palette.acrylic;
      this.color.set(on ? palette.relies : tone).lerp(this.mixed.set(palette.file), (1 - focus) * 0.7);
      this.put(STEP_SHAPE[step.kind], own.x, top, own.z, own.r, height, `#${this.color.getHexString()}`);
      this.values.push({ step, x: own.x, y: top + height, z: own.z, r: own.r, within: node.id });
      const pixels = own.r * this.scaleAt(own.x, top, own.z);
      if (pixels > 5 && rise > 0.6) {
        const screen = this.project2(own.x, top + height, own.z);
        const text = step.kind === 'return' ? 'returns' : step.name;
        this.names.push({ text: shorten(text, 26), x: screen.x, y: screen.y - pixels * 0.2 - 7, rank: 40 + pixels + (on ? 200 : 0), style: 'detail', color: on ? palette.relies : palette.ink, halo: palette.file, alpha: Math.min(1, (pixels - 5) / 5) * focus });
      }
    });
  }

  /** Whether any of a round place can be seen, from its distance to the sides of the view. */
  private inView(x: number, y: number, z: number, r: number): boolean {
    this.point.set(x, y, z).applyMatrix4(this.camera.matrixWorldInverse);
    const reach = r + this.look.distance * 0.04;
    const up = Math.tan(FIELD / 2);
    const across = up * this.camera.aspect;
    const depth = -this.point.z;
    return depth > -reach
      && (Math.abs(this.point.x) - depth * across) / Math.hypot(1, across) < reach
      && (Math.abs(this.point.y) - depth * up) / Math.hypot(1, up) < reach;
  }

  private nameIt(node: Node, x: number, y: number, z: number, r: number, pixels: number, open: number, focus: number, children: number, halo: string): void {
    const chosen = node.id === this.selected;
    const hovered = node.id === this.hovered || this.pointed.ends.has(node.id);
    const region = node.kind === 'directory';
    const opened = open > 0.45 && (children > 0 || this.insides.has(node.id));
    const least = region ? 20 : node.kind === 'data' ? 7 : node.kind === 'file' ? 22 : opened ? 26 : 13;
    if (pixels < least && !chosen && !hovered) return;
    // An opened place carries its name on its near edge, where nothing stands.
    const screen = opened
      ? this.project2(x + Math.sin(this.look.turn) * r * 0.97, y, z + Math.cos(this.look.turn) * r * 0.97)
      : this.project2(x, y, z);
    if (screen.behind) return;
    // In the background only places keep their names. Beside the selection its neighbours do.
    const beside = this.selected !== null && node.parent !== null && node.parent === this.project?.nodes.get(this.selected)?.parent;
    const back = region || node.kind === 'file' || beside ? 0.5 : 0;
    const clear = chosen || hovered ? 1 : back + (1 - back) * focus;
    if (clear < 0.05) return;
    const small = node.kind === 'data';
    const above = !opened && !region && (small || pixels < 26);
    const fits = Math.max(6, Math.floor((opened || above ? Math.max(pixels * 2.2, 90) : Math.max(pixels * 2.5, 60)) / 6.4));
    this.names.push({
      text: shorten(node.name, chosen || hovered ? 60 : fits),
      x: screen.x,
      y: screen.y + (opened ? (region ? -9 : -2) : above ? -Math.min(pixels, 20) * 0.6 - 7 : 0),
      rank: (chosen ? 10_000 : hovered ? 9000 : 0) + pixels * (region ? 2.5 : 1) * (0.3 + focus),
      style: region ? 'region' : node.kind === 'file' ? 'place' : small ? 'detail' : 'part',
      color: region && !chosen ? this.palette.pencil : this.palette.ink,
      halo,
      alpha: (chosen || hovered ? 1 : Math.min(1, (pixels - least) / 6 + 0.35)) * clear,
    });
  }

  // Threads ---------------------------------------------------------------------

  /** The deepest thing in view that holds a part. */
  private holder(project: Project, id: number): Drawn | null {
    let at: number | null | undefined = id;
    while (at !== null && at !== undefined) {
      const drawn = this.drawn.get(at);
      if (drawn) return drawn;
      at = project.nodes.get(at)?.parent;
    }
    return null;
  }

  /** Regroups relations when other parts came into view, a few times a second at most. */
  private regroup(project: Project, now: number): boolean {
    const state = `${this.selected}:${this.drawn.size}:${this.drawnSum}`;
    if (state === this.grouped.state) return false;
    const chosen = this.grouped.selected !== this.selected;
    if (!chosen && now - this.grouped.at < REGROUP) return true;
    this.web ??= new Web(project);
    const bundles = this.web.gather(this.drawn, this.selected, this.coarse, this.selected === null ? RESTING_THREADS : SELECTED_THREADS);
    this.grouped = { state, at: now, selected: this.selected, bundles };
    return false;
  }

  private weave(project: Project): Thread[] {
    if (this.trace) return [...this.traceThreads(project), ...this.valueThreads()];
    const pointed = this.pointed.bundles;
    const about = this.pointed.id;
    const bundles = pointed.length > 0 ? [...this.grouped.bundles.filter(({ from, to }) => from !== about && to !== about), ...pointed] : this.grouped.bundles;
    // Few threads can be plain; many have to step back.
    const rest = (0.4 + 0.5 * Math.min(1, 50 / Math.max(1, bundles.length))) * (pointed.length > 0 ? 0.25 : 1);
    const { pencil, relies, used } = this.palette;
    const color: Record<Side, string> = { rest: pencil, own: pencil, relies, used };
    const lanes = new Map<string, number>();
    const lane = ({ from, to }: Bundle) => `${Math.min(from, to)}:${Math.max(from, to)}`;
    for (const bundle of bundles) lanes.set(lane(bundle), (lanes.get(lane(bundle)) ?? 0) + 1);
    const taken = new Map<string, number>();
    const beyond: Leaving[] = [];
    const threads = bundles.flatMap((bundle): Thread[] => {
      const [from, to] = [this.endOf(bundle.from), this.endOf(bundle.to)];
      if (!from || !to) return [];
      const strength = Math.min(1, 0.35 + Math.log2(bundle.count + 1) / 6);
      const outward = bundle.side === 'relies' || bundle.side === 'used';
      // Between small parts, or whole files, a pattern is only noise. From near by it tells the kinds apart.
      const near = [from, to].every((end) => !BROAD.has(project.nodes.get(end.id)?.kind ?? 'file') && end.r * this.scaleAt(end.x, end.y, end.z) > 20);
      const quiet = bundle.side === 'rest' ? rest * (0.4 + 0.6 * strength) : near ? 0.75 : 0.3 * strength;
      // Kinds that join the same two parts run side by side, so each can be told.
      const pair = lane(bundle);
      const at = taken.get(pair) ?? 0;
      taken.set(pair, at + 1);
      const aside = (at - ((lanes.get(pair) ?? 1) - 1) / 2) * (bundle.from < bundle.to ? 1 : -1);
      const whole = this.span(from, to, aside * LANE);
      const span = outward ? this.within(whole, bundle, bundle.side === 'relies' ? to : from, beyond) : whole;
      if (!span) return [];
      return [{
        ...span,
        width: outward ? 1.1 + strength * 1.7 : (0.55 + strength * 0.9) * (near && PATTERN[bundle.kind] !== 'solid' ? 1.7 : 1),
        color: color[bundle.side],
        alpha: (outward ? 0.4 + 0.55 * strength : quiet) * (bundle.exact ? 1 : 0.5),
        pattern: outward || near ? PATTERN[bundle.kind] : 'solid',
      }];
    });
    this.nameBeyond(project, beyond);
    return [...threads, ...this.consequences(project), ...this.valueThreads()];
  }

  private pointed: { id: number | null; sum: number; at: number; bundles: Bundle[]; ends: ReadonlySet<number> } = { id: null, sum: 0, at: 0, bundles: [], ends: new Set() };

  /** With nothing selected, pointing at a part brings out what it is connected to. */
  private pointAt(project: Project, now: number): boolean {
    const id = this.selected === null && !this.trace ? this.hovered : null;
    const { pointed } = this;
    if (id === pointed.id && (id === null || this.drawnSum === pointed.sum)) return false;
    if (id !== null && id === pointed.id && now - pointed.at < REGROUP) return true;
    this.web ??= new Web(project);
    const bundles = id === null ? [] : this.web.gather(this.drawn, id, this.coarse, SELECTED_THREADS).filter(({ side }) => side !== 'own');
    const ends = new Set(bundles.map(({ from, to, side }) => (side === 'relies' ? to : from)));
    this.pointed = { id, sum: this.drawnSum, at: now, bundles, ends: ends.size <= MOST_NAMED ? ends : new Set() };
    return false;
  }

  /** Beside a file or a folder stand whole files. */
  private get coarse(): boolean {
    const about = this.selected ?? this.hovered;
    const kind = about === null ? undefined : this.project?.nodes.get(about)?.kind;
    return kind === 'directory' || kind === 'file';
  }

  private endOf(id: number): End | null {
    const drawn = this.drawn.get(id);
    if (drawn) return drawn;
    const place = this.absolute(id);
    return place && { ...place, id, open: false, focus: 1, depth: 0 };
  }

  /** Whether a point lies where nothing covers the model. */
  private clear(at: readonly [number, number, number]): boolean {
    const { x, y, behind } = this.project2(...at);
    return !behind && x > 14 && x < this.width * (1 - this.inset) - 14 && y > 64 && y < this.height - this.foot;
  }

  /** Ends a thread at the edge of the view when its other end lies beyond it. */
  private within(span: Span, { side, kind }: Bundle, other: End, beyond: Leaving[]): Span | null {
    const out = side === 'relies';
    const leave = (at: readonly [number, number, number]): boolean => {
      const { x, y } = this.project2(...at);
      const known = beyond.find((leaving) => leaving.side === side && Math.abs(leaving.x - x) < 110 && Math.abs(leaving.y - y) < 26);
      if (!known) {
        beyond.push({ x, y, side, ids: new Set([other.id]), kinds: new Set([kind]) });
        return true;
      }
      // One line stands for all that leave together, or one of each kind.
      const more = !known.kinds.has(kind) && !this.coarse;
      known.ids.add(other.id);
      known.kinds.add(kind);
      return more;
    };
    const [near, far] = out ? [span.from, span.to] : [span.to, span.from];
    if (this.clear(far)) {
      // Only its side can be seen, not its name.
      if (!this.clear([other.x, other.y, other.z])) leave(far);
      return span;
    }
    if (!this.clear(near)) return this.drawn.has(other.id) ? span : null;
    const along = (t: number) => [0, 1, 2].map((axis) => (near[axis] ?? 0) + ((far[axis] ?? 0) - (near[axis] ?? 0)) * t) as [number, number, number];
    let [inside, outside] = [0, 1];
    for (let step = 0; step < 14; step += 1) {
      const middle = (inside + outside) / 2;
      if (this.clear(along(middle))) inside = middle;
      else outside = middle;
    }
    const edge = along(inside);
    if (!leave(edge)) return null;
    return { from: out ? near : edge, to: out ? edge : near, lift: span.lift * inside };
  }

  /** Names what lies beyond the edge, where the threads to it leave the view. */
  private nameBeyond(project: Project, beyond: readonly Leaving[]): void {
    const right = this.width * (1 - this.inset);
    for (const { x, y, side, ids } of beyond) {
      const [one = '', two, ...more] = [...ids].map((id) => project.nodes.get(id)?.name ?? '');
      const text = !two ? shorten(one, 30) : more.length === 0 ? `${shorten(one, 18)} and ${shorten(two, 18)}` : `${shorten(one, 22)} and ${more.length + 1} more`;
      const half = text.length * 3.4 + 12;
      const color = side === 'used' ? this.palette.used : this.palette.relies;
      this.names.push({ text, x: Math.min(Math.max(x, half), right - half), y: y < 90 ? y + 12 : y - 11, rank: 8000, style: 'part', color, halo: this.palette.ground, alpha: 1 });
    }
  }

  /** From words to what was changed because of them. */
  private consequences(project: Project): Thread[] {
    const { reading } = this;
    if (!reading) return [];
    const note = this.notes.find(({ id }) => id === reading.id);
    const start = reading.on.map((id) => this.holder(project, id)).find((drawn) => drawn !== null);
    if (!note || !start) return [];
    return reading.changed.flatMap((id): Thread[] => {
      const to = this.holder(project, id);
      if (!to || to === start) return [];
      return [{ ...this.span(start, to), width: 2.6, color: this.palette.consequence, alpha: 0.9, pattern: 'dots' }];
    });
  }

  /** Joins two parts at their sides, `aside` pixels from the shortest way. */
  private span(from: End, to: End, aside = 0): Span {
    const [dx, dz] = [to.x - from.x, to.z - from.z];
    const distance = Math.hypot(dx, dz) || 1;
    const start = Math.min(from.r * (from.open ? 0.98 : 0.5), distance * 0.45) / distance;
    const end = Math.min(to.r * (to.open ? 0.98 : 0.5), distance * 0.45) / distance;
    const shift = aside === 0 ? 0 : Math.max(-1, Math.min(1, aside / this.scaleAt(from.x, from.y, from.z) / (Math.min(from.r, to.r) * 0.6))) * Math.min(from.r, to.r) * 0.6;
    const [sx, sz] = [(-dz / distance) * shift, (dx / distance) * shift];
    return {
      from: [from.x + dx * start + sx, from.y, from.z + dz * start + sz],
      to: [to.x - dx * end + sx, to.y, to.z - dz * end + sz],
      lift: distance * 0.16 + 0.2,
    };
  }

  private valueThreads(): Thread[] {
    const threads: Thread[] = [];
    for (const [id, inside] of this.insides) {
      const drawn = this.drawn.get(id);
      if (!drawn || (this.openness.get(id) ?? 0) < 0.6) continue;
      const own = this.values.filter((value) => value.within === id);
      for (const [from, to] of inside.trace.links) {
        const [a, b] = [own[from], own[to]];
        if (!a || !b) continue;
        const [dx, dz] = [b.x - a.x, b.z - a.z];
        const distance = Math.hypot(dx, dz) || 1;
        threads.push({
          from: [a.x + (dx / distance) * a.r * 0.8, drawn.y + a.r * 0.35, a.z + (dz / distance) * a.r * 0.8],
          to: [b.x - (dx / distance) * b.r * 1.05, drawn.y + b.r * 0.35, b.z - (dz / distance) * b.r * 1.05],
          lift: distance * 0.05,
          width: 1.3,
          color: this.palette.ink,
          alpha: 0.42 * drawn.focus,
          pattern: 'solid',
        });
      }
    }
    return threads;
  }

  private traceThreads(project: Project): Thread[] {
    const trace = this.trace;
    if (!trace) return [];
    const at = (step: Step): End | null => {
      const value = this.values.find((other) => JSON.stringify(other.step.place) === JSON.stringify(step.place));
      if (value) return { id: -1, x: value.x, y: value.y, z: value.z, r: value.r, open: false, focus: 1, depth: 0 };
      const key = step.kind === 'memory' && step.target ? step.target : step.within;
      const node = project.find(key);
      return node ? this.holder(project, node.id) : null;
    };
    const seen = new Set<string>();
    const threads: Thread[] = [];
    for (const [one, two] of trace.links) {
      const [a, b] = [trace.steps[one], trace.steps[two]];
      if (!a || !b) continue;
      const [from, to] = [at(a), at(b)];
      if (!from || !to || (from.x === to.x && from.z === to.z)) continue;
      const key = `${from.x},${from.z}>${to.x},${to.z}`;
      if (seen.has(key)) continue;
      seen.add(key);
      threads.push({ ...this.span(from, to), width: 3.4, color: this.palette.relies, alpha: 0.95, pattern: 'beads' });
    }
    return threads;
  }

  private lookBeyond(now: number): void {
    const sides: Beyond = { left: 0, right: 0, top: 0, bottom: 0 };
    for (const [id, at] of this.warm) {
      const place = this.absolute(id);
      const heat = 1 - (now - at) / WARM;
      if (!place || heat <= 0) continue;
      const screen = this.project2(place.x, 0, place.z);
      if (screen.x < 0) sides.left = Math.max(sides.left, heat);
      else if (screen.x > this.width * (1 - this.inset)) sides.right = Math.max(sides.right, heat);
      else if (screen.y < 0) sides.top = Math.max(sides.top, heat);
      else if (screen.y > this.height) sides.bottom = Math.max(sides.bottom, heat);
    }
    this.callbacks.beyond(sides);
  }

  // Pointer ---------------------------------------------------------------------

  private toView(event: { clientX: number; clientY: number }): [number, number] {
    const box = this.canvas.getBoundingClientRect();
    return [((event.clientX - box.left) / box.width) * 2 - 1, 1 - ((event.clientY - box.top) / box.height) * 2];
  }

  private under(u: number, v: number): Drawn | null {
    const line = ray(this.look, this.width / this.height, u, v);
    let best: Drawn | null = null;
    for (const drawn of this.drawn.values()) {
      const hit = meet(line, drawn.y);
      if (!hit || Math.hypot(hit.x - drawn.x, hit.z - drawn.z) > drawn.r) continue;
      if (!best || drawn.depth > best.depth) best = drawn;
    }
    return best;
  }

  /** How near one can go towards a point: until the smallest part about there fills the
      view. Any nearer, and there would be nothing but bare floor to see. */
  private closest(u: number, v: number): number {
    const [x, y] = [((u + 1) / 2) * this.width, ((1 - v) / 2) * this.height];
    let r = (this.project && this.layout.spots.get(this.project.top.id)?.r) ?? 10;
    for (const drawn of this.drawn.values()) {
      if (drawn.r >= r) continue;
      const at = this.project2(drawn.x, drawn.y, drawn.z);
      if (Math.hypot(at.x - x, at.y - y) < drawn.r * this.scaleAt(drawn.x, drawn.y, drawn.z) + 40) r = drawn.r;
    }
    return Math.max(this.limits.near, (r * 0.8) / Math.tan(FIELD / 2));
  }

  private valueUnder(u: number, v: number): Step | null {
    const line = ray(this.look, this.width / this.height, u, v);
    let best: { step: Step; off: number } | null = null;
    for (const value of this.values) {
      const hit = meet(line, value.y);
      if (!hit) continue;
      const off = Math.hypot(hit.x - value.x, hit.z - value.z) / value.r;
      if (off < 1.5 && (!best || off < best.off)) best = { step: value.step, off };
    }
    return best?.step ?? null;
  }

  private noteUnder(event: { clientX: number; clientY: number }): string | null {
    const box = this.canvas.getBoundingClientRect();
    const [x, y] = [event.clientX - box.left, event.clientY - box.top];
    const near = this.notes.map((note) => ({ note, off: Math.hypot(note.x - x, note.y - y) / note.r }));
    return near.filter(({ off }) => off < 1).sort((a, b) => a.off - b.off)[0]?.note.id ?? null;
  }

  private listen(): void {
    const { canvas } = this;
    const on = <K extends keyof HTMLElementEventMap>(name: K, handler: (event: HTMLElementEventMap[K]) => void, options?: AddEventListenerOptions) => {
      canvas.addEventListener(name, handler, options);
      this.stop.push(() => canvas.removeEventListener(name, handler, options));
    };
    let held: { at: [number, number]; level: number; x: number; y: number; turning: boolean; moved: boolean } | null = null;
    on('pointerdown', (event) => {
      canvas.setPointerCapture(event.pointerId);
      this.flight = null;
      const at = this.toView(event);
      held = { at, level: this.under(...at)?.y ?? 0, x: event.clientX, y: event.clientY, turning: event.button === 2 || event.shiftKey, moved: false };
    });
    on('pointerleave', () => {
      if (this.hovered === null) return;
      this.hovered = null;
      this.callbacks.hover(null);
      this.redraw();
    });
    on('pointermove', (event) => {
      if (!held) {
        const found = this.under(...this.toView(event));
        const id = found?.id ?? null;
        if (id !== this.hovered) {
          this.hovered = id;
          canvas.style.cursor = id === null ? 'grab' : 'pointer';
          this.callbacks.hover(id);
          this.redraw();
        }
        return;
      }
      const [dx, dy] = [event.clientX - held.x, event.clientY - held.y];
      if (!held.moved && Math.hypot(dx, dy) < 4) return;
      held.moved = true;
      const to = this.toView(event);
      this.look = held.turning ? orbit(this.look, -dx * 0.006, dy * 0.005) : pan(this.look, this.width / this.height, held.at, to, held.level);
      held = { ...held, at: to, x: event.clientX, y: event.clientY };
      this.redraw();
    });
    const release = (event: PointerEvent) => {
      if (held && !held.moved && event.type === 'pointerup' && !held.turning) {
        const note = this.noteUnder(event);
        const value = this.valueUnder(...held.at);
        if (note !== null) this.callbacks.pickNote(note);
        else if (value) this.callbacks.pickValue(value);
        else this.callbacks.pick(this.under(...held.at)?.id ?? null, event.ctrlKey || event.metaKey);
      }
      held = null;
    };
    on('pointerup', release);
    on('pointercancel', release);
    on('contextmenu', (event) => event.preventDefault());
    on('dblclick', (event) => {
      const found = this.under(...this.toView(event));
      if (found) this.flyTo(found.id);
    });
    on('wheel', (event) => {
      event.preventDefault();
      this.flight = null;
      const lines = event.deltaMode === 1 ? 18 : 1;
      const factor = Math.exp(Math.max(-120, Math.min(120, event.deltaY * lines)) * (event.ctrlKey ? 0.008 : 0.0016));
      const at = this.toView(event);
      const y = this.under(...at)?.y ?? 0;
      const hit = meet(ray(this.look, this.width / this.height, ...at), y);
      if (hit) this.look = zoom(this.look, { ...hit, y }, factor, { near: Math.min(this.look.distance, this.closest(...at)), far: this.limits.far });
      this.redraw();
    }, { passive: false });
  }
}

/** All instances of one shape, drawn at once. */
class Pile {
  mesh: InstancedMesh;
  private readonly shape: Shape;
  private count = 0;

  constructor(shape: Shape) {
    this.shape = shape;
    this.mesh = this.make(256);
  }

  clear(): void {
    this.count = 0;
  }

  add(matrix: Matrix4, color: Color): void {
    if (this.count >= this.mesh.instanceMatrix.count) this.grow();
    this.mesh.setMatrixAt(this.count, matrix);
    this.mesh.setColorAt(this.count, color);
    this.count += 1;
  }

  commit(): void {
    this.mesh.count = this.count;
    this.mesh.visible = this.count > 0;
    this.mesh.instanceMatrix.needsUpdate = true;
    if (this.mesh.instanceColor) this.mesh.instanceColor.needsUpdate = true;
  }

  dispose(): void {
    this.mesh.geometry.dispose();
    (this.mesh.material as Material).dispose();
    this.mesh.dispose();
  }

  private make(capacity: number): InstancedMesh {
    const flat = this.shape === 'hex' || this.shape === 'ring';
    const mesh = new InstancedMesh(geometry(this.shape), finish(flat, this.shape), capacity);
    mesh.instanceMatrix.setUsage(DynamicDrawUsage);
    mesh.setColorAt(0, new Color());
    mesh.castShadow = true;
    mesh.receiveShadow = true;
    mesh.frustumCulled = false;
    return mesh;
  }

  private grow(): void {
    const before = this.mesh;
    const next = this.make(before.instanceMatrix.count * 2);
    next.instanceMatrix.array.set(before.instanceMatrix.array);
    if (next.instanceColor && before.instanceColor) next.instanceColor.array.set(before.instanceColor.array);
    before.parent?.add(next);
    before.removeFromParent();
    this.mesh = next;
    before.geometry.dispose();
    (before.material as Material).dispose();
    before.dispose();
  }
}

/** Paper is lit from every side, or its yellow would turn to mud in the shade. */
function finish(flat: boolean, shape: Shape): Material {
  return shape === 'sheet' ? new MeshBasicMaterial({ side: DoubleSide }) : new MeshLambertMaterial({ flatShading: flat });
}

export function shorten(text: string, most: number): string {
  return text.length <= most ? text : `${text.slice(0, Math.max(1, most - 1))}…`;
}
