function plain(o) { if (o === null || typeof o !== 'object' || Array.isArray(o)) return false; const p = Object.getPrototypeOf(o); return p === null || p === Object.prototype }
function redux(obj) { if (typeof obj !== 'object' || obj === null) return false; let proto = obj; while (Object.getPrototypeOf(proto) !== null) { proto = Object.getPrototypeOf(proto) } return Object.getPrototypeOf(obj) === proto }
class Box { constructor() { this.a = 1 } }
module.exports = () => [{}, { a: 1 }, [], null, 3, 'x', new Date(0), new Map(), /a/, new Box(), () => 1, new Error('x')].map((x) => [plain(x), redux(x)])
