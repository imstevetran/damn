export function metres(feet) {
  return Math.round(feet * 0.3048 * 100) / 100;
}

export function feet(metres) {
  return Math.round((metres / 0.3048) * 100) / 100;
}

export function inches(feet) {
  return feet * 12;
}
