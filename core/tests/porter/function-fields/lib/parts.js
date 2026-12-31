export function defaults() {
  return { size: 2 };
}

export class Box {
  constructor(size) {
    this.size = size;
  }
  area() {
    return this.size * this.size;
  }
}
