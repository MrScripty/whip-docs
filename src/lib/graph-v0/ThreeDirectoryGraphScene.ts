import { SymbolSceneLayer } from '../intent-graph/SymbolSceneLayer';
import type { SymbolOverlay } from '../intent-graph/symbolOverlay';
import { adjacentSelection, isGraphNavigationKey, type GraphNavigationKey } from '../intent/keyboardNavigation';
import {
  AmbientLight,
  BoxGeometry,
  BufferGeometry,
  CanvasTexture,
  ClampToEdgeWrapping,
  Color,
  CylinderGeometry,
  DirectionalLight,
  DoubleSide,
  Float32BufferAttribute,
  Group,
  Line,
  LineBasicMaterial,
  Mesh,
  MeshBasicMaterial,
  MeshLambertMaterial,
  NoColorSpace,
  PerspectiveCamera,
  Raycaster,
  Scene,
  SphereGeometry,
  SRGBColorSpace,
  Sprite,
  SpriteMaterial,
  type Texture,
  TextureLoader,
  TubeGeometry,
  Vector2,
  Vector3,
  WebGLRenderTarget,
  WebGLRenderer,
  type Material,
  type Object3D,
} from 'three';
import fileModelObj from './assets/3dmodels/file.obj?raw';
import bashIconUrl from './assets/icons/bash-icon.svg?url';
import csharpIconUrl from './assets/icons/c-sharp-icon.svg?url';
import cfgIconUrl from './assets/icons/cfg-icon.svg?url';
import cssIconUrl from './assets/icons/css-3-icon.svg?url';
import gitIconUrl from './assets/icons/git-icon.svg?url';
import htmlIconUrl from './assets/icons/html-5-icon.svg?url';
import javascriptIconUrl from './assets/icons/javascript-icon.svg?url';
import jsonIconUrl from './assets/icons/json-icon.svg?url';
import markdownIconUrl from './assets/icons/markdown-icon.svg?url';
import pythonIconUrl from './assets/icons/pytho-icon.svg?url';
import rustIconUrl from './assets/icons/rust-icon.svg?url';
import sqlIconUrl from './assets/icons/sql-icon.svg?url';
import svelteIconUrl from './assets/icons/svelte-icon.svg?url';
import tomlIconUrl from './assets/icons/toml-icom.svg?url';
import typescriptIconUrl from './assets/icons/typescript-icon.svg?url';
import {
  GRAPH_V0_CAMERA_DEFAULTS,
  GRAPH_V0_DEPTH_STYLE_DEFAULTS,
  GRAPH_V0_INTERACTION_DEFAULTS,
} from './constants';
import {
  directoryEdgeCurve,
  directoryEdgeElbowPoints,
  directoryEdgePathPoints,
  focusedCircularBundleEdgePathPoints,
} from './edgeGeometry';
import {
  buildFocusedFileHierarchy,
  focusedFileHierarchyPath,
  focusedFileHierarchyRadiusRatio,
  focusedFileOffsets,
  type FocusedFileHierarchy,
  type FocusedFileHierarchyNode,
} from './focusLayout';
import {
  layoutLayeredGrid,
  layoutRadialTree,
  layoutSafeRadialTree,
  layoutWeightedSafeRadialTree,
} from './layouts';
import { encodeSelectionId, selectFromIdMap } from './selection';
import { diffSelectionState, emptySelectionState } from './selectionIndex';
import { shouldRenderSceneEdge } from './sceneVisibility';
import type { GraphSelectionState } from './selectionIndex';
import type {
  DirectoryGraphSceneOptions,
  DirectoryGraphSceneSelection,
  DirectoryGraphSceneTheme,
  DirectoryGraphSceneControlMode,
  DirectoryGraphEdgeStyle,
  DirectoryGraphLeafEdgeStyle,
  FocusedCircularBundlingMode,
  FocusedFileLayoutAlgorithmId,
  GraphNodeKind,
  LayoutOptions,
  LayoutNodePosition,
  LayoutResult,
  RenderGraph,
  RenderGraphEdge,
  RenderGraphNode,
  SelectionEntityKind,
  Vec3,
} from './types';

type NodeMesh = Mesh<BufferGeometry, MeshLambertMaterial> | Group;
type EdgeLine = Line<BufferGeometry, LineBasicMaterial>;
type SelectionMesh = Mesh<BufferGeometry, MeshBasicMaterial> | Group;

type NodeSceneEntry = {
  readonly mesh: NodeMesh;
  readonly kind: GraphNodeKind;
  readonly name: string;
  readonly depth: number;
  readonly position: LayoutNodePosition;
};

type EdgeSceneEntry = {
  readonly line: EdgeLine;
  readonly fromNodeId: string;
  readonly toNodeId: string;
  readonly depth: number;
  readonly edgeStyle: DirectoryGraphEdgeStyle;
  readonly selectionId: number;
};

type FocusedDirectoryView = {
  readonly fileHierarchy: FocusedFileHierarchy;
  readonly directoryNodeId: string;
  readonly hiddenEdgeIds: readonly string[];
  readonly fileNodeIds: readonly string[];
  readonly hierarchyRadius: number;
  readonly layoutAlgorithm: FocusedFileLayoutAlgorithmId;
  readonly bundlingMode: FocusedCircularBundlingMode;
  readonly bundleCenter: Vec3;
  readonly bundleRight: Vec3;
  readonly bundleUp: Vec3;
};

type FocusedAdjacencyFanout = {
  readonly sourceNodeId: string;
  readonly targetNodeId: string;
  readonly runNodeIds: readonly string[];
};

type PointerDragState = {
  readonly pointerId: number;
  readonly mode: DirectoryGraphSceneControlMode;
  readonly origin: Vector2;
  readonly cameraPosition: Vector3;
  readonly cameraTarget: Vector3;
  moved: boolean;
};

type SelectionTarget = {
  readonly kind: SelectionEntityKind;
  readonly id: string;
  readonly selectionId: number;
};

type LayoutBounds = {
  readonly center: Vector3;
  readonly radius: number;
};

type CameraTransition = {
  readonly startedAtMs: number;
  readonly durationMs: number;
  readonly fromPosition: Vector3;
  readonly toPosition: Vector3;
  readonly fromTarget: Vector3;
  readonly toTarget: Vector3;
  readonly toFar: number;
};

type FocusedEdgeTone = {
  readonly color: number;
  readonly opacity: number;
};

const FILE_NODE_GEOMETRY = fileNodeGeometryFromObj(fileModelObj);
FILE_NODE_GEOMETRY.userData = { sharedFileNodeGeometry: true };
const FOCUSED_EDGE_COLOR = {
  directional: 0x56b6ff,
  bidirectional: 0xc084fc,
  incoming: 0x34d399,
  outgoing: 0xf59e0b,
  selectedBidirectional: 0xf472b6,
  dimmed: 0x6b7280,
} as const;
const FOCUSED_EDGE_OPACITY = {
  internal: 0.88,
  selectedInternal: 0.96,
  external: 0.16,
  selectedExternal: 0.42,
  dimmedInternal: 0.2,
  dimmedExternal: 0.1,
} as const;
const FILE_ICON_BY_EXTENSION = new Map<string, string>([
  ['bash', bashIconUrl],
  ['cfg', cfgIconUrl],
  ['conf', cfgIconUrl],
  ['cs', csharpIconUrl],
  ['css', cssIconUrl],
  ['gitconfig', gitIconUrl],
  ['gitignore', gitIconUrl],
  ['htm', htmlIconUrl],
  ['html', htmlIconUrl],
  ['cjs', javascriptIconUrl],
  ['js', javascriptIconUrl],
  ['jsx', javascriptIconUrl],
  ['json', jsonIconUrl],
  ['markdown', markdownIconUrl],
  ['md', markdownIconUrl],
  ['mdx', markdownIconUrl],
  ['mjs', javascriptIconUrl],
  ['py', pythonIconUrl],
  ['rs', rustIconUrl],
  ['sh', bashIconUrl],
  ['sql', sqlIconUrl],
  ['svelte', svelteIconUrl],
  ['tml', tomlIconUrl],
  ['toml', tomlIconUrl],
  ['ts', typescriptIconUrl],
  ['tsx', typescriptIconUrl],
  ['zsh', bashIconUrl],
]);

export class DirectoryGraphScene {
  private navigationCallback: DirectoryGraphSceneOptions['onNavigate'];
  private readonly scene = new Scene();
  private readonly symbols: SymbolSceneLayer;
  private readonly camera = new PerspectiveCamera(
    GRAPH_V0_CAMERA_DEFAULTS.fieldOfView,
    1,
    GRAPH_V0_CAMERA_DEFAULTS.near,
    GRAPH_V0_CAMERA_DEFAULTS.far,
  );
  private readonly renderer = new WebGLRenderer({ antialias: true });
  private readonly nodeGroup = new Group();
  private readonly edgeGroup = new Group();
  private readonly labelGroup = new Group();
  private readonly selectionScene = new Scene();
  private readonly selectionNodeGroup = new Group();
  private readonly selectionEdgeGroup = new Group();
  private readonly selectionTarget = new WebGLRenderTarget(1, 1);
  private readonly resizeObserver: ResizeObserver;
  private readonly raycaster = new Raycaster();
  private readonly theme: DirectoryGraphSceneTheme;
  private readonly selectionTargetById = new Map<number, SelectionTarget>();
  private readonly textureLoader = new TextureLoader();
  private readonly fileIconTextureByUrl = new Map<string, Texture>();
  private readonly graphNodesById = new Map<string, RenderGraphNode>();
  private readonly graphEdgesById = new Map<string, RenderGraphEdge>();
  private readonly bidirectionalRelationPairKeys = new Set<string>();
  private readonly nodeEntries = new Map<string, NodeSceneEntry>();
  private readonly edgeEntries = new Map<string, EdgeSceneEntry>();
  private readonly selectionNodeMeshesByNodeId = new Map<string, SelectionMesh>();
  private readonly selectionEdgeMeshesByEdgeId = new Map<string, SelectionMesh>();
  private readonly labelEntries = new Map<string, Sprite>();
  private readonly baseLabeledNodeIds = new Set<string>();
  private readonly preferredChildDirectoryByParentId = new Map<string, string>();
  private selectionCallback: ((selection: DirectoryGraphSceneSelection) => void) | null = null;
  private activeSelectionState: GraphSelectionState = emptySelectionState();
  private activeSelectedNodeId: string | null = null;
  private activeSelectedEdgeId: string | null = null;
  private activeNodeDistanceById: ReadonlyMap<string, number> | null = null;
  private activeVisibleEdgeIds: ReadonlySet<string> | null = null;
  private cameraTarget = new Vector3(0, 0, 0);
  private currentGraph: RenderGraph | null = null;
  private currentLayoutAlgorithm: string | null = null;
  private currentLayoutOptionsKey: string | null = null;
  private currentEdgeStyle: DirectoryGraphEdgeStyle | null = null;
  private currentRootEdgeStyle: DirectoryGraphEdgeStyle | null = null;
  private currentLeafDirectoryEdgeStyle: DirectoryGraphLeafEdgeStyle | null = null;
  private currentFocusedFileLayoutAlgorithm: FocusedFileLayoutAlgorithmId = 'circular';
  private currentFocusedCircularBundlingMode: FocusedCircularBundlingMode = 'hierarchy';
  private currentLayoutBounds: LayoutBounds | null = null;
  private focusedDirectoryView: FocusedDirectoryView | null = null;
  private cameraTransition: CameraTransition | null = null;
  private renderWidth = 1;
  private renderHeight = 1;
  private animationFrame: number | null = null;
  private dragState: PointerDragState | null = null;
  private disposed = false;

  constructor(private readonly container: HTMLElement, theme?: DirectoryGraphSceneTheme) {
    this.theme = theme ?? directoryGraphSceneThemeFromCss(container);
    this.renderer.setPixelRatio(window.devicePixelRatio);
    this.renderer.setClearColor(new Color(this.theme.background), 1);
    this.selectionTarget.texture.colorSpace = NoColorSpace;
    this.selectionScene.background = new Color(cssColorHex(this.container, '--scene-selection-background'));
    this.container.append(this.renderer.domElement);
    this.renderer.domElement.tabIndex = 0;
    this.renderer.domElement.setAttribute('aria-label', 'File graph. Drag to orbit, scroll to zoom; arrows navigate, Enter opens directory files or file symbols, Backspace returns one level, Tab focuses a directory, period centers selection.');
    this.symbols = new SymbolSceneLayer(container, id => this.nodeEntries.get(id)?.mesh);
    this.scene.add(this.symbols.group);
    this.scene.add(this.edgeGroup, this.nodeGroup, this.labelGroup);
    this.selectionScene.add(this.selectionEdgeGroup, this.selectionNodeGroup);
    this.addLighting();
    this.resetCamera();
    this.resizeObserver = new ResizeObserver(() => {
      this.resize();
    });
    this.resizeObserver.observe(this.container);
    this.renderer.domElement.addEventListener('wheel', this.handleWheel, { passive: false });
    this.renderer.domElement.addEventListener('pointerdown', this.handlePointerDown);
    this.renderer.domElement.addEventListener('pointermove', this.handlePointerMove);
    this.renderer.domElement.addEventListener('pointerup', this.handlePointerUp);
    this.renderer.domElement.addEventListener('pointercancel', this.handlePointerUp);
    this.renderer.domElement.addEventListener('contextmenu', this.handleContextMenu);
    window.addEventListener('keydown', this.handleKeyDown);
    this.resize();
    this.animationFrame = window.requestAnimationFrame(this.render);
  }

