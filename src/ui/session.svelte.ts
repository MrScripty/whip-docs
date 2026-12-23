import type { Link } from '../link/link.ts';
import { Refused, get } from '../link/link.ts';
import { Project, type Node } from '../project/Project.ts';
import type { Event } from '../wire/Event.ts';
import type { Patch } from '../wire/Patch.ts';
import type { Place } from '../wire/Place.ts';
import type { Reach } from '../wire/Reach.ts';
import type { Scene } from '../wire/Scene.ts';
import type { Source } from '../wire/Source.ts';
import type { Step } from '../wire/Step.ts';
import type { Trace } from '../wire/Trace.ts';
import type { Way } from '../wire/Way.ts';

const LAST = 'whip.last-project';

/** Where a value was followed from, and what was found. */
export interface Followed {
  step: Step;
  way: Way;
  trace: Trace;
}

/** What is open and what the person is looking at. */
export class Session {
  /** Parts and relations change in place; read `revision` to notice. */
  project = $state.raw<Project | null>(null);
  revision = $state(0);
  selected = $state<number | null>(null);
  followed = $state.raw<Followed | null>(null);
  reading = $state.raw<{ done: number; total: number } | null>(null);
  reach = $state.raw<Reach | null>(null);
  truncated = $state(false);
  /** Something went wrong and the person can do something about it. */
  trouble = $state<string | null>(null);
  busy = $state(false);

  readonly selection: Node | null = $derived.by(() => {
    void this.revision;
    return this.selected === null ? null : (this.project?.nodes.get(this.selected) ?? null);
  });
  readonly path: Node[] = $derived.by(() => {
    void this.revision;
    return this.project ? this.project.path(this.selected ?? this.project.top.id) : [];
  });

  /** The scene listens here, because it is not drawn by Svelte. */
  onopen: (project: Project) => void = () => {};
  onpatch: (patch: Patch) => void = () => {};

  private readonly link: Link;
  /** Edits that arrive while the project itself is still on its way. */
  private early: Patch[] | null = null;
  private asked = 0;

  constructor(link: Link) {
    this.link = link;
  }

  /** Continues where the person left off. */
  async start(): Promise<() => void> {
    const stop = await this.link.listen((event) => this.hear(event));
    const reply = await this.link.ask({ do: 'current' });
    if (reply.is === 'scene') this.show(reply.value);
    else {
      const last = localStorage.getItem(LAST);
      if (last) await this.open(last);
    }
    return stop;
  }

  async choose(): Promise<void> {
    const path = await this.attempt(() => this.link.chooseFolder());
    if (path) await this.open(path);
  }

  async open(path: string): Promise<void> {
    this.busy = true;
    this.early = [];
    const scene = await this.attempt(() => get(this.link, { do: 'open', path }, 'scene'));
    this.busy = false;
    this.reading = null;
    if (!scene) {
      this.early = null;
      localStorage.removeItem(LAST);
      return;
    }
    localStorage.setItem(LAST, path);
    this.show(scene);
  }

  select(id: number | null): void {
    this.selected = id;
    this.followed = null;
    this.asked += 1;
  }

  async inside(key: string): Promise<Trace | null> {
    return this.quietly(() => get(this.link, { do: 'inside', key }, 'trace'));
  }

  async source(key: string): Promise<Source | null> {
    return this.attempt(() => get(this.link, { do: 'source', key }, 'source'));
  }

  /** Follows one value to where it was made, or to everything made from it. */
  async follow(step: Step, way: Way): Promise<void> {
    const mine = (this.asked += 1);
    const place: Place = step.place;
    const trace = await this.attempt(() => get(this.link, { do: 'trace', place, way }, 'trace'));
    if (trace && mine === this.asked) this.followed = { step, way, trace };
  }

  letGo(): void {
    this.asked += 1;
    this.followed = null;
  }

  private show(scene: Scene): void {
    const project = new Project(scene);
    this.project = project;
    this.reach = scene.reach;
    this.truncated = scene.truncated;
    this.selected = null;
    this.followed = null;
    this.trouble = null;
    this.revision += 1;
    this.onopen(project);
    const early = this.early ?? [];
    this.early = null;
    for (const patch of early) this.apply(patch);
  }

  private apply(patch: Patch): void {
    if (!this.project) return;
    this.project.apply(patch);
    if (this.selected !== null && !this.project.nodes.has(this.selected)) this.select(null);
    this.revision += 1;
    this.onpatch(patch);
  }

  private hear(event: Event): void {
    switch (event.is) {
      case 'reading':
        this.reading = event.value;
        break;
      case 'patch':
        if (this.early) this.early.push(event.value);
        else this.apply(event.value);
        break;
      case 'unwatched':
        this.trouble = event.value.message;
        break;
    }
  }

  private async attempt<T>(work: () => Promise<T>): Promise<T | null> {
    try {
      const value = await work();
      this.trouble = null;
      return value;
    } catch (cause) {
      if (cause instanceof Refused && cause.code === 'gone') return null;
      this.trouble = cause instanceof Error ? cause.message : String(cause);
      return null;
    }
  }

  /** For what the view asks by itself: a part may vanish between seeing and asking. */
  private async quietly<T>(work: () => Promise<T>): Promise<T | null> {
    try {
      return await work();
    } catch (cause) {
      if (cause instanceof Refused) return null;
      throw cause;
    }
  }
}
