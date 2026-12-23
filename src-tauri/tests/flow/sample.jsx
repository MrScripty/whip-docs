import Row from './row';
export const List = ({ items, onPick }) => items.map((item) => <Row item={item} onClick={() => onPick(item)} />);
export default List;