  updateGraph(graph: RenderGraph, options: DirectoryGraphSceneOptions): void {
    this.selectionCallback = options.onSelect ?? null;
    this.navigationCallback = options.onNavigate;
    const layoutOptionsKey = stableLayoutOptionsKey(options.layoutOptions);
    const edgeStyle = options.edgeStyle ?? 'straight';
    const rootEdgeStyle = options.rootEdgeStyle ?? edgeStyle;
    const leafDirectoryEdgeStyle = options.leafDirectoryEdgeStyle ?? 'global';
    const focusedFileLayoutAlgorithm = options.focusedFileLayoutAlgorithm ?? 'circular';
    const focusedCircularBundlingMode = options.focusedCircularBundlingMode ?? 'hierarchy';
    if (
      this.currentGraph !== graph ||
      this.currentLayoutAlgorithm !== options.layoutAlgorithm ||
      this.currentLayoutOptionsKey !== layoutOptionsKey ||
      this.currentEdgeStyle !== edgeStyle ||
      this.currentRootEdgeStyle !== rootEdgeStyle ||
      this.currentLeafDirectoryEdgeStyle !== leafDirectoryEdgeStyle
    ) {
      this.rebuildGraph(
        graph,
        options.layoutAlgorithm,
        options.layoutOptions ?? {},
        edgeStyle,
        rootEdgeStyle,
        leafDirectoryEdgeStyle,
        options.selectedNodeId ?? graph.rootNodeId,
      );
      this.currentLayoutOptionsKey = layoutOptionsKey;
      this.currentEdgeStyle = edgeStyle;
      this.currentRootEdgeStyle = rootEdgeStyle;
      this.currentLeafDirectoryEdgeStyle = leafDirectoryEdgeStyle;
    }

    if (this.currentFocusedFileLayoutAlgorithm !== focusedFileLayoutAlgorithm) {
      const focusedDirectoryNodeId = this.focusedDirectoryView?.directoryNodeId ?? null;
      this.currentFocusedFileLayoutAlgorithm = focusedFileLayoutAlgorithm;

      if (focusedDirectoryNodeId) {
        this.exitFocusedDirectoryView();
        this.enterFocusedDirectoryView(focusedDirectoryNodeId);
      }
    }

    if (this.currentFocusedCircularBundlingMode !== focusedCircularBundlingMode) {
      this.currentFocusedCircularBundlingMode = focusedCircularBundlingMode;
      const focusedFileNodeIds = this.focusedDirectoryView?.fileNodeIds ?? [];

      if (this.focusedDirectoryView) {
        this.focusedDirectoryView = {
          ...this.focusedDirectoryView,
          bundlingMode: focusedCircularBundlingMode,
        };
        this.syncConnectedEdgeGeometry(focusedFileNodeIds);
      }
    }

    this.applySceneState(options);
  }

  updateSymbols(projection: SymbolOverlay, selectedId: string | null, onSelect: (id: string) => void): void {
    this.symbols.update(projection, selectedId, onSelect);
  }

  clearGraph(): void {
    this.symbols.clear();
    for (const group of [this.edgeGroup, this.nodeGroup, this.labelGroup, this.selectionEdgeGroup, this.selectionNodeGroup]) this.clearGroup(group);
    this.selectionTargetById.clear();
    this.graphNodesById.clear();
    this.graphEdgesById.clear();
    this.bidirectionalRelationPairKeys.clear();
    this.nodeEntries.clear();
    this.edgeEntries.clear();
    this.selectionNodeMeshesByNodeId.clear();
    this.selectionEdgeMeshesByEdgeId.clear();
    this.labelEntries.clear();
    this.baseLabeledNodeIds.clear();
    this.preferredChildDirectoryByParentId.clear();
    this.currentGraph = null;
    this.currentLayoutBounds = null;
    this.activeSelectionState = emptySelectionState();
    this.activeSelectedNodeId = this.activeSelectedEdgeId = null;
    this.activeNodeDistanceById = this.activeVisibleEdgeIds = null;
    this.focusedDirectoryView = this.cameraTransition = this.dragState = null;
    this.selectionCallback = null;
    this.navigationCallback = undefined;
  }

  fitGraph(): void { this.frameBounds(this.currentLayoutBounds); }
  focusSelection(): void {
    const symbol = this.symbols.selectedPosition();
    if (symbol) this.frameBounds({ center: symbol, radius: 6 });
    else this.frameNode(this.activeSelectedNodeId ?? this.currentGraph?.rootNodeId ?? '');
  }
  focusSymbols(fileId?: string): void { this.symbols.synchronize(); this.frameBounds(this.symbols.bounds(fileId)); }
  focusFileNeighborhood(fileId: string): void {
    const file = this.graphNodeById(fileId);
    const parent = file?.parentId ? this.graphNodeById(file.parentId) : null;
    const entries = (parent?.childIds ?? [fileId])
      .filter(id => this.graphNodeById(id)?.kind === 'file')
      .flatMap(id => {
        const entry = this.nodeEntries.get(id);
        return entry ? [{ ...entry.position, position: entry.mesh.position }] : [];
      });
    this.frameBounds(layoutBoundsForEntries(entries));
  }
  toggleDirectoryFocus(): void { this.toggleFocusedDirectoryView(); }

  private rebuildGraph(
    graph: RenderGraph,
    layoutAlgorithm: string,
    layoutOptions: LayoutOptions,
    edgeStyle: DirectoryGraphEdgeStyle,
    rootEdgeStyle: DirectoryGraphEdgeStyle,
    leafDirectoryEdgeStyle: DirectoryGraphLeafEdgeStyle,
    focusNodeId: string | null,
  ): void {
    const layout = layoutForAlgorithm(graph, layoutAlgorithm, layoutOptions);
    this.currentGraph = graph;
    this.currentLayoutAlgorithm = layoutAlgorithm;
    this.currentLayoutBounds = layoutBounds(layout.positions);
    this.selectionTargetById.clear();
    this.graphNodesById.clear();
    this.graphEdgesById.clear();
    this.bidirectionalRelationPairKeys.clear();
    this.nodeEntries.clear();
    this.edgeEntries.clear();
    this.selectionNodeMeshesByNodeId.clear();
    this.selectionEdgeMeshesByEdgeId.clear();
    this.labelEntries.clear();
    this.baseLabeledNodeIds.clear();
    this.activeSelectionState = emptySelectionState();
    this.activeSelectedNodeId = null;
    this.activeSelectedEdgeId = null;
    this.activeNodeDistanceById = null;
    this.activeVisibleEdgeIds = null;
    this.focusedDirectoryView = null;
    this.preferredChildDirectoryByParentId.clear();

    for (const node of graph.nodes) {
      this.graphNodesById.set(node.id, node);
    }

    for (const edge of graph.edges) {
      this.graphEdgesById.set(edge.id, edge);
    }
    this.rebuildBidirectionalRelationPairKeys(graph.edges);

    this.clearGroup(this.edgeGroup);
    this.clearGroup(this.nodeGroup);
    this.clearGroup(this.labelGroup);
    this.clearGroup(this.selectionEdgeGroup);
    this.clearGroup(this.selectionNodeGroup);

    graph.edges.forEach((edge, edgeIndex) => {
      if (!shouldRenderSceneEdge(edge, this.graphNodesById)) {
        return;
      }

      const source = layout.positions.get(edge.fromNodeId);
      const target = layout.positions.get(edge.toNodeId);

      if (!source || !target) {
        return;
      }

      const effectiveEdgeStyle = this.edgeStyleForEdge(
        edge.fromNodeId,
        edge.toNodeId,
        edgeStyle,
        rootEdgeStyle,
        leafDirectoryEdgeStyle,
      );
      const line = this.createEdge(source, target, effectiveEdgeStyle);
      const selectionId = encodeSelectionId('edge', edgeIndex);
      this.edgeGroup.add(line);
      this.edgeEntries.set(edge.id, {
        line,
        fromNodeId: edge.fromNodeId,
        toNodeId: edge.toNodeId,
        depth: Math.max(source.depth, target.depth),
        edgeStyle: effectiveEdgeStyle,
        selectionId,
      });
      this.selectionTargetById.set(selectionId, {
        kind: 'edge',
        id: edge.id,
        selectionId,
      });
      const selectionMesh = this.createSelectionEdge(source, target, effectiveEdgeStyle, selectionId);
      this.selectionEdgeMeshesByEdgeId.set(edge.id, selectionMesh);
      this.selectionEdgeGroup.add(selectionMesh);
    });

    graph.nodes.forEach((node, nodeIndex) => {
      const position = layout.positions.get(node.id);

      if (!position) {
        return;
      }

      const mesh = this.createNode(node, position);
      mesh.position.set(position.position.x, position.position.y, position.position.z);
      mesh.userData = { nodeId: node.id, nodePath: node.path };
      this.nodeGroup.add(mesh);
      this.nodeEntries.set(node.id, {
        mesh,
        kind: node.kind,
        name: node.name,
        depth: position.depth,
        position,
      });
      if (shouldBaseLabelNode(node.kind, position.depth)) {
        this.baseLabeledNodeIds.add(node.id);
      }
      const selectionId = encodeSelectionId('node', nodeIndex);
      this.selectionTargetById.set(selectionId, {
        kind: 'node',
        id: node.id,
        selectionId,
      });
      const selectionMesh = this.createSelectionNode(node.kind, position, selectionId);
      this.selectionNodeMeshesByNodeId.set(node.id, selectionMesh);
      this.selectionNodeGroup.add(selectionMesh);
    });

    this.frameNode(focusNodeId ?? graph.rootNodeId);
  }

  private applySceneState(options: DirectoryGraphSceneOptions): void {
    const selectedNodeId = options.selectedNodeId ?? null;
    const selectedEdgeId = options.selectedEdgeId ?? null;
    const nextNodeDistanceById = options.nodeDistanceById ?? null;
    const nextVisibleEdgeIds = normalizeVisibleEdgeIds(options.visibleEdgeIds);
    const nodeDistanceChanged = this.activeNodeDistanceById !== nextNodeDistanceById;
    const visibleEdgesChanged = this.activeVisibleEdgeIds !== nextVisibleEdgeIds;
    const nextSelectionState = this.selectionStateForOptions(options);
    const selectionDiff = diffSelectionState(this.activeSelectionState, nextSelectionState);
    const focusedSelectionChanged = Boolean(
      this.focusedDirectoryView &&
      this.focusedDirectoryView.bundlingMode === 'adjacency-fanout' &&
      this.activeSelectedNodeId !== selectedNodeId,
    );
    const changedNodeIds = new Set([
      ...selectionDiff.enteredHighlightedNodeIds,
      ...selectionDiff.exitedHighlightedNodeIds,
    ]);
    const changedEdgeIds = new Set([
      ...selectionDiff.enteredHighlightedEdgeIds,
      ...selectionDiff.exitedHighlightedEdgeIds,
    ]);
    const changedLabelIds = new Set([
      ...selectionDiff.enteredLabeledNodeIds,
      ...selectionDiff.exitedLabeledNodeIds,
    ]);

    addNullableId(changedNodeIds, this.activeSelectedNodeId);
    addNullableId(changedNodeIds, selectedNodeId);
    addNullableId(changedEdgeIds, this.activeSelectedEdgeId);
    addNullableId(changedEdgeIds, selectedEdgeId);
    addNullableId(changedLabelIds, this.activeSelectedNodeId);
    addNullableId(changedLabelIds, selectedNodeId);

    if (visibleEdgesChanged) {
      addMapKeys(changedEdgeIds, this.edgeEntries);
    }

    if (this.focusedDirectoryView && this.activeSelectedNodeId !== selectedNodeId) {
      this.addFocusedDirectoryEdgeIds(changedEdgeIds);
    }

    if (nodeDistanceChanged) {
      addMapKeys(changedNodeIds, this.nodeEntries);
      addMapKeys(changedEdgeIds, this.edgeEntries);
      addMapKeys(changedLabelIds, this.labelEntries);
      addSetValues(changedLabelIds, nextSelectionState.labeledNodeIds);
    }

    for (const nodeId of changedNodeIds) {
      const entry = this.nodeEntries.get(nodeId);

      if (entry) {
        this.styleNode(
          entry.mesh,
          entry.kind,
          entry.depth,
          nextNodeDistanceById?.get(nodeId) ?? null,
          nodeId === selectedNodeId,
          nextSelectionState.highlightedNodeIds.has(nodeId),
        );
      }
    }

    for (const edgeId of changedEdgeIds) {
      const entry = this.edgeEntries.get(edgeId);

      if (entry) {
        const visible = !nextVisibleEdgeIds || nextVisibleEdgeIds.has(edgeId);
        entry.line.visible = visible;
        const selectionMesh = this.selectionEdgeMeshesByEdgeId.get(edgeId);
        if (selectionMesh) {
          selectionMesh.visible = visible;
        }
        this.styleEdge(
          edgeId,
          entry,
          graphDistanceForEdge(entry, nextNodeDistanceById),
          edgeId === selectedEdgeId,
          nextSelectionState.highlightedEdgeIds.has(edgeId),
          selectedNodeId,
        );
      }
    }

    for (const nodeId of changedLabelIds) {
      if (nextSelectionState.labeledNodeIds.has(nodeId)) {
        this.replaceLabel(nodeId, nodeId === selectedNodeId, nextNodeDistanceById?.get(nodeId) ?? null);
      } else {
        this.removeLabel(nodeId);
      }
    }

    this.activeSelectionState = nextSelectionState;
    this.activeSelectedNodeId = selectedNodeId;
    this.activeSelectedEdgeId = selectedEdgeId;
    this.activeNodeDistanceById = nextNodeDistanceById;
    this.activeVisibleEdgeIds = nextVisibleEdgeIds;

    if (focusedSelectionChanged && this.focusedDirectoryView) {
      this.syncConnectedEdgeGeometry(this.focusedDirectoryView.fileNodeIds);
    }
  }

