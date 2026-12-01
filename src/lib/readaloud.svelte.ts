// Read aloud with the Windows voices (Web Speech API in WebView2): no download, no size.
// Speaks sentence by sentence so the current sentence is shown and pause/resume is exact.
import { api } from "./ipc";
import { activeTab } from "./state.svelte";

export const readAloudState = $state({
  on: false,
  playing: false,
  page: 0,
  sentence: "",
  index: 0,
  total: 0,
  rate: 1,
  voice: "",
  voices: [] as { name: string; lang: string }[],
  started: false,
  spoken: 0,
});

let sentences: string[] = [];
let token = 0;

export function loadVoices() {
  const v = speechSynthesis.getVoices();
  readAloudState.voices = v.map((x) => ({ name: x.name, lang: x.lang }));
  if (!readAloudState.voice && v.length) readAloudState.voice = (v.find((x) => x.default) ?? v[0]).name;
}

export function splitSentences(text: string): string[] {
  const clean = text.replace(/-\n/g, "").replace(/\s*\n\s*/g, " ").replace(/\s+/g, " ").trim();
  if (!clean) return [];
  return clean.match(/[^.!?…]+[.!?…]+["')\]]*\s*|[^.!?…]+$/g)?.map((s) => s.trim()).filter(Boolean) ?? [clean];
}

async function loadPage(page: number) {
  const t = activeTab();
  if (!t) return;
  const text = await api.plainText(t.id, page, page + 1).catch(() => "");
  sentences = splitSentences(text);
  readAloudState.page = page;
  readAloudState.index = 0;
  readAloudState.total = sentences.length;
}

function speakNext(my: number) {
  if (my !== token || !readAloudState.playing) return;
  const t = activeTab();
  if (!t) return stop();
  if (readAloudState.index >= sentences.length) {
    const next = readAloudState.page + 1;
    if (next >= t.count) return stop();
    loadPage(next).then(() => {
      t.go(next);
      speakNext(my);
    });
    return;
  }
  const s = sentences[readAloudState.index];
  readAloudState.sentence = s;
  const u = new SpeechSynthesisUtterance(s);
  const v = speechSynthesis.getVoices().find((x) => x.name === readAloudState.voice);
  if (v) u.voice = v;
  u.rate = readAloudState.rate;
  u.onstart = () => {
    readAloudState.started = true;
    readAloudState.spoken++;
  };
  const advance = () => {
    if (my !== token) return;
    readAloudState.index++;
    speakNext(my);
  };
  u.onend = advance;
  u.onerror = advance;
  speechSynthesis.speak(u);
}

export async function play() {
  const t = activeTab();
  if (!t) return;
  const my = ++token;
  speechSynthesis.cancel();
  if (!sentences.length || readAloudState.page !== t.page) await loadPage(t.page);
  readAloudState.playing = true;
  speakNext(my);
}

export function pause() {
  token++;
  readAloudState.playing = false;
  speechSynthesis.cancel();
}

export function stop() {
  token++;
  readAloudState.playing = false;
  readAloudState.sentence = "";
  sentences = [];
  speechSynthesis.cancel();
}

export function skip(d: number) {
  readAloudState.index = Math.max(0, Math.min(Math.max(0, sentences.length - 1), readAloudState.index + d));
  if (readAloudState.playing) {
    const my = ++token;
    speechSynthesis.cancel();
    speakNext(my);
  }
}
