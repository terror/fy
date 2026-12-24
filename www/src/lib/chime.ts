const NOTES = [0, 3, 5, 7, 10, 12, 15, 17];
const ROOT = 392;
const LIMIT = 6;

let context: AudioContext | undefined;
let playing = 0;

export function chime(bug: number) {
  if (playing >= LIMIT) return;

  context ??= new AudioContext();

  const { currentTime, destination } = context;
  const note = context.createOscillator();
  const volume = context.createGain();

  note.type = 'triangle';
  note.frequency.value = ROOT * 2 ** (NOTES[bug % NOTES.length] / 12);
  volume.gain.setValueAtTime(0, currentTime);
  volume.gain.linearRampToValueAtTime(0.04, currentTime + 0.01);
  volume.gain.exponentialRampToValueAtTime(0.0001, currentTime + 0.5);
  note.connect(volume).connect(destination);
  note.start();
  note.stop(currentTime + 0.5);

  playing += 1;

  note.onended = () => {
    playing -= 1;
  };
}