  dispose(): void {
    this.disposed = true;
    this.symbols.dispose();
    if (this.animationFrame !== null) {
      window.cancelAnimationFrame(this.animationFrame);
      this.animationFrame = null;
    }
    this.resizeObserver.disconnect();
    this.renderer.domElement.removeEventListener('wheel', this.handleWheel);
    this.renderer.domElement.removeEventListener('pointerdown', this.handlePointerDown);
    this.renderer.domElement.removeEventListener('pointermove', this.handlePointerMove);
    this.renderer.domElement.removeEventListener('pointerup', this.handlePointerUp);
    this.renderer.domElement.removeEventListener('pointercancel', this.handlePointerUp);
    this.renderer.domElement.removeEventListener('contextmenu', this.handleContextMenu);
    window.removeEventListener('keydown', this.handleKeyDown);
    this.clearGroup(this.edgeGroup);
    this.clearGroup(this.nodeGroup);
    this.clearGroup(this.labelGroup);
    this.clearGroup(this.selectionEdgeGroup);
    this.clearGroup(this.selectionNodeGroup);
    this.nodeEntries.clear();
    this.edgeEntries.clear();
    this.graphNodesById.clear();
    this.selectionNodeMeshesByNodeId.clear();
    this.selectionEdgeMeshesByEdgeId.clear();
    this.labelEntries.clear();
    this.baseLabeledNodeIds.clear();
    this.selectionTargetById.clear();
    this.disposeFileIconTextures();
    this.selectionTarget.dispose();
    this.renderer.dispose();
    this.renderer.domElement.remove();
  }

  private addLighting(): void {
    const lightColor = cssColorHex(this.container, '--scene-light');
    const ambient = new AmbientLight(lightColor, 0.72);
    const directional = new DirectionalLight(lightColor, 0.76);
    directional.position.set(16, 30, 22);
    this.scene.add(ambient, directional);
  }

  private resetCamera(): void {
    this.cameraTransition = null;
    this.cameraTarget.set(0, 0, 0);
    this.camera.position.set(
      GRAPH_V0_CAMERA_DEFAULTS.positionX,
      GRAPH_V0_CAMERA_DEFAULTS.positionY,
      GRAPH_V0_CAMERA_DEFAULTS.positionZ,
    );
    this.camera.lookAt(this.cameraTarget);
  }

  private frameBounds(bounds: LayoutBounds | null): void {
    if (!bounds) {
      this.resetCamera();
      return;
    }

    const cameraDirection = new Vector3(
      GRAPH_V0_CAMERA_DEFAULTS.positionX,
      GRAPH_V0_CAMERA_DEFAULTS.positionY,
      GRAPH_V0_CAMERA_DEFAULTS.positionZ,
    ).normalize();

    this.frameBoundsFromCameraOffset(bounds, cameraDirection);
  }

  private frameBoundsFromCameraOffset(bounds: LayoutBounds, cameraOffsetDirection: Vector3): void {
    const distance = this.cameraDistanceForBounds(bounds);
    const cameraDirection = cameraOffsetDirection.clone().normalize();
    const targetPosition = bounds.center.clone().add(cameraDirection.multiplyScalar(distance));
    const targetFar = this.cameraFarForBounds(bounds, distance);

    this.animateCameraTo(bounds.center, targetPosition, targetFar);
  }

  private animateCameraTo(target: Vector3, position: Vector3, far: number): void {
    this.cameraTransition = {
      startedAtMs: performance.now(),
      durationMs: GRAPH_V0_INTERACTION_DEFAULTS.cameraTransitionMs,
      fromPosition: this.camera.position.clone(),
      toPosition: position.clone(),
      fromTarget: this.cameraTarget.clone(),
      toTarget: target.clone(),
      toFar: far,
    };
    this.camera.far = Math.max(this.camera.far, far);
    this.camera.updateProjectionMatrix();
  }

  private updateCameraTransition(nowMs: number): void {
    const transition = this.cameraTransition;

    if (!transition) {
      return;
    }

    const progress = clamp((nowMs - transition.startedAtMs) / transition.durationMs, 0, 1);
    const easedProgress = easeOutCubic(progress);

    this.cameraTarget.copy(transition.fromTarget).lerp(transition.toTarget, easedProgress);
    this.camera.position.copy(transition.fromPosition).lerp(transition.toPosition, easedProgress);

    if (progress >= 1) {
      this.cameraTransition = null;
      this.cameraTarget.copy(transition.toTarget);
      this.camera.position.copy(transition.toPosition);
      this.camera.far = transition.toFar;
      this.camera.updateProjectionMatrix();
    }

    this.camera.lookAt(this.cameraTarget);
  }

  private cameraDistanceForBounds(bounds: LayoutBounds): number {
    const verticalFieldOfView = (this.camera.fov * Math.PI) / 180;
    const horizontalFieldOfView = 2 * Math.atan(Math.tan(verticalFieldOfView / 2) * this.camera.aspect);
    const verticalDistance = bounds.radius / Math.tan(verticalFieldOfView / 2);
    const horizontalDistance = bounds.radius / Math.tan(horizontalFieldOfView / 2);

    return clamp(
      Math.max(verticalDistance, horizontalDistance) * GRAPH_V0_CAMERA_DEFAULTS.framingPadding,
      GRAPH_V0_INTERACTION_DEFAULTS.minCameraDistance,
      GRAPH_V0_INTERACTION_DEFAULTS.maxCameraDistance,
    );
  }

  private frameNode(nodeId: string): void {
    const bounds = this.focusBoundsForNode(nodeId);
    this.frameBounds(bounds ?? this.currentLayoutBounds);
  }

  private focusBoundsForNode(nodeId: string): LayoutBounds | null {
    const entry = this.nodeEntries.get(nodeId);

    if (!entry) {
      return null;
    }

    const focusNodeIds = new Set([nodeId]);
    const graphNode = this.graphNodeById(nodeId);

    if (graphNode?.parentId) {
      focusNodeIds.add(graphNode.parentId);
    }

    for (const childId of graphNode?.childIds ?? []) {
      focusNodeIds.add(childId);
    }

    return layoutBoundsForEntries(
      Array.from(focusNodeIds)
        .map((focusNodeId) => this.nodeEntries.get(focusNodeId)?.position)
        .filter((position): position is LayoutNodePosition => position !== undefined),
    );
  }

  private navigationBoundsForNode(nodeId: string, previousNodeId: string): LayoutBounds | null {
    const navigationNodeIds = new Set([nodeId, previousNodeId]);
    const node = this.graphNodeById(nodeId);
    const previousNode = this.graphNodeById(previousNodeId);
    const parentNode = this.graphNodeById(node?.parentId ?? previousNode?.parentId ?? '');

    if (node?.parentId) {
      navigationNodeIds.add(node.parentId);
    }

    if (previousNode?.parentId) {
      navigationNodeIds.add(previousNode.parentId);
    }

    if (parentNode) {
      navigationNodeIds.add(parentNode.id);
      for (const childId of parentNode.childIds) {
        const child = this.graphNodeById(childId);
        if (child?.kind === 'directory') {
          navigationNodeIds.add(childId);
        }
      }
    }

    for (const childId of node?.childIds ?? []) {
      const child = this.graphNodeById(childId);
      if (child?.kind === 'directory') {
        navigationNodeIds.add(childId);
      }
    }

    return layoutBoundsForEntries(
      Array.from(navigationNodeIds)
        .map((navigationNodeId) => this.nodeEntries.get(navigationNodeId)?.position)
        .filter((position): position is LayoutNodePosition => position !== undefined),
    );
  }

  private toggleFocusedDirectoryView(): void {
    if (this.focusedDirectoryView) {
      const directoryNodeId = this.focusedDirectoryView.directoryNodeId;
      this.selectGraphNode(directoryNodeId);
      return;
    }

    const directoryNodeId = this.focusDirectoryNodeId();

    if (directoryNodeId) {
      const fileId = this.enterFocusedDirectoryView(directoryNodeId);
      if (fileId) this.selectionCallback?.({ kind: 'node', id: fileId });
    }
  }

  private enterFocusedDirectoryView(directoryNodeId: string): string | null {
    const directoryNode = this.graphNodeById(directoryNodeId);
    const directoryEntry = this.nodeEntries.get(directoryNodeId);

    if (!directoryNode || directoryNode.kind === 'file' || !directoryEntry) {
      return null;
    }

    const fileNodeIds = directoryNode.childIds.filter((childId) => {
      const childNode = this.graphNodeById(childId);
      return childNode?.kind === 'file' && this.nodeEntries.has(childId);
    });

    if (fileNodeIds.length === 0) {
      return null;
    }

    this.exitFocusedDirectoryView();

    const fileNodeIdSet = new Set(fileNodeIds);
    const hiddenEdgeIds = Array.from(this.edgeEntries.entries())
      .filter(([, edge]) => edgeConnectsNodeSet(edge, directoryNodeId, fileNodeIdSet))
      .map(([edgeId]) => edgeId);

    directoryEntry.mesh.visible = false;
    const directorySelectionMesh = this.selectionNodeMeshesByNodeId.get(directoryNodeId);
    if (directorySelectionMesh) {
      directorySelectionMesh.visible = false;
    }
    const directoryLabel = this.labelEntries.get(directoryNodeId);
    if (directoryLabel) {
      directoryLabel.visible = false;
    }

    for (const edgeId of hiddenEdgeIds) {
      const edgeEntry = this.edgeEntries.get(edgeId);
      const selectionEdge = this.selectionEdgeMeshesByEdgeId.get(edgeId);
      if (edgeEntry) {
        edgeEntry.line.visible = false;
      }
      if (selectionEdge) {
        selectionEdge.visible = false;
      }
    }

    const forward = new Vector3();
    this.camera.getWorldDirection(forward);
    forward.normalize();
    const right = new Vector3().crossVectors(forward, this.camera.up).normalize();
    const up = new Vector3().crossVectors(right, forward).normalize();
    const center = vectorFromPosition(directoryEntry.position);
    const spacing = Math.max(3.4, GRAPH_V0_INTERACTION_DEFAULTS.minCameraDistance * 0.18);
    const fileNodes = fileNodeIds
      .map((fileNodeId) => this.graphNodesById.get(fileNodeId))
      .filter((fileNode): fileNode is RenderGraphNode => fileNode !== undefined);
    const fileHierarchy = buildFocusedFileHierarchy(fileNodeIds, this.currentGraph?.edges ?? [], fileNodes);
    const fileOffsets = focusedFileOffsets(fileNodeIds, this.currentGraph?.edges ?? [], {
      algorithm: this.currentFocusedFileLayoutAlgorithm,
      fileNodes,
      spacing,
    });
    const focusRadius = Array.from(fileOffsets.values()).reduce(
      (maxRadius, offset) => Math.max(maxRadius, Math.hypot(offset.x, offset.y)),
      0,
    );

    for (const fileNodeId of fileNodeIds) {
      const fileEntry = this.nodeEntries.get(fileNodeId);

      if (!fileEntry) {
        continue;
      }

      const fileOffset = fileOffsets.get(fileNodeId) ?? { x: 0, y: 0 };
      const offset = right
        .clone()
        .multiplyScalar(fileOffset.x)
        .add(up.clone().multiplyScalar(fileOffset.y));
      const filePosition = center.clone().add(offset);

      fileEntry.mesh.position.copy(filePosition);
      fileEntry.mesh.quaternion.copy(this.camera.quaternion);

      const selectionMesh = this.selectionNodeMeshesByNodeId.get(fileNodeId);
      if (selectionMesh) {
        selectionMesh.position.copy(filePosition);
        selectionMesh.quaternion.copy(this.camera.quaternion);
      }

      this.syncLabelPosition(fileNodeId);
    }

    const radius = Math.max(4, focusRadius + spacing);
    this.focusedDirectoryView = {
      bundleCenter: { x: center.x, y: center.y, z: center.z },
      bundleRight: { x: right.x, y: right.y, z: right.z },
      bundleUp: { x: up.x, y: up.y, z: up.z },
      directoryNodeId,
      fileHierarchy,
      hiddenEdgeIds,
      fileNodeIds,
      hierarchyRadius: focusRadius,
      layoutAlgorithm: this.currentFocusedFileLayoutAlgorithm,
      bundlingMode: this.currentFocusedCircularBundlingMode,
    };
    this.syncConnectedEdgeGeometry(fileNodeIds);
    this.restyleConnectedEdges(fileNodeIds);
    this.frameBoundsFromCameraOffset(
      { center, radius },
      forward.multiplyScalar(-1),
    );
    return fileNodeIds[0];
  }

