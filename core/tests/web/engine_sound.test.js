// examples/game/engine_sound.dn in the browser, with a sound device that
// only takes notes: loops made before the first press start with it, the
// handle fades and stops, and one-shot samples play once.
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const played = [];
class FakeAudio extends EventTarget {
  state = "suspended";
  currentTime = 1;
  destination = "out";
  resume() { if (this.state !== "running") { this.state = "running"; setTimeout(() => this.dispatchEvent(new Event("statechange"))); } return Promise.resolve(); }
  createBuffer(channels, length, rate) { const data = new Float32Array(length); return { length, sampleRate: rate, getChannelData: () => data }; }
  createGain() {
    const ramps = [];
    return { ramps, connect: (to) => to, gain: { value: 1, cancelScheduledValues() {}, setValueAtTime(v) { this.value = v; }, linearRampToValueAtTime(v, t) { this.value = v; ramps.push([v, Math.round((t - 1) * 1000) / 1000]); } } };
  }
  createDynamicsCompressor() {
    const p = () => ({ value: 0 });
    return { threshold: p(), knee: p(), ratio: p(), attack: p(), release: p(), connect: (to) => to };
  }
  createBufferSource() {
    const s = { connect: (g) => { s.out = g; return g; }, start: () => { s.first = s.out.gain.value; played.push(s); }, stop: (t) => { s.stopped = t; } };
    return s;
  }
}
globalThis.AudioContext = FakeAudio;
export default async (t) => {
  const key = async (code) => {
    dispatchEvent(new KeyboardEvent("keydown", { code, key: code, bubbles: true }));
    await wait(80);
    dispatchEvent(new KeyboardEvent("keyup", { code, key: code, bubbles: true }));
    await wait(40);
  };
  await wait(150);
  t.eq(played.length, 0, "nothing plays before the player presses anything");
  await key("ShiftLeft");
  t.eq(played.map((s) => [s.loop, s.buffer.length, s.buffer.sampleRate]), [[true, 11025, 22050], [true, 17640, 22050]], "then both loops start");
  const [engine, music] = played;
  t.eq(music.first, 0.5, "at the volume asked for");
  t.eq(Math.max(...music.buffer.getChannelData(0)) > 0.3, true, "with the samples made");
  await key("Space");
  t.eq(engine.out.ramps.some(([v, over]) => v > 0 && over === 0.05), true, "the engine gets louder over 0.05 s");
  await key("KeyF");
  t.eq(music.out.ramps.at(-1), [0, 2], "the tune fades over 2 s");
  await key("KeyS");
  t.eq([music.out.ramps.at(-1), music.stopped > 1], [[0, 0.005], true], "and stops");
  await key("Enter");
  t.eq(played.length, 3, "a blip");
  t.eq([played[2].loop, played[2].buffer.length, played[2].first], [false, 2205, 0.6], "played once");
};
