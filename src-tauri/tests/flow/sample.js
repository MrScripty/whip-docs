const { save, open: openStore } = require('./store');
export * from './again';
export { make as build } from './make';
class Counter extends Base {
  constructor(start) { super(start); this.count = start; }
  add(by = 1) { this.count += by; return save(this.count, by); }
}
module.exports = { Counter };