  private exitFocusedDirectoryView(): void {
    const focusedView = this.focusedDirectoryView;

    if (!focusedView) {
      return;
    }

    const directoryEntry = this.nodeEntries.get(focusedView.directoryNodeId);
    if (directoryEntry) {
      directoryEntry.mesh.visible = true;
      this.syncNodeSelectionMeshPosition(focusedView.directoryNodeId);
      const directorySelectionMesh = this.selectionNodeMeshesByNodeId.get(focusedView.directoryNodeId);
      if (directorySelectionMesh) {
        directorySelectionMesh.visible = true;
      }
      const directoryLabel = this.labelEntries.get(focusedView.directoryNodeId);
      if (directoryLabel) {
        directoryLabel.visible = true;
      }
      this.syncLabelPosition(focusedView.directoryNodeId);
    }

    for (const edgeId of focusedView.hiddenEdgeIds) {
      const edgeEntry = this.edgeEntries.get(edgeId);
      const selectionEdge = this.selectionEdgeMeshesByEdgeId.get(edgeId);
      if (edgeEntry) {
        edgeEntry.line.visible = true;
      }
      if (selectionEdge) {
        selectionEdge.visible = true;
      }
    }

    for (const fileNodeId of focusedView.fileNodeIds) {
      const fileEntry = this.nodeEntries.get(fileNodeId);

      if (!fileEntry) {
        continue;
      }

      fileEntry.mesh.position.copy(vectorFromPosition(fileEntry.position));
      fileEntry.mesh.quaternion.identity();
      this.syncNodeSelectionMeshPosition(fileNodeId);
      this.syncLabelPosition(fileNodeId);
    }

    this.focusedDirectoryView = null;
    this.syncConnectedEdgeGeometry(focusedView.fileNodeIds);
    this.restyleConnectedEdges(focusedView.fileNodeIds);
  }

  private syncConnectedEdgeGeometry(nodeIds: readonly string[]): void {
    const nodeIdSet = new Set(nodeIds);
    const edgeIds = Array.from(this.edgeEntries.entries())
      .filter(([, edge]) => nodeIdSet.has(edge.fromNodeId) || nodeIdSet.has(edge.toNodeId))
      .map(([edgeId]) => edgeId);

    for (const edgeId of edgeIds) {
      this.syncEdgeGeometry(edgeId);
    }
  }

  private restyleConnectedEdges(nodeIds: readonly string[]): void {
    const nodeIdSet = new Set(nodeIds);
    const edgeIds = Array.from(this.edgeEntries.entries())
      .filter(([, edge]) => nodeIdSet.has(edge.fromNodeId) || nodeIdSet.has(edge.toNodeId))
      .map(([edgeId]) => edgeId);

    for (const edgeId of edgeIds) {
      this.restyleEdge(edgeId);
    }
  }

  private addFocusedDirectoryEdgeIds(edgeIds: Set<string>): void {
    const focusedView = this.focusedDirectoryView;

    if (!focusedView) {
      return;
    }

    const focusedFileNodeIds = new Set(focusedView.fileNodeIds);

    for (const [edgeId, edge] of this.edgeEntries.entries()) {
      if (focusedFileNodeIds.has(edge.fromNodeId) || focusedFileNodeIds.has(edge.toNodeId)) {
        edgeIds.add(edgeId);
      }
    }
  }

  private syncEdgeGeometry(edgeId: string): void {
    const edgeEntry = this.edgeEntries.get(edgeId);

    if (!edgeEntry) {
      return;
    }

    const source = this.dynamicLayoutPosition(edgeEntry.fromNodeId);
    const target = this.dynamicLayoutPosition(edgeEntry.toNodeId);

    if (!source || !target) {
      return;
    }

    const bundledPathPoints = this.focusedCircularBundlePathPoints(edgeEntry, source, target);
    const nextGeometry = new BufferGeometry().setFromPoints(
      bundledPathPoints ?? directoryEdgePathPoints(source, target, edgeEntry.edgeStyle),
    );
    edgeEntry.line.geometry.dispose();
    edgeEntry.line.geometry = nextGeometry;

    const previousSelectionEdge = this.selectionEdgeMeshesByEdgeId.get(edgeId);
    const wasVisible = previousSelectionEdge?.visible ?? true;
    if (previousSelectionEdge) {
      this.selectionEdgeGroup.remove(previousSelectionEdge);
      disposeObject(previousSelectionEdge);
    }

    const selectionEdge = bundledPathPoints
      ? this.createSelectionEdgePath(bundledPathPoints, edgeEntry.selectionId)
      : this.createSelectionEdge(source, target, edgeEntry.edgeStyle, edgeEntry.selectionId);
    selectionEdge.visible = wasVisible;
    this.selectionEdgeMeshesByEdgeId.set(edgeId, selectionEdge);
    this.selectionEdgeGroup.add(selectionEdge);
    this.restyleEdge(edgeId);
  }

  private restyleEdge(edgeId: string): void {
    const entry = this.edgeEntries.get(edgeId);

    if (!entry) {
      return;
    }

    this.styleEdge(
      edgeId,
      entry,
      graphDistanceForEdge(entry, this.activeNodeDistanceById),
      edgeId === this.activeSelectedEdgeId,
      this.activeSelectionState.highlightedEdgeIds.has(edgeId),
      this.activeSelectedNodeId,
    );
  }

  private focusedCircularBundlePathPoints(
    edgeEntry: EdgeSceneEntry,
    source: LayoutNodePosition,
    target: LayoutNodePosition,
  ): Vector3[] | null {
    const focusedView = this.focusedDirectoryView;

    if (!focusedView || focusedView.layoutAlgorithm !== 'circular') {
      return null;
    }

    const focusedFileNodeIds = new Set(focusedView.fileNodeIds);

    if (!focusedFileNodeIds.has(edgeEntry.fromNodeId) || !focusedFileNodeIds.has(edgeEntry.toNodeId)) {
      return null;
    }

    if (focusedView.bundlingMode === 'none') {
      return null;
    }

    if (focusedView.bundlingMode === 'adjacency-fanout') {
      return this.focusedAdjacencyFanoutPathPoints(edgeEntry, focusedView);
    }

    const hierarchyPath = focusedFileHierarchyPath(
      focusedView.fileHierarchy,
      edgeEntry.fromNodeId,
      edgeEntry.toNodeId,
    );
    const controlPath = hierarchyPath.map((hierarchyNode) => this.focusedHierarchyNodePosition(
      hierarchyNode,
      focusedView,
      source,
      target,
    ));

    return focusedCircularBundleEdgePathPoints(controlPath);
  }

  private focusedAdjacencyFanoutPathPoints(
    edgeEntry: EdgeSceneEntry,
    focusedView: FocusedDirectoryView,
  ): Vector3[] | null {
    const fanout = this.focusedAdjacencyFanout(edgeEntry, focusedView);

    if (!fanout) {
      return null;
    }

    const source = this.dynamicLayoutPosition(fanout.sourceNodeId);
    const target = this.dynamicLayoutPosition(fanout.targetNodeId);

    if (!source || !target) {
      return null;
    }

    const bundleCenter = new Vector3(
      focusedView.bundleCenter.x,
      focusedView.bundleCenter.y,
      focusedView.bundleCenter.z,
    );
    const leafCount = Math.max(1, focusedView.fileHierarchy.leafOrder.length);
    const sourceLeaf = focusedView.fileHierarchy.leafByFileNodeId.get(fanout.sourceNodeId);
    const sourceAngle = this.focusedRingAngle(sourceLeaf?.leafStartIndex ?? 0, leafCount);
    const runStartIndex = Math.min(...fanout.runNodeIds.map((nodeId) =>
      focusedView.fileHierarchy.leafByFileNodeId.get(nodeId)?.leafStartIndex ?? 0));
    const runEndIndex = Math.max(...fanout.runNodeIds.map((nodeId) =>
      focusedView.fileHierarchy.leafByFileNodeId.get(nodeId)?.leafStartIndex ?? 0));
    const runMidIndex = (runStartIndex + runEndIndex) / 2;
    const runMidAngle = this.focusedRingAngle(runMidIndex, leafCount);
    const runSize = Math.max(1, runEndIndex - runStartIndex + 1);
    const runRadiusRatio = Math.max(0.48, Math.min(0.9, 1 - Math.pow(runSize / leafCount, 0.75)));
    const sourceTrunkRadiusRatio = 0.18;
    const sourcePoint = vectorFromPosition(source);
    const targetPoint = vectorFromPosition(target);
    const controlPath = [
      sourcePoint,
      this.focusedBundlePlanePosition(
        focusedView,
        sourceAngle,
        focusedView.hierarchyRadius * sourceTrunkRadiusRatio,
        bundleCenter,
      ),
      this.focusedBundlePlanePosition(
        focusedView,
        runMidAngle,
        focusedView.hierarchyRadius * runRadiusRatio,
        bundleCenter,
      ),
      targetPoint,
    ];
    const pathPoints = focusedCircularBundleEdgePathPoints(controlPath);

    return fanout.sourceNodeId === edgeEntry.fromNodeId ? pathPoints : [...pathPoints].reverse();
  }

  private focusedAdjacencyFanout(
    edgeEntry: EdgeSceneEntry,
    focusedView: FocusedDirectoryView,
  ): FocusedAdjacencyFanout | null {
    const focusedFileNodeIds = new Set(focusedView.fileNodeIds);
    const selectedFocusedFileId = this.activeSelectedNodeId && focusedFileNodeIds.has(this.activeSelectedNodeId)
      ? this.activeSelectedNodeId
      : null;
    const sourceNodeId = selectedFocusedFileId &&
      (edgeEntry.fromNodeId === selectedFocusedFileId || edgeEntry.toNodeId === selectedFocusedFileId)
      ? selectedFocusedFileId
      : edgeEntry.fromNodeId;
    const targetNodeId = edgeEntry.fromNodeId === sourceNodeId ? edgeEntry.toNodeId : edgeEntry.fromNodeId;

    if (!focusedFileNodeIds.has(sourceNodeId) || !focusedFileNodeIds.has(targetNodeId)) {
      return null;
    }

    const targetNodeIds = this.focusedAdjacentTargetNodeIds(sourceNodeId, focusedView);
    const targetIndex = targetNodeIds.indexOf(targetNodeId);

    if (targetIndex < 0) {
      return null;
    }

    return {
      runNodeIds: this.focusedTargetRun(targetNodeIds, targetIndex, focusedView),
      sourceNodeId,
      targetNodeId,
    };
  }

  private focusedAdjacentTargetNodeIds(
    sourceNodeId: string,
    focusedView: FocusedDirectoryView,
  ): string[] {
    const focusedFileNodeIds = new Set(focusedView.fileNodeIds);
    const targetNodeIds = new Set<string>();

    for (const edge of this.edgeEntries.values()) {
      if (edge.fromNodeId === sourceNodeId && focusedFileNodeIds.has(edge.toNodeId)) {
        targetNodeIds.add(edge.toNodeId);
      } else if (edge.toNodeId === sourceNodeId && focusedFileNodeIds.has(edge.fromNodeId)) {
        targetNodeIds.add(edge.fromNodeId);
      }
    }

    return [...targetNodeIds].sort((leftNodeId, rightNodeId) =>
      this.focusedLeafIndex(leftNodeId, focusedView) - this.focusedLeafIndex(rightNodeId, focusedView) ||
      leftNodeId.localeCompare(rightNodeId));
  }

