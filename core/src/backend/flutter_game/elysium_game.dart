// Sound for Damn games on phones and desktops (decision 28). The app's
// runtime (elysium_ui.dart) talks to the platform code over the
// 'elysium/game' channel: 'load' {id, samples, rate}, then 'play' {id, volume,
// loop, voice}, and 'volume' {voice, volume, seconds} and 'stop' {voice}.
library;
