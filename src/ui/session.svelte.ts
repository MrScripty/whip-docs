import type { Link } from '../link/link.ts';
import { Refused, get } from '../link/link.ts';
import { Project, type Node } from '../project/Project.ts';
import type { Agent } from '../wire/Agent.ts';
import type { Agents } from '../wire/Agents.ts';
import type { Event } from '../wire/Event.ts';
import type { Past } from '../wire/Past.ts';
import type { Patch } from '../wire/Patch.ts';
import type { Place } from '../wire/Place.ts';
import type { Quote } from '../wire/Quote.ts';
import type { Reach } from '../wire/Reach.ts';
import type { Run } from '../wire/Run.ts';
import type { Scene } from '../wire/Scene.ts';
import type { Source } from '../wire/Source.ts';
import type { Step } from '../wire/Step.ts';
import type { Timeline } from '../wire/Timeline.ts';
import type { Trace } from '../wire/Trace.ts';
import type { Way } from '../wire/Way.ts';
import type { Words } from '../wire/Words.ts';

const LAST = 'whip.last-project';
const AGENT = 'whip.agent';

/** A quote, and the parts it is about at the moment that is shown. */
export interface Note {
  quote: Quote;
  on: number[];
}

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
  /** More parts, chosen together with the selected one. */
  also = $state.raw<number[]>([]);
  words = $state.raw<Words>({ quotes: [], unread: [] });
  /** The quote whose consequences are shown. */
  quote = $state<string | null>(null);
  timeline = $state.raw<Timeline>({ moments: [], truncated: false });
  /** The commit that is shown, or nothing for the present. */
  moment = $state<string | null>(null);
  past = $state.raw<Past | null>(null);
  agents = $state.raw<Agents>({ agents: [], notes: [], terminal: false });
  /** Agents at work, and those that ended until the person has seen it. */
  runs = $state.raw<Run[]>([]);
  /** The view goes where an agent makes changes. */
  following = $state(false);
  private preferred = $state(localStorage.getItem(AGENT));
  readonly agent: Agent | undefined = $derived(this.agents.agents.find(({ id }) => id === this.preferred) ?? this.agents.agents[0]);
  followed = $state.raw<Followed | null>(null);
  reading = $state.raw<{ done: number; total: number } | null>(null);
  reach = $state.raw<Reach | null>(null);
  truncated = $state(false);
  private approached: string[] = [];
  /** Something went wrong and the person can do something about it. */
  trouble = $state<string | null>(null);
  busy = $state(false);

  readonly selection: Node | null = $derived.by(() => {
    void this.revision;
    return this.selected === null ? null : (this.project?.nodes.get(this.selected) ?? null);
  });
  /** Everything chosen, for saying something about it. */
  readonly chosen: Node[] = $derived.by(() => {
    void this.revision;
    const ids = this.selected === null ? [] : [this.selected, ...this.also];
    return ids.flatMap((id) => this.project?.nodes.get(id) ?? []);
  });
  /** Words known at the moment that is shown, with the parts they are about in it. */
  readonly notes: Note[] = $derived.by(() => {
    void this.revision;
    const project = this.project;
    if (!project) return [];
    const until = this.moment === null ? Infinity : (this.timeline.moments.find(({ commit }) => commit === this.moment)?.at ?? Infinity) + 999;
    return this.words.quotes
      .filter(({ at }) => at <= until)
      .map((quote) => ({ quote, on: quote.about.map(({ key, now }) => (project.find(key) ?? project.nearest(now)).id).filter((id, at, all) => all.indexOf(id) === at) }));
  });
  readonly path: Node[] = $derived.by(() => {
    void this.revision;
    return this.project ? this.project.path(this.selected ?? this.project.top.id) : [];
  });

  /** The scene listens here, because it is not drawn by Svelte. */
  onopen: (project: Project) => void = () => {};
  onpatch: (patch: Patch) => void = () => {};
  /** Another moment is shown; `home` when it is the present. */
  ontravel: (patch: Patch, home: boolean) => void = () => {};

  private readonly link: Link;
  private wishes = 0;
  private granted: Promise<unknown> = Promise.resolve();
  /** Edits that arrive while the project itself is still on its way. */
  private early: Patch[] | null = null;
  private asked = 0;
  private travelling = false;
  private wanted: string | null = null;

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

  /** Has a screen reader say what a live region now holds. */
  tell(news: string): void {
    if (news) this.link.say(news);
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
    if (id !== null) this.near(id);
    this.selected = id;
    this.also = [];
    this.quote = null;
    this.followed = null;
    this.asked += 1;
    void this.recall();
  }

  /** Adds a part to what is chosen, or takes it out again. */
  toggle(id: number): void {
    if (this.selected === null) this.select(id);
    else if (this.selected === id) this.select(this.also[0] ?? null);
    else this.also = this.also.includes(id) ? this.also.filter((other) => other !== id) : [...this.also, id];
  }

  /** Shows where a quote belongs and what came of it. */
  read(quote: string | null): void {
    const note = this.notes.find((other) => other.quote.id === quote);
    const [first, ...others] = note?.on ?? [];
    if (note && first !== undefined && !(this.selected !== null && this.project?.contains(this.selected, first))) {
      this.select(first);
      this.also = others;
    }
    this.quote = quote;
  }

  /** Keeps exactly what the person wrote. */
  async say(text: string): Promise<boolean> {
    const about = this.chosen.map(({ key }) => key);
    return (await this.attempt(() => this.link.ask({ do: 'say', about, text }))) !== null;
  }

  /** Keeps the words and hands them to the chosen agent. */
  async ask(text: string): Promise<boolean> {
    const about = this.chosen.map(({ key }) => key);
    const agent = this.agent;
    if (!agent) return false;
    // Agents work on what is there now.
    await this.travel(null);
    return (await this.attempt(() => this.link.ask({ do: 'ask', about, text, agent: agent.id }))) !== null;
  }

  async stop(): Promise<void> {
    await this.attempt(() => this.link.ask({ do: 'stop' }));
  }

  dismiss(id: string): void {
    this.runs = this.runs.filter((run) => run.id !== id);
  }

  prefer(agent: string): void {
    this.preferred = agent;
    localStorage.setItem(AGENT, agent);
  }

  /** Wishes are carried out in order, and the last one is what is shown. */
  async hearTerminal(on: boolean): Promise<void> {
    const mine = (this.wishes += 1);
    this.agents = { ...this.agents, terminal: on };
    this.granted = this.granted.then(() => this.attempt(() => this.link.ask({ do: 'listen', on })));
    await this.granted;
    if (mine === this.wishes) await this.meetAgents();
  }

  private async meetAgents(): Promise<void> {
    const wishes = this.wishes;
    const agents = await this.quietly(() => get(this.link, { do: 'agents' }, 'agents'));
    if (agents && wishes === this.wishes) this.agents = agents;
  }

  private follows(run: Run): void {
    const others = this.runs.filter(({ id }) => id !== run.id);
    // A turn in a terminal that changed nothing has nothing to show here.
    const over = run.status !== null && run.quote === null && run.trouble === null;
    // What ended before gives way to what starts now.
    const kept = run.status === null ? others.filter(({ status }) => status === null) : others;
    this.runs = over ? kept : [...kept, run];
  }

  /** Shows a commit or the present. While one is on its way, only the latest wish counts. */
  async travel(commit: string | null): Promise<void> {
    this.wanted = commit;
    if (this.travelling) return;
    this.travelling = true;
    while (this.wanted !== this.moment) {
      const next: string | null = this.wanted;
      const patch = await this.attempt(() => get(this.link, { do: 'at', commit: next }, 'moved'));
      if (!patch || !this.project) break;
      this.moment = next;
      this.project.apply(patch);
      if (this.selected !== null && !this.project.nodes.has(this.selected)) this.select(null);
      this.also = this.also.filter((id) => this.project?.nodes.has(id));
      this.letGo();
      this.revision += 1;
      this.ontravel(patch, next === null);
    }
    this.wanted = this.moment;
    this.travelling = false;
  }

  /** When the selected part changed. */
  private async recall(): Promise<void> {
    const key = this.selection?.key;
    if (key === undefined || this.timeline.moments.length === 0) {
      this.past = null;
      return;
    }
    const past = await this.quietly(() => get(this.link, { do: 'past', key }, 'past'));
    if (this.selection?.key === key) this.past = past;
  }

  private async remember(): Promise<void> {
    const [timeline, words] = await Promise.all([
      this.attempt(() => get(this.link, { do: 'timeline' }, 'timeline')),
      this.attempt(() => get(this.link, { do: 'words' }, 'words')),
    ]);
    if (timeline) this.timeline = timeline;
    if (words) this.words = words;
    await this.recall();
  }

  /** Has a file read that was left for later. Those met at the same time go together. */
  near(id: number): void {
    const node = this.project?.nodes.get(id);
    if (node?.unread !== 'later') return;
    if (this.approached.length === 0) {
      setTimeout(() => {
        const keys = this.approached;
        this.approached = [];
        void this.quietly(() => this.link.ask({ do: 'near', keys }));
      }, 120);
    }
    this.approached.push(node.key);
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
    this.moment = this.wanted = null;
    this.past = null;
    this.runs = [];
    void this.remember();
    void this.meetAgents();
    void this.quietly(() => get(this.link, { do: 'runs' }, 'runs')).then((runs) => runs?.forEach((run) => this.follows(run)));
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
      case 'words':
        this.words = event.value;
        break;
      case 'run':
        this.follows(event.value);
        break;
      case 'committed':
        void this.remember();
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