  private focusedTargetRun(
    targetNodeIds: readonly string[],
    targetIndex: number,
    focusedView: FocusedDirectoryView,
  ): readonly string[] {
    const targetNodeId = targetNodeIds[targetIndex];

    if (!targetNodeId) {
      return [];
    }

    const runNodeIds = [targetNodeId];
    const leafIndex = this.focusedLeafIndex(targetNodeId, focusedView);

    for (let index = targetIndex - 1; index >= 0; index -= 1) {
      const previousNodeId = targetNodeIds[index];

      if (!previousNodeId || this.focusedLeafIndex(previousNodeId, focusedView) !== leafIndex - runNodeIds.length) {
        break;
      }

      runNodeIds.unshift(previousNodeId);
    }

    for (let index = targetIndex + 1; index < targetNodeIds.length; index += 1) {
      const nextNodeId = targetNodeIds[index];

      if (!nextNodeId || this.focusedLeafIndex(nextNodeId, focusedView) !== leafIndex + (index - targetIndex)) {
        break;
      }

      runNodeIds.push(nextNodeId);
    }

    return runNodeIds;
  }

  private focusedLeafIndex(nodeId: string, focusedView: FocusedDirectoryView): number {
    return focusedView.fileHierarchy.leafByFileNodeId.get(nodeId)?.leafStartIndex ?? Number.MAX_SAFE_INTEGER;
  }

  private focusedHierarchyNodePosition(
    hierarchyNode: FocusedFileHierarchyNode,
    focusedView: FocusedDirectoryView,
    source: LayoutNodePosition,
    target: LayoutNodePosition,
  ): Vector3 {
    if (hierarchyNode.fileNodeId === source.nodeId) {
      return vectorFromPosition(source);
    }

    if (hierarchyNode.fileNodeId === target.nodeId) {
      return vectorFromPosition(target);
    }

    const bundleCenter = new Vector3(
      focusedView.bundleCenter.x,
      focusedView.bundleCenter.y,
      focusedView.bundleCenter.z,
    );

    if (hierarchyNode.depth === 0) {
      return bundleCenter;
    }

    const leafCount = Math.max(1, focusedView.fileHierarchy.leafOrder.length);
    const spanCenterIndex = (hierarchyNode.leafStartIndex + hierarchyNode.leafEndIndex) / 2;
    const angle = (spanCenterIndex / leafCount) * Math.PI * 2 - Math.PI / 2;
    const hierarchyRadiusRatio = focusedFileHierarchyRadiusRatio(hierarchyNode, leafCount);

    return this.focusedBundlePlanePosition(
      focusedView,
      angle,
      focusedView.hierarchyRadius * hierarchyRadiusRatio,
      bundleCenter,
    );
  }

  private focusedBundlePlanePosition(
    focusedView: FocusedDirectoryView,
    angle: number,
    radius: number,
    center: Vector3,
  ): Vector3 {
    const right = new Vector3(
      focusedView.bundleRight.x,
      focusedView.bundleRight.y,
      focusedView.bundleRight.z,
    );
    const up = new Vector3(
      focusedView.bundleUp.x,
      focusedView.bundleUp.y,
      focusedView.bundleUp.z,
    );

    return center
      .clone()
      .add(right.multiplyScalar(Math.cos(angle) * radius))
      .add(up.multiplyScalar(Math.sin(angle) * radius));
  }

  private focusedRingAngle(leafIndex: number, leafCount: number): number {
    return (leafIndex / Math.max(1, leafCount)) * Math.PI * 2 - Math.PI / 2;
  }

  private dynamicLayoutPosition(nodeId: string): LayoutNodePosition | null {
    const entry = this.nodeEntries.get(nodeId);

    if (!entry) {
      return null;
    }

    return {
      ...entry.position,
      position: {
        x: entry.mesh.position.x,
        y: entry.mesh.position.y,
        z: entry.mesh.position.z,
      },
    };
  }

  private syncNodeSelectionMeshPosition(nodeId: string): void {
    const entry = this.nodeEntries.get(nodeId);
    const selectionMesh = this.selectionNodeMeshesByNodeId.get(nodeId);

    if (!entry || !selectionMesh) {
      return;
    }

    selectionMesh.position.copy(entry.mesh.position);
    selectionMesh.quaternion.copy(entry.mesh.quaternion);
  }

  private syncLabelPosition(nodeId: string): void {
    const entry = this.nodeEntries.get(nodeId);
    const label = this.labelEntries.get(nodeId);

    if (!entry || !label) {
      return;
    }

    const up = new Vector3(0, entry.position.radius + 1.25, 0).applyQuaternion(entry.mesh.quaternion);
    label.position.copy(entry.mesh.position.clone().add(up));
  }

  private focusDirectoryNodeId(): string | null {
    const activeNode = this.activeSelectedNodeId ? this.graphNodeById(this.activeSelectedNodeId) : null;

    if (activeNode?.kind === 'directory' || activeNode?.kind === 'repo') {
      return activeNode.id;
    }

    if (activeNode?.parentId) {
      const parentNode = this.graphNodeById(activeNode.parentId);
      return parentNode && parentNode.kind !== 'file' ? parentNode.id : null;
    }

    return this.currentGraph?.rootNodeId ?? null;
  }

  private navigateDirectorySelection(key: KeyboardEvent['key']): void {
    const currentDirectory = this.focusDirectoryNodeId();

    if (!currentDirectory) {
      return;
    }

    const nextNodeId = (() => {
      if (key === 'ArrowUp') {
        this.recordPreferredChildDirectory(currentDirectory);
        return this.parentDirectoryId(currentDirectory);
      }

      if (key === 'ArrowDown') {
        return this.preferredChildDirectoryId(currentDirectory) ?? this.firstChildDirectoryId(currentDirectory);
      }

      if (key === 'ArrowLeft') {
        return this.siblingDirectoryId(currentDirectory, -1);
      }

      if (key === 'ArrowRight') {
        return this.siblingDirectoryId(currentDirectory, 1);
      }

      return null;
    })();

    if (nextNodeId) {
      this.recordPreferredChildDirectory(nextNodeId);
      this.selectGraphNode(nextNodeId, this.navigationBoundsForNode(nextNodeId, currentDirectory));
    }
  }

  private navigateFileSelection(key: GraphNavigationKey): boolean {
    const node = this.activeSelectedNodeId ? this.graphNodeById(this.activeSelectedNodeId) : null;
    if (node?.kind !== 'file' || !node.parentId) return false;
    if (key === 'Backspace') {
      this.selectGraphNode(node.parentId);
    } else if (key !== 'Enter') {
      const parent = this.graphNodeById(node.parentId);
      const files = parent?.childIds.filter(id => this.graphNodeById(id)?.kind === 'file') ?? [];
      const id = adjacentSelection(files, node.id, key);
      if (id) {
        this.selectionCallback?.({ kind: 'node', id });
        this.focusFileNeighborhood(id);
      }
    }
    return true;
  }

  private recordPreferredChildDirectory(nodeId: string): void {
    const node = this.graphNodeById(nodeId);

    if (node?.kind !== 'directory' || !node.parentId) {
      return;
    }

    this.preferredChildDirectoryByParentId.set(node.parentId, node.id);
  }

  private preferredChildDirectoryId(nodeId: string): string | null {
    const node = this.graphNodeById(nodeId);
    const preferredChildId = this.preferredChildDirectoryByParentId.get(nodeId);

    if (!node || !preferredChildId) {
      return null;
    }

    const preferredChild = preferredChildId ? this.graphNodeById(preferredChildId) : null;

    if (
      preferredChild?.kind === 'directory' &&
      preferredChild.parentId === nodeId &&
      node.childIds.includes(preferredChildId)
    ) {
      return preferredChildId;
    }

    this.preferredChildDirectoryByParentId.delete(nodeId);
    return null;
  }

  private parentDirectoryId(nodeId: string): string | null {
    const node = this.graphNodeById(nodeId);

    if (!node?.parentId) {
      return null;
    }

    const parent = this.graphNodeById(node.parentId);
    return parent && parent.kind !== 'file' ? parent.id : null;
  }

  private firstChildDirectoryId(nodeId: string): string | null {
    const node = this.graphNodeById(nodeId);

    if (!node) {
      return null;
    }

    return node.childIds.find((childId) => {
      const child = this.graphNodeById(childId);
      return child?.kind === 'directory';
    }) ?? null;
  }

  private siblingDirectoryId(nodeId: string, direction: -1 | 1): string | null {
    const node = this.graphNodeById(nodeId);

    if (!node?.parentId) {
      return null;
    }

    const parent = this.graphNodeById(node.parentId);
    const siblingIds = parent?.childIds.filter((childId) => {
      const child = this.graphNodeById(childId);
      return child?.kind === 'directory';
    }) ?? [];
    const currentIndex = siblingIds.indexOf(nodeId);

    if (currentIndex === -1 || siblingIds.length < 2) {
      return null;
    }

    return siblingIds[(currentIndex + direction + siblingIds.length) % siblingIds.length] ?? null;
  }

  private selectGraphNode(nodeId: string, bounds: LayoutBounds | null = null): void {
    if (!this.selectionCallback) {
      return;
    }

    this.exitFocusedDirectoryView();
    this.selectionCallback({ kind: 'node', id: nodeId });
    this.frameBounds(bounds ?? this.focusBoundsForNode(nodeId) ?? this.currentLayoutBounds);
  }

  private graphNodeById(nodeId: string): RenderGraphNode | null {
    return this.graphNodesById.get(nodeId) ?? null;
  }

  private cameraFarForBounds(focusBounds: LayoutBounds, focusDistance: number): number {
    if (!this.currentLayoutBounds) {
      return Math.max(GRAPH_V0_CAMERA_DEFAULTS.far, focusDistance + focusBounds.radius * 3);
    }

    const fullGraphDistance =
      this.camera.position.distanceTo(this.currentLayoutBounds.center) + this.currentLayoutBounds.radius * 2;

    return Math.max(GRAPH_V0_CAMERA_DEFAULTS.far, focusDistance + focusBounds.radius * 3, fullGraphDistance);
  }

  private resize(): void {
    const width = Math.max(1, this.container.clientWidth);
    const height = Math.max(1, this.container.clientHeight);
    const pixelRatio = this.renderer.getPixelRatio();
    this.renderWidth = Math.max(1, Math.floor(width * pixelRatio));
    this.renderHeight = Math.max(1, Math.floor(height * pixelRatio));
    this.renderer.setSize(width, height, false);
    this.selectionTarget.setSize(this.renderWidth, this.renderHeight);
    this.camera.aspect = width / height;
    this.camera.updateProjectionMatrix();
  }

  private readonly render = (): void => {
    if (this.disposed) {
      return;
    }

    this.updateCameraTransition(performance.now());
    this.symbols.renderLabels(this.camera);
    this.renderer.render(this.scene, this.camera);
    this.animationFrame = window.requestAnimationFrame(this.render);
  };

  private createEdge(
    source: LayoutNodePosition,
    target: LayoutNodePosition,
    edgeStyle: DirectoryGraphEdgeStyle,
  ): EdgeLine {
    const geometry = new BufferGeometry().setFromPoints(directoryEdgePathPoints(source, target, edgeStyle));
    const material = new LineBasicMaterial({
      color: this.theme.edge,
      transparent: true,
      opacity: opacityForDepth(Math.max(source.depth, target.depth)) * 0.58,
    });

    return new Line(geometry, material);
  }

  private edgeStyleForEdge(
    fromNodeId: string,
    toNodeId: string,
    preferredEdgeStyle: DirectoryGraphEdgeStyle,
    preferredRootEdgeStyle: DirectoryGraphEdgeStyle,
    preferredLeafDirectoryEdgeStyle: DirectoryGraphLeafEdgeStyle,
  ): DirectoryGraphEdgeStyle {
    if (this.isOnlySubdirectoryEdge(fromNodeId, toNodeId)) {
      return 'straight';
    }

    if (
      preferredLeafDirectoryEdgeStyle !== 'global' &&
      this.isDirectoryWithoutSubdirectories(toNodeId)
    ) {
      return preferredLeafDirectoryEdgeStyle;
    }

    if (fromNodeId === this.currentGraph?.rootNodeId) {
      return preferredRootEdgeStyle;
    }

    return preferredEdgeStyle;
  }

  private isOnlySubdirectoryEdge(fromNodeId: string, toNodeId: string): boolean {
    const sourceNode = this.graphNodesById.get(fromNodeId);
    const targetNode = this.graphNodesById.get(toNodeId);

    if (!sourceNode || !targetNode || sourceNode.kind === 'file' || targetNode.kind === 'file') {
      return false;
    }

    const subdirectoryChildIds = sourceNode.childIds.filter((childId) => {
      const childNode = this.graphNodesById.get(childId);
      return childNode && childNode.kind !== 'file';
    });

    return subdirectoryChildIds.length === 1 && subdirectoryChildIds[0] === toNodeId;
  }

  private isDirectoryWithoutSubdirectories(nodeId: string): boolean {
    const node = this.graphNodesById.get(nodeId);

    if (!node || node.kind === 'file') {
      return false;
    }

    return !node.childIds.some((childId) => {
      const childNode = this.graphNodesById.get(childId);
      return childNode && childNode.kind !== 'file';
    });
  }

