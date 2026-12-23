import React from 'react'; import { Panel } from './panel';
export default function App({ title, items }: Props) { const [n, setN] = useState(0); return <Panel title={title} count={n + 1} onPick={(x) => setN(x)}><p>{items.map((i) => <Row key={i.id} item={i} />)}</p></Panel>; }
interface P extends Q, R<T> { a: number } class X extends Y implements Z {}
