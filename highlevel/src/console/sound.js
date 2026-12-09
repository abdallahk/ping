// The console's sounds: a soft click as a button is pressed, a lighter one as
// a choice is made, and a short chime when something long is done. Made as
// they play with the Web Audio API, from nothing but tones and a breath of
// noise. They can be turned off, and stay off, from the top bar or Settings.
'use strict';

const Sound = (() => {
  let ctx = null;
  let out = null;
  let noiseBuffer = null;
  let lastAt = 0;

  const enabled = () => localStorage.getItem('highlevel-sound') !== 'off';

  function audio() {
    if (!ctx) {
      const Ctx = window.AudioContext || window.webkitAudioContext;
      if (!Ctx) return null;
      ctx = new Ctx();
      out = ctx.createGain();
      out.gain.value = 0.8;
      out.connect(ctx.destination);
    }
    if (ctx.state === 'suspended') ctx.resume();
    return ctx;
  }

  /// A short burst of noise that dies away at once: the body of a click.
  function noise(a) {
    if (!noiseBuffer) {
      const length = Math.floor(a.sampleRate * 0.04);
      noiseBuffer = a.createBuffer(1, length, a.sampleRate);
      const data = noiseBuffer.getChannelData(0);
      for (let i = 0; i < length; i++) data[i] = (Math.random() * 2 - 1) * Math.pow(1 - i / length, 6);
    }
    const source = a.createBufferSource();
    source.buffer = noiseBuffer;
    return source;
  }

  function tone(a, at, freq, length, volume, type, glide) {
    const osc = a.createOscillator();
    const gain = a.createGain();
    osc.type = type || 'sine';
    osc.frequency.setValueAtTime(freq, at);
    if (glide) osc.frequency.exponentialRampToValueAtTime(glide, at + length);
    gain.gain.setValueAtTime(0.0001, at);
    gain.gain.exponentialRampToValueAtTime(volume, at + 0.005);
    gain.gain.exponentialRampToValueAtTime(0.0001, at + length);
    osc.connect(gain).connect(out);
    osc.start(at);
    osc.stop(at + length + 0.03);
  }

  const SOUNDS = {
    click(a, at) {
      const burst = noise(a);
      const band = a.createBiquadFilter();
      band.type = 'bandpass';
      band.frequency.value = 3400;
      band.Q.value = 0.9;
      const gain = a.createGain();
      gain.gain.value = 0.18;
      burst.connect(band).connect(gain).connect(out);
      burst.start(at);
      tone(a, at, 1750, 0.03, 0.03, 'sine', 1100);
    },
    select(a, at) {
      tone(a, at, 1180, 0.055, 0.032, 'sine', 1560);
      tone(a, at, 590, 0.07, 0.016, 'triangle');
    },
    done(a, at) {
      tone(a, at, 784, 0.22, 0.045);
      tone(a, at + 0.085, 1175, 0.34, 0.04);
      tone(a, at + 0.085, 2350, 0.2, 0.008);
    },
    error(a, at) {
      tone(a, at, 311, 0.18, 0.05, 'triangle', 233);
    },
  };

  function play(kind) {
    if (!enabled() || !SOUNDS[kind]) return;
    const a = audio();
    if (!a) return;
    const now = a.currentTime;
    // A click and the change it makes are one sound, not two.
    if ((kind === 'click' || kind === 'select') && now - lastAt < 0.05) return;
    lastAt = now;
    try { SOUNDS[kind](a, now + 0.002); } catch (e) { /* no sound is no harm */ }
  }

  function set(on) {
    localStorage.setItem('highlevel-sound', on ? 'on' : 'off');
    if (on) { lastAt = 0; play('select'); }
  }

  const CHOICE = '[role="radio"], [role="switch"], input[type="checkbox"], input[type="radio"], label.check, .choice, .seg-control button, .seg button, .stack-card';
  document.addEventListener('click', (e) => {
    const el = e.target.closest('button, a[href], summary, ' + CHOICE);
    if (!el || el.disabled || el.getAttribute('aria-disabled') === 'true' || el.closest('.sound-toggle')) return;
    play(el.matches(CHOICE) ? 'select' : 'click');
  }, true);

  return { play, enabled, set };
})();

/// The button that turns the sounds on and off.
function SoundToggle(cls) {
  const on = Sound.enabled();
  return h('button', { class: 'sound-toggle ' + (cls || ''), 'aria-pressed': String(on), title: on ? t('Sounds on: turn them off') : t('Sounds off: turn them on'), 'aria-label': on ? t('Turn sounds off') : t('Turn sounds on'),
    onclick: () => { Sound.set(!on); if (S.state) render(); else if (S.ws) renderWorkspace(); } },
  Icon(on ? 'Volume2' : 'VolumeX'), cls && cls.includes('nav-item') ? h('span', { class: 'nav-label' }, on ? t('Sounds on') : t('Sounds off')) : '');
}