  private rebuildBidirectionalRelationPairKeys(edges: readonly RenderGraphEdge[]): void {
    const directedRelationKeys = new Set<string>();

    for (const edge of edges) {
      if (edge.kind === 'contains' || edge.direction === 'undirected') {
        continue;
      }

      directedRelationKeys.add(directedRelationKey(edge.fromNodeId, edge.toNodeId));
    }

    for (const edge of edges) {
      if (edge.kind === 'contains' || edge.direction === 'undirected') {
        continue;
      }

      if (directedRelationKeys.has(directedRelationKey(edge.toNodeId, edge.fromNodeId))) {
        this.bidirectionalRelationPairKeys.add(relationPairKey(edge.fromNodeId, edge.toNodeId));
      }
    }
  }

  private styleEdge(
    edgeId: string,
    edge: EdgeSceneEntry,
    graphDistance: number | null,
    selected: boolean,
    highlighted: boolean,
    selectedNodeId: string | null,
  ): void {
    const focusedTone = this.focusedEdgeTone(edgeId, edge, selectedNodeId);
    const opacity = focusedTone?.opacity ?? (selected || highlighted ? 0.95 : styleOpacity(edge.depth, graphDistance) * 0.58);
    const color = focusedTone?.color ?? (selected
      ? this.theme.selected
      : highlighted
        ? this.theme.highlighted
        : new Color(this.theme.edge)
            .lerp(new Color(this.theme.distantEdge), styleFadeBlend(edge.depth, graphDistance))
            .getHex());

    edge.line.material.color.setHex(color);
    edge.line.material.opacity = opacity;
  }

  private focusedEdgeTone(
    edgeId: string,
    edge: EdgeSceneEntry,
    selectedNodeId: string | null,
  ): FocusedEdgeTone | null {
    const focusedView = this.focusedDirectoryView;

    if (!focusedView) {
      return null;
    }

    const focusedFileNodeIds = new Set(focusedView.fileNodeIds);
    const sourceFocused = focusedFileNodeIds.has(edge.fromNodeId);
    const targetFocused = focusedFileNodeIds.has(edge.toNodeId);

    if (!sourceFocused && !targetFocused) {
      return null;
    }

    const internal = sourceFocused && targetFocused;
    const selectedFocusedFileId = selectedNodeId && focusedFileNodeIds.has(selectedNodeId)
      ? selectedNodeId
      : null;

    if (selectedFocusedFileId) {
      const selectedEdgeEndpoint = edge.fromNodeId === selectedFocusedFileId || edge.toNodeId === selectedFocusedFileId;

      if (!selectedEdgeEndpoint) {
        return {
          color: FOCUSED_EDGE_COLOR.dimmed,
          opacity: internal ? FOCUSED_EDGE_OPACITY.dimmedInternal : FOCUSED_EDGE_OPACITY.dimmedExternal,
        };
      }

      return {
        color: this.focusedSelectedEdgeColor(edgeId, edge, selectedFocusedFileId),
        opacity: internal ? FOCUSED_EDGE_OPACITY.selectedInternal : FOCUSED_EDGE_OPACITY.selectedExternal,
      };
    }

    if (!internal) {
      return {
        color: FOCUSED_EDGE_COLOR.dimmed,
        opacity: FOCUSED_EDGE_OPACITY.external,
      };
    }

    return {
      color: this.isBidirectionalRelationEdge(edgeId, edge)
        ? FOCUSED_EDGE_COLOR.bidirectional
        : FOCUSED_EDGE_COLOR.directional,
      opacity: FOCUSED_EDGE_OPACITY.internal,
    };
  }

  private focusedSelectedEdgeColor(
    edgeId: string,
    edge: EdgeSceneEntry,
    selectedFileNodeId: string,
  ): number {
    if (this.isBidirectionalRelationEdge(edgeId, edge)) {
      return FOCUSED_EDGE_COLOR.selectedBidirectional;
    }

    if (edge.toNodeId === selectedFileNodeId) {
      return FOCUSED_EDGE_COLOR.incoming;
    }

    return FOCUSED_EDGE_COLOR.outgoing;
  }

  private isBidirectionalRelationEdge(edgeId: string, edge: EdgeSceneEntry): boolean {
    const graphEdge = this.graphEdgesById.get(edgeId);

    if (graphEdge?.direction === 'undirected') {
      return true;
    }

    return this.bidirectionalRelationPairKeys.has(relationPairKey(edge.fromNodeId, edge.toNodeId));
  }

  private createSelectionEdge(
    source: LayoutNodePosition,
    target: LayoutNodePosition,
    edgeStyle: DirectoryGraphEdgeStyle,
    selectionId: number,
  ): SelectionMesh {
    if (edgeStyle === 'elbow') {
      const group = new Group();
      const [sourcePosition, cornerPosition, targetPosition] = directoryEdgeElbowPoints(source, target);
      group.add(
        this.createSelectionEdgeSegment(sourcePosition, cornerPosition, selectionId),
        this.createSelectionEdgeSegment(cornerPosition, targetPosition, selectionId),
      );
      group.userData = { selectionId };
      return group;
    }

    if (edgeStyle !== 'straight') {
      const geometry = new TubeGeometry(directoryEdgeCurve(source, target, edgeStyle), 28, 0.22, 8, false);
      const mesh = new Mesh(geometry, this.createSelectionMaterial(selectionId));
      mesh.userData = { selectionId };
      return mesh;
    }

    const [sourcePosition, targetPosition] = directoryEdgePathPoints(source, target, 'straight');
    return this.createSelectionEdgeSegment(sourcePosition, targetPosition, selectionId);
  }

  private createSelectionEdgePath(
    pathPoints: readonly Vector3[],
    selectionId: number,
  ): SelectionMesh {
    const group = new Group();

    for (let index = 1; index < pathPoints.length; index += 1) {
      const sourcePosition = pathPoints[index - 1];
      const targetPosition = pathPoints[index];

      if (!sourcePosition || !targetPosition) {
        continue;
      }

      group.add(this.createSelectionEdgeSegment(sourcePosition, targetPosition, selectionId));
    }

    group.userData = { selectionId };
    return group;
  }

  private createSelectionEdgeSegment(
    sourcePosition: Vector3,
    targetPosition: Vector3,
    selectionId: number,
  ): Mesh<BufferGeometry, MeshBasicMaterial> {
    const direction = targetPosition.clone().sub(sourcePosition);
    const length = Math.max(0.001, direction.length());
    const geometry = new CylinderGeometry(0.22, 0.22, length, 8);
    const material = this.createSelectionMaterial(selectionId);
    const mesh = new Mesh(geometry, material);
    mesh.position.copy(sourcePosition.clone().add(targetPosition).multiplyScalar(0.5));
    mesh.quaternion.setFromUnitVectors(new Vector3(0, 1, 0), direction.normalize());
    mesh.userData = { selectionId };
    return mesh;
  }

  private createNode(
    node: RenderGraphNode,
    position: LayoutNodePosition,
  ): NodeMesh {
    const kind = node.kind;
    if (kind === 'file') {
      return this.createFileNode(node, position);
    }

    const material = new MeshLambertMaterial({
      color: this.colorForNodeKind(kind, position.depth, null),
      opacity: baseNodeOpacity(kind, position.depth, null),
      depthWrite: false,
      side: DoubleSide,
      transparent: true,
    });
    const geometry = new SphereGeometry(1, 32, 20);
    const mesh = new Mesh(geometry, material);

    mesh.scale.setScalar(position.radius);

    return mesh;
  }

  private createFileNode(node: RenderGraphNode, position: LayoutNodePosition): Group {
    const group = new Group();
    const baseMaterial = new MeshLambertMaterial({
      color: this.colorForNodeKind('file', position.depth, null),
      opacity: baseNodeOpacity('file', position.depth, null),
      transparent: true,
    });
    const baseMesh = new Mesh(FILE_NODE_GEOMETRY, baseMaterial);
    const iconTexture = this.fileIconTextureForNode(node);

    group.add(baseMesh);

    if (iconTexture) {
      const decalMaterial = new MeshLambertMaterial({
        color: 0xffffff,
        map: iconTexture,
        opacity: baseNodeOpacity('file', position.depth, null),
        transparent: true,
        alphaTest: 0.05,
        depthWrite: false,
        polygonOffset: true,
        polygonOffsetFactor: -1,
        polygonOffsetUnits: -1,
      });
      decalMaterial.userData = { sharedMap: true, fileIconDecal: true };
      applyUvBoundedDecalShader(decalMaterial);
      const decalMesh = new Mesh(FILE_NODE_GEOMETRY, decalMaterial);
      decalMesh.renderOrder = 1;
      group.add(decalMesh);
    }

    return group;
  }

  private styleNode(
    mesh: NodeMesh,
    kind: GraphNodeKind,
    depth: number,
    graphDistance: number | null,
    selected: boolean,
    highlighted: boolean,
  ): void {
    const color = selected
      ? this.theme.selected
      : highlighted
        ? this.theme.highlighted
        : this.colorForNodeKind(kind, depth, graphDistance);
    const opacity = selected || highlighted
      ? activeNodeOpacity(kind)
      : baseNodeOpacity(kind, depth, graphDistance);

    setNodeMaterialStyle(mesh, color, opacity);
  }

  private fileIconTextureForNode(node: RenderGraphNode): Texture | null {
    const url = FILE_ICON_BY_EXTENSION.get(fileExtension(node.path || node.name));

    if (!url) {
      return null;
    }

    const cached = this.fileIconTextureByUrl.get(url);

    if (cached) {
      return cached;
    }

    const texture = this.textureLoader.load(url);
    texture.colorSpace = SRGBColorSpace;
    texture.wrapS = ClampToEdgeWrapping;
    texture.wrapT = ClampToEdgeWrapping;
    texture.anisotropy = Math.max(1, this.renderer.capabilities.getMaxAnisotropy());
    this.fileIconTextureByUrl.set(url, texture);
    return texture;
  }

  private disposeFileIconTextures(): void {
    for (const texture of this.fileIconTextureByUrl.values()) {
      texture.dispose();
    }

    this.fileIconTextureByUrl.clear();
  }

  private createSelectionNode(
    kind: GraphNodeKind,
    position: LayoutNodePosition,
    selectionId: number,
  ): Mesh<BufferGeometry, MeshBasicMaterial> {
    const geometry =
      kind === 'file'
        ? new BoxGeometry(1.55, 2.85, 0.72)
        : new SphereGeometry(1, 16, 12);
    const mesh = new Mesh(geometry, this.createSelectionMaterial(selectionId));
    mesh.position.set(position.position.x, position.position.y, position.position.z);
    if (kind !== 'file') {
      mesh.scale.setScalar(position.radius);
    }
    mesh.userData = { selectionId };
    return mesh;
  }

  private createSelectionMaterial(selectionId: number): MeshBasicMaterial {
    return new MeshBasicMaterial({
      color: selectionIdToColor(selectionId),
      toneMapped: false,
    });
  }

  private createLabel(
    label: string,
    position: LayoutNodePosition,
    selected: boolean,
    graphDistance: number | null,
  ): Sprite {
    const texture = labelTexture(label, this.theme);
    const material = new SpriteMaterial({
      map: texture,
      transparent: true,
      opacity: selected ? 1 : Math.max(0.42, styleOpacity(position.depth, graphDistance)),
      depthTest: true,
      depthWrite: false,
    });
    const sprite = new Sprite(material);
    sprite.position.set(
      position.position.x,
      position.position.y + position.radius + 1.25,
      position.position.z,
    );
    sprite.scale.set(7.4, 1.85, 1);
    return sprite;
  }

  private replaceLabel(nodeId: string, selected: boolean, graphDistance: number | null): void {
    const entry = this.nodeEntries.get(nodeId);

    if (!entry) {
      this.removeLabel(nodeId);
      return;
    }

    this.removeLabel(nodeId);
    const label = this.createLabel(entry.name, entry.position, selected, graphDistance);
    this.labelEntries.set(nodeId, label);
    this.labelGroup.add(label);
    this.syncLabelPosition(nodeId);
  }

  private removeLabel(nodeId: string): void {
    const label = this.labelEntries.get(nodeId);

    if (!label) {
      return;
    }

    this.labelGroup.remove(label);
    disposeObject(label);
    this.labelEntries.delete(nodeId);
  }

  private selectionStateForOptions(options: DirectoryGraphSceneOptions): GraphSelectionState {
    const highlightedNodeIds = new Set(options.highlightedNodeIds ?? []);
    const highlightedEdgeIds = new Set(options.highlightedEdgeIds ?? []);
    const labeledNodeIds = new Set([
      ...this.baseLabeledNodeIds,
      ...highlightedNodeIds,
      ...(options.labeledNodeIds ?? []),
    ]);
    const selectedNodeId = options.selectedNodeId ?? null;
    const selectedEdgeId = options.selectedEdgeId ?? null;

    if (selectedNodeId) {
      highlightedNodeIds.add(selectedNodeId);
      labeledNodeIds.add(selectedNodeId);
    }

    if (selectedEdgeId) {
      highlightedEdgeIds.add(selectedEdgeId);
    }

    return {
      highlightedNodeIds,
      highlightedEdgeIds,
      labeledNodeIds,
    };
  }

