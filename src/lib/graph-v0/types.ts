export type GraphNodeKind = 'repo' | 'directory' | 'file';

export type GraphEdgeKind =
  | 'contains'
  | 'imports'
  | 'calls'
  | 'references_type'
  | 'passes_data'
  | 'reads_data'
  | 'writes_data'
  | 'borrows_data'
  | 'mutably_borrows_data'
  | 'copies_data'
  | 'tests'
  | 'configures'
  | 'implements_contract';

export type GraphEdgeDirection = 'directed' | 'undirected';

export type GraphEdgeConfidence = 'exact' | 'inferred' | 'partial';

export type GraphEdgeProvenance = 'rust_analyzer' | 'syn' | 'normalized' | 'tree_sitter';

export type FileRelationDetail =
  | 'structure'
  | 'imports'
  | 'calls'
  | 'data'
  | 'tests'
  | 'configuration'
  | 'contracts';

export type FocusedFileLayoutAlgorithmId =
  | 'grid'
  | 'flow-layered'
  | 'dag-layered'
  | 'force-directed'
  | 'circular';

export type FocusedCircularBundlingMode =
  | 'hierarchy'
  | 'adjacency-fanout'
  | 'none';

export type SourceLanguage = 'rust' | 'typescript' | 'javascript' | 'python' | 'csharp' | 'unknown';

export type Vec3 = {
  readonly x: number;
  readonly y: number;
  readonly z: number;
};

export type RenderGraphNode = {
  readonly id: string;
  readonly kind: GraphNodeKind;
  readonly name: string;
  readonly path: string;
  readonly parentId?: string;
  readonly childIds: readonly string[];
  readonly language?: SourceLanguage;
};

export type RenderGraphEdge = {
  readonly id: string;
  readonly kind: GraphEdgeKind;
  readonly fromNodeId: string;
  readonly toNodeId: string;
  readonly weight?: number;
  readonly direction?: GraphEdgeDirection;
  readonly confidence?: GraphEdgeConfidence;
  readonly provenance?: GraphEdgeProvenance;
  readonly evidenceCount?: number;
  readonly visibleAtDetails?: readonly FileRelationDetail[];
};

export type RenderGraph = {
  readonly rootNodeId: string;
  readonly nodes: readonly RenderGraphNode[];
  readonly edges: readonly RenderGraphEdge[];
};

export type DirectoryGraphSceneTheme = {
  readonly background: number;
  readonly edge: number;
  readonly distantEdge: number;
  readonly repo: number;
  readonly directory: number;
  readonly file: number;
  readonly selected: number;
  readonly highlighted: number;
  readonly labelText: string;
  readonly labelBackground: string;
};

export type DirectoryGraphSceneOptions = {
  readonly layoutAlgorithm: LayoutAlgorithmId;
  readonly focusedFileLayoutAlgorithm?: FocusedFileLayoutAlgorithmId;
  readonly focusedCircularBundlingMode?: FocusedCircularBundlingMode;
  readonly layoutOptions?: LayoutOptions;
  readonly edgeStyle?: DirectoryGraphEdgeStyle;
  readonly rootEdgeStyle?: DirectoryGraphEdgeStyle;
  readonly leafDirectoryEdgeStyle?: DirectoryGraphLeafEdgeStyle;
  readonly selectedNodeId?: string | null;
  readonly selectedEdgeId?: string | null;
  readonly nodeDistanceById?: ReadonlyMap<string, number> | null;
  readonly highlightedNodeIds?: readonly string[];
  readonly highlightedEdgeIds?: readonly string[];
  readonly labeledNodeIds?: readonly string[];
  readonly visibleEdgeIds?: ReadonlySet<string> | readonly string[];
  readonly onSelect?: (selection: DirectoryGraphSceneSelection) => void;
  /** Return true when the workspace handled navigation (for example, symbol detail). */
  readonly onNavigate?: (key: import('../intent/keyboardNavigation').GraphNavigationKey) => boolean;
};

export type DirectoryGraphSceneSelection = {
  readonly kind: SelectionEntityKind;
  readonly id: string;
} | {
  readonly kind: 'none';
};

export type DirectoryGraphSceneControlMode = 'select' | 'orbit' | 'pan';

export type DirectoryGraphEdgeStyle = 'straight' | 'bezier' | 'c-curve' | 'elbow';

export type DirectoryGraphLeafEdgeStyle = DirectoryGraphEdgeStyle | 'global';

export type DirectoryGraphNeighborhood = {
  readonly highlightedNodeIds: readonly string[];
  readonly highlightedEdgeIds: readonly string[];
  readonly labeledNodeIds: readonly string[];
  readonly firstLevelNodeIds: readonly string[];
  readonly secondLevelNodeIds: readonly string[];
};

export type LayoutAlgorithmId =
  | 'radial-tree'
  | 'safe-radial-tree'
  | 'weighted-safe-radial-tree'
  | 'layered-grid';

export type LayoutOptions = Partial<{
  readonly depthSpacing: number;
  readonly siblingSpacing: number;
  readonly layerSpacing: number;
  readonly rootLayerSpacing: number;
  readonly gridColumns: number;
  readonly nodeRadius: number;
  readonly directoryRadius: number;
  readonly repoRadius: number;
}>;

export type LayoutNodePosition = {
  readonly nodeId: string;
  readonly position: Vec3;
  readonly radius: number;
  readonly depth: number;
  readonly order: number;
};

export type LayoutResult = {
  readonly algorithm: LayoutAlgorithmId;
  readonly positions: ReadonlyMap<string, LayoutNodePosition>;
};

export type SelectionEntityKind = 'node' | 'edge';

export type DecodedSelectionId = {
  readonly kind: SelectionEntityKind;
  readonly index: number;
  readonly selectionId: number;
};

export type SelectionPoint = {
  readonly x: number;
  readonly y: number;
};

export type SelectionSampleBuffer = {
  readonly width: number;
  readonly height: number;
  readonly ids: ArrayLike<number>;
  readonly depths?: ArrayLike<number>;
};

export type SelectionOptions = Partial<{
  readonly radius: number;
}>;

export type SelectionHit = DecodedSelectionId & {
  readonly x: number;
  readonly y: number;
  readonly depth: number;
  readonly distanceSquared: number;
};