  private colorForNodeKind(kind: GraphNodeKind, depth: number, graphDistance: number | null): number {
    const distanceBlend = styleFadeBlend(depth, graphDistance);
    const baseColor = (() => {
      if (kind === 'repo') {
        return this.theme.repo;
      }

      if (kind === 'directory') {
        return this.theme.directory;
      }

      return this.theme.file;
    })();

    return new Color(baseColor).lerp(new Color(this.theme.distantEdge), distanceBlend).getHex();
  }

  private readonly handleWheel = (event: WheelEvent): void => {
    event.preventDefault();
    this.cameraTransition = null;
    const offset = this.camera.position.clone().sub(this.cameraTarget);
    const direction = offset.clone().normalize();
    const nextDistance = clamp(
      offset.length() * (1 + event.deltaY * GRAPH_V0_INTERACTION_DEFAULTS.wheelZoomFactor),
      GRAPH_V0_INTERACTION_DEFAULTS.minCameraDistance,
      GRAPH_V0_INTERACTION_DEFAULTS.maxCameraDistance,
    );
    this.camera.position.copy(this.cameraTarget.clone().add(direction.multiplyScalar(nextDistance)));
    this.camera.lookAt(this.cameraTarget);
  };

  private readonly handlePointerDown = (event: PointerEvent): void => {
    event.preventDefault();
    this.renderer.domElement.focus({ preventScroll: true });
    this.cameraTransition = null;
    this.renderer.domElement.setPointerCapture(event.pointerId);
    this.dragState = {
      pointerId: event.pointerId,
      mode: controlModeForPointer(event),
      origin: new Vector2(event.clientX, event.clientY),
      cameraPosition: this.camera.position.clone(),
      cameraTarget: this.cameraTarget.clone(),
      moved: false,
    };
  };

  private readonly handlePointerMove = (event: PointerEvent): void => {
    if (!this.dragState || this.dragState.pointerId !== event.pointerId) {
      return;
    }

    const deltaX = event.clientX - this.dragState.origin.x;
    const deltaY = event.clientY - this.dragState.origin.y;
    this.dragState.moved ||= Math.abs(deltaX) > 3 || Math.abs(deltaY) > 3;

    if (this.dragState.mode === 'pan') {
      const panOffset = panOffsetForCamera(
        this.camera,
        deltaX,
        deltaY,
        GRAPH_V0_INTERACTION_DEFAULTS.panFactor,
      );
      this.cameraTarget.copy(this.dragState.cameraTarget.clone().add(panOffset));
      this.camera.position.copy(this.dragState.cameraPosition.clone().add(panOffset));
    } else {
      const offset = this.dragState.cameraPosition.clone().sub(this.dragState.cameraTarget);
      const radius = offset.length();
      const azimuth = Math.atan2(offset.x, offset.z) - deltaX * GRAPH_V0_INTERACTION_DEFAULTS.rotateFactor;
      const elevation = clamp(
        Math.asin(offset.y / radius) + deltaY * GRAPH_V0_INTERACTION_DEFAULTS.rotateFactor,
        -1.1,
        1.1,
      );
      const nextOffset = new Vector3(
        Math.sin(azimuth) * Math.cos(elevation) * radius,
        Math.sin(elevation) * radius,
        Math.cos(azimuth) * Math.cos(elevation) * radius,
      );
      this.cameraTarget.copy(this.dragState.cameraTarget);
      this.camera.position.copy(this.cameraTarget.clone().add(nextOffset));
    }

    this.camera.lookAt(this.cameraTarget);
  };

  private readonly handlePointerUp = (event: PointerEvent): void => {
    if (this.dragState?.pointerId === event.pointerId) {
      const wasClick = !this.dragState.moved;
      const wasSelectClick = this.dragState.mode === 'select';
      this.dragState = null;

      if (wasClick && wasSelectClick) {
        this.selectAtPointer(event);
      }
    }
  };

  private readonly handleContextMenu = (event: MouseEvent): void => {
    event.preventDefault();
  };

  private readonly handleKeyDown = (event: KeyboardEvent): void => {
    if (event.target !== this.renderer.domElement || isEditableShortcutTarget(event.target)) {
      return;
    }

    if (isGraphNavigationKey(event.key) && !event.ctrlKey && !event.metaKey && !event.altKey && !event.shiftKey) {
      event.preventDefault();
      if (event.repeat && (event.key === 'Enter' || event.key === 'Backspace')) return;
      if (this.navigationCallback?.(event.key)) return;
      if (this.navigateFileSelection(event.key)) return;
      if (event.key === 'Enter') {
        // Directory entry also selects its first file, ready for arrow navigation.
        const directoryId = this.focusDirectoryNodeId();
        if (directoryId) {
          const fileId = this.enterFocusedDirectoryView(directoryId);
          if (fileId) this.selectionCallback?.({ kind: 'node', id: fileId });
        }
      } else {
        this.navigateDirectorySelection(event.key === 'Backspace' ? 'ArrowUp' : event.key);
      }
      return;
    }

    if (event.key === '.') {
      const focusNodeId = this.activeSelectedNodeId ?? this.currentGraph?.rootNodeId ?? null;

      if (!focusNodeId) {
        return;
      }

      event.preventDefault();
      this.focusSelection();
      return;
    }

    if (event.key.toLowerCase() === 'r') { event.preventDefault(); this.fitGraph(); return; }

    if (event.key === 'Tab' && !event.shiftKey) {
      event.preventDefault();
      this.toggleFocusedDirectoryView();
      return;
    }
  };

  private selectAtPointer(event: PointerEvent): void {
    if (!this.selectionCallback) {
      return;
    }

    const rect = this.renderer.domElement.getBoundingClientRect();
    const pixelRatio = this.renderer.getPixelRatio();
    const x = Math.floor((event.clientX - rect.left) * pixelRatio);
    const y = Math.floor((rect.bottom - event.clientY) * pixelRatio);
    this.raycaster.setFromCamera(new Vector2(((event.clientX - rect.left) / rect.width) * 2 - 1, -((event.clientY - rect.top) / rect.height) * 2 + 1), this.camera);
    const symbolHit = this.symbols.hit(this.raycaster);
    const fileHit = this.raycaster.intersectObjects(this.selectionNodeGroup.children, true).find(hit => visibleSelectionIdForObject(hit.object) !== null);
    if (symbolHit && (!fileHit || symbolHit.distance < fileHit.distance)) { this.symbols.selectHit(symbolHit.id); return; }
    const hit = this.readSelectionHit(x, y);
    const target = hit
      ? this.selectionTargetById.get(hit.selectionId)
      : this.raycastSelection(event);

    if (target) {
      this.selectionCallback({ kind: target.kind, id: target.id });
      return;
    }

    this.selectionCallback({ kind: 'none' });
  }

  private raycastSelection(event: PointerEvent): SelectionTarget | null {
    const rect = this.renderer.domElement.getBoundingClientRect();
    const pointer = new Vector2(
      ((event.clientX - rect.left) / rect.width) * 2 - 1,
      -((event.clientY - rect.top) / rect.height) * 2 + 1,
    );
    this.raycaster.setFromCamera(pointer, this.camera);

    const nodeHit = this.raycaster
      .intersectObjects(this.selectionNodeGroup.children, true)
      .find((hit) => visibleSelectionIdForObject(hit.object) !== null);
    const edgeHit = this.raycaster
      .intersectObjects(this.selectionEdgeGroup.children, true)
      .find((hit) => visibleSelectionIdForObject(hit.object) !== null);
    const object = nodeHit?.object ?? edgeHit?.object;
    const selectionId = visibleSelectionIdForObject(object);

    return selectionId === null ? null : (this.selectionTargetById.get(selectionId) ?? null);
  }

  private readSelectionHit(x: number, y: number): ReturnType<typeof selectFromIdMap> {
    const radius = 5;
    const diameter = radius * 2 + 1;
    const minX = clampInteger(x - radius, 0, this.renderWidth - 1);
    const minY = clampInteger(y - radius, 0, this.renderHeight - 1);
    const width = Math.min(diameter, this.renderWidth - minX);
    const height = Math.min(diameter, this.renderHeight - minY);
    const pixels = new Uint8Array(width * height * 4);
    const ids = new Uint32Array(width * height);

    this.renderer.setRenderTarget(this.selectionTarget);
    this.renderer.render(this.selectionScene, this.camera);
    this.renderer.readRenderTargetPixels(this.selectionTarget, minX, minY, width, height, pixels);
    this.renderer.setRenderTarget(null);

    for (let index = 0; index < ids.length; index += 1) {
      const pixelIndex = index * 4;
      ids[index] = selectionIdFromPixel(
        pixels[pixelIndex],
        pixels[pixelIndex + 1],
        pixels[pixelIndex + 2],
      );
    }

    return selectFromIdMap(
      { width, height, ids },
      {
        x: x - minX,
        y: y - minY,
      },
      { radius },
    );
  }

  private clearGroup(group: Group): void {
    for (const child of [...group.children]) {
      group.remove(child);
      disposeObject(child);
    }
  }
}

function disposeObject(object: Object3D): void {
  for (const child of [...object.children]) {
    disposeObject(child);
  }

  if (
    'geometry' in object &&
    object.geometry instanceof BufferGeometry &&
    !object.geometry.userData.sharedFileNodeGeometry
  ) {
    object.geometry.dispose();
  }

  if ('material' in object) {
    disposeMaterial(object.material);
  }
}

function disposeMaterial(material: unknown): void {
  if (Array.isArray(material)) {
    material.forEach(disposeMaterial);
    return;
  }

  if (
    material &&
    typeof material === 'object' &&
    'map' in material &&
    !('userData' in material && (material.userData as { sharedMap?: boolean }).sharedMap)
  ) {
    disposeTexture(material.map);
  }

  if (material && typeof material === 'object' && 'dispose' in material) {
    (material as Material).dispose();
  }
}

function disposeTexture(texture: unknown): void {
  if (texture && typeof texture === 'object' && 'dispose' in texture) {
    (texture as Texture).dispose();
  }
}

function setNodeMaterialStyle(object: Object3D, color: number, opacity: number): void {
  object.traverse((child) => {
    if (!(child instanceof Mesh)) {
      return;
    }

    const materials = Array.isArray(child.material) ? child.material : [child.material];

    materials.forEach((material) => {
      if (!(material instanceof MeshLambertMaterial)) {
        return;
      }

      material.opacity = opacity;

      if (!material.userData.fileIconDecal) {
        material.color.setHex(color);
      }
    });
  });
}

function applyUvBoundedDecalShader(material: MeshLambertMaterial): void {
  material.onBeforeCompile = (shader) => {
    shader.fragmentShader = shader.fragmentShader.replace(
      '#include <map_fragment>',
      `
#ifdef USE_MAP
  if (vMapUv.x < 0.0 || vMapUv.x > 1.0 || vMapUv.y < 0.0 || vMapUv.y > 1.0) {
    discard;
  }
#endif
#include <map_fragment>
      `,
    );
  };
  material.customProgramCacheKey = () => 'uv-bounded-file-icon-decal';
}

function fileNodeGeometryFromObj(objSource: string): BufferGeometry {
  const vertices: Vec3[] = [];
  const normals: Vec3[] = [];
  const uvs: Vector2[] = [];
  const positions: number[] = [];
  const geometryNormals: number[] = [];
  const geometryUvs: number[] = [];

  objSource.split(/\r?\n/).forEach((line) => {
    const trimmed = line.trim();

    if (!trimmed || trimmed.startsWith('#')) {
      return;
    }

    const parts = trimmed.split(/\s+/);
    const kind = parts[0];

    if (kind === 'v') {
      vertices.push({
        x: Number(parts[1]),
        y: Number(parts[2]),
        z: Number(parts[3]),
      });
      return;
    }

    if (kind === 'vn') {
      normals.push({
        x: Number(parts[1]),
        y: Number(parts[2]),
        z: Number(parts[3]),
      });
      return;
    }

    if (kind === 'vt') {
      uvs.push(new Vector2(Number(parts[1]), Number(parts[2])));
      return;
    }

    if (kind !== 'f' || parts.length < 4) {
      return;
    }

    const faceVertices = parts.slice(1);

    for (let index = 1; index < faceVertices.length - 1; index += 1) {
      appendObjFaceVertex(faceVertices[0], vertices, normals, uvs, positions, geometryNormals, geometryUvs);
      appendObjFaceVertex(faceVertices[index], vertices, normals, uvs, positions, geometryNormals, geometryUvs);
      appendObjFaceVertex(faceVertices[index + 1], vertices, normals, uvs, positions, geometryNormals, geometryUvs);
    }
  });

  if (positions.length === 0) {
    return new BoxGeometry(1.15, 2.4, 0.42);
  }

  const geometry = new BufferGeometry();
  geometry.setAttribute('position', new Float32BufferAttribute(positions, 3));

  if (geometryNormals.length === positions.length) {
    geometry.setAttribute('normal', new Float32BufferAttribute(geometryNormals, 3));
  } else {
    geometry.computeVertexNormals();
  }

  if (geometryUvs.length === (positions.length / 3) * 2) {
    geometry.setAttribute('uv', new Float32BufferAttribute(geometryUvs, 2));
  }

  geometry.rotateY(Math.PI / 2);
  geometry.scale(0.9, 0.9, 0.9);
  geometry.center();
  geometry.computeBoundingBox();
  geometry.computeBoundingSphere();
  return geometry;
}

function appendObjFaceVertex(
  token: string,
  vertices: readonly Vec3[],
  normals: readonly Vec3[],
  uvs: readonly Vector2[],
  positions: number[],
  geometryNormals: number[],
  geometryUvs: number[],
): void {
  const [vertexIndex, uvIndex, normalIndex] = token.split('/');
  const vertex = vertices[objIndex(vertexIndex, vertices.length)];

  if (!vertex) {
    return;
  }

  positions.push(vertex.x, vertex.y, vertex.z);

  const uv = uvIndex ? uvs[objIndex(uvIndex, uvs.length)] : null;
  if (uv) {
    geometryUvs.push(uv.x, uv.y);
  }

  const normal = normalIndex ? normals[objIndex(normalIndex, normals.length)] : null;
  if (normal) {
    geometryNormals.push(normal.x, normal.y, normal.z);
  }
}

function objIndex(value: string, length: number): number {
  const index = Number.parseInt(value, 10);
  return index < 0 ? length + index : index - 1;
}

function fileExtension(path: string): string {
  const fileName = path.split('/').pop() ?? path;
  const dotIndex = fileName.lastIndexOf('.');

  return dotIndex >= 0 ? fileName.slice(dotIndex + 1).toLowerCase() : '';
}

function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value));
}

function easeOutCubic(value: number): number {
  return 1 - (1 - value) ** 3;
}

function clampInteger(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, Math.round(value)));
}

function controlModeForPointer(event: PointerEvent): DirectoryGraphSceneControlMode {
  if (event.button === 1 || event.button === 2 || event.shiftKey || event.altKey) {
    return 'pan';
  }

  return 'select';
}

function panOffsetForCamera(
  camera: PerspectiveCamera,
  deltaX: number,
  deltaY: number,
  panFactor: number,
): Vector3 {
  const forward = new Vector3();
  camera.getWorldDirection(forward);
  const right = new Vector3().crossVectors(forward, camera.up).normalize();
  const up = new Vector3().crossVectors(right, forward).normalize();

  return right
    .multiplyScalar(-deltaX * panFactor)
    .add(up.multiplyScalar(deltaY * panFactor));
}

function selectionIdToColor(selectionId: number): number {
  return selectionId & 0x00ff_ffff;
}

function selectionIdFromPixel(red: number, green: number, blue: number): number {
  return (red << 16) | (green << 8) | blue;
}

function shouldBaseLabelNode(kind: GraphNodeKind, depth: number): boolean {
  return kind === 'repo' || (kind === 'directory' && depth <= GRAPH_V0_DEPTH_STYLE_DEFAULTS.maxLabelDepth);
}

function addNullableId(ids: Set<string>, id: string | null): void {
  if (id) {
    ids.add(id);
  }
}

function normalizeVisibleEdgeIds(
  visibleEdgeIds: ReadonlySet<string> | readonly string[] | undefined,
): ReadonlySet<string> | null {
  if (!visibleEdgeIds) {
    return null;
  }

  return visibleEdgeIds instanceof Set ? visibleEdgeIds : new Set(visibleEdgeIds);
}

function addMapKeys(ids: Set<string>, map: ReadonlyMap<string, unknown>): void {
  for (const id of map.keys()) {
    ids.add(id);
  }
}

function addSetValues(ids: Set<string>, values: ReadonlySet<string>): void {
  for (const id of values) {
    ids.add(id);
  }
}

function graphDistanceForEdge(
  edge: EdgeSceneEntry,
  nodeDistanceById: ReadonlyMap<string, number> | null,
): number | null {
  if (!nodeDistanceById) {
    return null;
  }

  const sourceDistance = nodeDistanceById.get(edge.fromNodeId);
  const targetDistance = nodeDistanceById.get(edge.toNodeId);

  if (sourceDistance === undefined && targetDistance === undefined) {
    return null;
  }

  return Math.max(sourceDistance ?? targetDistance ?? 0, targetDistance ?? sourceDistance ?? 0);
}

function edgeConnectsNodeSet(edge: EdgeSceneEntry, nodeId: string, connectedNodeIds: ReadonlySet<string>): boolean {
  return (
    (edge.fromNodeId === nodeId && connectedNodeIds.has(edge.toNodeId)) ||
    (edge.toNodeId === nodeId && connectedNodeIds.has(edge.fromNodeId))
  );
}

function vectorFromPosition(position: LayoutNodePosition): Vector3 {
  return new Vector3(position.position.x, position.position.y, position.position.z);
}

function visibleSelectionIdForObject(object: Object3D | undefined): number | null {
  let current: Object3D | null | undefined = object;

  while (current) {
    if (!current.visible) {
      return null;
    }

    const selectionId = current.userData.selectionId;

    if (typeof selectionId === 'number') {
      return selectionId;
    }

    current = current.parent;
  }

  return null;
}

function opacityForDepth(depth: number): number {
  const distance =
    (depth - GRAPH_V0_DEPTH_STYLE_DEFAULTS.fadeStartDepth) /
    GRAPH_V0_DEPTH_STYLE_DEFAULTS.fadeDepthSpan;
  const fade = clamp(distance, 0, 1);
  return (
    GRAPH_V0_DEPTH_STYLE_DEFAULTS.minOpacity +
    (1 - fade) * (1 - GRAPH_V0_DEPTH_STYLE_DEFAULTS.minOpacity)
  );
}

function opacityForGraphDistance(distance: number): number {
  const fade = clamp(
    (distance - 1) / GRAPH_V0_DEPTH_STYLE_DEFAULTS.fadeDepthSpan,
    0,
    1,
  );
  return (
    GRAPH_V0_DEPTH_STYLE_DEFAULTS.minOpacity +
    (1 - fade) * (1 - GRAPH_V0_DEPTH_STYLE_DEFAULTS.minOpacity)
  );
}

function styleOpacity(depth: number, graphDistance: number | null): number {
  return graphDistance === null ? opacityForDepth(depth) : opacityForGraphDistance(graphDistance);
}

function baseNodeOpacity(kind: GraphNodeKind, depth: number, graphDistance: number | null): number {
  const opacity = styleOpacity(depth, graphDistance);

  if (kind === 'file') {
    return opacity;
  }

  return Math.max(0.08, opacity * 0.2);
}

function activeNodeOpacity(kind: GraphNodeKind): number {
  return kind === 'file' ? 1 : 0.38;
}

function directoryGraphSceneThemeFromCss(element: HTMLElement): DirectoryGraphSceneTheme {
  return {
    background: cssColorHex(element, '--scene-background'),
    edge: cssColorHex(element, '--scene-edge'),
    distantEdge: cssColorHex(element, '--scene-distant-edge'),
    repo: cssColorHex(element, '--node-repo'),
    directory: cssColorHex(element, '--node-directory'),
    file: cssColorHex(element, '--node-file'),
    selected: cssColorHex(element, '--scene-selected'),
    highlighted: cssColorHex(element, '--scene-highlighted'),
    labelText: cssCustomProperty(element, '--color-text'),
    labelBackground: cssCustomProperty(element, '--scene-label-background'),
  };
}

function cssColorHex(element: HTMLElement, propertyName: string): number {
  return new Color(cssCustomProperty(element, propertyName)).getHex();
}

function cssCustomProperty(element: HTMLElement, propertyName: string): string {
  const elementValue = getComputedStyle(element).getPropertyValue(propertyName).trim();

  if (elementValue) {
    return elementValue;
  }

  return getComputedStyle(element.ownerDocument.documentElement).getPropertyValue(propertyName).trim();
}

function styleFadeBlend(depth: number, graphDistance: number | null): number {
  return 1 - styleOpacity(depth, graphDistance);
}

function stableLayoutOptionsKey(options: LayoutOptions | undefined): string {
  if (!options) {
    return '';
  }

  return Object.entries(options)
    .filter(([, value]) => value !== undefined)
    .sort(([leftKey], [rightKey]) => leftKey.localeCompare(rightKey))
    .map(([key, value]) => `${key}:${value}`)
    .join('|');
}

function layoutForAlgorithm(
  graph: RenderGraph,
  layoutAlgorithm: string,
  layoutOptions: LayoutOptions,
): LayoutResult {
  if (layoutAlgorithm === 'layered-grid') {
    return layoutLayeredGrid(graph, layoutOptions);
  }

  if (layoutAlgorithm === 'safe-radial-tree') {
    return layoutSafeRadialTree(graph, layoutOptions);
  }

  if (layoutAlgorithm === 'weighted-safe-radial-tree') {
    return layoutWeightedSafeRadialTree(graph, layoutOptions);
  }

  return layoutRadialTree(graph, layoutOptions);
}

function layoutBounds(positions: ReadonlyMap<string, LayoutNodePosition>): LayoutBounds | null {
  return layoutBoundsForEntries(positions.values());
}

function layoutBoundsForEntries(positions: Iterable<LayoutNodePosition>): LayoutBounds | null {
  const positionList = Array.from(positions);

  if (positionList.length === 0) {
    return null;
  }

  const min = new Vector3(Number.POSITIVE_INFINITY, Number.POSITIVE_INFINITY, Number.POSITIVE_INFINITY);
  const max = new Vector3(Number.NEGATIVE_INFINITY, Number.NEGATIVE_INFINITY, Number.NEGATIVE_INFINITY);

  for (const position of positionList) {
    min.x = Math.min(min.x, position.position.x - position.radius);
    min.y = Math.min(min.y, position.position.y - position.radius);
    min.z = Math.min(min.z, position.position.z - position.radius);
    max.x = Math.max(max.x, position.position.x + position.radius);
    max.y = Math.max(max.y, position.position.y + position.radius);
    max.z = Math.max(max.z, position.position.z + position.radius);
  }

  const center = min.clone().add(max).multiplyScalar(0.5);
  const radius = Math.max(1, max.clone().sub(center).length());

  return { center, radius };
}

function isEditableShortcutTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) {
    return false;
  }

  return (
    target.isContentEditable ||
    target instanceof HTMLInputElement ||
    target instanceof HTMLSelectElement ||
    target instanceof HTMLTextAreaElement
  );
}

function directedRelationKey(fromNodeId: string, toNodeId: string): string {
  return `${fromNodeId}\u0000${toNodeId}`;
}

function relationPairKey(leftNodeId: string, rightNodeId: string): string {
  return leftNodeId < rightNodeId
    ? directedRelationKey(leftNodeId, rightNodeId)
    : directedRelationKey(rightNodeId, leftNodeId);
}

function labelTexture(label: string, theme: DirectoryGraphSceneTheme): CanvasTexture {
  const canvas = document.createElement('canvas');
  const context = canvas.getContext('2d');

  if (!context) {
    throw new Error('2D canvas context is required for graph labels');
  }

  const text = truncateLabel(label);
  const width = 512;
  const height = 128;
  canvas.width = width;
  canvas.height = height;
  context.clearRect(0, 0, width, height);
  context.fillStyle = theme.labelBackground;
  roundRect(context, 18, 28, width - 36, 68, 16);
  context.fill();
  context.fillStyle = theme.labelText;
  context.font = '600 38px Inter, ui-sans-serif, system-ui, sans-serif';
  context.textAlign = 'center';
  context.textBaseline = 'middle';
  context.fillText(text, width / 2, height / 2 + 1, width - 64);

  const texture = new CanvasTexture(canvas);
  texture.colorSpace = NoColorSpace;
  return texture;
}

function truncateLabel(label: string): string {
  const maxLength = 22;
  return label.length <= maxLength ? label : `${label.slice(0, maxLength - 1)}...`;
}

function roundRect(
  context: CanvasRenderingContext2D,
  x: number,
  y: number,
  width: number,
  height: number,
  radius: number,
): void {
  context.beginPath();
  context.moveTo(x + radius, y);
  context.arcTo(x + width, y, x + width, y + height, radius);
  context.arcTo(x + width, y + height, x, y + height, radius);
  context.arcTo(x, y + height, x, y, radius);
  context.arcTo(x, y, x + width, y, radius);
  context.closePath();
}
